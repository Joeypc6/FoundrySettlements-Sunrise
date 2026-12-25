use super::{AnimalClick, AnimalData, HerdAnimal, Marks, Order, Owner, data::is_huntable, herd as core_herd, herd::Marked, hunger::Hunger, pens, tame};
use crate::core::camp::{Camp, ZoneKind, block_of};
use crate::core::claims::Claim;
use crate::core::{Pos, World};
use crate::core::permissions::Action;
use crate::core::screens::{Click, Live, Screen};
use crate::core::ui::build::Targets;
use crate::core::ui::paper::{PaperView, Row, Rows, Tone, targets};
use crate::core::ui::registry::{TabDef, Window};
use crate::core::ui::sheet::NO_TAB;
use crate::core::ui::view::{Body, Txt, View};
use crate::line;

pub const TAB: TabDef = TabDef::opens(Window::Colony, "foundry:colony/animals", "animals", "screen.foundry_settlements.animals_herd", 950, Screen::Animals(0));

#[derive(Clone, Debug)]
pub struct HerdLive {
    pub uuid: u128,
    pub baby: Option<bool>,
    pub health: Option<(f32, f32)>,
    pub data: AnimalData,
    /// `None` while the hunger rule is off or the kind has no definition.
    pub hunger: Option<Hunger>,
}

/// A tameable wild animal loaded in the claim.
#[derive(Clone, Debug)]
pub struct WildLive {
    pub uuid: u128,
    pub kind: String,
    pub wildness: f32,
    pub min_handling: u8,
    pub revenge: f32,
    /// Hunters take it: game that is not hostile.
    pub huntable: bool,
}

/// Most wild animals one Wild page lists (nearest first).
const WILD_SHOWN: usize = 40;

pub(crate) fn wild_animals(camp: &Camp, w: &dyn World) -> Vec<WildLive> {
    let mut found = w.creatures(camp.center, camp.radius.min(32));
    found.sort_by_key(|c| crate::core::manhattan(block_of(c.pos), camp.center));
    found
        .into_iter()
        .filter(|c| !c.tamed && !c.corpse && c.owner.is_none() && !tame::forbidden_kind(&c.kind))
        .filter_map(|c| {
            let def = w.animal_def(&c.kind).filter(|d| d.tameable() && d.wildness() < 1.0)?;
            let uuid = w.ranged_target_uuid(c.handle)?;
            let huntable = !c.hostile && is_huntable(&c.kind, Some(&def));
            let revenge = tame::revenge_tame_chance(&def, &camp.rt.animal_rules);
            Some(WildLive { uuid, wildness: def.wildness(), min_handling: def.min_handling(), revenge, huntable, kind: c.kind })
        })
        .collect()
}

/// The loaded entity a Wild page click stands on, as the server sees it now.
pub(crate) struct WildTarget {
    pub kind: String,
    pub name: String,
    pub pos: Pos,
    /// Live-tamed, or tagged as never ours (visitors, raiders).
    pub refused: bool,
    pub huntable: bool,
}

/// A click on a wild animal: toggles its tame or hunt (slaughter) mark; the two exclude each other.
pub(crate) fn mark_wild(camp: &mut Camp, player: u128, click: &AnimalClick, target: WildTarget, data: &AnimalData) -> bool {
    let WildTarget { kind, name, pos, refused, huntable } = target;
    let (uuid, tame) = match *click {
        AnimalClick::ToggleTame { uuid } => (uuid, true),
        AnimalClick::Slaughter { uuid } => (uuid, false),
        _ => return false,
    };
    if !camp.admits(player) || !camp.can(player, Action::ManageHuts) || !Claim::of(camp).holds(pos) || refused || tame::forbidden_kind(&kind) || data.owner.is_some() || data.corpse.is_some() {
        return false;
    }
    if tame && !(camp.rt.animal_rules.animals && camp.rt.animal_rules.taming) {
        return false;
    }
    let old = core_herd::row(camp, uuid).map(|r| r.marks).unwrap_or_default();
    if !tame && !old.slaughter && (!huntable || camp.animal_on_caravan(uuid) || !core_herd::may_slaughter(data, None)) {
        return false;
    }
    let marks = if tame { Marks { tame: !old.tame, ..Default::default() } } else { Marks { slaughter: !old.slaughter, ..Default::default() } };
    match core_herd::mark(camp, uuid, marks) {
        Marked::Refused => return false,
        Marked::NoRow if marks != Marks::default() => {
            core_herd::upsert(camp, HerdAnimal { uuid, kind, name, pos, marks, data: data.clone(), ..Default::default() });
        }
        _ => {}
    }
    true
}

pub(crate) fn eligible(camp: &Camp, player: u128, uuid: u128, data: &AnimalData) -> bool {
    camp.admits(player)
        && camp.can(player, Action::ManageHuts)
        && data.owner == Some(Owner::Colony(camp.colony_id))
        && data.corpse.is_none()
        && camp.herd.iter().any(|a| a.uuid == uuid && a.data.owner == data.owner)
}

fn order_key(order: Order) -> &'static str {
    match order {
        Order::Free => "screen.foundry_settlements.animals_free",
        Order::Follow => "screen.foundry_settlements.animals_follow",
        Order::Stay => "screen.foundry_settlements.animals_stay",
    }
}

fn training_values(training: [u8; 4]) -> Txt {
    Txt::from(line!("screen.foundry_settlements.herd_training_values", "%s / %s / %s / %s", training[0], training[1], training[2], training[3]))
}

pub(crate) fn view(camp: &Camp, page: u8, player: u128, live: &Live, scroll: u16) -> Option<(View, Targets)> {
    if !camp.admits(player) { return None; }
    let mut b = Rows::new(camp, player);
    for (to, key, current) in [(0, "screen.foundry_settlements.animals_herd", page == 0 || page > 2), (1, "screen.foundry_settlements.animals_wild", page == 1), (2, "screen.foundry_settlements.animals_pens", page == 2)] {
        b.button(None, Txt::key(key), None, Click::Open(Screen::Animals(to)), true, current);
    }
    b.button(None, Txt::key("screen.foundry_settlements.mobs_golems"), None, Click::Open(Screen::Golems), true, false);
    let tabs = b.rows.len();
    let title = match page {
        1 => { wild_rows(camp, live, &mut b); "screen.foundry_settlements.animals_wild" }
        2 => { pen_rows(camp, live, &mut b); "screen.foundry_settlements.animals_pens" }
        _ => { herd_rows(camp, page, live, &mut b); "screen.foundry_settlements.animals_herd" }
    };
    if b.rows.len() == tabs { b.push(Row::text(Txt::key("screen.foundry_settlements.nothing"), Tone::Muted)); }
    let title = Txt::key(title);
    let paper = PaperView { offer_base: 0, tab: NO_TAB, title: title.clone(), sub: Txt::lit(""), row_h: 18, rows: b.rows, back: true };
    let view = View { title, scroll, manage: camp.can(player, Action::ManageHuts), edit_perms: camp.can(player, Action::EditPermissions), hidden_tabs: 0, extra_tabs: Vec::new(), body: Body::Letter(paper) };
    Some((view, targets(Screen::Animals(page), b.clicks)))
}

fn herd_rows(camp: &Camp, page: u8, live: &Live, b: &mut Rows) {
    let herd: Vec<_> = camp.herd.iter().filter(|a| a.data.owner == Some(Owner::Colony(camp.colony_id))).collect();
    let start = if page == 0 { 0 } else { usize::from(page - 2) * 30 };
    if start > 0 {
        let previous = if page == 3 { 0 } else { page - 1 };
        b.button(None, Txt::key("screen.foundry_settlements.herd_previous"), None, Click::Open(Screen::Animals(previous)), true, false);
    }
    for animal in herd.iter().skip(start).take(30) {
        let current = live.herd.iter().find(|a| a.uuid == animal.uuid && a.data.owner == Some(Owner::Colony(camp.colony_id)) && a.data.corpse.is_none());
        let data = current.map_or(&animal.data, |a| &a.data);
        b.push(Row::Header(named_kind(&animal.name, &animal.kind)));
        if current.is_none() {
            b.push(Row::text(Txt::key("screen.foundry_settlements.herd_away"), Tone::Muted));
        }
        let age = current.and_then(|a| a.baby).or(animal.baby).map_or("screen.foundry_settlements.herd_unavailable", |baby| if baby { "screen.foundry_settlements.herd_young" } else { "screen.foundry_settlements.herd_adult" });
        let health = current.and_then(|a| a.health).or(animal.health).map(|(h, m)| Txt::lit(format!("{h:.1}/{m:.1}"))).unwrap_or_else(|| Txt::key("screen.foundry_settlements.herd_unavailable"));
        b.push(Row::pair(Txt::key(age), health));
        let food = current.and_then(|a| a.hunger).map_or_else(|| Txt::lit(format!("{:.1}", data.food)), |h| Txt::from(h.line()));
        b.push(Row::pair(Txt::key("screen.foundry_settlements.herd_food"), food));
        b.push(Row::pair(Txt::key("screen.foundry_settlements.herd_training"), training_values(data.training)));
        b.button(None, Txt::key("screen.foundry_settlements.animals_open"), None, Click::Open(Screen::Animal(animal.uuid)), current.is_some(), false);
        let next = match data.order { Order::Free => Order::Follow, Order::Follow => Order::Stay, Order::Stay => Order::Free };
        b.button(Some(Txt::key(order_key(data.order))), Txt::key("screen.foundry_settlements.herd_change_order"), None, Click::Animal(AnimalClick::SetOrder { uuid: animal.uuid, order: next }), current.is_some(), false);
        let tip = data.bonded.is_some().then(|| Txt::key("screen.foundry_settlements.herd_bonded_confirm"));
        b.button(None, Txt::key("screen.foundry_settlements.animals_slaughter"), tip, Click::Animal(AnimalClick::Slaughter { uuid: animal.uuid }), current.is_some() && (animal.marks.slaughter || !camp.animal_on_caravan(animal.uuid) && !data.never_butcher), animal.marks.slaughter);
    }
    if start + 30 < herd.len() && page < u8::MAX {
        let next = if page == 0 { 3 } else { page + 1 };
        b.button(None, Txt::key("screen.foundry_settlements.herd_next"), None, Click::Open(Screen::Animals(next)), true, false);
    }
}

/// An animal's own name with its species.
pub(crate) fn named_kind(name: &str, kind: &str) -> Txt {
    Txt::Template { en: "%s (%s)".into(), args: vec![Txt::lit(name), Txt::entity(kind)] }
}

fn percent(value: f32) -> Txt {
    Txt::lit(format!("{:.0}%", value * 100.0))
}

fn wild_rows(camp: &Camp, live: &Live, b: &mut Rows) {
    let taming = camp.rt.animal_rules.animals && camp.rt.animal_rules.taming;
    for animal in live.wild.iter().take(WILD_SHOWN) {
        let marks = core_herd::row(camp, animal.uuid).map(|r| r.marks).unwrap_or_default();
        b.push(Row::Header(Txt::entity(&animal.kind)));
        b.push(Row::pair(Txt::key("screen.foundry_settlements.wild_wildness"), percent(animal.wildness)));
        b.push(Row::pair(Txt::key("screen.foundry_settlements.wild_handling"), Txt::lit(animal.min_handling.to_string())));
        b.push(Row::pair(Txt::key("screen.foundry_settlements.wild_revenge"), percent(animal.revenge)));
        b.button(None, Txt::key("screen.foundry_settlements.animals_tame"), None, Click::Animal(AnimalClick::ToggleTame { uuid: animal.uuid }), taming, marks.tame);
        if animal.huntable || marks.slaughter {
            b.button(None, Txt::key("screen.foundry_settlements.wild_hunt"), None, Click::Animal(AnimalClick::Slaughter { uuid: animal.uuid }), camp.rt.animal_rules.animals && (marks.slaughter || !camp.animal_on_caravan(animal.uuid)), marks.slaughter);
        }
    }
}

/// Kinds a pen can be limited to: the colony's herd kinds plus those already allowed.
fn pen_kinds(camp: &Camp, zone: u32) -> std::collections::BTreeSet<String> {
    let herd = camp.herd.iter().filter(|a| a.data.owner == Some(Owner::Colony(camp.colony_id))).map(|a| a.kind.clone());
    herd.chain(camp.pens.get(&zone).into_iter().flat_map(|p| p.kinds.iter().cloned())).filter(|k| !k.is_empty()).collect()
}

fn pen_rows(camp: &Camp, live: &Live, b: &mut Rows) {
    for zone in camp.zones.iter().filter(|z| z.kind == ZoneKind::Pasture) {
        if b.rows.len() >= crate::core::ui::paper::MAX_PAPER_ROWS / 2 { break; }
        let pen = camp.pens.get(&zone.id).cloned().unwrap_or_default();
        let name = zone.name.clone().map(Txt::lit).unwrap_or_else(|| Txt::Key { key: "screen.foundry_settlements.pen_name".into(), args: vec![Txt::lit(zone.id.to_string())] });
        b.push(Row::Header(name));
        let mouths: Vec<u128> = camp.herd.iter().filter(|a| a.pen == Some(zone.id) && a.data.owner == Some(Owner::Colony(camp.colony_id)) && a.data.corpse.is_none()).map(|a| a.uuid).collect();
        let hungry = live.herd.iter().filter(|a| mouths.contains(&a.uuid) && a.hunger.is_some_and(|h| h != Hunger::Fed)).count();
        b.push(Row::pair(Txt::key("screen.foundry_settlements.pen_mouths"), Txt::lit(mouths.len().to_string())));
        b.push(Row::pair(Txt::key("screen.foundry_settlements.pen_hungry"), Txt::lit(hungry.to_string())));
        if let Some(&(_, grass)) = live.pen_grass.iter().find(|(id, _)| *id == zone.id) {
            b.push(Row::pair(Txt::key("screen.foundry_settlements.pen_grass"), Txt::lit(grass.to_string())));
        }
        if pen.kinds.is_empty() {
            b.push(Row::text(Txt::key("screen.foundry_settlements.pen_any_kind"), Tone::Muted));
        }
        for kind in pen_kinds(camp, zone.id) {
            let marked = pen.kinds.contains(&kind);
            let label = Txt::entity(&kind);
            b.button(None, label, None, Click::Animal(AnimalClick::PenKind { zone: zone.id, kind }), true, marked);
        }
        let max = if pen.max_adults == 0 { Txt::key("screen.foundry_settlements.pen_no_limit") } else { Txt::lit(pen.max_adults.to_string()) };
        b.push(Row::pair(Txt::key("screen.foundry_settlements.pen_max_adults"), max));
        b.button(None, Txt::lit("-"), None, Click::Animal(AnimalClick::PenMax { zone: zone.id, up: false }), pen.max_adults > 0, false);
        b.button(None, Txt::lit("+"), None, Click::Animal(AnimalClick::PenMax { zone: zone.id, up: true }), true, false);
    }
}

/// Applies a pen click and says what to show next (rights are checked by the caller).
pub(crate) fn apply(camp: &mut Camp, screen: Screen, click: &AnimalClick) -> Option<Screen> {
    let zone = match click {
        AnimalClick::PenKind { zone, .. } | AnimalClick::PenMax { zone, .. } => *zone,
        _ => return Some(screen),
    };
    if !camp.zones.iter().any(|z| z.id == zone && z.kind == ZoneKind::Pasture) {
        return Some(screen);
    }
    let offered = pen_kinds(camp, zone);
    let adults = u16::try_from(pens::adults(camp, zone).count()).unwrap_or(u16::MAX);
    let mut pen = camp.pens.get(&zone).cloned().unwrap_or_default();
    match click {
        AnimalClick::PenKind { kind, .. } if pen.kinds.contains(kind) => pen.kinds.retain(|k| k != kind),
        AnimalClick::PenKind { kind, .. } if offered.contains(kind) => pen.kinds.push(kind.clone()),
        // A new limit starts at what the pen holds, so setting one marks nobody.
        AnimalClick::PenMax { up: true, .. } if pen.max_adults == 0 => pen.max_adults = adults.max(1),
        AnimalClick::PenMax { up: true, .. } => pen.max_adults = pen.max_adults.saturating_add(1),
        AnimalClick::PenMax { up: false, .. } => pen.max_adults = pen.max_adults.saturating_sub(1),
        _ => {}
    }
    if pen == Default::default() {
        camp.pens.remove(&zone);
    } else {
        camp.pens.insert(zone, pen);
    }
    Some(screen)
}
