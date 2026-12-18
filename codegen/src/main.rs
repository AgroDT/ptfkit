//! Specification validation and deterministic binding generation for ptfkit.

use std::{
    fmt::Display,
    path::{Path, PathBuf},
    process::ExitCode,
};

use anyhow::{Context, Result};
use clap::{Parser, Subcommand, ValueEnum};
use serde::Serialize;

mod cache;
mod compile;
mod corpus_report;
mod diagnostics;
mod documentation;
mod formula;
mod model;
mod neural;
mod output;
mod qrf;
mod render;
mod semantic;
mod specs;
mod targets;
mod validate;
mod version;

#[cfg(test)]
mod test_support;

#[derive(Parser)]
#[command(about = "Validate ptfkit specifications and generate bindings")]
pub(crate) struct Cli {
    /// Cache database file. Defaults to ptfkit/codegen.redb in the system cache directory.
    #[arg(long, global = true, value_name = "FILE")]
    cache_file: Option<PathBuf>,

    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Prepare exact typed parameter arrays for local builds and release packages.
    PrepareModels,
    Validate,
    Generate {
        /// Rebuild all publications and refresh the cache.
        #[arg(long)]
        force: bool,
        #[arg(short, long, value_enum, default_value_t)]
        format: ReportFormat,
    },
    /// Manage the shared local generation cache.
    Cache {
        #[arg(short, long, global = true, value_enum, default_value_t)]
        format: ReportFormat,
        #[command(subcommand)]
        command: cache::Command,
    },
    CheckGenerated,
    /// Summarize the validated specification corpus.
    CorpusReport {
        #[arg(short, long, value_enum, default_value_t)]
        format: ReportFormat,
    },
    Version {
        version: String,
        #[arg(long)]
        release_date: String,
    },
}

#[derive(Clone, Copy, Default, ValueEnum)]
enum ReportFormat {
    #[default]
    Text,
    Json,
}

impl ReportFormat {
    fn print(self, report: &(impl Display + Serialize)) -> Result<()> {
        match self {
            Self::Text => println!("{report}"),
            Self::Json => println!("{}", serde_json::to_string_pretty(report)?),
        }
        Ok(())
    }
}

impl Cli {
    fn run(self) -> Result<()> {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .context("finding the ptfkit workspace root")?;

        let cache_file = || -> Result<PathBuf> {
            match &self.cache_file {
                Some(path) => Ok(std::path::absolute(path)?),
                None => Ok(dirs::cache_dir()
                    .context("no user cache directory")?
                    .join("ptfkit/codegen.redb")),
            }
        };

        match self.command {
            Command::PrepareModels => {
                let loaded = load_validated_all(root)?;
                neural::parameters::prepare(root, &loaded.entries)
            }
            Command::Validate => {
                let entries = load_validated_specifications(root)?;
                compile::functions(entries.clone())?;
                println!(
                    "validated {} PTF specification files containing {} functions",
                    entries.len(),
                    entries
                        .iter()
                        .map(|entry| entry.spec.functions.len())
                        .sum::<usize>()
                );
                Ok(())
            }
            Command::Generate { force, format } => {
                let report = cache::generate(root, force, &cache_file()?)?;
                format.print(&report)
            }
            Command::Cache { command, format } => {
                let report = command.run(cache_file()?)?;
                format.print(&report)
            }
            Command::CheckGenerated => {
                let loaded = load_validated_all(root)?;
                targets::check_generated(root, loaded)
            }
            Command::CorpusReport { format } => {
                let entries = load_validated_specifications(root)?;
                compile::functions(entries.clone())?;
                let report = corpus_report::Report::from_entries(&entries);
                format.print(&report)
            }
            Command::Version {
                version,
                release_date,
            } => version::run(root, &version, &release_date),
        }
    }
}

fn load_validated_specifications(root: &Path) -> Result<Vec<model::Entry>> {
    Ok(load_validated_all(root)?.entries)
}

fn load_validated_all(root: &Path) -> Result<specs::LoadedSpecifications> {
    let loaded = specs::load_all(root)?;
    validate_entries(&loaded.entries)?;
    Ok(loaded)
}

fn validate_entries(entries: &[model::Entry]) -> Result<()> {
    let errors = validate::specifications(entries);
    if !errors.is_empty() {
        return Err(diagnostics::ValidationReport::specifications(
            errors.into_iter().map(Into::into).collect(),
        )
        .into());
    }
    neural::public::validate(entries)?;
    qrf::validate(entries)
}

fn main() -> ExitCode {
    match Cli::parse().run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprint!("{error:#}");
            ExitCode::FAILURE
        }
    }
}
