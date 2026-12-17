use std::process::ExitCode;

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
