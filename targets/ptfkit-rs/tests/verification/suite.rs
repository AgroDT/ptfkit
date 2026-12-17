use crate::cases::Case;

pub(crate) struct Suite {
    pub(crate) file: &'static str,
    pub(crate) functions: &'static [Function],
}

pub(crate) struct Function {
    pub(crate) name: &'static str,
    pub(crate) label: &'static str,
    pub(crate) run: fn(&Case) -> Result<(), String>,
}

macro_rules! function {
    ($module:ident::$name:ident) => {
        $crate::suite::Function {
            name: stringify!($name),
            label: concat!(stringify!($module), "::", stringify!($name)),
            run: $module::$name,
        }
    };
}

pub(crate) use function;
