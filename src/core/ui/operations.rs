//! The operations windows: a patient's ordered operations and every part of their body, then what can
//! be done to one part (remove, harvest, install). The rules are `core::operations` and
//! `core::surgery`; a row stands for the click the server applies (`operations::apply_click`).

use super::paper::{PartState, Row, RowButton, Rows, Tone};
use super::sheet::{NO_TAB, Sheet, goods};
use super::view::{Body, Txt};
use crate::core::body::State;
use crate::core::camp::{Camp, Colonist};
use crate::core::operations::{BillError, OpClick, chance_line, op_line, part_line};
use crate::core::screens::{Click, Live, Screen};
use crate::core::surgery::{self, MAX_BILLS, OpKind, PartRef, Refusal};
use crate::core::{ColonistId, Line, Reason, bionics, body_sheet, short};
use crate::line;

fn lit(s: impl Into<String>) -> Txt {
    Txt::lit(s)
}

/// An item id as words.
fn words(item: &str) -> Line {
    Line::lit(short(item).replace('_', " "))
}

fn pct(v: f32) -> u8 {
    (v * 100.0).round().clamp(0.0, 100.0) as u8
}

/// Parts joined by " - ".
fn dashed(parts: Vec<Txt>) -> Txt {
    Txt::Template { en: vec!["%s"; parts.len()].join(" - "), args: parts }
}

/// Where Back leads from the operations window: a prisoner's list, else the colonist's own sheet.
fn back_of(c: &Colonist) -> Screen {
    if c.prisoner.is_some() { Screen::Prison } else { Screen::Colonist(c.id) }
}

fn patient(camp: &Camp, id: ColonistId) -> Option<&Colonist> {
    camp.colonists.iter().find(|c| c.id == id)
}

/// The ordered operations, then the body.
pub(super) fn page<'a>(mut b: Rows<'a>, id: ColonistId, live: &Live) -> Option<Sheet<'a>> {
    let camp = b.camp;
    let c = patient(camp, id)?;
    b.push(Row::Header(Txt::key("ui.foundry_settlements.ops_ordered")));
    for bill in c.ops.iter().take(MAX_BILLS) {
        let mut about = vec![Txt::from(chance_line(camp.predicted_chance(id, bill.part, bill.op, bill.item.as_deref(), &live.stock)))];
        if let Some(item) = &bill.item {
            about.push(Txt::from(line!("operations.foundry_settlements.bill_item", "With: %s", words(item))));
        }
        // Why it waits: the part isn't to be had or is rotten, or no doctor is free.
        let gap = camp.rt.op_gaps.get(&(id.0, bill.id)).map(|g| match g {
            Reason::MissingPart(i) => Reason::MissingPart(i.replace('_', " ")).line(),
            Reason::PartRotten(i) => Reason::PartRotten(i.replace('_', " ")).line(),
            other => other.line(),
        });
        let tone = if gap.is_some() { Tone::Bad } else { Tone::Muted };
        // The reason it waits comes first: it is what the player can fix.
        if let Some(g) = gap {
            about.insert(0, Txt::from(g));
        }
        let skill = Txt::from(line!("operations.foundry_settlements.bill_skill", "Needs Medicine skill %s", surgery::required_skill(bill.op, bill.item.as_deref()).to_string()));
        let click = Click::Op(OpClick::Bill { id, bill: bill.id });
        let enabled = b.allowed(&click);
        // Cancelling was a right click in the chest page: the button sends it as one.
        let cancel = RowButton { label: Txt::key("ui.foundry_settlements.ops_cancel"), tip: enabled.then_some(skill), right: true, enabled, marked: false };
        let row = Row::Goods {
            icon: bill.item.clone().unwrap_or_else(|| "minecraft:shears".to_owned()),
            title: Txt::from(line!("operations.foundry_settlements.bill", "%s %s", op_line(bill.op), part_line(bill.part))),
            sub: dashed(about),
            value: lit(""),
            tone,
            buttons: vec![cancel],
            tip: None,
        };
        b.act(row, click);
    }
    if c.ops.is_empty() {
        b.push(Row::text(Txt::from(line!("operations.foundry_settlements.bills_hint", "Click a part, choose what to do")), Tone::Muted));
    }
    b.push(Row::text(Txt::from(line!("operations.foundry_settlements.bills_note", "The doctor operates when the patient lies in a bed")), Tone::Muted));
    b.push(Row::Header(Txt::key("ui.foundry_settlements.body_parts")));
    for r in body_sheet::rows(&c.body) {
        let state = if r.missing {
            PartState::Missing
        } else if r.fitted.is_some() {
            PartState::Fitted
        } else {
            PartState::Natural
        };
        let note = r.fitted.as_deref().map(|i| lit(short(i).replace('_', " ")));
        let row = Row::Part { label: Txt::from(r.label()), depth: r.depth, pct: pct(r.hp), state, note, act: true };
        b.act(row, Click::Open(Screen::OperationPart(id, r.part)));
    }
    Some(Sheet {
        rows: b,
        title: Txt::from(line!("operations.foundry_settlements.title", "%s - operations", &c.name)),
        sub: Txt::from(line!("operations.foundry_settlements.bills_count", "Operations ordered: %s/%s", c.ops.len().to_string(), MAX_BILLS.to_string())),
        tab: NO_TAB,
        row_h: 20,
        back: back_of(c),
        body: Body::Operations,
    })
}

/// The patient and the part the offers are for.
struct Table<'a> {
    patient: &'a Colonist,
    idx: usize,
    part: PartRef,
    live: &'a Live,
}

/// One operation that could be ordered on the part: left out when the body refuses it, shown but dead
/// when it would kill a colonist, marked when it would kill a prisoner.
fn offer(b: &mut Rows, t: &Table, icon: &str, title: Line, op: OpKind, item: Option<&str>, extra: Line) {
    let camp = b.camp;
    let id = t.patient.id;
    let chance = Txt::from(chance_line(camp.predicted_chance(id, t.part, op, item, &t.live.stock)));
    let kills = matches!(op, OpKind::Remove | OpKind::Harvest) && surgery::would_kill(&t.patient.body, t.idx);
    let order = || Click::Op(OpClick::Add { id, part: t.part, op, item: item.map(str::to_owned) });
    let (sub, tone, tip, click) = match camp.check_bill(id, t.part, op, item).err() {
        Some(BillError::Refused(Refusal::Lethal)) => {
            let why = Txt::from(line!("operations.foundry_settlements.lethal_refused", "Would kill: refused for a colonist"));
            (why.clone(), Tone::Bad, why, Click::Nothing)
        }
        Some(BillError::NeedsResearch(node)) => {
            let name = crate::core::fabrication::research_name(node);
            let why = Txt::from(line!("screen.foundry_settlements.needs_topic", "Needs the %s research first", name));
            (why.clone(), Tone::Off, why, Click::Nothing)
        }
        Some(_) => return,
        None if kills => {
            let warn = Txt::from(line!("operations.foundry_settlements.lethal", "WOULD KILL the prisoner"));
            let confirm = dashed(vec![warn.clone(), Txt::from(line!("operations.foundry_settlements.lethal_confirm", "Click to confirm"))]);
            (dashed(vec![warn, chance]), Tone::Bad, confirm, order())
        }
        None => (dashed(vec![chance, Txt::from(extra.clone())]), Tone::Muted, Txt::from(extra), order()),
    };
    let enabled = click != Click::Nothing && b.allowed(&click);
    // A rank that may not order is told so by the window; anyone else what the order does.
    let tip = (enabled || click == Click::Nothing).then_some(tip);
    let button = RowButton { label: Txt::key("ui.foundry_settlements.ops_order"), tip, right: false, enabled, marked: kills && enabled };
    b.act(Row::Goods { icon: icon.to_owned(), title: Txt::from(title), sub, value: lit(""), tone, buttons: vec![button], tip: None }, click);
}

/// One part: what can be done to it.
pub(super) fn part_page<'a>(mut b: Rows<'a>, id: ColonistId, pr: PartRef, live: &Live) -> Option<Sheet<'a>> {
    let camp = b.camp;
    let c = patient(camp, id)?;
    let idx = pr.resolve(&c.body)?;
    let part = &c.body.parts[idx];
    let shown = match &part.state {
        State::Fitted { item, .. } => item.clone(),
        State::Missing => "minecraft:gray_stained_glass_pane".to_owned(),
        State::Natural => pr.kind.natural_item().unwrap_or("minecraft:paper").to_owned(),
    };
    let state = match &part.state {
        State::Natural => line!("operations.foundry_settlements.natural", "Natural"),
        State::Missing => line!("operations.foundry_settlements.missing", "Missing"),
        State::Fitted { item, .. } => line!("operations.foundry_settlements.fitted", "Fitted: %s", words(item)),
    };
    let health = (!matches!(part.state, State::Missing)).then(|| line!("operations.foundry_settlements.hp", "Health: %s%%", format!("{:.0}", c.body.eff_hp(idx) * 100.0)));
    let wounds = match part.injuries.len() {
        0 => lit(""),
        n => Txt::from(line!("operations.foundry_settlements.wounds", "Wounds: %s", n.to_string())),
    };
    b.push(goods(&shown, Txt::from(state.clone()), health.clone().map_or_else(|| lit(""), Txt::from), wounds));
    b.push(Row::Header(Txt::key("ui.foundry_settlements.ops_here")));
    let before = b.rows.len();
    let t = Table { patient: c, idx, part: pr, live };
    offer(&mut b, &t, "minecraft:shears", op_line(OpKind::Remove), OpKind::Remove, None, line!("operations.foundry_settlements.remove_lore", "Take the part out; it goes to the stockpile"));
    if c.prisoner.is_some() {
        offer(&mut b, &t, "minecraft:iron_axe", op_line(OpKind::Harvest), OpKind::Harvest, None, line!("operations.foundry_settlements.harvest_lore", "Organ harvest: the prisoner and the camp mind"));
    }
    // Natural parts of the slot's kind, then every prosthetic that fits.
    let in_stock = |item: &str| line!("operations.foundry_settlements.in_stock", "In stock: %s", live.stock.get(item).copied().unwrap_or(0).to_string());
    if let Some(natural) = pr.kind.natural_item() {
        offer(&mut b, &t, natural, line!("operations.foundry_settlements.install_natural", "Install a natural part"), OpKind::Install, Some(natural), in_stock(natural));
    }
    for def in bionics::DEFS.iter().filter(|d| d.slot == pr.kind) {
        offer(&mut b, &t, def.id, line!("operations.foundry_settlements.install_item", "Install %s", words(def.id)), OpKind::Install, Some(def.id), in_stock(def.id));
    }
    if b.rows.len() == before {
        b.push(Row::text(Txt::key("ui.foundry_settlements.ops_none_here"), Tone::Muted));
    }
    let sub = match health {
        Some(h) => dashed(vec![Txt::from(state), Txt::from(h)]),
        None => Txt::from(state),
    };
    Some(Sheet {
        rows: b,
        title: Txt::from(line!("operations.foundry_settlements.part_title", "%s - %s", &c.name, part_line(pr))),
        sub,
        tab: NO_TAB,
        row_h: 20,
        back: Screen::Operations(id),
        body: Body::Operations,
    })
}
