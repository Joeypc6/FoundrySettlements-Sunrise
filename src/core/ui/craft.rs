//! #678: what the colony may craft: one entry per item it asked about, with both answers and a revoke.

use super::paper::{Opt, Row, Rows, Tile, Tone};
use super::registry::SectionDef;
use super::sheet::{Sheet, NO_TAB};
use super::view::{Body, Txt};
use crate::core::craft_permission::{title, Answer};
use crate::core::screens::{Click, Screen};

pub(super) fn page(mut b: Rows<'_>) -> Sheet<'_> {
    let rules = b.camp.crafting.clone();
    if rules.answers.is_empty() {
        b.empty("minecraft:crafting_table", "ui.foundry_settlements.craft_none", "ui.foundry_settlements.craft_none_hint");
    }
    for (item, answer) in &rules.answers {
        let allowed = *answer == Answer::Allowed;
        let state = Txt::key(if allowed { "ui.foundry_settlements.craft_allowed" } else { "ui.foundry_settlements.craft_refused" });
        let answer = |label: &str, answer: Option<Answer>| Opt::new(Txt::key(&format!("ui.foundry_settlements.{label}")), Click::CraftAnswer { item: item.clone(), answer });
        b.entry(item, Txt::lit(title(item)), state, if allowed { Tone::Good } else { Tone::Bad }, None, vec![
            answer("craft_permit", Some(Answer::Allowed)).marked(allowed),
            answer("craft_forbid", Some(Answer::Refused)).marked(!allowed),
            answer("craft_revoke_short", None).tip(Txt::key("ui.foundry_settlements.craft_revoke")),
        ]);
    }
    if !rules.keep.is_empty() {
        b.push(Row::Header(Txt::key("ui.foundry_settlements.craft_keep")));
        b.tiles(3, rules.keep.iter().map(|(item, n)| (Tile::new(item, Txt::lit(title(item)), Txt::lit(n.to_string())), Click::Nothing)).collect());
    }
    Sheet { rows: b, title: Txt::key("screen.foundry_settlements.craft_permissions"), sub: Txt::lit(""), tab: NO_TAB, row_h: 20, back: Screen::Orders, body: Body::Bench }
}

pub const SECTION: SectionDef = SectionDef {
    tab: super::sheet::ORDERS.id,
    order: 900,
    header: None,
    visible: |_| true,
    build: |b, _| {
        let open = Opt::new(Txt::key("ui.foundry_settlements.sheet_open"), Click::Open(Screen::CraftPermissions));
        b.entry("minecraft:crafting_table", Txt::key("ui.foundry_settlements.craft_open"), Txt::key("ui.foundry_settlements.craft_open_sub"), Tone::Muted, None, vec![open]);
    },
};
