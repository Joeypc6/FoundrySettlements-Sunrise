//! What Jade shows for colony blocks, colonists and animals, as plain data (`engine/jade.rs` sends it).

use super::animals::{AnimalData, Flags, Order, Owner, Trainable};
use super::camp::{Camp, Colonist};
use super::events::EventMarker;
use super::hall::{self, HutView, Txt};
use super::mobs::seller::SellerData;
use super::mobs::witch;
use super::passions::{Passion, Passions};
use super::power::{PowerGrid, PowerNode};
use super::rules::Rules;
use super::{Line, Pos, bandit_camp, blueprint, caravan_battle, construction, curse_stone, fortress, icebox, room_info, sealed_crypt, siege_camp, war_machine};

/// The RF converter's line at `pos`, the same one the multimeter reads.
pub fn converter_line(grid: &PowerGrid, pos: Pos, rules: &Rules) -> Option<Line> {
    match grid.node(pos)? {
        PowerNode::RfConverter(c) => Some(c.readout_line(rules)),
        _ => None,
    }
}

/// Volts, amps and EU of a cable or machine at `pos`; the converter has [`converter_line`].
pub fn power_line(grid: &PowerGrid, pos: Pos, rules: &Rules) -> Option<Line> {
    let (volts, amps, stored, capacity) = match grid.node(pos)? {
        PowerNode::Cable { spec, last_voltage, last_amps } => {
            return Some(crate::line!("message.foundry_settlements.jade_cable", "Cable: %s of %s V, %s of %s A", *last_voltage, spec.max_voltage(), *last_amps, spec.max_amps()));
        }
        PowerNode::BurntCable => return Some(crate::line!("message.foundry_settlements.jade_cable_burnt", "Burnt cable, no power")),
        PowerNode::Transformer(t) => (t.last_voltage, t.last_amps, u64::from(t.stored_eu), u64::from(t.capacity_eu())),
        PowerNode::Machine(m) => (m.last_voltage, m.last_amps, u64::from(m.stored_eu), u64::from(m.capacity_eu)),
        PowerNode::BatteryBuffer(b) => (b.last_voltage, b.last_amps, b.total_stored_eu(), b.total_capacity_eu(rules)),
        PowerNode::Generator(g) => (g.last_voltage, g.last_amps, u64::from(g.stored_eu), u64::from(g.capacity_eu())),
        PowerNode::Consumer(c) => (c.last_voltage, c.last_amps, u64::from(c.stored_eu), u64::from(c.capacity_eu())),
        _ => return None,
    };
    Some(crate::line!("message.foundry_settlements.jade_power", "%s V, %s A, %s of %s EU", volts, amps, stored, capacity))
}

/// A colonist's passions, burning ones first; `None` without any.
pub fn passion_line(passions: &Passions) -> Option<Line> {
    let mut entries: Vec<_> = passions.levels.iter().filter(|(_, p)| **p != Passion::None).collect();
    entries.sort_by(|a, b| b.1.cmp(a.1).then(a.0.cmp(b.0)));
    let list = entries
        .into_iter()
        .rev()
        .map(|(work, passion)| crate::line!("message.foundry_settlements.jade_passion", "%s (%s)", work.title_line(), passion.label()))
        .reduce(|rest, entry| crate::line!("message.foundry_settlements.jade_list_pair", "%s, %s", entry, rest))?;
    Some(crate::line!("message.foundry_settlements.jade_passions", "Passions: %s", list))
}

/// The tooltip lines of one tameable animal. Filled by J1.
pub fn lines(flags: Flags, data: &AnimalData, def: Option<&super::animals::data::AnimalDef>, owner_name: Option<&str>, master_name: Option<&str>, show_details: bool, show_training: bool, now: u64) -> Vec<Line> {
    let mut out = Vec::new();
    if flags.downed {
        out.push(crate::line!("message.foundry_settlements.jade_animal_downed", "Downed, wakes in %s s", data.down_until.saturating_sub(now).div_ceil(20)));
    }
    if let Some(cs) = data.corpse {
        out.push(match super::animals::corpse::stage(&cs) {
            super::animals::corpse::Stage::Fresh => crate::line!("message.foundry_settlements.jade_animal_corpse_fresh", "Corpse (fresh)"),
            super::animals::corpse::Stage::Rotting => crate::line!("message.foundry_settlements.jade_animal_corpse_rotting", "Corpse (rotting)"),
            super::animals::corpse::Stage::Dessicated => crate::line!("message.foundry_settlements.jade_animal_corpse_bones", "Corpse (bones)"),
            super::animals::corpse::Stage::Gone => crate::line!("message.foundry_settlements.jade_animal_corpse_gone", "Corpse (gone)"),
        });
        if cs.max_hp > 0.0 {
            out.push(crate::line!(
                "message.foundry_settlements.jade_corpse_hp",
                "Corpse HP %s/%s",
                format!("{:.0}", cs.hp.max(0.0)),
                format!("{:.0}", cs.max_hp)
            ));
        }
    }
    if let Some(owner) = owner_name {
        out.push(crate::line!("message.foundry_settlements.jade_animal_owner", "Tamed: %s", owner));
    }
    let breed = data.breed.checked_sub(1).and_then(|i| def.and_then(|d| d.breeds().get(usize::from(i))));
    match breed.filter(|_| data.owner.is_some()).map(|b| b.key.as_str()) {
        Some("carries_more") => out.push(crate::line!("message.foundry_settlements.mobs_breed_carries_more", "Carries more")),
        Some("quick_learner") => out.push(crate::line!("message.foundry_settlements.mobs_breed_quick_learner", "Quick learner")),
        _ => {}
    }
    if data.owner.is_none() {
        if let Some(def) = def.filter(|d| d.tameable()) {
            out.push(crate::line!("message.foundry_settlements.jade_animal_wildness", "Wildness %s%%, handling %s", format!("{:.0}", def.wildness() * 100.0), def.min_handling()));
        }
    }
    if show_details && data.owner.is_some() {
        out.push(match data.order {
            Order::Free => crate::line!("message.foundry_settlements.jade_animal_order_free", "Order: Free"),
            Order::Follow => crate::line!("message.foundry_settlements.jade_animal_order_follow", "Order: Follow"),
            Order::Stay => crate::line!("message.foundry_settlements.jade_animal_order_stay", "Order: Stay"),
        });
        if let Some(def) = def {
            out.push(super::animals::hunger::hunger_stage(data, def, flags.baby).line());
            if data.malnutrition > 0.0 {
                out.push(crate::line!("message.foundry_settlements.jade_animal_malnutrition", "Malnutrition %s%%", format!("{:.0}", data.malnutrition.clamp(0.0, 1.0) * 100.0)));
            }
        }
    }
    out.extend(super::hazards::ash_line(data.ash));
    if flags.mad {
        out.push(crate::line!("message.foundry_settlements.jade_animal_provoked", "Provoked"));
    }
    if show_details && show_training && matches!(data.owner, Some(Owner::Colony(_))) {
        let trained = Trainable::ALL.into_iter().filter_map(|t| {
            let steps = super::animals::train::steps(t);
            (data.training[t.index()] > 0).then(|| crate::line!("message.foundry_settlements.jade_animal_trained_one", "Trained: %s %s/%s", t.line(), data.training[t.index()], steps))
        });
        out.extend(trained);
    }
    if data.bonded.is_some() {
        if let Some(master) = master_name {
            out.push(crate::line!("message.foundry_settlements.jade_animal_bonded", "Bonded to %s", master));
        }
    }
    if let Some(body) = data.body.as_ref() {
        out.extend(animal_health_lines(body));
    }
    out
}

/// An untouched animal has nothing saved: a wild one that can be tamed, or has gone mad, still has a card.
pub fn card_data(saved: Option<AnimalData>, def: Option<&super::animals::data::AnimalDef>, kept: bool, mad: bool) -> Option<AnimalData> {
    saved.or_else(|| def.filter(|d| !kept && (d.tameable() || mad)).map(|_| AnimalData::default()))
}

/// Whether someone keeps an animal no owner is saved on (a fed pet has data), and the definition its wildness comes from.
pub fn taming_view<'a>(saved: Option<&AnimalData>, def: Option<&'a super::animals::data::AnimalDef>, untamable: bool, keeper: impl FnOnce() -> bool) -> (bool, Option<&'a super::animals::data::AnimalDef>) {
    let unowned = saved.is_none_or(|d| d.owner.is_none());
    let kept = unowned && keeper();
    (kept, def.filter(|_| !(kept || unowned && untamable)))
}

pub fn animal_health_lines(body: &super::health::CreatureBody) -> Vec<Line> {
    if body.is_unhurt() {
        return Vec::new();
    }
    let mut out = Vec::new();
    let pct = format!("{:.0}", body.health_fraction() * 100.0);
    if body.bleed_rate() > 0.0 {
        out.push(crate::line!("message.foundry_settlements.jade_health_bleeding", "Health %s%% (bleeding)", pct));
    } else {
        out.push(crate::line!("message.foundry_settlements.jade_health", "Health %s%%", pct));
    }
    let parts = body.damaged_parts();
    if !parts.is_empty() {
        let summary: Vec<String> = parts
            .into_iter()
            .take(3)
            .map(|(name, hp, max_hp, missing)| {
                let label = name.replace('_', " ");
                if missing {
                    format!("{label} (missing)")
                } else {
                    format!("{label} {:.0}/{:.0}", hp, max_hp)
                }
            })
            .collect();
        out.push(crate::line!("message.foundry_settlements.jade_parts_damaged", "Injured: %s", summary.join(", ")));
    }
    out
}

/// What the asking player can see of a mob beyond its animal lines (`specs/MOBS.md` §13).
#[derive(Clone, Copy, Debug, Default)]
pub struct MobFacts {
    pub corpse: bool,
    pub risen: bool,
    pub visitor: bool,
    pub stolen: bool,
    pub trades: bool,
    pub colony_golem: bool,
    pub hive_born: bool,
    /// A sniffer on its way through.
    pub passing: bool,
    /// Stacks held and pack slots; only set for a player who may see the owner's details.
    pub pack: Option<(usize, u8)>,
}

pub fn mob_lines(f: MobFacts) -> Vec<Line> {
    let mut out = Vec::new();
    if f.risen {
        out.push(crate::line!("message.foundry_settlements.mobs_jade_risen", "Risen"));
    }
    if f.corpse {
        return out;
    }
    if f.hive_born {
        out.push(crate::line!("message.foundry_settlements.jade_hive_born", "Hive-born"));
    }
    if let Some((used, slots)) = f.pack.filter(|p| p.1 > 0) {
        out.push(crate::line!("message.foundry_settlements.mobs_jade_pack", "Pack: %s/%s", used, slots));
    }
    if f.passing {
        out.push(crate::line!("message.foundry_settlements.mobs_jade_passing", "Passing through"));
    }
    if f.visitor {
        out.push(crate::line!("message.foundry_settlements.mobs_jade_visitor", "Visiting with traders"));
    }
    if f.stolen {
        out.push(crate::line!("message.foundry_settlements.mobs_jade_stolen", "Carrying stolen goods"));
    }
    if f.trades {
        out.push(crate::line!("message.foundry_settlements.mobs_jade_trades", "Trades (right-click)"));
    }
    if f.colony_golem {
        out.push(crate::line!("message.foundry_settlements.mobs_jade_colony_golem", "Colony golem"));
    }
    out
}

/// Whether a seller's saved data still allows a trade; `None` is a seller not yet asked, seeded on the first click.
pub fn seller_ready(saved: Option<&SellerData>, now: u64) -> bool {
    saved.is_none_or(|d| d.usable() && !witch::is_provoked(d.closed_until, now))
}

/// Whether `viewer` sees an animal's owner-only lines: its player owner or an op, else whom its colony admits (no op bypass).
pub fn owner_details(owner: Option<Owner>, viewer: u128, op: bool, camps: &[Camp]) -> bool {
    match owner {
        Some(Owner::Player(uuid)) => viewer == uuid || op,
        Some(Owner::Colony(cid)) => camps.iter().any(|c| c.colony_id == cid && c.admits(viewer)),
        None => false,
    }
}

/// Which of the toggleable block lines the asking player wants.
#[derive(Clone, Copy, Debug)]
pub struct BlockShow {
    pub building: bool,
    pub room: bool,
}

impl BlockShow {
    pub const ALL: BlockShow = BlockShow { building: true, room: true };
}

/// The building of the hut block at `pos`: a workplace, else its highest built level and any level on order.
fn hut_at(camp: &Camp, pos: Pos) -> Option<HutView> {
    if let Some(wp) = camp.workplaces.iter().find(|w| w.origin == pos) {
        return Some(hall::workplace_view(camp, wp));
    }
    let mut built: Option<HutView> = None;
    let mut pending: Option<(HutView, u8)> = None;
    for o in camp.orders.iter().filter(|o| o.origin == pos) {
        let Some((building, level)) = hall::building_level(&o.blueprint.name) else { continue };
        if !o.done {
            pending = Some((hall::order_view(o, &building, level), level));
        } else if o.kind == construction::Kind::Remove {
            built = None;
        } else if built.as_ref().is_none_or(|b| b.level < level) {
            built = Some(hall::order_view(o, &building, level));
        }
    }
    match (built, pending) {
        (Some(mut built), Some((next, level))) if level > built.level => {
            built.state = next.state;
            Some(built)
        }
        (Some(built), _) => Some(built),
        (None, pending) => pending.map(|p| p.0),
    }
}

fn staff_line(names: &[String], room: u32) -> Line {
    crate::line!("message.foundry_settlements.jade_staff", "%s of %s workers %s", names.len(), room, names.join(", "))
}

/// Lines for the hut block at `pos`, or empty.
pub fn hut_card(camp: &Camp, pos: Pos) -> Vec<Txt> {
    let Some(hut) = hut_at(camp, pos) else { return Vec::new() };
    let mut lines = Vec::new();
    if hut.level > 0 {
        let mut head = Txt::from(crate::line!("message.foundry_settlements.jade_building", "%s, level %s", "", hut.level));
        head.args[0] = hut.title;
        lines.push(head);
    } else {
        lines.push(hut.title);
        lines.push(hut.state.clone());
    }
    if hut.room > 0 {
        let names: Vec<String> = hut.workers.into_iter().map(|w| w.1).collect();
        lines.push(staff_line(&names, hut.room).into());
    }
    if hut.level > 0 && hut.state != Txt::from(hall::built_line()) {
        lines.push(hut.state);
    }
    lines
}

/// A workstation names its building, tier and staff; a block of an unfinished order, what is being built.
fn work_lines(camp: &Camp, pos: Pos) -> Vec<Txt> {
    let mut lines = Vec::new();
    if let Some(wp) = camp.workplaces.iter().find(|w| w.station == pos) {
        let names: Vec<String> = camp.colonists.iter().filter(|c| c.workplace == Some(wp.id)).map(|c| c.name.clone()).collect();
        let mut head = Txt::from(crate::line!("message.foundry_settlements.jade_hut", "%s of %s, tier %s", "", &camp.name, wp.tier));
        head.args[0] = hall::hut_title(wp.building_id());
        lines.push(head);
        lines.push(staff_line(&names, blueprint::workers(wp.tier) as u32).into());
    }
    if let Some(o) = camp.orders.iter().filter(|o| !o.done && !o.ghosts).find(|o| (0..o.blueprint.parts.len()).any(|k| o.part_pos(k) == pos)) {
        lines.push(crate::line!("message.foundry_settlements.jade_order", "Being built: %s (order #%s)", o.blueprint.name.replace('_', " "), o.id).into());
    }
    lines
}

fn event_line(m: &EventMarker) -> Txt {
    let label = Txt { key: m.label_key.clone(), en: m.label_fallback.clone(), args: Vec::new() };
    let mut line = Txt::from(crate::line!("message.foundry_settlements.jade_event", "Event: %s", ""));
    line.args = vec![label];
    line
}

fn within(p: Pos, origin: Pos, size: Pos) -> bool {
    (0..3).all(|i| p[i] >= origin[i] && p[i] < origin[i] + size[i])
}

/// The marked cell itself, or any block of the structure a marker stands for.
fn part_of_event(camp: &Camp, m: &EventMarker, pos: Pos) -> bool {
    if m.pos == pos {
        return true;
    }
    let events = &camp.trade.events;
    match m.id.as_str() {
        war_machine::MARKER_ID => events.war_machine.as_ref().is_some_and(|w| w.intact.iter().any(|&i| w.part_pos(i) == pos)),
        curse_stone::MARKER_ID => events.curse.as_ref().is_some_and(|c| c.placed && (c.at == pos || c.core() == pos)),
        sealed_crypt::MARKER_ID => events.crypt.as_ref().is_some_and(|c| sealed_crypt::shell(c.at).any(|(p, _)| p == pos)),
        siege_camp::MARKER_ID => events.siege.as_ref().is_some_and(|s| within(pos, s.origin, s.size)),
        fortress::MARKER_ID => events.fortress.as_ref().is_some_and(|f| f.parts.contains(&pos)),
        bandit_camp::MARKER_ID => events.bandit.as_ref().is_some_and(|b| b.spawners.contains(&pos) || within(pos, b.origin, b.size)),
        _ => false,
    }
}

/// Jade's line on a block an event marks.
pub fn event_block_line(camp: &Camp, pos: Pos) -> Option<Txt> {
    camp.trade.events.markers.iter().find(|m| part_of_event(camp, m, pos)).map(event_line)
}

/// Jade's line on an entity an event marks: besiegers and caravan ambushers.
pub fn event_entity_line(camp: &Camp, uuid: u128) -> Option<Txt> {
    let events = &camp.trade.events;
    let id = if events.siege.as_ref().is_some_and(|s| s.crew.iter().any(|d| d.uuid == uuid)) {
        siege_camp::MARKER_ID.to_owned()
    } else {
        let caravan = camp.caravans.iter().find(|c| c.trip.battle.as_ref().is_some_and(|b| b.foes.contains(&uuid)))?;
        caravan_battle::marker_id(caravan.id)
    };
    events.markers.iter().find(|m| m.id == id).map(event_line)
}

/// Everything the camp says about the block at `pos`, the hut card first.
pub fn block_card(camp: &Camp, pos: Pos, show: BlockShow) -> Vec<Txt> {
    let mut lines = Vec::new();
    if show.building {
        lines = hut_card(camp, pos);
        if lines.is_empty() {
            lines = work_lines(camp, pos);
        }
    }
    let mut rest: Vec<Line> = camp.burial_at(pos).into_iter().flat_map(|b| b.epitaph()).collect();
    rest.extend(icebox::jade_lines(camp, pos));
    rest.extend(camp.bench_jade(pos));
    rest.extend(butcher_jade(camp, pos));
    rest.extend(camp.workstation_lines(pos));
    rest.extend(camp.rot_lines(pos));
    if show.room {
        rest.extend(room_info::room_lines(camp, pos));
    }
    lines.extend(rest.into_iter().map(Txt::from));
    lines
}

/// The body's own health, for a wounded colonist on its feet (Jade's hearts show the entity's, which can differ).
pub fn health_line(camp: &Camp, c: &Colonist) -> Option<Line> {
    (!camp.colonist_downed(c.id) && !c.body.is_unhurt())
        .then(|| crate::line!("message.foundry_settlements.jade_health", "Health %s%%", format!("{:.0}", c.body.health_fraction() * 100.0)))
}

#[cfg(test)]
#[path = "tests/jade_view_tests.rs"]
mod tests;

/// Jade over a butcher table: the corpses waiting and whether the bills let them be butchered.
fn butcher_jade(camp: &Camp, pos: Pos) -> Vec<Line> {
    if !camp.rt.butcher_tables.contains(&pos) {
        return Vec::new();
    }
    let waiting = crate::core::animals::butcher::corpses_at(camp, pos);
    let mut lines = vec![crate::line!("butcher.foundry_settlements.waiting", "Corpses waiting: %s", waiting)];
    if !camp.butcher_bills.on && !camp.butcher_bills.hides_on && !camp.butcher_bills.bones_on {
        lines.push(crate::line!("butcher.foundry_settlements.bills_off", "Butchering is switched off"));
    } else if camp.butcher_bills.meat_limit > 0 {
        lines.push(crate::line!("butcher.foundry_settlements.until_meat", "Butchering until %s meat", camp.butcher_bills.meat_limit));
    }
    lines
}

