//! The graveyard hut's section of the hut page: its dead (MineColonies' resting citizens), latest first.

use super::hut;
use super::paper::{Opt, Row, RowButton, Rows, Tile, Tone};
use super::registry::SectionDef;
use super::view::Txt;
use crate::core::camp::{Camp, Workplace};
use crate::core::corpses::{Corpse, Origin};
use crate::core::permissions::Action;
use crate::core::Slot;
use crate::core::revival::{side_effect_chance, ReviveError, SERUM_ITEM};
use crate::core::screens::{Click, Live, Screen};
use super::sheet::{Sheet, NO_TAB};
use super::view::Body;
use crate::line;

const DEAD: &str = "minecraft:skeleton_skull";

fn revivable(camp: &Camp, corpse: &Corpse) -> bool {
    corpse.placed && match camp.can_revive_corpse(corpse.id) {
        Ok(_) => true,
        Err(ReviveError::Dessicated) => corpse.origin == Origin::Colonist,
        Err(_) => false,
    }
}

fn revival_button(b: &mut Rows, corpse: &Corpse, live: &Live) {
    if !revivable(b.camp, corpse) { return; }
    let marked = b.camp.revival_marks.contains(&corpse.id);
    let click = Click::RevivalMark { corpse: corpse.id, pos: corpse.pos, mark: !marked };
    let gone = b.camp.can_revive_corpse(corpse.id).is_err();
    let refusal = if gone {
        Some(Txt::from(ReviveError::Dessicated.line()))
    } else if !marked && live.stock.get(SERUM_ITEM).is_none_or(|&n| n == 0) {
        Some(Txt::key("ui.foundry_settlements.revival_no_serum"))
    } else {
        None
    };
    let sub = if gone {
        Txt::from(ReviveError::Dessicated.line())
    } else {
        let risk = if b.camp.rt.rules.revival_side_effects { side_effect_chance(corpse.rot) } else { 0.0 };
        let pct = (risk * 100.0).round() as u32;
        Txt::Key { key: "ui.foundry_settlements.revival_risk_short".into(), args: vec![Txt::lit(pct.to_string())] }
    };
    let label = Txt::key(if marked { "ui.foundry_settlements.revival_unmark" } else { "ui.foundry_settlements.revival_mark" });
    let ok = refusal.is_none();
    let order = Opt::new(label, click).marked(marked).ok_or(ok, refusal.unwrap_or_else(|| Txt::lit("")));
    b.entry(DEAD, Txt::lit(corpse.name.clone()), sub, Tone::Muted, None, vec![order]);
}

/// "Day 12", the day somebody died.
fn day(tick: u64) -> Txt {
    Txt::Key { key: "ui.foundry_settlements.grave_day".into(), args: vec![Txt::lit((tick / crate::core::thoughts::DAY).to_string())] }
}

fn page<'a>(b: Rows<'a>, title: Txt) -> Sheet<'a> {
    Sheet { rows: b, title, sub: Txt::lit(""), tab: NO_TAB, row_h: 20, back: Screen::Camp, body: Body::Bench }
}

pub(super) fn corpse_page<'a>(mut b: Rows<'a>, id: u32, live: &Live) -> Option<Sheet<'a>> {
    let corpse = b.camp.corpses.iter().find(|c| c.id == id && c.placed)?;
    let title = Txt::lit(corpse.name.clone());
    revival_button(&mut b, corpse, live);
    strip_buttons(&mut b, corpse);
    loot(&mut b, corpse, live);
    Some(page(b, title))
}

fn strip_buttons(b: &mut Rows, corpse: &Corpse) {
    let (rule, kept) = (b.camp.strip_before_bury, corpse.kept_dressed());
    b.choice(Txt::key("ui.foundry_settlements.strip_rule"), Some(Txt::key("ui.foundry_settlements.strip_rule_tip")), vec![Opt::switch(rule, Click::StripRule { on: !rule })]);
    b.choice(Txt::key("ui.foundry_settlements.dont_strip"), Some(Txt::key("ui.foundry_settlements.dont_strip_tip")), vec![Opt::switch(kept, Click::DontStrip { corpse: corpse.id, on: !kept })]);
}

fn loot(b: &mut Rows, corpse: &Corpse, live: &Live) {
    let may_take = b.camp.admits(b.viewer) && b.camp.can(b.viewer, Action::TossItem);
    if live.corpse_loot.is_empty() {
        b.empty("minecraft:chest", "ui.foundry_settlements.corpse_nothing", "ui.foundry_settlements.corpse_nothing_hint");
        return;
    }
    let gear = corpse.gear.len();
    let all = Opt::new(Txt::key("ui.foundry_settlements.corpse_take_all"), Click::CorpseTakeAll { corpse: corpse.id });
    let stacks = Txt::Key { key: "ui.foundry_settlements.corpse_stacks".into(), args: vec![Txt::lit(live.corpse_loot.len().to_string())] };
    b.choice(stacks, None, if may_take { vec![all] } else { Vec::new() });
    // What they wear, then what they carried: the filled slots only.
    let worn: Vec<(Slot, usize)> = [Slot::MainHand, Slot::OffHand, Slot::Head, Slot::Chest, Slot::Legs, Slot::Feet]
        .into_iter()
        .filter_map(|slot| corpse.gear.iter().position(|g| g.slot == Some(slot)).filter(|&i| i < live.corpse_loot.len()).map(|i| (slot, i)))
        .collect();
    if !worn.is_empty() {
        b.push(Row::Header(Txt::key("ui.foundry_settlements.body_gear")));
    }
    for (slot, i) in worn {
        stack_row(b, corpse.id, i, Txt::from(crate::core::screens::slot_line(slot)), live, may_take);
    }
    if live.corpse_loot.len() > gear {
        b.push(Row::Header(Txt::key("ui.foundry_settlements.body_tab_inventory")));
    }
    for i in gear..live.corpse_loot.len() {
        stack_row(b, corpse.id, i, Txt::lit(""), live, may_take);
    }
}

fn stack_row(b: &mut Rows, corpse: u32, slot: usize, label: Txt, live: &Live, may_take: bool) {
    let (item, count, snapshot) = &live.corpse_loot[slot];
    let button = RowButton { label: Txt::key("ui.foundry_settlements.corpse_take"), tip: None, right: false, enabled: snapshot.is_some(), marked: false };
    let row = Row::Goods { icon: item.clone(), title: Txt::item(item), sub: label, value: Txt::lit(format!("x{count}")), tone: Tone::Ink, buttons: if may_take { vec![button] } else { vec![] }, tip: None };
    match snapshot.clone().filter(|_| may_take) {
        Some(snapshot) => b.act(row, Click::CorpseTake { corpse, slot, snapshot }),
        None => b.push(row),
    }
}

pub(super) fn memorials_page<'a>(mut b: Rows<'a>, live: &Live) -> Sheet<'a> {
    for memorial in &b.camp.memorials {
        let mut matches = b.camp.corpses.iter().filter(|c| c.name == memorial.name && c.died == memorial.died);
        if let Some(corpse) = matches.next().filter(|_| matches.next().is_none() && memorial.revived.is_none()) {
            if revivable(b.camp, corpse) {
                revival_button(&mut b, corpse, live);
                continue;
            }
        }
        b.entry("minecraft:candle", Txt::lit(memorial.name.clone()), day(memorial.died), Tone::Muted, None, Vec::new());
    }
    if b.camp.memorials.is_empty() {
        b.empty("minecraft:candle", "ui.foundry_settlements.memorials_none", "ui.foundry_settlements.memorials_none_hint");
    }
    page(b, Txt::from(line!("screen.foundry_settlements.memorials", "Memorials")))
}

pub const RESTING: SectionDef = SectionDef {
    tab: hut::HOME.id,
    order: 100,
    header: Some("ui.foundry_settlements.hut_resting"),
    visible: |x| x.hut().is_some_and(|w| w.building_id() == "graveyard"),
    build: |b, x| {
        if let Some(w) = x.hut() {
            resting(b, w, x.live)
        }
    },
};

fn resting(b: &mut Rows, w: &Workplace, live: &Live) {
    let camp = b.camp;
    for corpse in &camp.corpses {
        revival_button(b, corpse, live);
    }
    let graves: Vec<(Tile, Click)> = camp
        .burials
        .iter()
        .rev()
        .filter(|r| r.hut == Some(w.id))
        .take(60)
        .map(|r| (Tile::new(DEAD, Txt::lit(r.name.clone()), day(r.died)), Click::Nothing))
        .collect();
    let any = !graves.is_empty();
    b.tiles(3, graves);
    if !any {
        b.empty(DEAD, "ui.foundry_settlements.hut_resting_none", "ui.foundry_settlements.hut_resting_hint");
    }
}
