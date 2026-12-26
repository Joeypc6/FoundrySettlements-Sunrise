//! The request window: open requests with their answers, running promises and past answers (a paper window).

use super::book::Outcome;
use super::direction;
use super::def::{AnswerDef, Registry, RequestDef};
use crate::core::camp::Camp;
use crate::core::permissions::Action;
use crate::core::screens::{Click, Screen};
use crate::core::traders::DAY;
use crate::core::ui::build::Targets;
use crate::core::ui::paper::{Opt, PaperView, Row, Rows, Tile, Tone, targets};
use crate::core::ui::sheet::tab_of;
use crate::core::ui::view::{Body, Txt, View};

/// How many past answers the window lists.
const LOG_ROWS: usize = 8;

#[derive(Clone, Debug, PartialEq)]
pub enum AskClick {
    Answer { request: u32, answer: String },
    Change { kind: String, answer: String },
    /// Ends the running colony direction early, at a price.
    EndDirection,
    /// Allow or forbid one food for the colony.
    Food { item: String },
}

fn text_of(def: &RequestDef, name: &str, detail: &str, craft: Option<&crate::core::craft_orders::CraftAsk>) -> Txt {
    if let Some(ask) = craft {
        let from = ask.from.iter().map(|(item, count)| format!("{count} {}", crate::core::craft_permission::title(item))).collect::<Vec<_>>().join(", ");
        let key = match ask.lacks {
            None => "message.foundry_settlements.craft_ask",
            Some(crate::core::craft_permission::Station::Furnace) => "message.foundry_settlements.craft_ask_furnace",
            Some(crate::core::craft_permission::Station::Stonecutter) => "message.foundry_settlements.craft_ask_stonecutter",
            Some(_) => "message.foundry_settlements.craft_ask_table",
        };
        return Txt::Key { key: key.into(), args: vec![Txt::lit(name), Txt::lit(ask.count.to_string()), Txt::lit(crate::core::craft_permission::title(&ask.item)), Txt::lit(from)] };
    }
    let mut args = vec![Txt::lit(name)];
    if !detail.is_empty() {
        args.push(Txt::key(detail));
    }
    Txt::Key { key: def.file.text_key.clone(), args }
}

fn outcome_text(outcome: Outcome) -> (Txt, Tone) {
    let (key, tone) = match outcome {
        Outcome::Answered => ("screen.foundry_settlements.asks_result_answered", Tone::Muted),
        Outcome::Pending => ("screen.foundry_settlements.asks_result_pending", Tone::Title),
        Outcome::Kept => ("screen.foundry_settlements.asks_result_kept", Tone::Good),
        Outcome::Broken => ("screen.foundry_settlements.asks_result_broken", Tone::Bad),
        Outcome::Voided => ("screen.foundry_settlements.asks_result_voided", Tone::Off),
    };
    (Txt::key(key), tone)
}

/// The answers that can be given now, each with what comes of it.
fn answers(camp: &Camp, answers: &[AnswerDef], click: impl Fn(&AnswerDef) -> Click) -> Vec<Opt> {
    let now = camp.rt.last_tick.unwrap_or(0);
    answers.iter().filter(|a| super::run::offered(camp, a, now)).map(|a| Opt::new(Txt::key(&a.label_key), click(a)).tip(Txt::key(&a.outcome_key))).collect()
}

fn direction_rows(b: &mut Rows, camp: &Camp) {
    b.push(Row::Header(Txt::key("screen.foundry_settlements.asks_direction")));
    let (Some(active), Some(def)) = (camp.asks.direction.as_ref(), direction::active_def(&camp.asks)) else {
        b.empty("minecraft:compass", "screen.foundry_settlements.asks_no_direction", "screen.foundry_settlements.asks_no_direction_hint");
        return;
    };
    let now = camp.rt.last_tick.unwrap_or(0);
    let days = active.until.saturating_sub(now).div_ceil(DAY);
    let title = Txt::Key { key: "screen.foundry_settlements.asks_direction_line".into(), args: vec![Txt::key(&def.name_key), Txt::lit(days.to_string())] };
    let said = |key: &str, what: &str| Txt::Key { key: format!("screen.foundry_settlements.{key}"), args: vec![Txt::key(what)] };
    let end = Opt::new(Txt::key("screen.foundry_settlements.asks_direction_end_short"), Click::Ask(AskClick::EndDirection)).tip(Txt::Template {
        en: "%s\n%s".into(),
        args: vec![Txt::key("screen.foundry_settlements.asks_direction_end"), Txt::key("screen.foundry_settlements.asks_direction_end_note")],
    });
    b.entry("minecraft:compass", title, said("asks_direction_gain", &def.advantage_key), Tone::Good, None, vec![end]);
    b.push(Row::text(said("asks_direction_price", &def.cost_key), Tone::Bad));
}

pub fn view(camp: &Camp, viewer: u128, reg: &Registry, scroll: u16) -> Option<(View, Targets)> {
    let mut b = Rows::new(camp, viewer);
    let book = &camp.asks;
    b.push(Row::Header(Txt::key("screen.foundry_settlements.asks_open")));
    if book.open.is_empty() {
        b.empty("requests", "screen.foundry_settlements.asks_none", "screen.foundry_settlements.asks_none_hint");
    }
    for open in &book.open {
        let Some(def) = reg.get(&open.kind) else { continue };
        let given = def.file.answers.iter().filter(|a| open.craft.is_none() || a.id != "revoke").cloned().collect::<Vec<_>>();
        let options = answers(camp, &given, |a| Click::Ask(AskClick::Answer { request: open.id, answer: a.id.clone() }));
        b.entry("requests", text_of(def, &open.name, &open.detail, open.craft.as_ref()), Txt::key(&def.file.reason_key), Tone::Muted, None, options);
    }
    direction_rows(&mut b, camp);
    if !book.promises.is_empty() {
        b.push(Row::Header(Txt::key("screen.foundry_settlements.asks_promises")));
    }
    let now = camp.rt.last_tick.unwrap_or(0);
    for p in &book.promises {
        let goal = reg.get(&p.kind).and_then(|d| d.answer(&p.answer)).and_then(|a| a.promise.as_ref()).map_or_else(|| Txt::lit(String::new()), |pr| Txt::key(&pr.text_key));
        let days = p.due.saturating_sub(now).div_ceil(DAY);
        let left = Txt::Key { key: "ui.foundry_settlements.letter_days_left".into(), args: vec![Txt::lit(days.to_string())] };
        let title = Txt::Template { en: "%s: %s".into(), args: vec![Txt::lit(&p.name), goal] };
        b.entry("minecraft:clock", title, left, if days <= 1 { Tone::Bad } else { Tone::Muted }, None, Vec::new());
    }
    b.push(Row::Header(Txt::key("screen.foundry_settlements.asks_log")));
    if book.log.is_empty() {
        b.empty("minecraft:paper", "screen.foundry_settlements.asks_no_log", "screen.foundry_settlements.asks_no_log_hint");
    }
    for entry in book.log.iter().rev().take(LOG_ROWS) {
        let Some(def) = reg.get(&entry.kind) else { continue };
        let label = def.answer(&entry.answer).map_or_else(|| Txt::lit(entry.answer.clone()), |a| Txt::key(&a.label_key));
        let title = Txt::Key { key: "screen.foundry_settlements.asks_log_line".into(), args: vec![Txt::lit(&entry.name), label] };
        let (sub, tone) = outcome_text(entry.result);
        let mut change = Vec::new();
        if book.latest(&entry.kind).is_some_and(|l| l.request == entry.request) && !direction::is_direction_kind(def) {
            let others: Vec<AnswerDef> = def.file.answers.iter().filter(|a| a.id != entry.answer).cloned().collect();
            change = answers(camp, &others, |a| Click::Ask(AskClick::Change { kind: def.id.clone(), answer: a.id.clone() }));
            for (opt, a) in change.iter_mut().zip(others.iter().filter(|a| super::run::offered(camp, a, now))) {
                opt.tip = Some(Txt::Key { key: "screen.foundry_settlements.asks_change".into(), args: vec![Txt::key(&a.label_key)] });
            }
        }
        b.entry("minecraft:paper", title, sub, tone, None, change);
    }
    b.push(Row::Header(Txt::key("screen.foundry_settlements.asks_food")));
    b.push(Row::text(Txt::key("screen.foundry_settlements.asks_food_hint"), Tone::Muted));
    // A card per food: a press forbids or allows it.
    let foods = crate::core::food::FOODS.iter().filter(|f| f.colonist_edible).map(|food| {
        let forbidden = camp.diet.forbids(food.id);
        let state = if forbidden { "screen.foundry_settlements.asks_food_forbidden" } else { "screen.foundry_settlements.asks_food_allowed" };
        let name = Txt::key(&crate::core::diet::item_key(food.id));
        let value = Txt::key(if forbidden { "screen.foundry_settlements.asks_food_no" } else { "screen.foundry_settlements.asks_food_yes" });
        let card = Tile::new(food.id, name.clone(), value).tone(if forbidden { Tone::Bad } else { Tone::Good });
        (card.tip(Txt::Key { key: state.into(), args: vec![name] }), Click::Ask(AskClick::Food { item: food.id.to_owned() }))
    });
    b.tiles(3, foods.collect());
    let title = Txt::key("screen.foundry_settlements.asks_title");
    let sub = Txt::Key { key: "screen.foundry_settlements.asks_sub".into(), args: vec![Txt::lit(book.open.len().to_string()), Txt::lit(book.promises.len().to_string())] };
    let paper = PaperView { offer_base: 0, tab: tab_of(Screen::Asks), title: title.clone(), sub, row_h: 16, rows: b.rows, back: true };
    let view = View { title, scroll, manage: camp.can(viewer, Action::ManageHuts), edit_perms: camp.can(viewer, Action::EditPermissions), hidden_tabs: 0, extra_tabs: Vec::new(), body: Body::Letter(paper) };
    Some((view, targets(Screen::Asks, b.clicks)))
}

#[cfg(test)]
mod craft_ask_text_tests {
    use super::*;
    use crate::core::craft_orders::CraftAsk;
    use crate::core::craft_permission::Station;

    #[test]
    fn a_missing_stonecutter_is_named_as_such() {
        let registry = Registry::shipped();
        for (lacks, key) in [(Station::Stonecutter, "craft_ask_stonecutter"), (Station::Table, "craft_ask_table"), (Station::Furnace, "craft_ask_furnace")] {
            let ask = CraftAsk { item: "minecraft:stone_bricks".into(), count: 4, from: Vec::new(), lacks: Some(lacks) };
            let text = text_of(registry.all().next().unwrap(), "Ada", "", Some(&ask));
            assert!(matches!(&text, Txt::Key { key: k, .. } if *k == format!("message.foundry_settlements.{key}")), "{text:?}");
        }
    }
}
