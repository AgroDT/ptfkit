use std::{
    io::{self, IsTerminal},
    panic,
    process::ExitCode,
};

use crate::{
    cases::{Case, CasesDir},
    options::Options,
    suite::{Function, Suite},
};

pub(crate) struct Runner {
    options: Options,
    cases: CasesDir,
    passed: usize,
    failed: usize,
    ok_label: &'static str,
    failed_label: &'static str,
}

impl Runner {
    pub(crate) fn new(options: Options) -> Self {
        Self {
            options,
            cases: CasesDir::new(),
            passed: 0,
            failed: 0,
            ok_label: if io::stdout().is_terminal() {
                "\x1b[32mok\x1b[0m"
            } else {
                "ok"
            },
            failed_label: if io::stderr().is_terminal() {
                "\x1b[31mFAILED\x1b[0m"
            } else {
                "FAILED"
            },
        }
    }

    pub(crate) fn run(mut self, suites: &[Suite]) -> ExitCode {
        for suite in suites {
            self.run_suite(suite);
        }

        if !self.options.list {
            println!("\n{} passed, {} failed", self.passed, self.failed);
        }

        if self.failed == 0 {
            ExitCode::SUCCESS
        } else {
            ExitCode::FAILURE
        }
    }

    fn run_suite(&mut self, suite: &Suite) {
        let functions: Vec<_> = suite
            .functions
            .iter()
            .filter(|function| self.options.includes_function(function.label))
            .collect();
        if functions.is_empty() {
            return;
        }

        let document = match self.cases.document(suite.file, |name| {
            functions.iter().any(|function| function.name == name)
        }) {
            Ok(document) => document,
            Err(error) => return self.report_error(error),
        };

        for function in functions {
            let Some(cases) = document.get(function.name) else {
                self.report_error(format!(
                    "{}: {}: missing case list",
                    suite.file, function.name
                ));
                continue;
            };

            for case in cases {
                self.run_case(function, case);
            }
        }
    }

    fn run_case(&mut self, function: &Function, case: &Case) {
        let name = format!("{}::{}", function.label, case.id);
        if !self.options.includes_case(&name) {
            return;
        }
        if self.options.list {
            println!("{name}: test");
            return;
        }

        match panic::catch_unwind(|| (function.run)(case)) {
            Ok(Ok(())) => {
                self.passed += 1;
                println!("test {name} ... {}", self.ok_label);
            }
            Ok(Err(error)) => {
                self.report_error(format!("test {name} ... {}\n{error}", self.failed_label))
            }
            Err(_) => self.report_error(format!("test {name} ... {}", self.failed_label)),
        }
    }

    fn report_error(&mut self, error: String) {
        self.failed += 1;
        eprintln!("{error}");
    }
}
