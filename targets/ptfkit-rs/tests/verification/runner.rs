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
    ignored: usize,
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
            ignored: 0,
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
            println!(
                "\n{} passed, {} failed, {} ignored",
                self.passed, self.failed, self.ignored
            );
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
            .filter(|function| !self.options.only_ignored || function.ignored)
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

            (function.run)(&mut Group {
                runner: self,
                function,
                cases,
            });
        }
    }

    fn run_case(
        &mut self,
        function: &Function,
        case: &Case,
        verify: &dyn Fn(&Case) -> Result<(), String>,
    ) {
        let name = format!("{}::{}", function.label, case.id);
        if !self.options.includes_case(&name) {
            return;
        }
        if self.options.list {
            println!("{name}: test");
            return;
        }

        if function.ignored && !self.options.run_ignored {
            self.ignored += 1;
            if !self.options.quiet {
                println!("test {name} ... ignored");
            }
            return;
        }

        match panic::catch_unwind(panic::AssertUnwindSafe(|| verify(case))) {
            Ok(Ok(())) => {
                self.passed += 1;
                if !self.options.quiet {
                    println!("test {name} ... {}", self.ok_label);
                }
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

pub(crate) struct Group<'a> {
    runner: &'a mut Runner,
    function: &'a Function,
    cases: &'a [Case],
}

impl Group<'_> {
    pub(crate) fn run(&mut self, verify: impl Fn(&Case) -> Result<(), String>) {
        for case in self.cases {
            self.runner.run_case(self.function, case, &verify);
        }
    }
}
