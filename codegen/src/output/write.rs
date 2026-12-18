use std::{
    collections::{BTreeMap, BTreeSet},
    fs, io,
    io::Write,
    path::{Path, PathBuf},
    process::Command,
};

use anyhow::{Context, Result};
use tempfile::TempPath;

use super::error::{FormatterFailure, GeneratedDrift};

use super::{Formatter, LAYOUTS, Layout, Output};

pub(crate) struct GeneratedTree(BTreeMap<PathBuf, blake3::Hash>);

pub(crate) fn snapshot_generated(root: &Path) -> Result<GeneratedTree> {
    let mut files = BTreeMap::new();
    for layout in LAYOUTS {
        collect_generated(
            root,
            &root.join(layout.cleanup_directory),
            layout.generated_header,
            &mut files,
        )?;
    }
    Ok(GeneratedTree(files))
}

pub(crate) fn assert_unchanged(root: &Path, before: GeneratedTree) -> Result<()> {
    let after = snapshot_generated(root)?;
    if let Some(report) = drift_report(&before.0, &after.0) {
        return Err(report.into());
    }
    println!("generated output is unchanged");
    Ok(())
}

fn collect_generated(
    root: &Path,
    directory: &Path,
    header: &str,
    files: &mut BTreeMap<PathBuf, blake3::Hash>,
) -> Result<()> {
    if !directory.is_dir() {
        return Ok(());
    }
    for entry in fs::read_dir(directory)? {
        let path = entry?.path();
        if is_temporary(&path) {
            continue;
        }
        if path.is_dir() {
            collect_generated(root, &path, header, files)?;
        } else {
            let contents = fs::read(&path)?;
            if is_generated(&contents, header) {
                let relative = path
                    .strip_prefix(root)
                    .context("finding generated-file path relative to the workspace root")?
                    .to_owned();
                files.insert(relative, blake3::hash(&contents));
            }
        }
    }
    Ok(())
}

fn drift_report(
    before: &BTreeMap<PathBuf, blake3::Hash>,
    after: &BTreeMap<PathBuf, blake3::Hash>,
) -> Option<GeneratedDrift> {
    let added = after
        .keys()
        .filter(|path| !before.contains_key(*path))
        .cloned()
        .collect::<Vec<_>>();
    let removed = before
        .keys()
        .filter(|path| !after.contains_key(*path))
        .cloned()
        .collect::<Vec<_>>();
    let modified = before
        .iter()
        .filter(|(path, contents)| after.get(*path).is_some_and(|after| after != *contents))
        .map(|(path, _)| path.clone())
        .collect::<Vec<_>>();

    if added.is_empty() && removed.is_empty() && modified.is_empty() {
        return None;
    }

    Some(GeneratedDrift {
        added,
        removed,
        modified,
    })
}

pub(crate) fn commit(root: &Path, outputs: Vec<Output>) -> Result<()> {
    let layouts = outputs.iter().map(|o| o.layout).collect::<Vec<_>>();
    let mut paths = BTreeSet::new();
    for output in &outputs {
        for file in &output.files {
            let path = Path::new(output.layout.output_directory).join(&file.path);
            anyhow::ensure!(
                paths.insert(path.clone()),
                "duplicate generated path {}",
                path.display()
            );
        }
    }
    let staged = stage_and_format(root, outputs)?;
    for (relative, temporary) in staged {
        let path = root.join(relative);
        let hash = blake3::hash(&fs::read(&temporary)?);
        if !matches_hash(&path, hash.as_bytes())? {
            replace(temporary, &path)?;
        }
    }
    cleanup(root, layouts, paths.iter())
}

fn read_existing(path: &Path) -> Result<Option<Vec<u8>>> {
    match fs::read(path) {
        Ok(bytes) => Ok(Some(bytes)),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error).with_context(|| format!("reading {}", path.display())),
    }
}

pub(crate) type Staged = BTreeMap<PathBuf, TempPath>;

fn matches_hash(path: &Path, hash: &[u8; 32]) -> Result<bool> {
    Ok(read_existing(path)?.is_some_and(|bytes| blake3::hash(&bytes).as_bytes() == hash))
}

fn stage(path: &Path, bytes: &[u8]) -> Result<TempPath> {
    let parent = path.parent().context("finding generated-file parent")?;
    fs::create_dir_all(parent)?;
    let stem = path.file_stem().context("missing generated file name")?;
    let prefix = format!(".{}.ptfkit-tmp-", stem.to_string_lossy());
    let suffix = path
        .extension()
        .map(|ext| format!(".{}", ext.to_string_lossy()))
        .unwrap_or_default();
    let mut builder = tempfile::Builder::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        builder.permissions(fs::Permissions::from_mode(0o666));
    }
    let mut file = builder
        .prefix(&prefix)
        .suffix(&suffix)
        .tempfile_in(parent)
        .with_context(|| format!("staging {}", path.display()))?;
    file.write_all(bytes)
        .with_context(|| format!("writing {}", path.display()))?;
    Ok(file.into_temp_path())
}

fn replace(temporary: TempPath, path: &Path) -> Result<()> {
    anyhow::ensure!(
        !path.is_symlink(),
        "refusing to overwrite symlink {}",
        path.display()
    );
    temporary
        .persist(path)
        .with_context(|| format!("replacing {}", path.display()))
}

pub(crate) fn write(path: &Path, bytes: &[u8]) -> Result<()> {
    replace(stage(path, bytes)?, path)
}

pub(crate) fn apply(
    root: &Path,
    files: &BTreeMap<PathBuf, [u8; 32]>,
    mut staged: Staged,
    mut restore: impl FnMut(&Path, [u8; 32]) -> Result<()>,
) -> Result<usize> {
    let mut count = 0;
    for (relative, hash) in files {
        let path = root.join(relative);
        let temporary = staged.remove(relative);
        if matches_hash(&path, hash)? {
            continue;
        }
        if let Some(temporary) = temporary {
            replace(temporary, &path)?;
        } else {
            restore(&path, *hash)?;
        }
        count += 1;
    }
    cleanup(root, LAYOUTS, files.keys())?;
    Ok(count)
}

fn is_temporary(path: &Path) -> bool {
    path.file_name()
        .and_then(|name| name.to_str())
        .is_some_and(|name| name.starts_with('.') && name.contains(".ptfkit-tmp-"))
}

fn cleanup<'a>(
    root: &Path,
    layouts: impl IntoIterator<Item = &'static Layout>,
    paths: impl Iterator<Item = &'a PathBuf>,
) -> Result<()> {
    let expected = paths.map(|path| root.join(path)).collect();
    let mut seen = BTreeSet::new();
    for layout in layouts {
        if seen.insert((layout.cleanup_directory, layout.generated_header)) {
            remove_obsolete(
                &root.join(layout.cleanup_directory),
                &expected,
                layout.generated_header,
            )?;
        }
    }
    Ok(())
}

fn remove_obsolete(directory: &Path, expected: &BTreeSet<PathBuf>, header: &str) -> Result<()> {
    if !directory.is_dir() {
        return Ok(());
    }
    for entry in fs::read_dir(directory)? {
        let path = entry?.path();
        if is_temporary(&path) {
            continue;
        }
        if path.is_dir() {
            remove_obsolete(&path, expected, header)?;
        } else if !expected.contains(&path) && is_generated(&fs::read(&path)?, header) {
            fs::remove_file(path)?;
        }
    }
    Ok(())
}

fn is_generated(contents: &[u8], header: &str) -> bool {
    contents.starts_with(header.as_bytes())
        || (header == super::MARKDOWN_HEADER
            && (contents.strip_prefix(b"---\n").is_some_and(|contents| {
                contents.starts_with(crate::render::markdown::FRONTMATTER_HEADER.as_bytes())
            }) || (contents.starts_with(b"---\n")
                && contents
                    .windows(header.len())
                    .any(|window| window == header.as_bytes()))))
}

pub(crate) fn stage_and_format(root: &Path, outputs: Vec<Output>) -> Result<Staged> {
    let mut staged = Staged::new();
    let mut batches = BTreeMap::<Formatter, Vec<PathBuf>>::new();
    for output in outputs {
        let formatter = output.layout.formatter;
        for file in output.files {
            let relative = Path::new(output.layout.output_directory).join(&file.path);
            let path = root.join(&relative);
            if formatter == Formatter::None
                && read_existing(&path)?.as_deref() == Some(file.bytes())
            {
                continue;
            }
            let temporary = stage(&path, file.bytes())?;
            if formatter != Formatter::None {
                batches
                    .entry(formatter)
                    .or_default()
                    .push(temporary.to_path_buf());
            }
            anyhow::ensure!(
                staged.insert(relative, temporary).is_none(),
                "duplicate generated path {}",
                path.display()
            );
        }
    }
    for (formatter, paths) in batches {
        for batch in paths.chunks(100) {
            if let Err(mut error) = format_layout(formatter, root, batch) {
                if let Some(failure) = error.downcast_mut::<FormatterFailure>() {
                    for (relative, temporary) in &staged {
                        failure.stderr = failure.stderr.replace(
                            temporary.to_string_lossy().as_ref(),
                            &root.join(relative).to_string_lossy(),
                        );
                    }
                }
                return Err(error);
            }
        }
    }
    Ok(staged)
}

fn format_layout(formatter: Formatter, root: &Path, paths: &[PathBuf]) -> Result<()> {
    match formatter {
        Formatter::None => Ok(()),
        // Every generated file is supplied explicitly. Do not traverse handwritten modules.
        Formatter::Rust => run(
            "rustfmt",
            &["--edition", "2024", "--config", "skip_children=true"],
            paths,
            None,
        ),
        Formatter::Python => run(
            "ruff",
            &["format", "--config", "ruff.toml"],
            paths,
            Some(&root.join("targets/ptfkit-py")),
        ),
        Formatter::C => run(
            "clang-format",
            &["--style=file", "--assume-filename=generated.c", "-i"],
            paths,
            None,
        ),
        Formatter::Cpp => run(
            "clang-format",
            &["--style=file", "--assume-filename=generated.cpp", "-i"],
            paths,
            None,
        ),
    }
}

fn run(
    program: &str,
    arguments: &[&str],
    paths: &[PathBuf],
    current_dir: Option<&Path>,
) -> Result<()> {
    let mut command = Command::new(program);
    command.args(arguments).args(paths);
    if let Some(current_dir) = current_dir {
        command.current_dir(current_dir);
    }
    let output = command
        .output()
        .with_context(|| format!("running {program}"))?;
    if output.status.success() {
        Ok(())
    } else {
        Err(FormatterFailure::from_output(program, output).into())
    }
}

#[cfg(test)]
mod tests {
    use std::{collections::BTreeMap, fs};

    use super::*;
    use crate::{
        output::{GeneratedFile, Output, REFERENCE_PYTHON},
        render::markdown::HEADER,
    };

    fn temporary_root(label: &str) -> PathBuf {
        std::env::temp_dir().join(format!(
            "ptfkit-codegen-write-{label}-{}",
            std::process::id()
        ))
    }

    #[test]
    fn formatter_failure_reports_the_target_and_skips_obsolete_cleanup() {
        let root = temporary_root("failed-format");
        let target = root.join("targets/ptfkit-rs/src");
        fs::create_dir_all(&target).unwrap();
        let obsolete = target.join("obsolete.rs");
        fs::write(&obsolete, crate::output::RUST.generated_header).unwrap();
        fs::write(target.join("lib.rs"), "original").unwrap();
        let invalid = GeneratedFile::new("lib.rs".into(), "pub fn invalid( {".into());
        let error = commit(
            &root,
            vec![Output::new(&crate::output::RUST, vec![invalid])],
        )
        .unwrap_err();
        let failure = error.downcast_ref::<FormatterFailure>().unwrap();
        assert_eq!(failure.program, "rustfmt");
        assert!(failure.stderr.contains("lib.rs"));
        assert!(!failure.stderr.contains(".ptfkit-tmp-"));
        assert_eq!(
            fs::read_to_string(target.join("lib.rs")).unwrap(),
            "original"
        );
        assert_eq!(fs::read_dir(&target).unwrap().count(), 2);
        assert!(obsolete.exists());
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn removes_obsolete_generated_python_reference_pages_only() {
        let root = temporary_root("python-documentation");
        let python_reference = root.join("docs/src/reference/python");
        let c_reference = root.join("docs/src/reference/c");
        fs::create_dir_all(&python_reference).expect("create Python reference directory");
        fs::create_dir_all(&c_reference).expect("create C reference directory");
        fs::write(
            python_reference.join("obsolete.md"),
            format!("{HEADER}# Obsolete\n"),
        )
        .expect("write obsolete Python page");
        fs::write(
            c_reference.join("preserved.md"),
            format!("{HEADER}# Preserved\n"),
        )
        .expect("write C page");
        let handwritten = "# Handwritten Python guide\n\nKeep this content.\n";
        fs::write(python_reference.join("guide.md"), handwritten)
            .expect("write handwritten Python page");

        let output = Output::new(
            &REFERENCE_PYTHON,
            vec![GeneratedFile::new(
                "index.md".into(),
                format!("{HEADER}# Python\n"),
            )],
        );
        commit(&root, vec![output]).expect("commit Python documentation");

        assert!(python_reference.join("index.md").is_file());
        assert!(!python_reference.join("obsolete.md").exists());
        assert!(c_reference.join("preserved.md").is_file());
        assert_eq!(
            fs::read_to_string(python_reference.join("guide.md"))
                .expect("handwritten Python page survives cleanup"),
            handwritten
        );

        fs::remove_dir_all(root).expect("remove temporary test directory");
    }

    #[test]
    fn generated_documentation_front_matter_is_recognized_for_cleanup() {
        assert!(is_generated(
            format!("---\ntitle: \"ptfkit.test\"\n---\n\n{HEADER}::: ptfkit.test\n").as_bytes(),
            HEADER,
        ));
        assert!(is_generated(
            format!(
                "---\n{}title: ptfkit.test\n---\n",
                crate::render::markdown::FRONTMATTER_HEADER
            )
            .as_bytes(),
            HEADER,
        ));
        assert!(!is_generated(b"# Handwritten page\n", HEADER));
    }

    #[test]
    fn generated_output_drift_reports_added_removed_and_modified_files() {
        let before = BTreeMap::from([
            (PathBuf::from("generated/modified"), blake3::hash(b"before")),
            (PathBuf::from("generated/removed"), blake3::hash(b"removed")),
        ]);
        let after = BTreeMap::from([
            (PathBuf::from("generated/added"), blake3::hash(b"added")),
            (PathBuf::from("generated/modified"), blake3::hash(b"after")),
        ]);

        let drift = drift_report(&before, &after).unwrap();
        assert_eq!(drift.added, [PathBuf::from("generated/added")]);
        assert_eq!(drift.removed, [PathBuf::from("generated/removed")]);
        assert_eq!(drift.modified, [PathBuf::from("generated/modified")]);
        assert!(drift_report(&before, &before).is_none());
    }
}
