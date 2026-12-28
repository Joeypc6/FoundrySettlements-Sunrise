//! The hut window (MineColonies' `windowhuthome.xml`, `layouthutpageactions.xml`, `windowhireworker.xml`
//! and the building window's module tabs): what the server shows for one workplace on each tab, and
//! the click every row of it stands for. Drawing is `compose::paper`.
//!
//! Tabs: the hut (its workers and a summary), the workers (fire, hire), build and repair
//! (Upgrade, Repair, Remove with their materials and state), the settings (`builder_mode`,
//! `recipes` and the rest of the hut's `modules::defs`), the hut's work orders and requests.

use super::build::Targets;
use super::paper::{Opt, PaperView, Pill, Row, Rows, Tile, Tone};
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

fn key(k: &str) -> Txt {
    Txt::key(&format!("ui.foundry_settlements.{k}"))
}

fn level(n: u32) -> Txt {
    Txt::Key { key: "ui.foundry_settlements.level".into(), args: vec![lit(n.to_string())] }
}

/// One of the hut's workers: what they are doing now, and a way to their own window.
fn worker(b: &mut Rows, c: &crate::core::camp::Colonist, more: Vec<Opt>) {
    let about = Txt::Template { en: "%s - %s".into(), args: vec![level(c.level()), super::activity::activity_phrase(b.camp, c)] };
    let mut options = vec![Opt::new(key("sheet_open"), Click::Open(Screen::Colonist(c.id))).tip(key("hut_worker_tip"))];
    options.extend(more);
    b.entry(super::state::face(c.mood), lit(c.name.clone()), about, Tone::Muted, None, options);
}

fn home(b: &mut Rows, w: &Workplace) {
    let camp = b.camp;
    let room = m::max_workers(w.building_id(), w.tier);
    let staff = staff(camp, w);
    let to = |tab: &TabDef| Click::Open(open(w.id, tab));
    if !m::enabled(camp, w.id) {
        b.pills(vec![Pill::new(key("hut_off"), Tone::Off).tip(key("hut_off_tip"))]);
    }
    let mut cards = Vec::new();
    if room > 0 {
        let few = if staff.is_empty() { Tone::Bad } else { Tone::Ink };
        cards.push((Tile::new(WORKERS.icon, key("hut_workers"), Txt::ratio(staff.len(), room)).tone(few).tip(key("hut_workers_tip")), to(&WORKERS)));
    }
    cards.push((Tile::new(BUILD.icon, key("hut_building"), level(w.tier.into())).tip(key("hut_building_tip")), to(&BUILD)));
    let mode = if w.work == Work::Build && crate::core::research_effects::builder_mode(camp) {
        let manual = screens::builder_mode(camp, w.id) == "manual";
        Tile::new(SETTINGS.icon, Txt::key("screen.foundry_settlements.builder_mode"), Txt::key(if manual { "screen.foundry_settlements.builder_mode_manual" } else { "screen.foundry_settlements.builder_mode_auto" }))
    } else {
        Tile::new(SETTINGS.icon, Txt::key(SETTINGS.title), key(if m::enabled(camp, w.id) { "hut_on" } else { "hut_off" }))
    };
    cards.push((mode.tip(key("hut_settings_tip")), to(&SETTINGS)));
    b.tiles(3, cards);
    let requests = camp.modules.board.list(m::Scope::From(m::RequestSource::Hut(w.id))).len();
    let count = |icon: &str, k: &str, n: usize| Tile::new(icon, key(k), lit(n.to_string())).tone(if n == 0 { Tone::Muted } else { Tone::Ink });
    let mut cards = vec![
        (count("minecraft:brick", "hut_open_orders", open_orders(camp, w).count()), to(&REQUESTS)),
        (count(REQUESTS.icon, "hut_open_requests", requests), to(&REQUESTS)),
    ];
    if w.work == Work::Ranch {
        cards.push((Tile::new("animals", Txt::key("screen.foundry_settlements.animals_title"), key("sheet_open")), Click::Open(Screen::HutAnimals(w.id))));
    }
    b.tiles(3, cards);
    if let Some(why) = camp.rt.net_why.get(&w.origin) {
        b.entry("minecraft:redstone_torch", Txt::from(why.clone()), lit(""), Tone::Off, None, Vec::new());
    }
    if room > 0 {
        b.push(Row::Header(key("hut_workers")));
        for c in &staff {
            worker(b, c, Vec::new());
        }
        if staff.is_empty() {
            b.empty(WORKERS.icon, "ui.foundry_settlements.hut_nobody", "ui.foundry_settlements.hut_nobody_hint");
        }
    }
    super::mine::rows(b, w);
    super::quarry::rows(b, w);
}

fn workers(b: &mut Rows, w: &Workplace) {
    let camp = b.camp;
    let room = m::max_workers(w.building_id(), w.tier);
    let staff = staff(camp, w);
    if room == 0 {
        b.empty(HOME.icon, "ui.foundry_settlements.hut_no_workers", "ui.foundry_settlements.hut_no_workers_hint");
        return;
    }
    b.push(Row::Header(Txt::Key { key: "ui.foundry_settlements.hut_assigned".into(), args: vec![lit(staff.len().to_string()), lit(room.to_string())] }));
    for c in &staff {
        worker(b, c, vec![Opt::new(key("hut_fire"), Click::Fire { id: c.id }).tip(key("hut_fire_tip"))]);
    }
    if staff.is_empty() {
        b.push(Row::text(key("hut_nobody"), Tone::Muted));
    }
    if staff.len() >= room {
        b.push(Row::text(key("hut_full"), Tone::Muted));
        return;
    }
    b.push(Row::Header(key("hut_free")));
    let mut free: Vec<_> = camp.colonists.iter().filter(|c| c.hired.is_none() && c.prisoner.is_none()).collect();
    free.sort_by(|a, c| c.skill(w.work).cmp(&a.skill(w.work)).then(a.name.cmp(&c.name)));
    if free.is_empty() {
        b.empty(WORKERS.icon, "ui.foundry_settlements.hut_no_free", "ui.foundry_settlements.hut_no_free_hint");
    }
    // The best at this work first.
    for c in free.iter().take(60) {
        let skill = Txt::Key { key: "ui.foundry_settlements.work_skill".into(), args: vec![Txt::from(w.work.title_line()), lit(c.skill(w.work).to_string())] };
        let hire = Opt::new(key("hut_hire"), Click::Hire { wp: w.id, id: c.id }).tip(key("hut_hire_tip"));
        b.entry(super::state::face(c.mood), lit(c.name.clone()), skill, Tone::Muted, None, vec![hire]);
    }
}

/// The most material kinds an order lists under itself.
const TOP_KINDS: usize = 6;

fn bill_rows(b: &mut Rows, bill: &Counts, half: bool) {
    let mut items: Vec<(&String, u32)> = bill.iter().map(|(k, n)| (k, if half { n / 2 } else { *n })).filter(|(_, n)| *n > 0).collect();
    items.sort_by(|a, c| c.1.cmp(&a.1).then(a.0.cmp(c.0)));
    b.tiles(3, items.iter().take(TOP_KINDS).map(|(item, n)| (Tile::new(item, Txt::item(item), lit(format!("x{n}"))), Click::Nothing)).collect());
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
    let busy_line = || Txt::from(line!("screen.foundry_settlements.hut_busy", "It already has an open order"));
    // REPAIR-RP2 / REPAIR-RP5: what is broken comes first.
    let damaged = camp.damage.ghosts().iter().filter(|g| g.building == w.origin).count();
    if damaged > 0 {
        let held = camp.repair_held(w.origin);
        let ordered = busy || camp.ghost_order(w.origin).is_some();
        let tip = if held {
            Txt::key("message.foundry_settlements.repair_held")
        } else {
            key(if ordered { "damage_ordered_tip" } else { "damage_repair_tip" })
        };
        let armed = camp.clear_armed(w.origin);
        let options = vec![
            Opt::new(key("damage_repair_btn"), Click::DamageRepair { building: w.origin }).tip(tip.clone()).ok_or(!held && !ordered, tip),
            Opt::new(key(if armed { "damage_clear_again" } else { "damage_clear" }), Click::DamageClear { building: w.origin }).tip(key("damage_clear_tip")).marked(armed),
        ];
        let sub = if held { Txt::key("message.foundry_settlements.repair_held") } else { lit("") };
        b.entry("minecraft:cracked_stone_bricks", Txt::Key { key: "ui.foundry_settlements.damage_blocks".into(), args: vec![lit(damaged.to_string())] }, sub, Tone::Bad, None, options);
    }
    // Upgrade.
    let gate = screens::hut_upgrade_gate(camp, w.id);
    let title = if w.tier < blueprint::MAX_TIER && !crate::core::quarry::is_quarry(w.building_id()) { Txt::Key { key: "ui.foundry_settlements.hut_upgrade_to".into(), args: vec![lit((w.tier + 1).to_string())] } } else { key("hut_top_level") };
    let why = gate.as_ref().err().map(|e| Txt::from(e.clone()));
    let upgrade = Opt::new(Txt::key("screen.foundry_settlements.hut_upgrade"), Click::HutUpgrade { wp: w.id }).ok_or(why.is_none(), why.clone().unwrap_or_else(busy_line));
    b.push(Row::Header(Txt::key("screen.foundry_settlements.hut_upgrade")));
    b.entry("minecraft:iron_pickaxe", title, why.clone().unwrap_or_else(|| key("hut_needs_header")), if why.is_some() { Tone::Off } else { Tone::Muted }, None, vec![upgrade]);
    if gate.is_ok() {
        bill_rows(b, &bill.next, false);
    }
    // Repair.
    b.push(Row::Header(Txt::key("screen.foundry_settlements.hut_repair")));
    let repair = Opt::new(Txt::key("screen.foundry_settlements.hut_repair"), Click::HutRepair { wp: w.id }).ok_or(!busy, busy_line());
    let sub = if busy { busy_line() } else { Txt::from(line!("ui.foundry_settlements.hut_repair_short", "Puts back the blocks that differ")) };
    b.entry("minecraft:anvil", sub, key(if busy { "hut_busy_hint" } else { "hut_needs_header" }), Tone::Muted, None, vec![repair]);
    if !busy {
        bill_rows(b, &bill.standing, false);
    }
    // Remove: the first click asks, a second within five seconds confirms.
    let armed = screens::remove_armed(camp, w.id);
    b.push(Row::Header(Txt::key("screen.foundry_settlements.hut_remove")));
    let label = if armed { key("hut_remove_sure") } else { Txt::key("screen.foundry_settlements.hut_remove") };
    let remove = Opt::new(label, Click::HutRemove { wp: w.id }).marked(armed).ok_or(!busy, busy_line());
    let title = if busy { busy_line() } else if armed { Txt::key("screen.foundry_settlements.hut_remove_again") } else { key("hut_remove_short") };
    b.entry("minecraft:tnt", title, key(if busy { "hut_busy_hint" } else { "hut_returns_header" }), if armed { Tone::Bad } else { Tone::Muted }, None, vec![remove]);
    if !busy {
        bill_rows(b, &bill.standing, true);
    }
}

fn settings(b: &mut Rows, w: &Workplace) {
    let camp = b.camp;
    let hint = || Txt::from(line!("screen.foundry_settlements.click_hint", "Left click: next, right click: back"));
    for d in m::defs(w.building_id()) {
        let value = m::get(camp, w.id, d.key);
        b.choice(Txt::from(Line::new(d.title_key, d.title)), None, vec![Opt::new(Txt::from(m::value_line(value)), Click::Setting { wp: w.id, key: d.key }).tip(hint())]);
    }
    if w.work == Work::Build && crate::core::research_effects::builder_mode(camp) {
        let manual = screens::builder_mode(camp, w.id) == "manual";
        let value = Txt::key(if manual { "screen.foundry_settlements.builder_mode_manual" } else { "screen.foundry_settlements.builder_mode_auto" });
        let tip = Txt::from(line!("ui.foundry_settlements.builder_mode_tip", "Automatic: solid blocks first. Manual: the order the building was saved"));
        b.choice(Txt::key("screen.foundry_settlements.builder_mode"), Some(tip.clone()), vec![Opt::new(value, Click::BuilderMode { wp: w.id }).tip(tip)]);
    }
    if w.work == Work::Fish {
        let (pond, near) = match camp.rt.pond_dist {
            None => (line!("screen.foundry_settlements.fish_no_pond", "No water found within %s blocks", crate::core::fishing::SEARCH_RANGE), false),
            Some(d) if crate::core::fishing::is_far(d) => (line!("screen.foundry_settlements.fish_far", "Pond is far (%s blocks)", d), false),
            Some(d) => (line!("screen.foundry_settlements.fish_pond", "Pond: %s blocks", d), true),
        };
        let rod = if camp.rt.fish_rod { line!("screen.foundry_settlements.fish_rod_yes", "Rod: yes") } else { line!("screen.foundry_settlements.fish_rod_no", "Rod: no") };
        let nearby = crate::core::mobs::water::summary(camp.rt.fish_water, camp.rt.rules.fisher_water_life);
        let good = |ok: bool| if ok { Tone::Good } else { Tone::Bad };
        b.push(Row::Header(key("hut_fishing")));
        b.pills(vec![
            Pill::new(Txt::from(rod), good(camp.rt.fish_rod)),
            Pill::new(Txt::from(pond), good(near)),
            Pill::new(Txt::from(line!("screen.foundry_settlements.fish_carrying", "Carrying: %s/%s", camp.rt.fish_carry, crate::core::fishing::MAX_FISHES_IN_INV)), Tone::Ink),
            Pill::new(Txt::from(line!("screen.foundry_settlements.fish_nearby", "Fish nearby: %s", nearby)), Tone::Ink),
        ]);
    }
    if b.rows.is_empty() {
        b.empty(SETTINGS.icon, "ui.foundry_settlements.hut_no_settings", "ui.foundry_settlements.hut_no_settings_hint");
    }
}

fn requests(b: &mut Rows, w: &Workplace, live: &Live) {
    let camp = b.camp;
    if w.work == Work::Tailor {
        sewing(b);
    }
    b.push(Row::Header(Txt::key("ui.foundry_settlements.hut_orders_header")));
    let mut cards = Vec::new();
    for o in open_orders(camp, w) {
        let (placed, total) = live.orders.iter().find(|x| x.0 == o.id).map_or((0, o.blueprint.parts.len() as u32), |x| (x.1, x.2));
        let who = match o.claimed_by.and_then(|id| camp.index(id)) {
            Some(i) => Txt::from(line!("screen.foundry_settlements.wo_builder", "Builder: %s", &camp.colonists[i].name)),
            None => Txt::from(line!("screen.foundry_settlements.wo_waiting", "Waiting for a builder")),
        };
        let stage = Txt::from(line!("screen.foundry_settlements.wo_stage", "Stage: %s %s/%s", o.stage.title(), placed, total));
        let tile = Tile::new("minecraft:brick", Txt::from(line!("screen.foundry_settlements.wo_name", "#%s %s", o.id, o.kind.title())), Txt::Template { en: "%s - %s".into(), args: vec![stage, who] });
        cards.push((tile.bar((placed * 100 / total.max(1)).min(100) as u8), Click::Nothing));
    }
    if cards.is_empty() {
        b.push(Row::text(Txt::key("ui.foundry_settlements.hut_no_orders"), Tone::Muted));
    }
    b.tiles(1, cards);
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
        let title = Txt::from(line!("screen.foundry_settlements.req_name", "%s x%s", super::orders::asked_item(r), r.qty));
        // A left press hands it in, a right one withdraws it.
        let options = vec![
            Opt::new(key("req_hand_in"), Click::Request(r.id)).tip(key("req_hand_in_tip")),
            Opt::new(key("req_withdraw"), Click::Request(r.id)).tip(key("req_withdraw_tip")).right(),
        ];
        let sub = Txt::Template { en: "%s - %s".into(), args: vec![Txt::from(r.reason.line()), Txt::from(status)] };
        b.entry(&r.item, title, sub, Tone::Muted, None, options);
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
        let input = match material {
            Material::Cloth => "ui.foundry_settlements.sew_input_string",
            Material::Wool => "ui.foundry_settlements.sew_input_wool",
            Material::Leather => "ui.foundry_settlements.sew_input_leather",
        };
        let need = recipe.inputs.first().map_or(0, |i| i.1);
        let tip = Txt::Key { key: "ui.foundry_settlements.sew_tip".into(), args: vec![Txt::key(input), lit(need.to_string())] };
        let sub = if n == 0 { lit("") } else { Txt::Key { key: "ui.foundry_settlements.sew_ordered".into(), args: vec![lit(n.to_string())] } };
        let sew = || Click::Sew { kind, material };
        b.entry(&recipe.output, name, sub, Tone::Good, None, vec![
            Opt::new(lit("-"), sew()).tip(key("sew_fewer")).right().ok_or(n > 0, key("sew_fewer_none")),
            Opt::new(key("sew_order"), sew()).tip(tip),
        ]);
    }
}
