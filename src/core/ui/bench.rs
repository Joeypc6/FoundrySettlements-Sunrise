//! The fabrication bench's window (BN1): what is on order and why it waits, then every prosthetic,
//! bionic and medicine with its materials. The rules are `core::fabrication`; a row stands for the click the server
//! applies (a left click orders one more, a right click takes one off).

use super::paper::{Opt, Row, RowButton, Rows, Tone};
use super::sheet::{NO_TAB, Sheet};
use super::view::{Body, Txt};
use crate::core::bionics;
use crate::core::body::Medicine;
use crate::core::fabrication::{self, Product};
use crate::core::line::Arg;
use crate::core::revival::SERUM_ITEM;
use crate::core::screens::{Click, Live, Screen};
use crate::core::short;
use crate::line;

/// The item's own name.
pub(crate) fn item_txt(item: &str) -> Txt {
    Txt::key(&format!("item.foundry_settlements.{}", short(item)))
}

pub(super) fn title(def: &Product) -> Txt {
    if def.dismantles() { Txt::from(line!("fabrication.foundry_settlements.dismantle", "Dismantle %s", Arg::item(def.id))) } else { item_txt(def.item()) }
}

/// "4x Iron, 2x Leather".
fn materials(def: &Product) -> Txt {
    let args = def.ingredients.iter().map(|(item, n)| Txt::Key { key: format!("ui.foundry_settlements.bench_mat_{}", short(item)), args: vec![Txt::lit(n.to_string())] }).collect::<Vec<_>>();
    Txt::Template { en: vec!["%s"; args.len()].join(", "), args }
}

fn click_of(def: &Product) -> Click {
    let index = fabrication::products().position(|d| d.id == def.id).unwrap_or(0);
    Click::Fabricate { def: index as u8 }
}

/// A part's efficiency, or a medicine's potency; nothing for other products.
fn percent(def: &Product) -> Txt {
    let share = bionics::efficiency_of(def.id).or_else(|| match Medicine::of_item(def.item()) {
        Medicine::None => None,
        medicine => Some(medicine.potency()),
    });
    Txt::lit(share.map_or_else(String::new, |share| format!("{:.0}%", share * 100.0)))
}

pub(super) fn page<'a>(mut b: Rows<'a>, live: &Live) -> Sheet<'a> {
    let camp = b.camp;
    b.push(Row::Header(Txt::key("ui.foundry_settlements.bench_ordered")));
    for bill in &camp.fabrication.bills {
        let Some(def) = fabrication::product(&bill.item) else { continue };
        let click = click_of(&def);
        let may = b.allowed(&click);
        let gap = camp.fabrication_gap(def, &live.stock);
        let tone = if gap.is_some() { Tone::Bad } else { Tone::Good };
        let sub = gap.map_or_else(|| Txt::key("ui.foundry_settlements.bench_ready"), Txt::from);
        let more = may && camp.may_fabricate(def).is_ok() && bill.left < crate::core::fabrication::MAX_COUNT;
        let buttons = vec![
            RowButton { label: Txt::lit("+"), tip: None, right: false, enabled: more, marked: false },
            RowButton { label: Txt::lit("-"), tip: None, right: true, enabled: may, marked: false },
        ];
        let row = Row::Goods { icon: def.shown().to_owned(), title: title(&def), sub, value: Txt::lit(format!("x{}", bill.left)), tone, buttons, tip: None };
        b.act(row, click);
    }
    if camp.fabrication.is_empty() {
        b.empty("minecraft:smithing_table", "ui.foundry_settlements.bench_nothing", "ui.foundry_settlements.bench_nothing_hint");
    }
    b.push(Row::Header(Txt::key("ui.foundry_settlements.bench_recipes")));
    for def in fabrication::products().filter(|d| d.craftable && (d.id != SERUM_ITEM || camp.rt.rules.revival_serum_craftable)) {
        let click = click_of(&def);
        let locked = camp.may_fabricate(def).err();
        let skill = Txt::Key { key: "ui.foundry_settlements.bench_skill".into(), args: vec![Txt::lit(def.skill.to_string())] };
        let secs = Txt::from(line!("fabrication.foundry_settlements.work", "Smith skill %s, %s s of work", def.skill, def.work_secs));
        let (sub, tone, tip) = match &locked {
            Some(why) => (Txt::from(why.line()), Tone::Off, materials(&def)),
            None => (Txt::Template { en: "%s | %s".into(), args: vec![materials(&def), skill] }, Tone::Muted, Txt::Template { en: "%s. %s".into(), args: vec![materials(&def), secs] }),
        };
        let queued = camp.fabrication.queued(def.id);
        let order = Opt::new(Txt::key("ui.foundry_settlements.bench_order"), click).tip(tip).marked(queued > 0);
        let order = match locked {
            Some(why) => order.ok_or(false, Txt::from(why.line())),
            None => order,
        };
        // How good the product is belongs to its name.
        let share = percent(&def);
        let name = if share == Txt::lit("") { title(&def) } else { Txt::Template { en: "%s (%s)".into(), args: vec![title(&def), share] } };
        b.entry(def.shown(), name, sub, tone, None, vec![order]);
    }
    super::bills::open_button(&mut b, Some(crate::core::bills::Bench::Fabrication));
    Sheet {
        rows: b,
        title: Txt::from(line!("fabrication.foundry_settlements.title", "%s - fabrication bench", &camp.name)),
        sub: Txt::from(line!("fabrication.foundry_settlements.on_order", "Pieces on order: %s", camp.fabrication.total())),
        tab: NO_TAB,
        row_h: 20,
        back: Screen::Camp,
        body: Body::Bench,
    }
}
