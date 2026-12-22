//! The request window: open requests with their answers, running promises and past answers (a paper window).

use super::book::Outcome;
use super::direction;
use super::def::{AnswerDef, Registry, RequestDef};
use crate::core::camp::Camp;
use crate::core::permissions::Action;
use crate::core::screens::{Click, Screen};
use crate::core::traders::DAY;
use crate::core::ui::build::Targets;
use crate::core::ui::paper::{PaperView, Row, Rows, Tone, targets};
use crate::core::ui::sheet::NO_TAB;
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

fn answer_rows(b: &mut Rows, camp: &Camp, answers: &[AnswerDef], click: impl Fn(&AnswerDef) -> Click) {
    let now = camp.rt.last_tick.unwrap_or(0);
    for a in answers.iter().filter(|a| super::run::offered(camp, a, now)) {
        b.button(None, Txt::key(&a.label_key), None, click(a), true, false);
        b.push(Row::text(Txt::key(&a.outcome_key), Tone::Muted));
    }
}

fn direction_rows(b: &mut Rows, camp: &Camp) {
    b.push(Row::Header(Txt::key("screen.foundry_settlements.asks_direction")));
    let (Some(active), Some(def)) = (camp.asks.direction.as_ref(), direction::active_def(&camp.asks)) else {
        b.push(Row::text(Txt::key("screen.foundry_settlements.asks_no_direction"), Tone::Muted));
        return;
    };
    let now = camp.rt.last_tick.unwrap_or(0);
    let days = active.until.saturating_sub(now).div_ceil(DAY);
    let title = Txt::Key { key: "screen.foundry_settlements.asks_direction_line".into(), args: vec![Txt::key(&def.name_key), Txt::lit(days.to_string())] };
    b.push(Row::Item { title, sub: Txt::Key { key: "screen.foundry_settlements.asks_direction_gain".into(), args: vec![Txt::key(&def.advantage_key)] }, tone: Tone::Title, act: false });
    b.push(Row::text(Txt::Key { key: "screen.foundry_settlements.asks_direction_price".into(), args: vec![Txt::key(&def.cost_key)] }, Tone::Muted));
    b.button(None, Txt::key("screen.foundry_settlements.asks_direction_end"), None, Click::Ask(AskClick::EndDirection), true, false);
    b.push(Row::text(Txt::key("screen.foundry_settlements.asks_direction_end_note"), Tone::Muted));
}

pub fn view(camp: &Camp, viewer: u128, reg: &Registry, scroll: u16) -> Option<(View, Targets)> {
    let mut b = Rows::new(camp, viewer);
    let book = &camp.asks;
    b.push(Row::Header(Txt::key("screen.foundry_settlements.asks_open")));
    if book.open.is_empty() {
        b.push(Row::text(Txt::key("screen.foundry_settlements.asks_none"), Tone::Muted));
    }
    for open in &book.open {
        let Some(def) = reg.get(&open.kind) else { continue };
        let item = Row::Item { title: text_of(def, &open.name, &open.detail, open.craft.as_ref()), sub: Txt::key(&def.file.reason_key), tone: Tone::Ink, act: false };
        b.push(item);
        let answers = def.file.answers.iter().filter(|a| open.craft.is_none() || a.id != "revoke").cloned().collect::<Vec<_>>();
        answer_rows(&mut b, camp, &answers, |a| Click::Ask(AskClick::Answer { request: open.id, answer: a.id.clone() }));
    }
    direction_rows(&mut b, camp);
    b.push(Row::Header(Txt::key("screen.foundry_settlements.asks_promises")));
    if book.promises.is_empty() {
        b.push(Row::text(Txt::key("screen.foundry_settlements.asks_no_promises"), Tone::Muted));
    }
    let now = camp.rt.last_tick.unwrap_or(0);
    for p in &book.promises {
        let goal = reg.get(&p.kind).and_then(|d| d.answer(&p.answer)).and_then(|a| a.promise.as_ref()).map_or_else(|| Txt::lit(String::new()), |pr| Txt::key(&pr.text_key));
        let days = p.due.saturating_sub(now).div_ceil(DAY);
        let line = Txt::Key { key: "screen.foundry_settlements.asks_promise_line".into(), args: vec![Txt::lit(&p.name), goal, Txt::lit(days.to_string())] };
        b.push(Row::text(line, Tone::Title));
    }
    b.push(Row::Header(Txt::key("screen.foundry_settlements.asks_log")));
    if book.log.is_empty() {
        b.push(Row::text(Txt::key("screen.foundry_settlements.asks_no_log"), Tone::Muted));
    }
    for entry in book.log.iter().rev().take(LOG_ROWS) {
        let Some(def) = reg.get(&entry.kind) else { continue };
        let label = def.answer(&entry.answer).map_or_else(|| Txt::lit(entry.answer.clone()), |a| Txt::key(&a.label_key));
        let title = Txt::Key { key: "screen.foundry_settlements.asks_log_line".into(), args: vec![Txt::lit(&entry.name), label] };
        let (sub, tone) = outcome_text(entry.result);
        b.push(Row::Item { title, sub, tone, act: false });
        if book.latest(&entry.kind).is_some_and(|l| l.request == entry.request) && !direction::is_direction_kind(def) {
            let now = camp.rt.last_tick.unwrap_or(0);
            for a in def.file.answers.iter().filter(|a| a.id != entry.answer && super::run::offered(camp, a, now)) {
                let label = Txt::Key { key: "screen.foundry_settlements.asks_change".into(), args: vec![Txt::key(&a.label_key)] };
                b.button(None, label, None, Click::Ask(AskClick::Change { kind: def.id.clone(), answer: a.id.clone() }), true, false);
            }
        }
    }
    b.push(Row::Header(Txt::key("screen.foundry_settlements.asks_food")));
    b.push(Row::text(Txt::key("screen.foundry_settlements.asks_food_hint"), Tone::Muted));
    for food in crate::core::food::FOODS.iter().filter(|f| f.colonist_edible) {
        let state = if camp.diet.forbids(food.id) { "screen.foundry_settlements.asks_food_forbidden" } else { "screen.foundry_settlements.asks_food_allowed" };
        let label = Txt::Key { key: state.into(), args: vec![Txt::key(&crate::core::diet::item_key(food.id))] };
        b.button(None, label, None, Click::Ask(AskClick::Food { item: food.id.to_owned() }), true, false);
    }
    let title = Txt::key("screen.foundry_settlements.asks_title");
    let sub = Txt::Key { key: "screen.foundry_settlements.asks_sub".into(), args: vec![Txt::lit(book.open.len().to_string()), Txt::lit(book.promises.len().to_string())] };
    let paper = PaperView { offer_base: 0, tab: NO_TAB, title: title.clone(), sub, row_h: 16, rows: b.rows, back: false };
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
