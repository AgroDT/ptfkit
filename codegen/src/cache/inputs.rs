use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::Path,
    process::Command,
};

use anyhow::{Context, Result, ensure};

use super::hash::{Hash, collect, digest};
use crate::output::Formatter;

pub(super) struct Inputs {
    pub generator: Hash,
    pub state: Hash,
    pub files: BTreeMap<String, Hash>,
    pub specs: BTreeMap<String, Hash>,
}

fn formatter_configs(root: &Path, common: &mut BTreeMap<String, Hash>) -> Result<()> {
    let mut candidates = BTreeSet::new();
    for layout in crate::output::LAYOUTS {
        let names: &[&str] = match layout.formatter {
            Formatter::Rust => &["rustfmt.toml", ".rustfmt.toml"],
            Formatter::C | Formatter::Cpp => {
                &[".clang-format", "_clang-format", ".clang-format-ignore"]
            }
            Formatter::None | Formatter::Python => continue,
        };
        // Formatters search upward from each output, including nested modules.
        let directory = Path::new(layout.cleanup_directory);
        for ancestor in directory.ancestors().skip(1) {
            candidates.extend(names.iter().map(|name| root.join(ancestor).join(name)));
        }
        let mut pending = vec![root.join(directory)];
        while let Some(dir) = pending.pop() {
            if !dir.is_dir() {
                continue;
            }
            for entry in fs::read_dir(dir)? {
                let entry = entry?;
                if entry.file_type()?.is_dir() {
                    pending.push(entry.path());
                } else if let Some(name) = entry.file_name().to_str()
                    && names.contains(&name)
                {
                    candidates.insert(entry.path());
                }
            }
        }
    }
    for path in candidates {
        if path.try_exists()? {
            collect(root, &path, common)?;
        }
    }
    Ok(())
}

impl Inputs {
    pub fn read(root: &Path) -> Result<Self> {
        let mut common = BTreeMap::new();
        for path in [
            "specs/schema",
            "specs/quantities.yaml",
            "specs/units.yaml",
            "ruff.toml",
            "targets/ptfkit-py/ruff.toml",
        ] {
            collect(root, &root.join(path), &mut common)?;
        }
        common.insert(
            "codegen".into(),
            blake3::Hash::from_hex(env!("PTFKIT_CODEGEN_HASH"))?.into(),
        );
        formatter_configs(root, &mut common)?;
        for program in ["rustfmt", "ruff", "clang-format"] {
            let version = Command::new(program)
                .arg("--version")
                .output()
                .with_context(|| format!("running {program}"))?;
            ensure!(version.status.success(), "{program} --version failed");
            common.insert(program.to_owned(), blake3::hash(&version.stdout).into());
        }
        let generator = digest(&common);
        let mut files = BTreeMap::new();
        for folder in ["functions", "definitions", "verification", "payloads"] {
            let path = root.join("specs").join(folder);
            if path.try_exists()? {
                collect(root, &path, &mut files)?;
            }
        }
        let mut specs = BTreeMap::new();
        for entry in fs::read_dir(root.join("specs/functions"))? {
            let path = entry?.path();
            if path.extension().is_some_and(|ext| ext == "yaml") {
                let slug = path
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .context("invalid spec path")?;
                let name = path
                    .strip_prefix(root)?
                    .to_str()
                    .context("invalid spec path")?;
                specs.insert(slug.to_owned(), files[name]);
                // A missing optional case file is also an input when the loader consults it.
                let cases = Path::new("specs/verification").join(format!("{slug}.yaml"));
                files
                    .entry(cases.to_string_lossy().into_owned())
                    .or_insert([0; 32]);
            }
        }
        files.insert("generator".into(), generator);
        Ok(Self {
            generator,
            state: digest(&files),
            files,
            specs,
        })
    }
}
