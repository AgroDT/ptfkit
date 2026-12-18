use std::{env, io, process::ExitCode};

mod cases;
mod generated;
mod options;
mod runner;
mod suite;
mod tolerances;

#[path = "../../src/test_tolerance.rs"]
mod tolerance;

pub(crate) use cases::Case;
use options::Options;
use runner::Runner;

fn main() -> ExitCode {
    match Options::parse() {
        Ok(Some(options)) => Runner::new(options).run(generated::SUITES),
        Ok(None) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("verification: {error}");
            ExitCode::FAILURE
        }
    }
}

fn weights_directory(source: &str) -> io::Result<std::ffi::OsString> {
    if source == "szabo_weynants_weber2021"
        && let Some(directory) = env::var_os("PTFKIT_EUPTF2_WEIGHTS_DIR")
    {
        return Ok(directory);
    }

    env::var_os(format!("PTFKIT_TEST_WEIGHTS_{source}"))
        .ok_or_else(|| io::Error::other(format!("no weights directory configured for {source}")))
}
