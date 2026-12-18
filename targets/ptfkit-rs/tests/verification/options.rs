#[derive(Default)]
pub(crate) struct Options {
    filters: Vec<String>,
    skips: Vec<String>,
    exact: bool,
    pub(crate) list: bool,
    pub(crate) run_ignored: bool,
    pub(crate) only_ignored: bool,
    pub(crate) quiet: bool,
}

impl Options {
    pub(crate) fn parse() -> Result<Option<Self>, String> {
        let mut options = Self::default();
        let mut args = std::env::args().skip(1);
        while let Some(arg) = args.next() {
            match arg.as_str() {
                "-h" | "--help" => {
                    println!(
                        "Usage: verification [FILTER...] [--exact] [--skip FILTER] [--list] [--ignored | --include-ignored] [--quiet]"
                    );
                    return Ok(None);
                }
                "--ignored" => {
                    options.only_ignored = true;
                    options.run_ignored = true;
                }
                "--include-ignored" => options.run_ignored = true,
                "--exact" => options.exact = true,
                "--list" => options.list = true,
                "-q" | "--quiet" => options.quiet = true,
                "--format" => match args.next().as_deref() {
                    Some("terse") => options.quiet = true,
                    Some("pretty") => options.quiet = false,
                    _ => return Err("--format expects pretty or terse".into()),
                },
                "--nocapture" | "--no-capture" => {}
                "--skip" => options
                    .skips
                    .push(args.next().ok_or("--skip requires a filter")?),
                _ if arg.starts_with('-') => {
                    return Err(format!("unsupported verification option: {arg}"));
                }
                _ => options.filters.push(arg),
            }
        }
        Ok(Some(options))
    }

    pub(crate) fn includes_function(&self, label: &str) -> bool {
        !self.exact
            || self.filters.is_empty()
            || self.filters.iter().any(|filter| {
                filter
                    .strip_prefix(label)
                    .is_some_and(|suffix| suffix.starts_with("::"))
            })
    }

    pub(crate) fn includes_case(&self, name: &str) -> bool {
        let matches = |filter: &String| {
            if self.exact {
                name == filter
            } else {
                name.contains(filter)
            }
        };
        (self.filters.is_empty() || self.filters.iter().any(matches))
            && !self.skips.iter().any(matches)
    }
}
