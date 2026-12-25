//! Translatable text. Every player-facing message is a lang key (assets/foundry_settlements/lang) with
//! its English text as the fallback, so a language without the key still reads correctly.
//! Pieces that come from `core` arrive as a [`Line`] and become translatable text with [`text`];
//! item ids go in as [`Arg::Item`], names as plain `%s` arguments.

use crate::core::{Arg, Line, hall::Txt};
use mod_api::Text;

/// A translatable line: `key`, its English `fallback` template (`%s` placeholders) and the arguments.
pub fn tr(key: &str, fallback: &str, args: &[String]) -> Text {
    Text::translate_with_fallback(key, fallback, args.iter().map(|a| Text::literal(a.clone())).collect())
}

/// Like [`tr`], with arguments that are themselves translatable.
pub fn trt(key: &str, fallback: &str, args: Vec<Text>) -> Text {
    Text::translate_with_fallback(key, fallback, args)
}

/// Text that comes from `core` and is shown as is.
pub fn lit(s: impl Into<String>) -> Text {
    Text::literal(s.into())
}

/// A `core::hall::Txt` as translatable text, recursively.
pub fn txt(t: &Txt) -> Text {
    if t.key.is_empty() {
        return Text::literal(t.render(&|_| None));
    }
    Text::translate_with_fallback(t.key.clone(), t.en.clone(), t.args.iter().map(txt).collect())
}

/// A `core` line as translatable text, recursively. A line without a key is laid out piece by piece.
pub fn text(l: &Line) -> Text {
    if l.key.is_empty() {
        if l.args.is_empty() {
            return Text::literal(l.en.clone());
        }
        let mut out = Text::literal(String::new());
        let mut args = l.args.iter();
        let mut rest = l.en.as_str();
        while let Some(at) = rest.find("%s") {
            if at > 0 {
                out = out.append(Text::literal(rest[..at].to_owned()));
            }
            if let Some(a) = args.next() {
                out = out.append(arg(a));
            }
            rest = &rest[at + 2..];
        }
        if !rest.is_empty() {
            out = out.append(Text::literal(rest.to_owned()));
        }
        return out;
    }
    Text::translate_with_fallback(l.key, l.en.clone(), l.args.iter().map(arg).collect())
}

fn arg(a: &Arg) -> Text {
    match a {
        Arg::Str(s) => Text::literal(s.clone()),
        Arg::Line(l) => text(l),
        Arg::Entity(id) => entity(id),
        Arg::Item(id) => {
            let [item, block] = crate::core::modules::item_keys(id);
            let block = Text::translate_with_fallback(&block, crate::core::modules::item_name(id), Vec::new());
            Text::translate_with_fallback(&item, "%s", vec![block])
        }
    }
}

/// An entity type's name in the viewer's language.
pub fn entity(kind: &str) -> Text {
    Text::translate_with_fallback(crate::core::modules::entity_key(kind), crate::core::modules::item_name(kind), Vec::new())
}

/// `tr!(key, "English %s", a, b)`: every argument is shown with `to_string()`.
#[macro_export]
macro_rules! tr {
    ($key:expr, $fallback:expr $(, $arg:expr)* $(,)?) => {
        $crate::engine::lang::tr($key, $fallback, &[$(($arg).to_string()),*])
    };
}
/// `trx!(key, "English %s", text, ...)`: arguments are `Text`s.
#[macro_export]
macro_rules! trx {
    ($key:expr, $fallback:expr $(, $arg:expr)* $(,)?) => {
        $crate::engine::lang::trt($key, $fallback, vec![$($arg),*])
    };
}
