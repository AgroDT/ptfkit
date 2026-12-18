//! Local snapshots of formatted outputs. No checkout-specific state is stored.
mod hash;
mod inputs;
#[cfg(test)]
mod tests;

use std::{
    collections::{BTreeMap, BTreeSet},
    fmt, fs,
    ops::Bound::Unbounded,
    path::{Path, PathBuf},
};

use anyhow::{Context, Result, ensure};
use redb::{
    Database, ReadableDatabase, ReadableTable, ReadableTableMetadata, StorageBackend,
    TableDefinition, WriteTransaction, backends::FileBackend,
};
use redb_derive::Value;

use crate::{
    output::{self, Output},
    specs,
    targets::{self, Source},
};
use hash::Hash;
use inputs::Inputs;

// Generator, publication, YAML digest, dependency digest.
type SourceKey = (Hash, String, Hash, Hash);
const SNAPSHOTS: TableDefinition<Hash, Snapshot> = TableDefinition::new("snapshots");
const SOURCES: TableDefinition<SourceKey, Publication> = TableDefinition::new("sources");
const BLOBS: TableDefinition<Hash, &[u8]> = TableDefinition::new("blobs");

#[derive(Debug, Clone, Value)]
struct Artifact {
    path: String,
    raw: Hash,
    blob: Hash,
    size: u64,
}

#[derive(Debug, Value)]
struct Publication {
    inputs: Vec<(String, Hash)>,
    metadata: Vec<Source>,
    outputs: Vec<Artifact>,
}

#[derive(Debug, Value)]
struct Snapshot {
    sequence: u64,
    generator: Hash,
    sources: Vec<SourceKey>,
    shared: Vec<Artifact>,
}

#[derive(clap::Subcommand)]
pub(crate) enum Command {
    /// Show the cache path, database size and object counts.
    Info,
    /// Delete the selected cache database.
    Clear,
}

#[derive(Debug, serde::Serialize)]
#[serde(tag = "status", rename_all = "snake_case")]
pub(crate) enum Report {
    Empty {
        path: PathBuf,
    },
    Exists {
        path: PathBuf,
        size: u64,
        snapshots: u64,
        source_results: u64,
        blobs: u64,
    },
    Cleared {
        path: PathBuf,
        size: u64,
    },
}

impl fmt::Display for Report {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Empty { path } => {
                write!(f, "Path: {}\nStatus: empty", path.display())
            }
            Self::Exists {
                path,
                size,
                snapshots,
                source_results,
                blobs,
            } => {
                write!(
                    f,
                    "Path: {}\nStatus: exists\nSize: {size}\nSnapshots: {snapshots}\nSource results: {source_results}\nBlobs: {blobs}",
                    path.display()
                )
            }
            Self::Cleared { path, size } => {
                write!(f, "Path: {}\nStatus: cleared\nSize: {size}", path.display())
            }
        }
    }
}

impl Command {
    pub(crate) fn run(self, path: PathBuf) -> Result<Report> {
        if path.try_exists()? {
            let size = fs::metadata(&path)?.len();
            match self {
                Self::Clear => {
                    let file = fs::File::options().read(true).write(true).open(&path)?;
                    // Use redb's native locks without parsing a possibly corrupt database.
                    let backend = FileBackend::new(file);
                    ensure!(
                        backend.try_lock_range(Unbounded, Unbounded)?,
                        "codegen cache is busy"
                    );
                    fs::remove_file(&path)?;
                    Ok(Report::Cleared { path, size })
                }
                Self::Info => {
                    let db = Database::open(&path)?;
                    let tx = db.begin_read()?;
                    if tx.list_tables()?.next().is_none() {
                        return Ok(Report::Empty { path });
                    }
                    let snapshots = tx.open_table(SNAPSHOTS)?.len()?;
                    let source_results = tx.open_table(SOURCES)?.len()?;
                    let blobs = tx.open_table(BLOBS)?.len()?;
                    Ok(Report::Exists {
                        path,
                        size,
                        snapshots,
                        source_results,
                        blobs,
                    })
                }
            }
        } else {
            Ok(Report::Empty { path })
        }
    }
}

#[derive(Debug, serde::Serialize)]
pub(crate) struct GenerationReport {
    specifications: Specifications,
    files: Files,
}

#[derive(Debug, serde::Serialize)]
struct Specifications {
    total: usize,
    rebuilt: usize,
}

#[derive(Debug, serde::Serialize)]
struct Files {
    total: usize,
    written: usize,
}

impl fmt::Display for GenerationReport {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Self {
            specifications,
            files,
        } = self;
        write!(
            f,
            "Specifications rebuilt: {}/{}\nFiles written: {}/{}",
            specifications.rebuilt, specifications.total, files.written, files.total
        )
    }
}

pub(crate) fn generate(root: &Path, force: bool, path: &Path) -> Result<GenerationReport> {
    fs::create_dir_all(path.parent().context("finding cache directory")?)?;
    let db = Database::create(path)?;
    let root = root.canonicalize()?;
    let inputs = Inputs::read(&root)?;
    generate_with(&root, &db, &inputs, force)
}

fn generate_with(
    root: &Path,
    db: &Database,
    inputs: &Inputs,
    force: bool,
) -> Result<GenerationReport> {
    let tx = db.begin_write()?;
    let hit = if force {
        None
    } else {
        tx.open_table(SNAPSHOTS)?
            .get(inputs.state)?
            .map(|v| v.value())
    };
    let (snapshot, rebuilt, staged) = if let Some(snapshot) = hit {
        tx.abort()?;
        (snapshot, 0, output::Staged::new())
    } else {
        let result = build(root, &tx, inputs, force)?;
        tx.commit()?;
        result
    };
    let tx = db.begin_read()?;
    let sources = tx.open_table(SOURCES)?;
    let blobs = tx.open_table(BLOBS)?;
    let mut files = BTreeMap::new();
    let mut add = |file: Artifact| -> Result<()> {
        ensure!(
            files.insert(PathBuf::from(&file.path), file.blob).is_none(),
            "duplicate generated path {}",
            file.path
        );
        Ok(())
    };
    for key in snapshot.sources {
        for file in sources
            .get(key)?
            .context("missing cached publication")?
            .value()
            .outputs
        {
            add(file)?;
        }
    }
    for file in snapshot.shared {
        add(file)?;
    }
    let written = output::apply(root, &files, staged, |path, hash| {
        let blob = blobs.get(hash)?.context("missing cached blob")?;
        output::write(path, blob.value())
    })?;
    Ok(GenerationReport {
        specifications: Specifications {
            total: inputs.specs.len(),
            rebuilt,
        },
        files: Files {
            total: files.len(),
            written,
        },
    })
}

fn reuse(tx: &WriteTransaction, inputs: &Inputs) -> Result<BTreeMap<SourceKey, Publication>> {
    let table = tx.open_table(SOURCES)?;
    let mut hits = BTreeMap::new();
    let mut covered = BTreeSet::new();
    for (slug, hash) in &inputs.specs {
        if covered.contains(slug) {
            continue;
        }
        let key = |suffix| (inputs.generator, slug.clone(), *hash, [suffix; 32]);
        for item in table.range(key(0)..=key(255))? {
            let (k, v) = item?;
            let result = v.value();
            if result
                .inputs
                .iter()
                .all(|(path, h)| inputs.files.get(path) == Some(h))
                && result.metadata.iter().all(|s| !covered.contains(&s.slug))
            {
                covered.extend(result.metadata.iter().map(|s| s.slug.clone()));
                hits.insert(k.value(), result);
                break;
            }
        }
    }
    Ok(hits)
}

fn build(
    root: &Path,
    tx: &WriteTransaction,
    inputs: &Inputs,
    force: bool,
) -> Result<(Snapshot, usize, output::Staged)> {
    let mut hits = if force {
        BTreeMap::new()
    } else {
        reuse(tx, inputs)?
    };
    let mut dependencies = BTreeMap::<String, BTreeSet<PathBuf>>::new();
    let loaded = loop {
        let covered = hits
            .values()
            .flat_map(|p| p.metadata.iter().map(|s| s.slug.as_str()))
            .collect::<BTreeSet<_>>();
        let loaded = specs::load_selected(
            root,
            |slug| !covered.contains(slug),
            |slug, path| {
                dependencies
                    .entry(slug.to_owned())
                    .or_default()
                    .insert(path.to_owned());
            },
        )?;
        // A new collection changes the common QRF tables and consecutive model IDs.
        let cached_groups = hits.values().filter(|p| p.metadata[0].qrf).count();
        if cached_groups == 0
            || (cached_groups == 1
                && !loaded
                    .entries
                    .iter()
                    .any(|e| e.spec.functions.iter().any(crate::qrf::enabled)))
        {
            break loaded;
        }
        hits.retain(|_, p| !p.metadata[0].qrf);
    };
    crate::validate_entries(&loaded.entries)?;
    let rebuilt = loaded.entries.len();
    let mut metadata = hits
        .values()
        .flat_map(|p| p.metadata.iter().cloned())
        .collect::<Vec<_>>();
    let mut pending = Vec::new();
    let mut outputs = Vec::new();
    for group in targets::groups(loaded.entries) {
        let mut deps = BTreeMap::new();
        for entry in &group {
            for path in std::iter::once(&entry.path)
                .chain(dependencies.get(&entry.slug).into_iter().flatten())
            {
                let name = path
                    .strip_prefix(root)?
                    .to_str()
                    .context("invalid input path")?;
                deps.insert(
                    name.to_owned(),
                    *inputs
                        .files
                        .get(name)
                        .with_context(|| format!("untracked input {name}"))?,
                );
            }
        }
        let slug = group[0].slug.clone();
        let key = (
            inputs.generator,
            slug.clone(),
            inputs.specs[&slug],
            hash::digest(&deps),
        );
        let (sources, files) = targets::local(group)?;
        metadata.extend(sources.iter().cloned());
        let paths = paths(&files)?;
        outputs.extend(files);
        pending.push((
            key,
            Publication {
                inputs: deps.into_iter().collect(),
                metadata: sources,
                outputs: Vec::new(),
            },
            paths,
        ));
    }
    metadata.sort_by(|a, b| a.slug.cmp(&b.slug));
    outputs.extend(targets::shared(&metadata, &loaded.definitions)?);
    let mut snapshots = tx.open_table(SNAPSHOTS)?;
    let mut sequence = 0;
    let mut previous: Option<Snapshot> = None;
    for row in snapshots.iter()? {
        let snapshot = row?.1.value();
        sequence = sequence.max(snapshot.sequence);
        if !force
            && snapshot.generator == inputs.generator
            && previous
                .as_ref()
                .is_none_or(|s| s.sequence < snapshot.sequence)
        {
            previous = Some(snapshot);
        }
    }
    let mut sources = tx.open_table(SOURCES)?;
    let mut old = BTreeMap::new();
    if let Some(snapshot) = previous {
        for key in &snapshot.sources {
            for file in sources.get(key)?.context("missing source")?.value().outputs {
                old.insert(file.path.clone(), file);
            }
        }
        for file in snapshot.shared {
            old.insert(file.path.clone(), file);
        }
    }
    let (mut artifacts, staged) = store(root, tx, outputs, &old)?;
    for file in hits.values().flat_map(|p| &p.outputs) {
        ensure!(
            !artifacts.contains_key(&file.path),
            "duplicate generated path {}",
            file.path
        );
    }
    let mut keys = hits.into_keys().collect::<Vec<_>>();
    for (key, mut result, paths) in pending {
        for path in paths {
            result.outputs.push(
                artifacts
                    .remove(&path)
                    .context("missing formatted output")?,
            );
        }
        sources.insert(&key, result)?;
        keys.push(key);
    }
    let snapshot = Snapshot {
        sequence: sequence + 1,
        generator: inputs.generator,
        sources: keys,
        shared: artifacts.into_values().collect(),
    };
    snapshots.insert(inputs.state, &snapshot)?;
    drop(sources);
    drop(snapshots);
    trim(tx, 512 << 20, 384 << 20)?;
    Ok((snapshot, rebuilt, staged))
}

fn paths(outputs: &[Output]) -> Result<Vec<String>> {
    outputs
        .iter()
        .flat_map(|o| {
            o.files
                .iter()
                .map(|f| Path::new(o.layout.output_directory).join(&f.path))
        })
        .map(|p| {
            p.into_os_string()
                .into_string()
                .map_err(|_| anyhow::anyhow!("invalid output path"))
        })
        .collect()
}

fn store(
    root: &Path,
    tx: &WriteTransaction,
    mut outputs: Vec<Output>,
    old: &BTreeMap<String, Artifact>,
) -> Result<(BTreeMap<String, Artifact>, output::Staged)> {
    let mut blobs = tx.open_table(BLOBS)?;
    let mut store_blob = |hash: Hash, bytes: &[u8]| -> Result<()> {
        if blobs.get(hash)?.is_none() {
            blobs.insert(hash, bytes)?;
        }
        Ok(())
    };
    let mut files = BTreeMap::new();
    for output in &mut outputs {
        let directory = Path::new(output.layout.output_directory);
        for file in std::mem::take(&mut output.files) {
            let path = directory
                .join(&file.path)
                .into_os_string()
                .into_string()
                .map_err(|_| anyhow::anyhow!("invalid output path"))?;
            let raw = blake3::hash(file.bytes()).into();
            let artifact = if let Some(hit) = old.get(&path).filter(|a| a.raw == raw) {
                hit.clone()
            } else if output.layout.formatter == output::Formatter::None {
                store_blob(raw, file.bytes())?;
                Artifact {
                    path: path.clone(),
                    raw,
                    blob: raw,
                    size: file.bytes().len() as u64,
                }
            } else {
                output.files.push(file);
                Artifact {
                    path: path.clone(),
                    raw,
                    blob: [0; 32],
                    size: 0,
                }
            };
            ensure!(
                files.insert(path.clone(), artifact).is_none(),
                "duplicate generated path {path}"
            );
        }
    }
    let staged = output::stage_and_format(root, outputs)?;
    for (path, temporary) in &staged {
        let bytes = fs::read(temporary)?;
        let file = files
            .get_mut(path.to_str().context("invalid output path")?)
            .context("unknown output")?;
        file.blob = blake3::hash(&bytes).into();
        file.size = bytes.len() as u64;
        store_blob(file.blob, &bytes)?;
    }
    Ok((files, staged))
}

fn trim(tx: &WriteTransaction, limit: u64, target: u64) -> Result<()> {
    let mut blobs = tx.open_table(BLOBS)?;
    let total = blobs.stats()?.stored_bytes() - blobs.len()? * 32;
    if total <= limit {
        return Ok(());
    }
    let mut snapshots = tx.open_table(SNAPSHOTS)?;
    let mut sources = tx.open_table(SOURCES)?;
    let mut history = snapshots
        .iter()?
        .map(|row| row.map(|(key, value)| (key.value(), value.value())))
        .collect::<redb::Result<Vec<_>>>()?;
    history.sort_by_key(|(_, s)| std::cmp::Reverse(s.sequence));
    let mut keep = BTreeSet::new();
    let mut live_sources = BTreeSet::new();
    let mut live_blobs = BTreeSet::new();
    let mut size = 0;
    for (key, snapshot) in history {
        let mut added = BTreeMap::new();
        for source in &snapshot.sources {
            if live_sources.contains(source) {
                continue;
            }
            for file in sources
                .get(source)?
                .context("missing cached source")?
                .value()
                .outputs
            {
                added.insert(file.blob, file.size);
            }
        }
        for file in snapshot.shared {
            added.insert(file.blob, file.size);
        }
        size += added
            .iter()
            .filter(|(hash, _)| !live_blobs.contains(*hash))
            .map(|(_, size)| size)
            .sum::<u64>();
        if size > target && !keep.is_empty() {
            break;
        }
        keep.insert(key);
        live_sources.extend(snapshot.sources);
        live_blobs.extend(added.into_keys());
    }
    snapshots.retain(|key, _| keep.contains(&key))?;
    sources.retain(|key, _| live_sources.contains(&key))?;
    blobs.retain(|hash, _| live_blobs.contains(&hash))?;
    Ok(())
}
