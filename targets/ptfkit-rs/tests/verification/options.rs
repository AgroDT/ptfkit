#[derive(Default)]
pub(crate) struct Options {
    filter: Option<String>,
    pub(crate) list: bool,
    exact: bool,
}

impl Options {
    pub(crate) fn parse() -> Result<Option<Self>, String> {
        let mut options = Self::default();
        for arg in std::env::args().skip(1) {
            match arg.as_str() {
                "-h" | "--help" => {
                    println!("Usage: verification [FILTER] [--exact] [--list] [--include-ignored]");
                    return Ok(None);
                }
                "--list" => options.list = true,
                "--exact" => options.exact = true,
                "--include-ignored" => {}
                _ if !arg.starts_with('-') && options.filter.is_none() => {
                    options.filter = Some(arg);
                }
                _ => return Err(format!("unexpected argument: {arg}")),
            }
        }
        Ok(Some(options))
    }

    pub(crate) fn includes_function(&self, label: &str) -> bool {
        !self.exact
            || self.filter.as_ref().is_none_or(|filter| {
                filter
                    .strip_prefix(label)
                    .is_some_and(|suffix| suffix.starts_with("::"))
            })
    }

    pub(crate) fn includes_case(&self, name: &str) -> bool {
        self.filter.as_ref().is_none_or(|filter| {
            if self.exact {
                name == filter
            } else {
                name.contains(filter)
            }
        })
    }
}
