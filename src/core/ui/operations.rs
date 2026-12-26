//! The operations windows: a patient's ordered operations and every part of their body, then what can
//! be done to one part (remove, harvest, install). The rules are `core::operations` and
//! `core::surgery`; a row stands for the click the server applies (`operations::apply_click`).

use super::paper::{Opt, Row, Rows, Tile, Tone};
use super::sheet::{NO_TAB, Sheet};
use super::view::{Body, Txt};
use crate::core::body::State;
use crate::core::camp::{Camp, Colonist};
use crate::core::operations::{BillError, OpClick, chance_line, op_line, part_line};
use crate::core::screens::{Click, Live, Screen};
use crate::core::surgery::{self, MAX_BILLS, OpKind, PartRef, Refusal};
use crate::core::{ColonistId, Line, bionics, short};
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
    super::body::op_bills(&mut b, c, live);
    b.push(Row::Header(Txt::key("ui.foundry_settlements.body_parts")));
    b.push(Row::text(Txt::from(line!("operations.foundry_settlements.bills_note", "The doctor operates when the patient lies in a bed")), Tone::Muted));
    super::body::part_rows(&mut b, c);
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
    let order = Opt::new(Txt::key("ui.foundry_settlements.ops_order"), Click::Op(OpClick::Add { id, part: t.part, op, item: item.map(str::to_owned) }));
    let dead = |why: &Txt| Opt::new(Txt::key("ui.foundry_settlements.ops_order"), Click::Nothing).ok_or(false, why.clone());
    let (sub, tone, button) = match camp.check_bill(id, t.part, op, item).err() {
        Some(BillError::Refused(Refusal::Lethal)) => {
            let why = Txt::from(line!("operations.foundry_settlements.lethal_refused", "Would kill: refused for a colonist"));
            let button = dead(&why);
            (why, Tone::Bad, button)
        }
        Some(BillError::NeedsResearch(node)) => {
            let name = crate::core::research_text::node_by_id(node);
            let why = Txt::from(line!("screen.foundry_settlements.needs_topic", "Needs the %s research first", name));
            let button = dead(&why);
            (why, Tone::Off, button)
        }
        Some(_) => return,
        None if kills => {
            let warn = Txt::from(line!("operations.foundry_settlements.lethal", "WOULD KILL the prisoner"));
            let confirm = dashed(vec![warn.clone(), Txt::from(line!("operations.foundry_settlements.lethal_confirm", "Click to confirm"))]);
            let marked = b.allowed(&order.click);
            (dashed(vec![warn, chance]), Tone::Bad, order.tip(confirm).marked(marked))
        }
        None => (chance, Tone::Muted, order.tip(Txt::from(extra))),
    };
    b.entry(icon, Txt::from(title), sub, tone, None, vec![button]);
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
    // The part as it is: its state, its health, its wounds.
    let share = pct(c.body.eff_hp(idx));
    let mut cards = vec![(Tile::new(&shown, Txt::key("ui.foundry_settlements.ops_state"), Txt::from(state.clone())), Click::Nothing)];
    if health.is_some() {
        cards.push((Tile::new("minecraft:golden_apple", Txt::key("ui.foundry_settlements.ops_health"), lit(format!("{share}%"))).tone(Tone::of_share(share)).bar(share), Click::Nothing));
    }
    if !part.injuries.is_empty() {
        cards.push((Tile::new("minecraft:redstone", Txt::key("ui.foundry_settlements.ops_wounds"), lit(part.injuries.len().to_string())).tone(Tone::Bad), Click::Nothing));
    }
    b.tiles(3, cards);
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
    let rows = crate::core::unarmed::live();
    for item in bionics::DEFS.iter().filter(|d| d.slot == pr.kind).map(|d| d.id).chain(rows.data_parts(pr.kind)) {
        offer(&mut b, &t, item, line!("operations.foundry_settlements.install_item", "Install %s", words(item)), OpKind::Install, Some(item), in_stock(item));
    }
    if b.rows.len() == before {
        b.empty("minecraft:shears", "ui.foundry_settlements.ops_none_here", "ui.foundry_settlements.ops_none_here_hint");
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
