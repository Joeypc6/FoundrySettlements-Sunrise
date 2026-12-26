//! #854: the allowed areas windows, and the area pickers of the colonist and animal windows.

use super::paper::{Opt, Pill, Row, Rows, Tone};
use super::registry::SectionDef;
use super::sheet::{NO_TAB, Sheet};
use super::view::{Body, Txt};
use crate::core::areas::{AreaClick, MAX_AREAS, Target};
use crate::core::camp::Colonist;
use crate::core::screens::{Click, Screen};
use crate::line;

fn sheet<'a>(rows: Rows<'a>, title: Txt, back: Screen) -> Sheet<'a> {
    let sub = Txt::lit(rows.camp.name.clone());
    Sheet { rows, title, sub, tab: NO_TAB, row_h: 20, back, body: Body::Bench }
}

fn act(label: crate::core::Line, click: AreaClick) -> Opt {
    Opt::new(Txt::from(label), Click::Area(click))
}

fn area_name(b: &Rows, id: Option<u32>) -> Txt {
    id.and_then(|id| b.camp.areas.get(id)).map_or_else(|| Txt::from(line!("area.foundry_settlements.unrestricted", "Unrestricted")), |a| Txt::lit(a.name.clone()))
}

/// The area kept to, as a button that steps through them.
fn picker(b: &Rows, area: Option<u32>, click: AreaClick) -> Opt {
    let hint = Txt::from(line!("screen.foundry_settlements.click_hint", "Left click: next, right click: back"));
    Opt::new(area_name(b, area), Click::Area(click)).tip(hint).marked(area.is_some())
}

fn paint(target: Target) -> [Opt; 2] {
    let tip = || Txt::from(line!("area.foundry_settlements.paint_tip", "Click two corners in the world; right-click or Esc ends it"));
    [
        act(line!("area.foundry_settlements.paint", "Paint blocks"), AreaClick::Paint { target, erase: false }).tip(tip()),
        act(line!("area.foundry_settlements.erase", "Erase blocks"), AreaClick::Paint { target, erase: true }).tip(tip()),
    ]
}

/// No room for another area.
fn full(b: &Rows) -> Option<Txt> {
    (b.camp.areas.list.len() >= MAX_AREAS).then(|| Txt::from(line!("error.foundry_settlements.area_limit", "A settlement has at most %s areas.", MAX_AREAS)))
}

fn colonist_row(b: &mut Rows, c: &Colonist) {
    let step = picker(b, c.area, AreaClick::Colonist { id: c.id });
    b.choice(Txt::lit(c.name.clone()), None, vec![step]);
}

fn colonist_rows(b: &mut Rows) {
    b.push(Row::Header(Txt::from(line!("area.foundry_settlements.colonists", "Colonists"))));
    for c in b.camp.colonists.iter().filter(|c| c.prisoner.is_none()) {
        colonist_row(b, c);
    }
}

pub(super) fn page(mut b: Rows<'_>) -> Sheet<'_> {
    let camp = b.camp;
    let areas = &camp.areas;
    let ready = areas.panic || areas.safe.is_some_and(|id| areas.usable(id).is_some());
    let tip = Txt::from(line!("area.foundry_settlements.panic_tip", "Everyone but the guards goes to the safe area and stays there"));
    let no_safe = Txt::from(line!("area.foundry_settlements.panic_no_safe", "Paint an area and mark it as the safe area first"));
    let (sub, tone) = if ready { (tip.clone(), if areas.panic { Tone::Bad } else { Tone::Muted }) } else { (no_safe.clone(), Tone::Muted) };
    let panic = Opt::switch(areas.panic, Click::Area(AreaClick::Panic)).tip(tip).ok_or(ready, no_safe);
    b.entry("minecraft:bell", Txt::from(line!("area.foundry_settlements.panic", "Panic: all inside")), sub, tone, None, vec![panic]);

    b.push(Row::Header(Txt::from(line!("area.foundry_settlements.areas", "Areas"))));
    for area in &areas.list {
        let users = camp.colonists.iter().filter(|c| c.area == Some(area.id)).count() + camp.herd.iter().filter(|r| r.area == Some(area.id)).count();
        let safe = areas.safe == Some(area.id);
        let name = Txt::lit(area.name.clone());
        let title = if safe { Txt::Template { en: "%s (%s)".into(), args: vec![name, Txt::from(line!("area.foundry_settlements.safe_mark", "Safe area"))] } } else { name };
        let sub = Txt::from(line!("area.foundry_settlements.row", "%s blocks, kept to by %s", area.cells.0.volume(), users));
        let open = Opt::new(Txt::key("ui.foundry_settlements.sheet_open"), Click::Open(Screen::Area(area.id)));
        b.entry(if safe { "minecraft:shield" } else { "minecraft:map" }, title, sub, if safe { Tone::Good } else { Tone::Muted }, None, vec![open]);
    }
    if areas.list.is_empty() {
        b.empty("minecraft:map", "area.foundry_settlements.none", "area.foundry_settlements.none_hint");
    }
    let full = full(&b);
    b.choice(Txt::lit(""), None, vec![act(line!("area.foundry_settlements.add", "New area"), AreaClick::Add).unless(full)]);

    b.push(Row::Header(Txt::from(line!("area.foundry_settlements.home", "Home area"))));
    let note = Txt::from(line!("area.foundry_settlements.home_note", "Cleaning, repairs and firefighting stay inside it"));
    b.choice(Txt::from(line!("area.foundry_settlements.home_auto", "Grows with buildings and crops")), Some(note), vec![Opt::switch(areas.home.auto, Click::Area(AreaClick::HomeAuto))]);
    b.choice(Txt::lit(""), None, paint(Target::Home).into());

    colonist_rows(&mut b);
    sheet(b, Txt::from(line!("area.foundry_settlements.title", "Allowed areas")), Screen::Orders)
}

pub(super) fn area_page(mut b: Rows<'_>, id: u32) -> Option<Sheet<'_>> {
    let camp = b.camp;
    let area = camp.areas.get(id)?;
    let safe = camp.areas.safe == Some(id);
    let size = Txt::Template { en: "%s: %s".into(), args: vec![Txt::from(line!("area.foundry_settlements.size", "Blocks")), Txt::lit(area.cells.0.volume().to_string())] };
    b.pills(vec![Pill::new(size, Tone::Ink)]);
    b.choice(Txt::lit(""), None, paint(Target::Area(id)).into());
    let shield = Opt::switch(safe, Click::Area(AreaClick::Safe { id })).ok_or(safe || camp.areas.usable(id).is_some(), Txt::key("area.foundry_settlements.paint_first"));
    b.choice(Txt::from(line!("area.foundry_settlements.safe", "Safe area for a panic")), Some(Txt::from(line!("area.foundry_settlements.panic_tip", "Everyone but the guards goes to the safe area and stays there"))), vec![shield]);
    let full = full(&b);
    b.choice(Txt::lit(""), None, vec![
        act(line!("area.foundry_settlements.invert", "Invert"), AreaClick::Invert { id }).tip(Txt::from(line!("area.foundry_settlements.invert_tip", "All of the settlement's land except this area"))),
        act(line!("area.foundry_settlements.copy", "Copy"), AreaClick::Copy { id }).unless(full),
        act(line!("area.foundry_settlements.rename", "Rename"), AreaClick::Rename { id }),
        act(line!("area.foundry_settlements.delete", "Delete"), AreaClick::Delete { id }).tip(Txt::from(line!("area.foundry_settlements.delete_tip", "Whoever keeps to it is unrestricted again"))),
    ]);
    let animals: Vec<_> = camp.herd.iter().filter(|r| r.area == Some(id)).collect();
    if !animals.is_empty() {
        b.push(Row::Header(Txt::from(line!("area.foundry_settlements.animals", "Animals"))));
        for r in animals {
            animal_row(&mut b, r.uuid, crate::core::animals::ui_tab::named_kind(&r.name, &r.kind));
        }
    }
    colonist_rows(&mut b);
    let title = Txt::lit(area.name.clone());
    Some(sheet(b, title, Screen::Areas))
}

/// The area picker of one herd animal.
pub(crate) fn animal_row(b: &mut Rows, uuid: u128, lead: Txt) {
    let area = b.camp.herd.iter().find(|r| r.uuid == uuid).and_then(|r| r.area);
    let step = picker(b, area, AreaClick::Animal { uuid });
    b.choice(lead, None, vec![step]);
}

pub(crate) fn animal_label() -> Txt {
    Txt::from(line!("area.foundry_settlements.allowed", "Allowed area"))
}

pub const ORDERS: SectionDef = SectionDef {
    tab: super::sheet::ORDERS.id,
    order: 896,
    header: None,
    visible: |_| true,
    build: |b, _| {
        let open = Opt::new(Txt::key("ui.foundry_settlements.sheet_open"), Click::Open(Screen::Areas)).marked(b.camp.areas.panic);
        b.entry("minecraft:map", Txt::from(line!("area.foundry_settlements.title", "Allowed areas")), Txt::key("area.foundry_settlements.orders_sub"), Tone::Muted, None, vec![open]);
    },
};

pub const COLONIST: SectionDef = SectionDef {
    tab: super::body::GEAR.id,
    order: 490,
    header: Some("area.foundry_settlements.allowed"),
    visible: |c| c.colonist().is_some_and(|c| c.prisoner.is_none()),
    build: |b, ctx| {
        if let Some(c) = ctx.colonist() {
            let step = picker(b, c.area, AreaClick::Colonist { id: c.id });
            b.entry("minecraft:map", Txt::key("area.foundry_settlements.keeps_to"), Txt::key("area.foundry_settlements.keeps_to_sub"), Tone::Muted, None, vec![step]);
        }
    },
};
