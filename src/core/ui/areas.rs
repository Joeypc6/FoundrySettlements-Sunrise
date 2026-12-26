//! #854: the allowed areas windows, and the area pickers of the colonist and animal windows.

use super::paper::{Row, RowButton, Rows, Tone};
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

fn on_off(on: bool) -> Txt {
    Txt::from(if on { line!("area.foundry_settlements.on", "On") } else { line!("area.foundry_settlements.off", "Off") })
}

fn cycle_hint() -> Option<Txt> {
    Some(Txt::from(line!("screen.foundry_settlements.click_hint", "Left click: next, right click: back")))
}

fn area_name(b: &Rows, id: Option<u32>) -> Txt {
    id.and_then(|id| b.camp.areas.get(id)).map_or_else(|| Txt::from(line!("area.foundry_settlements.unrestricted", "Unrestricted")), |a| Txt::lit(a.name.clone()))
}

fn paint_buttons(b: &mut Rows, target: Target) {
    let tip = || Some(Txt::from(line!("area.foundry_settlements.paint_tip", "Click two corners in the world; right-click or Esc ends it")));
    b.button(None, Txt::from(line!("area.foundry_settlements.paint", "Paint blocks")), tip(), Click::Area(AreaClick::Paint { target, erase: false }), true, false);
    b.button(None, Txt::from(line!("area.foundry_settlements.erase", "Erase blocks")), tip(), Click::Area(AreaClick::Paint { target, erase: true }), true, false);
}

fn colonist_row(b: &mut Rows, c: &Colonist) {
    b.button(Some(Txt::lit(c.name.clone())), area_name(b, c.area), cycle_hint(), Click::Area(AreaClick::Colonist { id: c.id }), true, c.area.is_some());
}

pub(super) fn page(mut b: Rows<'_>) -> Sheet<'_> {
    let camp = b.camp;
    let areas = &camp.areas;
    let ready = areas.safe.is_some_and(|id| areas.usable(id).is_some());
    let tip = if ready || areas.panic {
        line!("area.foundry_settlements.panic_tip", "Everyone but the guards goes to the safe area and stays there")
    } else {
        line!("area.foundry_settlements.panic_no_safe", "Paint an area and mark it as the safe area first")
    };
    b.button(Some(Txt::from(line!("area.foundry_settlements.panic", "Panic: all inside"))), on_off(areas.panic), Some(Txt::from(tip)), Click::Area(AreaClick::Panic), ready || areas.panic, areas.panic);

    b.push(Row::Header(Txt::from(line!("area.foundry_settlements.areas", "Areas"))));
    for area in &areas.list {
        let users = camp.colonists.iter().filter(|c| c.area == Some(area.id)).count() + camp.herd.iter().filter(|r| r.area == Some(area.id)).count();
        let safe = areas.safe == Some(area.id);
        let row = Row::Goods {
            icon: if safe { "minecraft:shield" } else { "minecraft:map" }.to_owned(),
            title: Txt::lit(area.name.clone()),
            sub: Txt::from(line!("area.foundry_settlements.row", "%s blocks, kept to by %s", area.cells.0.volume(), users)),
            value: if safe { Txt::from(line!("area.foundry_settlements.safe_mark", "Safe area")) } else { Txt::lit("") },
            tone: Tone::Muted,
            buttons: vec![RowButton { label: Txt::key("ui.foundry_settlements.sheet_open"), tip: None, right: false, enabled: true, marked: false }],
            tip: None,
        };
        b.act(row, Click::Open(Screen::Area(area.id)));
    }
    if areas.list.is_empty() {
        b.push(Row::text(Txt::from(line!("area.foundry_settlements.none", "No areas yet")), Tone::Muted));
    }
    b.button(None, Txt::from(line!("area.foundry_settlements.add", "New area")), None, Click::Area(AreaClick::Add), areas.list.len() < MAX_AREAS, false);

    b.push(Row::Header(Txt::from(line!("area.foundry_settlements.home", "Home area"))));
    b.push(Row::text(Txt::from(line!("area.foundry_settlements.home_note", "Cleaning, repairs and firefighting stay inside it")), Tone::Muted));
    b.button(Some(Txt::from(line!("area.foundry_settlements.home_auto", "Grows with buildings and crops"))), on_off(areas.home.auto), None, Click::Area(AreaClick::HomeAuto), true, areas.home.auto);
    paint_buttons(&mut b, Target::Home);

    b.push(Row::Header(Txt::from(line!("area.foundry_settlements.colonists", "Colonists"))));
    for c in camp.colonists.iter().filter(|c| c.prisoner.is_none()) {
        colonist_row(&mut b, c);
    }
    sheet(b, Txt::from(line!("area.foundry_settlements.title", "Allowed areas")), Screen::Orders)
}

pub(super) fn area_page(mut b: Rows<'_>, id: u32) -> Option<Sheet<'_>> {
    let camp = b.camp;
    let area = camp.areas.get(id)?;
    let safe = camp.areas.safe == Some(id);
    b.push(Row::pair(Txt::from(line!("area.foundry_settlements.size", "Blocks")), Txt::lit(area.cells.0.volume().to_string())));
    paint_buttons(&mut b, Target::Area(id));
    b.button(Some(Txt::from(line!("area.foundry_settlements.safe", "Safe area for a panic"))), on_off(safe), None, Click::Area(AreaClick::Safe { id }), safe || camp.areas.usable(id).is_some(), safe);
    b.button(None, Txt::from(line!("area.foundry_settlements.invert", "Invert")), Some(Txt::from(line!("area.foundry_settlements.invert_tip", "All of the settlement's land except this area"))), Click::Area(AreaClick::Invert { id }), true, false);
    b.button(None, Txt::from(line!("area.foundry_settlements.copy", "Copy")), None, Click::Area(AreaClick::Copy { id }), camp.areas.list.len() < MAX_AREAS, false);
    b.button(None, Txt::from(line!("area.foundry_settlements.rename", "Rename")), None, Click::Area(AreaClick::Rename { id }), true, false);
    b.button(None, Txt::from(line!("area.foundry_settlements.delete", "Delete")), Some(Txt::from(line!("area.foundry_settlements.delete_tip", "Whoever keeps to it is unrestricted again"))), Click::Area(AreaClick::Delete { id }), true, false);
    b.push(Row::Header(Txt::from(line!("area.foundry_settlements.colonists", "Colonists"))));
    for c in camp.colonists.iter().filter(|c| c.prisoner.is_none()) {
        colonist_row(&mut b, c);
    }
    let animals: Vec<_> = camp.herd.iter().filter(|r| r.area == Some(id)).collect();
    if !animals.is_empty() {
        b.push(Row::Header(Txt::from(line!("area.foundry_settlements.animals", "Animals"))));
        for r in animals {
            animal_row(&mut b, r.uuid, crate::core::animals::ui_tab::named_kind(&r.name, &r.kind));
        }
    }
    let title = Txt::lit(area.name.clone());
    Some(sheet(b, title, Screen::Areas))
}

/// The area picker of one herd animal.
pub(crate) fn animal_row(b: &mut Rows, uuid: u128, lead: Txt) {
    let area = b.camp.herd.iter().find(|r| r.uuid == uuid).and_then(|r| r.area);
    b.button(Some(lead), area_name(b, area), cycle_hint(), Click::Area(AreaClick::Animal { uuid }), true, area.is_some());
}

pub(crate) fn animal_label() -> Txt {
    Txt::from(line!("area.foundry_settlements.allowed", "Allowed area"))
}

pub const ORDERS: SectionDef = SectionDef {
    tab: super::sheet::ORDERS.id,
    order: 896,
    header: None,
    visible: |_| true,
    build: |b, _| b.button(None, Txt::from(line!("area.foundry_settlements.title", "Allowed areas")), None, Click::Open(Screen::Areas), true, b.camp.areas.panic),
};

pub const COLONIST: SectionDef = SectionDef {
    tab: super::body::GEAR.id,
    order: 490,
    header: Some("area.foundry_settlements.allowed"),
    visible: |c| c.colonist().is_some_and(|c| c.prisoner.is_none()),
    build: |b, ctx| {
        if let Some(c) = ctx.colonist() {
            colonist_row(b, c);
        }
    },
};
