//! The hut window (MineColonies' `windowhuthome.xml`, `layouthutpageactions.xml`, `windowhireworker.xml`
//! and the building window's module tabs): what the server shows for one workplace on each tab, and
//! the click every row of it stands for. Drawing is `compose::paper`.
//!
//! Tabs: the hut (its workers and a summary), the workers (fire, hire), build and repair
//! (Upgrade, Repair, Remove with their materials and state), the settings (`builder_mode`,
//! `recipes` and the rest of the hut's `modules::defs`), the hut's work orders and requests.

use super::build::Targets;
use super::paper::{PaperView, Row, Rows, Tone};
use super::registry::{self, Subject, TabCtx, TabDef, Window};
use super::view::{Body, Txt, View};
use crate::core::camp::{Camp, Workplace};
use crate::core::garments::{self, Material};
use crate::core::modules as m;
use crate::core::net_hub;
use crate::core::permissions::Action;
use crate::core::screens::{self, Click, Live, Screen};
use crate::core::{Counts, Line, Work, blueprint, building};
use crate::line;

pub const HOME: TabDef = TabDef::rows(Window::Hut, "foundry:hut/home", "info", "ui.foundry_settlements.hut_tab_home", 100, 17, |b, x| {
    if let Some(w) = x.hut() {
        home(b, w)
    }
})
.on_click(super::mine::press);
pub const WORKERS: TabDef = TabDef::rows(Window::Hut, "foundry:hut/workers", "workers", "ui.foundry_settlements.hut_tab_workers", 200, 19, |b, x| {
    if let Some(w) = x.hut() {
        workers(b, w)
    }
});
pub const BUILD: TabDef = TabDef::rows(Window::Hut, "foundry:hut/build", "stats", "ui.foundry_settlements.hut_tab_build", 300, 17, |b, x| {
    if let Some(w) = x.hut() {
        build(b, w, x.live)
    }
});
pub const SETTINGS: TabDef = TabDef::rows(Window::Hut, "foundry:hut/settings", "settings", "ui.foundry_settlements.hut_tab_settings", 400, 19, |b, x| {
    if let Some(w) = x.hut() {
        settings(b, w)
    }
});
pub const REQUESTS: TabDef = TabDef::rows(Window::Hut, "foundry:hut/requests", "requests", "ui.foundry_settlements.hut_tab_requests", 500, 24, |b, x| {
    if let Some(w) = x.hut() {
        requests(b, w, x.live)
    }
});

/// The screen of the hut window at `tab`.
pub fn open(wp: u32, tab: &TabDef) -> Screen {
    Screen::HutTab(wp, registry::slot(tab))
}

/// The window for `screen` if it is a hut window (`None` for another screen or a hut that is gone).
pub fn view(camp: &Camp, screen: Screen, viewer: u128, live: &Live, scroll: u16) -> Option<(View, Targets)> {
    let (wp, slot) = match screen {
        Screen::Hut(wp) => (wp, 0),
        Screen::HutTab(wp, slot) => (wp, slot),
        Screen::Tab { window: Window::Hut, target: wp, tab_id } => (wp, registry::slot_of_id(Window::Hut, tab_id)?),
        _ => return None,
    };
    let w = camp.workplaces.iter().find(|w| w.id == wp)?;
    let (tab, row_h, mut b) = registry::page(Window::Hut, slot, &TabCtx { camp, viewer, live, subject: Subject::Hut(w) })?;
    let title = Txt::from(line!("screen.foundry_settlements.hut_title", "%s - level %s", building::title(w.building_id()), w.tier));
    let open = open_orders(camp, w).count();
    let sub: Txt = if !m::enabled(camp, wp) {
        Txt::key("ui.foundry_settlements.hut_off")
    } else if let Some(_up) = w.upgrading {
        Txt::from(line!("screen.foundry_settlements.hut_upgrading", "Upgrading to level %s", w.tier + 1))
    } else if open > 0 {
        Txt::from(line!("ui.foundry_settlements.hut_state_orders", "%s open orders", open))
    } else {
        Txt::key("screen.foundry_settlements.hut_built")
    };
    let rows = std::mem::take(&mut b.rows);
    let clicks = std::mem::take(&mut b.clicks);
    let paper = PaperView { offer_base: 0, tab, title: title.clone(), sub, row_h, rows, back: true };
    let view = View { title, scroll, manage: camp.can(viewer, Action::ManageHuts), edit_perms: camp.can(viewer, Action::EditPermissions), hidden_tabs: 0, extra_tabs: Vec::new(), body: Body::Hut(paper) };
    Some((view, super::paper::targets(screen, clicks)))
}

fn open_orders<'a>(camp: &'a Camp, w: &'a Workplace) -> impl Iterator<Item = &'a crate::core::camp::BuildOrder> {
    camp.orders.iter().filter(move |o| !o.done && !o.ghosts && o.origin == w.origin)
}

fn lit(s: impl Into<String>) -> Txt {
    Txt::lit(s)
}

fn staff<'a>(camp: &'a Camp, w: &Workplace) -> Vec<&'a crate::core::camp::Colonist> {
    camp.colonists.iter().filter(|c| c.workplace == Some(w.id)).collect()
}

fn home(b: &mut Rows, w: &Workplace) {
    let camp = b.camp;
    let room = m::max_workers(w.building_id(), w.tier);
    let staff = staff(camp, w);
    if room > 0 {
        b.push(Row::pair(Txt::key("ui.foundry_settlements.hut_workers"), Txt::ratio(staff.len(), room)));
        for c in &staff {
            b.push(Row::text(Txt::Key { key: "ui.foundry_settlements.hut_worker_row".into(), args: vec![lit(c.name.clone()), lit(c.level().to_string())] }, Tone::Ink));
        }
        if staff.is_empty() {
            b.push(Row::text(Txt::key("ui.foundry_settlements.hut_nobody"), Tone::Muted));
        }
    }
    let requests = camp.modules.board.list(m::Scope::From(m::RequestSource::Hut(w.id))).len();
    b.push(Row::pair(Txt::key("ui.foundry_settlements.hut_open_orders"), lit(open_orders(camp, w).count().to_string())));
    b.push(Row::pair(Txt::key("ui.foundry_settlements.hut_open_requests"), lit(requests.to_string())));
    if let Some(why) = camp.rt.net_why.get(&w.origin) {
        b.push(Row::text(Txt::from(why.clone()), Tone::Off));
    }
    if w.work == Work::Build && crate::core::research_effects::builder_mode(camp) {
        let manual = screens::builder_mode(camp, w.id) == "manual";
        b.push(Row::pair(Txt::key("screen.foundry_settlements.builder_mode"), Txt::key(if manual { "screen.foundry_settlements.builder_mode_manual" } else { "screen.foundry_settlements.builder_mode_auto" })));
    }
    if w.work == Work::Ranch {
        b.button(None, Txt::key("screen.foundry_settlements.animals_title"), None, Click::Open(Screen::HutAnimals(w.id)), true, false);
    }
    let mut to = |tab: &TabDef| b.button(None, Txt::key(tab.title), None, Click::Open(open(w.id, tab)), true, false);
    if room > 0 {
        to(&WORKERS);
    }
    for tab in [&BUILD, &SETTINGS, &REQUESTS] {
        to(tab);
    }
    super::mine::rows(b, w);
    super::quarry::rows(b, w);
}

fn workers(b: &mut Rows, w: &Workplace) {
    let camp = b.camp;
    let room = m::max_workers(w.building_id(), w.tier);
    let staff = staff(camp, w);
    if room == 0 {
        b.push(Row::text(Txt::key("ui.foundry_settlements.hut_no_workers"), Tone::Muted));
        return;
    }
    b.push(Row::Header(Txt::Key { key: "ui.foundry_settlements.hut_assigned".into(), args: vec![lit(staff.len().to_string()), lit(room.to_string())] }));
    for c in &staff {
        let click = Click::Fire { id: c.id };
        let label = Txt::Key { key: "ui.foundry_settlements.hut_worker_row".into(), args: vec![lit(c.name.clone()), lit(c.level().to_string())] };
        b.button(Some(label), Txt::key("ui.foundry_settlements.hut_fire"), Some(Txt::key("ui.foundry_settlements.hut_fire_tip")), click, true, false);
    }
    if staff.len() >= room {
        b.push(Row::text(Txt::key("ui.foundry_settlements.hut_full"), Tone::Muted));
        return;
    }
    b.push(Row::Header(Txt::key("ui.foundry_settlements.hut_free")));
    let mut free: Vec<_> = camp.colonists.iter().filter(|c| c.hired.is_none() && c.prisoner.is_none()).collect();
    free.sort_by(|a, c| c.skill(w.work).cmp(&a.skill(w.work)).then(a.name.cmp(&c.name)));
    if free.is_empty() {
        b.push(Row::text(Txt::key("ui.foundry_settlements.hut_no_free"), Tone::Muted));
    }
    for c in free.iter().take(60) {
        let lead = Txt::Key { key: "ui.foundry_settlements.hut_candidate".into(), args: vec![lit(c.name.clone()), lit(c.skill(w.work).to_string())] };
        b.button(Some(lead), Txt::key("ui.foundry_settlements.hut_hire"), Some(Txt::key("ui.foundry_settlements.hut_hire_tip")), Click::Hire { wp: w.id, id: c.id }, true, false);
    }
}

/// The most material kinds a button lists under itself.
const TOP_KINDS: usize = 4;

fn bill_rows(b: &mut Rows, bill: &Counts, half: bool) {
    let mut items: Vec<(&String, u32)> = bill.iter().map(|(k, n)| (k, if half { n / 2 } else { *n })).filter(|(_, n)| *n > 0).collect();
    items.sort_by(|a, c| c.1.cmp(&a.1).then(a.0.cmp(c.0)));
    for (item, n) in items.iter().take(TOP_KINDS) {
        b.push(Row::Pair { left: lit(m::item_name(item)), right: lit(format!("x{n}")), tone: Tone::Muted });
    }
    if items.len() > TOP_KINDS {
        b.push(Row::text(Txt::Key { key: "ui.foundry_settlements.hut_more_kinds".into(), args: vec![lit((items.len() - TOP_KINDS).to_string())] }, Tone::Muted));
    }
}

fn build(b: &mut Rows, w: &Workplace, live: &Live) {
    let camp = b.camp;
    let mut bill = live.hut_bills.iter().find(|x| x.wp == w.id).cloned().unwrap_or_else(|| screens::HutBill {
        wp: w.id,
        next: if w.tier < blueprint::MAX_TIER { blueprint::hut(w.work, w.tier + 1).bill() } else { Counts::new() },
        standing: blueprint::hut(w.work, w.tier).bill(),
    });
    // The order adds the hut's terminal to these.
    if camp.hubbed() && w.building_id() != net_hub::HUB {
        for side in [&mut bill.next, &mut bill.standing].into_iter().filter(|s| !s.is_empty()) {
            side.insert(net_hub::TERMINAL_BLOCK.into(), 1);
        }
    }
    let busy = w.upgrading.is_some() || open_orders(camp, w).next().is_some();
    let busy_tip = || Some(Txt::from(line!("screen.foundry_settlements.hut_busy", "It already has an open order")));
    // Upgrade.
    let gate = screens::hut_upgrade_gate(camp, w.id);
    let label = if w.tier < blueprint::MAX_TIER && !crate::core::quarry::is_quarry(w.building_id()) { Txt::Key { key: "ui.foundry_settlements.hut_upgrade_to".into(), args: vec![lit((w.tier + 1).to_string())] } } else { Txt::key("ui.foundry_settlements.hut_top_level") };
    b.button(None, label, gate.as_ref().err().map(|e| Txt::from(e.clone())), Click::HutUpgrade { wp: w.id }, gate.is_ok(), false);
    if gate.is_ok() {
        b.push(Row::text(Txt::key("ui.foundry_settlements.hut_needs_header"), Tone::Muted));
        bill_rows(b, &bill.next, false);
    } else if let Err(why) = &gate {
        b.push(Row::text(Txt::from(why.clone()), Tone::Off));
    }
    // REPAIR-RP2 / REPAIR-RP5
    let damaged = camp.damage.ghosts().iter().filter(|g| g.building == w.origin).count();
    if damaged > 0 {
        let held = camp.repair_held(w.origin);
        let ordered = busy || camp.ghost_order(w.origin).is_some();
        b.push(Row::text(Txt::Key { key: "ui.foundry_settlements.damage_blocks".into(), args: vec![lit(damaged.to_string())] }, Tone::Bad));
        if held {
            b.push(Row::text(Txt::key("message.foundry_settlements.repair_held"), Tone::Off));
        }
        let repair = Click::DamageRepair { building: w.origin };
        let repair_tip = Txt::key(if !b.allowed(&repair) {
            "ui.foundry_settlements.no_rights"
        } else if held {
            "message.foundry_settlements.repair_held"
        } else if ordered {
            "ui.foundry_settlements.damage_ordered_tip"
        } else {
            "ui.foundry_settlements.damage_repair_tip"
        });
        b.button(None, Txt::key("ui.foundry_settlements.damage_repair_btn"), Some(repair_tip), repair, !held && !ordered, false);
        let armed = camp.clear_armed(w.origin);
        let label = Txt::key(if armed { "ui.foundry_settlements.damage_clear_again" } else { "ui.foundry_settlements.damage_clear" });
        b.button(None, label, Some(Txt::key("ui.foundry_settlements.damage_clear_tip")), Click::DamageClear { building: w.origin }, true, armed);
    }
    // Repair.
    b.button(None, Txt::key("screen.foundry_settlements.hut_repair"), if busy { busy_tip() } else { None }, Click::HutRepair { wp: w.id }, !busy, false);
    b.push(Row::text(if busy { Txt::from(line!("screen.foundry_settlements.hut_busy", "It already has an open order")) } else { Txt::from(line!("ui.foundry_settlements.hut_repair_short", "Puts back the blocks that differ")) }, if busy { Tone::Off } else { Tone::Muted }));
    if !busy {
        bill_rows(b, &bill.standing, false);
    }
    // Remove: the first click asks, a second within five seconds confirms.
    let armed = screens::remove_armed(camp, w.id);
    let label = if armed { Txt::key("screen.foundry_settlements.hut_remove_again") } else { Txt::key("screen.foundry_settlements.hut_remove") };
    b.button(None, label, if busy { busy_tip() } else { None }, Click::HutRemove { wp: w.id }, !busy, armed);
    if !busy {
        b.push(Row::text(Txt::key("ui.foundry_settlements.hut_returns_header"), Tone::Muted));
        bill_rows(b, &bill.standing, true);
    }
}

fn settings(b: &mut Rows, w: &Workplace) {
    let camp = b.camp;
    let hint = Some(Txt::from(line!("screen.foundry_settlements.click_hint", "Left click: next, right click: back")));
    for d in m::defs(w.building_id()) {
        let value = m::get(camp, w.id, d.key);
        b.button(Some(Txt::from(Line::new(d.title_key, d.title))), Txt::from(m::value_line(value)), hint.clone(), Click::Setting { wp: w.id, key: d.key }, true, false);
    }
    if w.work == Work::Build && crate::core::research_effects::builder_mode(camp) {
        let manual = screens::builder_mode(camp, w.id) == "manual";
        let value = Txt::key(if manual { "screen.foundry_settlements.builder_mode_manual" } else { "screen.foundry_settlements.builder_mode_auto" });
        let tip = Some(Txt::from(line!("ui.foundry_settlements.builder_mode_tip", "Automatic: solid blocks first. Manual: the order the building was saved")));
        b.button(Some(Txt::key("screen.foundry_settlements.builder_mode")), value, tip, Click::BuilderMode { wp: w.id }, true, false);
    }
    if w.work == Work::Fish {
        let pond = match camp.rt.pond_dist {
            None => line!("screen.foundry_settlements.fish_no_pond", "No water found within %s blocks", crate::core::fishing::SEARCH_RANGE),
            Some(d) if crate::core::fishing::is_far(d) => line!("screen.foundry_settlements.fish_far", "Pond is far (%s blocks)", d),
            Some(d) => line!("screen.foundry_settlements.fish_pond", "Pond: %s blocks", d),
        };
        let rod = if camp.rt.fish_rod { line!("screen.foundry_settlements.fish_rod_yes", "Rod: yes") } else { line!("screen.foundry_settlements.fish_rod_no", "Rod: no") };
        b.push(Row::text(Txt::from(rod), Tone::Ink));
        b.push(Row::text(Txt::from(pond), Tone::Muted));
        b.push(Row::text(Txt::from(line!("screen.foundry_settlements.fish_carrying", "Carrying: %s/%s", camp.rt.fish_carry, crate::core::fishing::MAX_FISHES_IN_INV)), Tone::Muted));
        let nearby = crate::core::mobs::water::summary(camp.rt.fish_water, camp.rt.rules.fisher_water_life);
        b.push(Row::text(Txt::from(line!("screen.foundry_settlements.fish_nearby", "Fish nearby: %s", nearby)), Tone::Muted));
    }
    if b.rows.is_empty() {
        b.push(Row::text(Txt::key("ui.foundry_settlements.hut_no_settings"), Tone::Muted));
    }
}

fn requests(b: &mut Rows, w: &Workplace, live: &Live) {
    let camp = b.camp;
    if w.work == Work::Tailor {
        sewing(b);
    }
    b.push(Row::Header(Txt::key("ui.foundry_settlements.hut_orders_header")));
    let mut any = false;
    for o in open_orders(camp, w) {
        any = true;
        let (placed, total) = live.orders.iter().find(|x| x.0 == o.id).map_or((0, o.blueprint.parts.len() as u32), |x| (x.1, x.2));
        let who = match o.claimed_by.and_then(|id| camp.index(id)) {
            Some(i) => Txt::from(line!("screen.foundry_settlements.wo_builder", "Builder: %s", &camp.colonists[i].name)),
            None => Txt::from(line!("screen.foundry_settlements.wo_waiting", "Waiting for a builder")),
        };
        let stage = Txt::from(line!("screen.foundry_settlements.wo_stage", "Stage: %s %s/%s", o.stage.title(), placed, total));
        b.push(Row::Item { title: Txt::from(line!("screen.foundry_settlements.wo_name", "#%s %s", o.id, o.kind.title())), sub: Txt::Template { en: "%s - %s".into(), args: vec![stage, who] }, tone: Tone::Ink, act: false });
    }
    if !any {
        b.push(Row::text(Txt::key("ui.foundry_settlements.hut_no_orders"), Tone::Muted));
    }
    b.push(Row::Header(Txt::key("ui.foundry_settlements.hut_requests_header")));
    let asks = camp.modules.board.list(m::Scope::From(m::RequestSource::Hut(w.id)));
    for r in asks.iter().take(40) {
        use crate::core::modules::RequestStatus;
        let status = match r.status {
            RequestStatus::Open => line!("screen.foundry_settlements.req_open", "Waiting for a hauler"),
            RequestStatus::Claimed(id) => match camp.colonists.iter().find(|c| c.id == id) {
                Some(c) => line!("screen.foundry_settlements.req_claimed", "%s is bringing it", &c.name),
                None => line!("screen.foundry_settlements.req_open", "Waiting for a hauler"),
            },
            RequestStatus::Fulfilled => line!("screen.foundry_settlements.req_done", "Delivered"),
            RequestStatus::Cancelled => line!("screen.foundry_settlements.req_cancelled", "Withdrawn"),
        };
        let title = Txt::from(line!("screen.foundry_settlements.req_name", "%s x%s", m::item_name(&r.item), r.qty));
        let click = Click::Request(r.id);
        let act = b.allowed(&click);
        b.act(Row::Item { title, sub: Txt::Template { en: "%s - %s".into(), args: vec![Txt::from(r.reason.line()), Txt::from(status)] }, tone: Tone::Ink, act }, click);
    }
    if asks.is_empty() {
        b.push(Row::text(Txt::key("screen.foundry_settlements.no_requests"), Tone::Muted));
    }
}

/// The tailor hut's sewing orders: every garment with the pieces on order; left click one more, right
/// click one fewer.
fn sewing(b: &mut Rows) {
    let camp = b.camp;
    b.push(Row::Header(Txt::key("ui.foundry_settlements.sew_header")));
    for recipe in garments::tailor_recipes() {
        let Some((kind, material)) = garments::parse_item_id(&recipe.output) else { continue };
        let name = Txt::key(&format!("item.foundry_settlements.{}_{}", material.id(), kind.id()));
        let n = camp.sewing.ordered(&recipe.output);
        let lead = if n == 0 { name } else { Txt::Key { key: "ui.foundry_settlements.sew_row".into(), args: vec![name, lit(n.to_string())] } };
        let input = match material {
            Material::Cloth => "ui.foundry_settlements.sew_input_string",
            Material::Wool => "ui.foundry_settlements.sew_input_wool",
            Material::Leather => "ui.foundry_settlements.sew_input_leather",
        };
        let need = recipe.inputs.first().map_or(0, |i| i.1);
        let tip = Txt::Key { key: "ui.foundry_settlements.sew_tip".into(), args: vec![Txt::key(input), lit(need.to_string())] };
        b.button(Some(lead), Txt::key("ui.foundry_settlements.sew_order"), Some(tip), Click::Sew { kind, material }, true, n > 0);
    }
}
