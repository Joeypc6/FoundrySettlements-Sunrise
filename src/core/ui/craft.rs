//! #678: what the colony may craft: one row per item it asked about, with a switch and a revoke.

use super::paper::{Row, Rows, Tone};
use super::registry::SectionDef;
use super::sheet::{Sheet, NO_TAB};
use super::view::{Body, Txt};
use crate::core::craft_permission::{title, Answer};
use crate::core::screens::{Click, Screen};

pub(super) fn page(mut b: Rows<'_>) -> Sheet<'_> {
    let rules = b.camp.crafting.clone();
    if rules.answers.is_empty() {
        b.push(Row::text(Txt::key("ui.foundry_settlements.craft_none"), Tone::Muted));
    }
    for (item, answer) in &rules.answers {
        let allowed = *answer == Answer::Allowed;
        let state = Txt::key(if allowed { "ui.foundry_settlements.craft_allowed" } else { "ui.foundry_settlements.craft_refused" });
        b.push(Row::pair(Txt::lit(title(item)), state));
        let flip = Click::CraftAnswer { item: item.clone(), answer: Some(if allowed { Answer::Refused } else { Answer::Allowed }) };
        b.button(None, Txt::key(if allowed { "ui.foundry_settlements.craft_forbid" } else { "ui.foundry_settlements.craft_permit" }), None, flip, true, false);
        b.button(None, Txt::key("ui.foundry_settlements.craft_revoke"), None, Click::CraftAnswer { item: item.clone(), answer: None }, true, false);
    }
    for (item, n) in &rules.keep {
        b.push(Row::pair(Txt::key("ui.foundry_settlements.craft_keep"), Txt::lit(format!("{n} {}", title(item)))));
    }
    Sheet { rows: b, title: Txt::key("screen.foundry_settlements.craft_permissions"), sub: Txt::lit(""), tab: NO_TAB, row_h: 20, back: Screen::Orders, body: Body::Bench }
}

pub const SECTION: SectionDef = SectionDef {
    tab: super::sheet::ORDERS.id,
    order: 900,
    header: None,
    visible: |_| true,
    build: |b, _| b.button(None, Txt::key("ui.foundry_settlements.craft_open"), None, Click::Open(Screen::CraftPermissions), true, false),
};
