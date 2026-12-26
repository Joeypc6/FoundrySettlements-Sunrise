//! #849: the production bills: every bench's list, what can be added, and one bill's settings.

use super::paper::{Opt, Pill, Row, RowButton, Rows, Tone};
use super::registry::{SectionDef, TabCtx};
use super::sheet::{NO_TAB, Sheet};
use super::view::{Body, Txt};
use crate::core::bills::{Bench, BillClick, BillMode, OutputMode, ProductionBill};
use crate::core::screens::{Click, Screen};
use crate::line;

fn sheet<'a>(rows: Rows<'a>, title: Txt, back: Screen) -> Sheet<'a> {
    let sub = Txt::lit(rows.camp.name.clone());
    Sheet { rows, title, sub, tab: NO_TAB, row_h: 20, back, body: Body::Bench }
}

/// The icon and name of what a bench's `item` stands for; a husk is named by the work, not the steel.
fn made(bench: Bench, item: &str) -> (String, Txt) {
    match crate::core::fabrication::product(item).filter(|_| bench == Bench::Fabrication) {
        Some(def) if def.dismantles() => (def.shown().to_owned(), super::bench::title(&def)),
        Some(def) => (def.item().to_owned(), Txt::item(def.item())),
        None => (item.to_owned(), Txt::item(item)),
    }
}

fn amount(b: &Rows, bill: &ProductionBill) -> Txt {
    match bill.mode {
        BillMode::DoXTimes(n) => Txt::lit(format!("x{n}")),
        BillMode::DoUntilCount { target, .. } => Txt::ratio(b.camp.bill_stock_of(bill.output()).unwrap_or(0), target),
        BillMode::DoForever => Txt::from(line!("bill.foundry_settlements.mode_forever", "Forever")),
    }
}

fn icon(bench: Bench) -> &'static str {
    match bench {
        Bench::Cook => "minecraft:smoker",
        Bench::Smith => "minecraft:anvil",
        Bench::Tailor => "minecraft:loom",
        Bench::Fabrication => "minecraft:smithing_table",
        Bench::Craft => "minecraft:crafting_table",
    }
}

pub(super) fn page(mut b: Rows<'_>, only: Option<Bench>) -> Sheet<'_> {
    let camp = b.camp;
    for bench in Bench::ALL.into_iter().filter(|x| only.is_none_or(|o| o == *x)) {
        b.push(Row::Header(Txt::from(bench.line())));
        let count = camp.bills.of(bench).count();
        let title = if count == 0 { Txt::key("ui.foundry_settlements.bills_none") } else { Txt::Key { key: "ui.foundry_settlements.bills_count".into(), args: vec![Txt::lit(count.to_string())] } };
        let sub = Txt::key(if count == 0 { "ui.foundry_settlements.bills_none_hint" } else { "ui.foundry_settlements.bills_order_hint" });
        let refused = b.refusal(&Click::Bill(BillClick::Suspend { id: 0 }));
        let add = Opt::new(Txt::key("ui.foundry_settlements.bills_add"), Click::Open(Screen::BillAdd(bench)));
        b.entry(icon(bench), title, sub, Tone::Muted, None, vec![add.ok_or(refused.is_none(), refused.unwrap_or_else(|| Txt::lit("")))]);
        for bill in camp.bills.of(bench) {
            let pause = Opt::new(Txt::key(if bill.suspended { "ui.foundry_settlements.bill_resume" } else { "ui.foundry_settlements.bill_pause" }), Click::Bill(BillClick::Suspend { id: bill.id })).marked(bill.suspended);
            let open = Opt::new(Txt::from(line!("bill.foundry_settlements.details", "Details")), Click::Open(Screen::Bill(bill.id)));
            let sub = Txt::Template { en: "%s - %s".into(), args: vec![amount(&b, bill), Txt::from(camp.bill_state(bill))] };
            let (icon, title) = made(bench, &bill.item);
            b.entry(&icon, title, sub, if bill.suspended { Tone::Off } else { Tone::Muted }, None, vec![pause, open]);
        }
    }
    let back = match only {
        None => Screen::Orders,
        Some(Bench::Fabrication) => Screen::Bench,
        Some(_) => Screen::Bills(None),
    };
    sheet(b, Txt::from(line!("bill.foundry_settlements.title", "Production bills")), back)
}

pub(super) fn add_page(mut b: Rows<'_>, bench: Bench) -> Sheet<'_> {
    for item in bench.catalog() {
        let (icon, title) = made(bench, item);
        let click = Click::Bill(BillClick::Add { bench, item: item.to_owned() });
        let add = RowButton { label: Txt::from(line!("bill.foundry_settlements.add_short", "Add")), tip: None, right: false, enabled: b.allowed(&click), marked: b.camp.bills.of(bench).any(|x| x.item == item) };
        let row = Row::Goods { icon, title, sub: Txt::lit(""), value: Txt::lit(""), tone: Tone::Muted, buttons: vec![add], tip: None };
        b.act(row, click);
    }
    sheet(b, Txt::from(bench.line()), Screen::Bills(Some(bench)))
}

/// A number with its + and -.
fn spin(b: &mut Rows, icon: &str, title: crate::core::Line, value: u32, click: BillClick) {
    let click = Click::Bill(click);
    let enabled = b.allowed(&click);
    let button = |label: &str, right| RowButton { label: Txt::lit(label), tip: None, right, enabled, marked: false };
    let row = Row::Goods { icon: icon.to_owned(), title: Txt::from(title), sub: Txt::lit(""), value: Txt::lit(value.to_string()), tone: Tone::Ink, buttons: vec![button("+", false), button("-", true)], tip: None };
    b.act(row, click);
}

pub(super) fn bill_page(mut b: Rows<'_>, id: u32) -> Option<Sheet<'_>> {
    let camp = b.camp;
    let bill = camp.bills.get(id)?;
    let (item, bench) = (bill.output(), bill.bench);
    b.pills(vec![Pill::new(Txt::from(camp.bill_state(bill)), if bill.suspended { Tone::Off } else { Tone::Ink })]);
    let mode = match bill.mode {
        BillMode::DoXTimes(_) => line!("bill.foundry_settlements.mode_times", "A number of times"),
        BillMode::DoUntilCount { .. } => line!("bill.foundry_settlements.mode_until", "Until you have"),
        BillMode::DoForever => line!("bill.foundry_settlements.mode_forever", "Forever"),
    };
    let step = Txt::from(line!("screen.foundry_settlements.click_hint", "Left click: next, right click: back"));
    b.choice(Txt::from(line!("bill.foundry_settlements.repeat", "Repeat")), None, vec![Opt::new(Txt::from(mode), Click::Bill(BillClick::Mode { id })).tip(step.clone())]);
    match bill.mode {
        BillMode::DoXTimes(n) => spin(&mut b, item, line!("bill.foundry_settlements.times", "Times left"), n, BillClick::Count { id }),
        BillMode::DoUntilCount { target, pause_when_satisfied, unpause_at, .. } => {
            spin(&mut b, item, line!("bill.foundry_settlements.target", "Stock to reach"), target, BillClick::Count { id });
            b.choice(Txt::from(line!("bill.foundry_settlements.pause", "Pause when reached")), None, vec![Opt::switch(pause_when_satisfied, Click::Bill(BillClick::Pause { id }))]);
            if pause_when_satisfied {
                spin(&mut b, item, line!("bill.foundry_settlements.unpause", "Go on at"), unpause_at, BillClick::Unpause { id });
            }
        }
        BillMode::DoForever => {}
    }
    b.choice(Txt::from(line!("bill.foundry_settlements.suspend", "Suspended")), None, vec![Opt::switch(bill.suspended, Click::Bill(BillClick::Suspend { id }))]);
    let place = camp.bills.of(bench).position(|x| x.id == id).unwrap_or(0);
    let count = camp.bills.of(bench).count();
    let place_txt = Txt::Template { en: "%s %s".into(), args: vec![Txt::from(line!("bill.foundry_settlements.place", "Place in the list")), Txt::ratio(place + 1, count)] };
    b.choice(place_txt, None, vec![
        Opt::new(Txt::from(line!("bill.foundry_settlements.up", "Move up")), Click::Bill(BillClick::Move { id, up: true })).ok_or(place > 0, Txt::key("ui.foundry_settlements.bill_is_first")),
        Opt::new(Txt::from(line!("bill.foundry_settlements.down", "Move down")), Click::Bill(BillClick::Move { id, up: false })).ok_or(place + 1 < count, Txt::key("ui.foundry_settlements.bill_is_last")),
    ]);

    b.push(Row::Header(Txt::from(line!("bill.foundry_settlements.workers", "Workers"))));
    let who = match bill.assigned_worker {
        None => Txt::from(line!("bill.foundry_settlements.anyone", "Anyone")),
        Some(w) => camp.colonists.iter().find(|c| c.id == w).map_or_else(|| Txt::from(line!("bill.foundry_settlements.gone", "Someone who left")), |c| Txt::lit(c.name.clone())),
    };
    b.choice(Txt::from(line!("bill.foundry_settlements.worker", "Worker")), None, vec![Opt::new(who, Click::Bill(BillClick::Worker { id })).tip(step.clone())]);
    spin(&mut b, item, line!("bill.foundry_settlements.min_skill", "Lowest skill"), bill.min_skill.into(), BillClick::MinSkill { id });
    spin(&mut b, item, line!("bill.foundry_settlements.max_skill", "Highest skill"), bill.max_skill.into(), BillClick::MaxSkill { id });

    b.push(Row::Header(Txt::from(line!("bill.foundry_settlements.ingredients", "Ingredients"))));
    let filter = &bill.allowed_ingredients;
    let radius = filter.radius.map_or_else(|| line!("bill.foundry_settlements.radius_any", "Any distance"), |r| line!("bill.foundry_settlements.radius", "%s blocks", r));
    b.choice(Txt::from(line!("bill.foundry_settlements.fetch_from", "Fetch from")), None, vec![Opt::new(Txt::from(radius), Click::Bill(BillClick::Radius { id })).tip(step.clone())]);
    for rule in filter.allow.iter().map(|x| line!("bill.foundry_settlements.only", "Only: %s", x)).chain(filter.deny.iter().filter(|x| x.starts_with('#')).map(|x| line!("bill.foundry_settlements.never", "Never: %s", x))) {
        b.push(Row::text(Txt::from(rule), Tone::Muted));
    }
    for ingredient in camp.bill_ingredients(bill) {
        let denied = filter.deny.contains(&ingredient);
        let label = if denied { line!("bill.foundry_settlements.denied", "Not used") } else { line!("bill.foundry_settlements.allowed", "Used") };
        let switch = Opt::new(Txt::from(label), Click::Bill(BillClick::Ingredient { id, item: ingredient.clone() })).marked(!denied);
        b.entry(&ingredient, Txt::item(&ingredient), Txt::lit(""), Tone::Muted, None, vec![switch]);
    }

    b.push(Row::Header(Txt::from(line!("bill.foundry_settlements.product", "Product"))));
    let output = match bill.output_mode {
        OutputMode::TakeToBestStockpile => line!("bill.foundry_settlements.to_stockpile", "To the stockpile"),
        OutputMode::DropOnFloor => line!("bill.foundry_settlements.on_floor", "Leave on the floor"),
    };
    b.choice(Txt::from(line!("bill.foundry_settlements.output", "Take it")), None, vec![Opt::new(Txt::from(output), Click::Bill(BillClick::Output { id })).tip(step)]);
    b.button(None, Txt::from(line!("bill.foundry_settlements.delete", "Delete the bill")), None, Click::Bill(BillClick::Delete { id }), true, false);
    Some(sheet(b, made(bench, &bill.item).1, Screen::Bills(Some(bench))))
}

/// The entry other pages open the bills with.
pub(super) fn open_button(b: &mut Rows, bench: Option<Bench>) {
    let open = Opt::new(Txt::key("ui.foundry_settlements.sheet_open"), Click::Open(Screen::Bills(bench)));
    b.entry("minecraft:crafting_table", Txt::from(line!("bill.foundry_settlements.title", "Production bills")), Txt::key("ui.foundry_settlements.bills_lore"), Tone::Muted, None, vec![open]);
}

fn hut_bench(ctx: &TabCtx) -> Option<Bench> {
    ctx.hut().and_then(|w| Bench::of_work(w.work))
}

pub const ORDERS: SectionDef = SectionDef { tab: super::sheet::ORDERS.id, order: 895, header: None, visible: |_| true, build: |b, _| open_button(b, None) };

pub const HUT: SectionDef = SectionDef { tab: super::hut::HOME.id, order: 500, header: None, visible: |c| hut_bench(c).is_some(), build: |b, c| open_button(b, hut_bench(c)) };
