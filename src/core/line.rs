//! Player-facing text as plain data. A [`Line`] carries a lang key, its English template (`%s`
//! placeholders) and its arguments; the engine turns it into a translatable `Text`. Core never names
//! an engine type, so the same data feeds the unit tests (`to_english`) and the logs.

use std::fmt;

/// One argument of a [`Line`]: shown as is, or itself a translatable line.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Arg {
    Str(String),
    Line(Line),
    /// An item or block id, shown by its name in the viewer's language.
    Item(String),
    /// An entity type id, shown by its name in the viewer's language.
    Entity(String),
}

impl Arg {
    pub fn item(id: impl Into<String>) -> Arg {
        Arg::Item(id.into())
    }

    pub fn entity(id: impl Into<String>) -> Arg {
        Arg::Entity(id.into())
    }
}

/// A translatable line. An empty `key` means plain text that is shown as is (`en`).
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Line {
    pub key: &'static str,
    /// The English template; `%s` is replaced by the arguments in order.
    pub en: String,
    pub args: Vec<Arg>,
}

impl Line {
    pub fn new(key: &'static str, en: &str) -> Line {
        Line { key, en: en.to_owned(), args: Vec::new() }
    }

    /// Text that is not translated (names, item ids, text from outside the mod).
    pub fn lit(s: impl Into<String>) -> Line {
        Line { key: "", en: s.into(), args: Vec::new() }
    }

    pub fn with(mut self, a: impl Into<Arg>) -> Line {
        self.args.push(a.into());
        self
    }

    /// Nothing to show.
    pub fn is_empty(&self) -> bool {
        self.key.is_empty() && self.en.is_empty()
    }

    /// The English text, for tests and logs.
    pub fn to_english(&self) -> String {
        let mut out = String::with_capacity(self.en.len() + 16);
        let mut args = self.args.iter();
        let mut rest = self.en.as_str();
        while let Some(at) = rest.find("%s") {
            out.push_str(&rest[..at]);
            match args.next() {
                Some(Arg::Str(s)) => out.push_str(s),
                Some(Arg::Line(l)) => out.push_str(&l.to_english()),
                Some(Arg::Item(id) | Arg::Entity(id)) => out.push_str(&crate::core::modules::item_name(id)),
                None => out.push_str("%s"),
            }
            rest = &rest[at + 2..];
        }
        out.push_str(rest);
        out
    }

    /// Lines joined by a literal `sep`, each keeping its translation. The result has no key: the
    /// engine lays its template (`%s, %s`) out piece by piece.
    pub fn joined(lines: Vec<Line>, sep: &str) -> Line {
        let en = vec!["%s"; lines.len()].join(sep);
        Line { key: "", en, args: lines.into_iter().map(Arg::Line).collect() }
    }
}

impl fmt::Display for Line {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.to_english())
    }
}

impl From<String> for Arg {
    fn from(s: String) -> Arg {
        Arg::Str(s)
    }
}
impl From<&String> for Arg {
    fn from(s: &String) -> Arg {
        Arg::Str(s.clone())
    }
}
impl From<&str> for Arg {
    fn from(s: &str) -> Arg {
        Arg::Str(s.to_owned())
    }
}
impl From<Line> for Arg {
    fn from(l: Line) -> Arg {
        Arg::Line(l)
    }
}
macro_rules! arg_from_num {
    ($($t:ty),*) => { $(impl From<$t> for Arg { fn from(n: $t) -> Arg { Arg::Str(n.to_string()) } })* };
}
arg_from_num!(u8, u16, u32, u64, usize, i32, i64);

/// `line!("key", "English %s", a, b)`: a [`Line`] with each argument converted by `Into<Arg>`.
#[macro_export]
macro_rules! line {
    ($key:expr, $en:expr $(, $arg:expr)* $(,)?) => {
        $crate::core::line::Line::new($key, $en)$(.with($arg))*
    };
}

/// A `{:+}`-formatted number; the sign is translatable because a bare "+3" draws as "3+" right-to-left.
pub fn signed(number: &str) -> Line {
    if let Some(digits) = number.strip_prefix('+') {
        line!("ui.foundry_settlements.signed_plus", "+%s", digits)
    } else if let Some(digits) = number.strip_prefix('-') {
        line!("ui.foundry_settlements.signed_minus", "-%s", digits)
    } else {
        Line::lit(number)
    }
}

/// "x y z"; translatable because bare coordinates draw right-to-left as "z y x" with trailing minus signs.
pub fn coords(p: [i32; 3]) -> Line {
    line!("ui.foundry_settlements.coords", "%s %s %s", p[0], p[1], p[2])
}

/// "x, y, z"
pub fn coords_comma(p: [i32; 3]) -> Line {
    line!("ui.foundry_settlements.coords_comma", "%s, %s, %s", p[0], p[1], p[2])
}

/// "[x, y, z]"
pub fn coords_list(p: [i32; 3]) -> Line {
    line!("ui.foundry_settlements.coords_list", "[%s, %s, %s]", p[0], p[1], p[2])
}

/// "a / b"; translatable because a spaced slash between bare numbers draws as "b / a" right-to-left.
pub fn ratio(a: impl ToString, b: impl ToString) -> Line {
    line!("ui.foundry_settlements.ratio", "%s / %s", a.to_string(), b.to_string())
}
