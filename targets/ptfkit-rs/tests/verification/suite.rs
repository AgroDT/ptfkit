use crate::runner::Group;

pub(crate) struct Suite {
    pub(crate) file: &'static str,
    pub(crate) functions: &'static [Function],
}

pub(crate) struct Function {
    pub(crate) name: &'static str,
    pub(crate) label: &'static str,
    pub(crate) ignored: bool,
    pub(crate) run: fn(&mut Group),
}

macro_rules! function {
    ($module:ident::$name:ident) => {
        function!($module::$name, false, |group| group.run($module::$name))
    };
    ($module:ident::$name:ident, with_weights) => {
        function!($module::$name, true, $module::$name)
    };
    ($module:ident::$name:ident, $ignored:expr, $run:expr) => {
        $crate::suite::Function {
            name: stringify!($name),
            label: concat!(stringify!($module), "::", stringify!($name)),
            ignored: $ignored,
            run: $run,
        }
    };
}

pub(crate) use function;
