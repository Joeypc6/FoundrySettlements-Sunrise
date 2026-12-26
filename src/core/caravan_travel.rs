use super::body::{Damage, Medicine, Rng, TendCtx};
use super::medical_policy::MedicinePolicy;
use super::medicine_pack::is_pack_medicine;
use super::work::choose_medicine_for;
use super::camp::{Camp, block_of};
use super::caravan_battle::{self, Battle};
use super::caravan_gear::{self, Kit};
use super::caravan::{
    Caravan, CaravanEventKind as Event, CaravanId, CaravanState, ExpeditionKind, MIN_TRAVEL_TICKS,
    Purpose, TravelMode, distance_2d, item_weight, party_capacity, total_load,
};
use super::caravan_trade::Stall;
use super::chronicle::What;
use super::claims::chunk;
use super::camp::ZoneKind;
use super::{BlockView, ColonistId, Pos, Work, World, food, manhattan, perish, traits};
use crate::line;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub const HOUR: u64 = 1000;
pub const REPORTS_KEPT: usize = 4;
/// Ticks between two tries to unload goods that found no room.
pub const UNLOAD_RETRY: u64 = 200;
const MAX_HOURS_PER_PASS: u32 = 24;
const AMBUSH_CHANCE: f32 = 0.02;
const DELAY_CHANCE: f32 = 0.02;
const INJURY_CHANCE: f32 = 0.01;
const TRADER_CHANCE: f32 = 0.01;
const AMBUSH_THREAT: f32 = 2.0;
const TRAIL_TEMP_C: f32 = 20.0;
const SILVER: &str = "foundry_settlements:silver";
const TRADER_PRICE: u32 = 10;
/// A led party farther than this from its leader stays put.
pub const LEFT_BEHIND: f32 = 64.0;
/// Ticks a leader may be gone before the party goes home alone.
pub const LEFT_GRACE: u64 = 600;
pub const SITE_REACH: f32 = 24.0;
/// Ticks a force-loaded chunk waits for its straggler before it is released.
pub const FETCH_WAIT: u64 = 1200;
/// Ticks before a straggler that did not show is looked for again.
pub const FETCH_AGAIN: u64 = 6000;
const WATCH_RADIUS: i32 = 16;
const RAIDER: &str = "minecraft:pillager";
const RAIDER_DISTANCE: i32 = 8;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Trip {
    pub hour_tick: u64,
    /// #911: it went out by cargo pod.
    pub flown: bool,
    /// #911: it waits at the Launch Tubes and does not set out on foot.
    pub by_pod: bool,
    pub roster: Vec<(ColonistId, String)>,
    pub eaten: u32,
    pub spoiled: u32,
    pub hungry: bool,
    pub loot: BTreeMap<String, u32>,
    pub injured: Vec<String>,
    pub dead: Vec<String>,
    pub returned_tick: u64,
    /// Where the leader last had the party; `None` until they first met.
    pub at: Option<Pos>,
    /// Where a led party set out from, and is put back when it goes home alone.
    pub muster: Option<Pos>,
    pub lost_since: Option<u64>,
    pub recall: bool,
    /// Set while raiders hold the party on the road.
    pub ambush: Option<Ambush>,
    /// The goods of a returned party still wait to go into the stockpile.
    pub unload: bool,
    /// They found no room so far; the loot is among them.
    pub waiting: bool,
    /// Where each follower of a led party was last seen, by entity uuid.
    pub seen: Vec<(u128, Pos)>,
    /// Followers still to be brought home.
    pub stranded: Vec<Straggler>,
    /// The open stall of a led trading party at its market.
    pub stall: Option<Stall>,
    /// Members and pack animals that are out of the world with a party gone alone.
    pub stowed: Vec<Stowed>,
    /// The site of a party caught on the road alone.
    pub battle: Option<Battle>,
    /// Each member's arms and armour as last seen.
    pub kit: Vec<Kit>,
    /// The items in the cargo that the weapon data calls weapons.
    pub arms: std::collections::BTreeSet<String>,
    /// Pack animals wearing a chest we put on them.
    pub bagged: Vec<u128>,
    /// The captive this party freed and is bringing home.
    pub freed: Option<u32>,
    /// When a packing party's assembly point was last tried for a way to it.
    #[serde(skip)]
    pub looked: u64,
}

/// A colonist or pack animal whose entity the game keeps until it is put back.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Stowed {
    pub uuid: u128,
    /// None for a pack animal.
    pub colonist: Option<ColonistId>,
}

/// A colonist or pack animal that has to be brought home.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Straggler {
    pub uuid: u128,
    /// None for a pack animal.
    pub colonist: Option<ColonistId>,
    pub last: Pos,
    /// Whether this straggler's chunk is force-loaded by us.
    pub held: bool,
    /// The next tick something is done about it.
    pub until: u64,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Ambush {
    /// Where the raiders of a led party were met; an autonomous party fights off the map.
    pub site: Option<Pos>,
}

pub(crate) fn tick(camp: &mut Camp, w: &dyn World, now: u64) {
    let away: Vec<CaravanId> = camp
        .caravans
        .iter()
        .filter(|c| c.mode == TravelMode::Autonomous && c.state.is_away())
        .map(|c| c.id)
        .collect();
    for id in away {
        let Some(idx) = camp.caravans.iter().position(|c| c.id == id) else {
            continue;
        };
        let mut caravan = camp.caravans[idx].clone();
        advance(camp, &mut caravan, w, now);
        camp.caravans[idx] = caravan;
    }
    prune(camp);
}

/// Player-led parties: the rest of their trip is walked in the world.
pub(crate) fn lead(camp: &mut Camp, w: &mut dyn World, now: u64) {
    let led: Vec<CaravanId> = camp
        .caravans
        .iter()
        .filter(|c| matches!(c.mode, TravelMode::PlayerLed { .. }) && c.state.is_away())
        .map(|c| c.id)
        .collect();
    for id in led {
        let Some(idx) = camp.caravans.iter().position(|c| c.id == id) else {
            continue;
        };
        let mut caravan = camp.caravans[idx].clone();
        accompany(camp, &mut caravan, w, now);
        camp.caravans[idx] = caravan;
    }
    for idx in 0..camp.caravans.len() {
        if camp.caravans[idx].state.is_away() {
            caravan_gear::note_kit(camp, idx, w);
        }
    }
    caravan_gear::saddlebags(camp, w);
    for idx in 0..camp.caravans.len() {
        let c = &camp.caravans[idx];
        if c.mode != TravelMode::Autonomous || !c.state.is_away() {
            continue;
        }
        let mut caravan = c.clone();
        stow_party(camp, &mut caravan, w);
        camp.caravans[idx] = caravan;
    }
    for idx in 0..camp.caravans.len() {
        if camp.caravans[idx].trip.battle.is_none() {
            continue;
        }
        let mut caravan = camp.caravans[idx].clone();
        caravan_battle::step(camp, &mut caravan, w, now);
        camp.caravans[idx] = caravan;
    }
    let mut restored = Vec::new();
    for idx in 0..camp.caravans.len() {
        let c = &camp.caravans[idx];
        if c.trip.stranded.is_empty() {
            continue;
        }
        let mut caravan = c.clone();
        restored.extend(bring_home(camp, &mut caravan, w, now));
        camp.caravans[idx] = caravan;
    }
    // The entity comes back as it left; the body may have changed on the road.
    for id in restored {
        if let Some(i) = camp.index(id) {
            camp.sync_body(i, w, now);
        }
    }
    unload(camp, w, now);
    super::caravan_rescue::clear_sites(camp, w);
    prune(camp);
}

fn accompany(camp: &mut Camp, c: &mut Caravan, w: &mut dyn World, now: u64) {
    let TravelMode::PlayerLed { player_uuid } = c.mode else {
        return;
    };
    muster(camp, c);
    note_deaths(camp, c);
    let party = living(camp, c);
    if party.is_empty() {
        finish(camp, c, now);
        return;
    }
    if c.trip.muster.is_none() {
        c.trip.muster = w.colonist_pos(camp.colonists[party[0]].id).map(block_of);
    }
    remember(camp, c, w, &party);
    for _ in 0..MAX_HOURS_PER_PASS {
        let next_hour = c.trip.hour_tick.saturating_add(HOUR);
        if next_hour > now {
            break;
        }
        c.trip.hour_tick = next_hour;
        hour(camp, c, &*w, next_hour);
        road_ambush(camp, c, w, next_hour);
    }
    if c.trip.recall && c.trip.ambush.is_none() {
        send_home(camp, c, now);
        return;
    }
    let leader = w.player_pos(player_uuid).map(block_of);
    let left = leader.is_none_or(|at| {
        party.iter().any(|&i| {
            let id = camp.colonists[i].id;
            !camp.rt.downed.contains(&id)
                && w.colonist_pos(id)
                    .is_none_or(|p| distance_2d(block_of(p), at) > LEFT_BEHIND)
        })
    });
    let Some(at) = leader.filter(|_| !left) else {
        // Before the first meeting the party just waits.
        if c.trip.at.is_some()
            && now.saturating_sub(*c.trip.lost_since.get_or_insert(now)) >= LEFT_GRACE
        {
            match c.trip.ambush.and_then(|a| a.site) {
                // While someone is still at the fight, the party stays until it is won.
                Some(site) if party.iter().any(|&i| stands_at(camp, w, i, site)) => {
                    if !raiders_left(camp, w, site) {
                        ambush_won(camp, c, now);
                    }
                }
                _ => send_home(camp, c, now),
            }
        }
        return;
    };
    c.trip.lost_since = None;
    c.trip.at = Some(at);
    for creature in w.creatures(at, WATCH_RADIUS) {
        if camp.is_threat(&creature) && !camp.rt.threats.iter().any(|t| t.handle == creature.handle)
        {
            camp.rt.threats.push(creature);
        }
    }
    let post = c.trip.ambush.and_then(|a| a.site);
    for &animal in &c.animals {
        w.escort_animal(animal, centre(post.unwrap_or(at)), false);
    }
    if let Some(site) = post {
        if raiders_left(camp, w, site) || !party.iter().any(|&i| stands_at(camp, w, i, site)) {
            return;
        }
        ambush_won(camp, c, now);
    }
    if c.state == CaravanState::Outbound && distance_2d(at, c.destination) <= SITE_REACH && !super::caravan_rescue::guarded(camp, c, w) {
        c.record(now, Event::Arrived, String::new());
        if !super::caravan_trade::arrive_led(camp, c, now) {
            resolve(camp, c, &*w, now);
            c.state = CaravanState::Returning;
            // Who missed the dormant ark is fetched, however far behind they lie.
            if super::endgame::boarded(c) && !(living(camp, c).is_empty() && c.animals.is_empty()) {
                send_home(camp, c, now);
            }
        }
    } else if c.state == CaravanState::AtSite
        && distance_2d(at, c.destination) > SITE_REACH * 2.0
    {
        // Leading the party away ends the trade.
        c.trip.stall = None;
        c.state = CaravanState::Returning;
    } else if c.state == CaravanState::Returning && distance_2d(at, camp.center) <= camp.radius.max(16) as f32 {
        // A downed member can lie far behind a party that is home.
        let near = camp.radius.max(16) as f32 + LEFT_BEHIND;
        let behind: Vec<usize> = party
            .iter()
            .copied()
            .filter(|&i| {
                w.colonist_pos(camp.colonists[i].id)
                    .is_none_or(|p| distance_2d(block_of(p), camp.center) > near)
            })
            .collect();
        strand(camp, c, &behind, &[]);
        finish(camp, c, now);
    }
}

fn stands_at(camp: &Camp, w: &dyn World, i: usize, site: Pos) -> bool {
    w.colonist_pos(camp.colonists[i].id)
        .is_some_and(|p| distance_2d(block_of(p), site) <= (WATCH_RADIUS * 2) as f32)
}

fn raiders_left(camp: &Camp, w: &dyn World, site: Pos) -> bool {
    w.creatures(site, WATCH_RADIUS * 2)
        .iter()
        .any(|cr| cr.kind == RAIDER && camp.is_threat(cr))
}

fn remember(camp: &Camp, c: &mut Caravan, w: &dyn World, party: &[usize]) {
    let mut now_at = Vec::new();
    for &i in party {
        let who = &camp.colonists[i];
        if let Some(p) = w.colonist_pos(who.id) {
            now_at.push((who.uuid, block_of(p)));
        }
    }
    for &animal in &c.animals {
        if let Some(p) = w.animal_pos(animal) {
            now_at.push((animal, block_of(p)));
        }
    }
    for (uuid, at) in now_at {
        match c.trip.seen.iter_mut().find(|s| s.0 == uuid) {
            Some(s) => s.1 = at,
            None => c.trip.seen.push((uuid, at)),
        }
    }
}

/// Queues these members and pack animals to be brought back to where the party set out.
fn strand(camp: &Camp, c: &mut Caravan, members: &[usize], animals: &[u128]) {
    let home = c.trip.muster.unwrap_or(c.assembly);
    let seen = |uuid: u128| c.trip.seen.iter().find(|s| s.0 == uuid).map(|s| s.1);
    let straggler = |uuid, colonist, last| Straggler {
        uuid,
        colonist,
        last,
        held: false,
        until: 0,
    };
    let mut stranded = Vec::new();
    for &i in members {
        let who = &camp.colonists[i];
        stranded.push(straggler(who.uuid, Some(who.id), seen(who.uuid).unwrap_or(home)));
    }
    for &animal in animals {
        let row = camp.herd.iter().find(|h| h.uuid == animal).map(|h| h.pos);
        stranded.push(straggler(animal, None, seen(animal).or(row).unwrap_or(home)));
    }
    c.trip.stranded.extend(stranded);
}

/// A straggler that no longer needs bringing home: dead, forgotten, or away again.
/// One the game keeps is put back even when dead, so the death happens in the world.
fn gone(camp: &Camp, id: CaravanId, s: &Straggler, stowed: bool) -> bool {
    match s.colonist {
        Some(who) => camp.index(who).is_none_or(|i| {
            let c = &camp.colonists[i];
            !stowed
                && (c.body.death().is_some() || c.on_caravan.is_some_and(|other| other != id))
        }),
        None => {
            !stowed
                && (!camp.herd.iter().any(|h| h.uuid == s.uuid)
                    || camp
                        .caravans
                        .iter()
                        .any(|o| o.id != id && o.state.is_active() && o.animals.contains(&s.uuid)))
        }
    }
}

fn keep_stowed(c: &mut Caravan, uuid: u128, colonist: Option<ColonistId>) {
    if !c.trip.stowed.iter().any(|s| s.uuid == uuid) {
        c.trip.stowed.push(Stowed { uuid, colonist });
    }
}

/// Takes the members and pack animals of a party gone alone out of the world (#86).
pub(super) fn stow_party(camp: &Camp, c: &mut Caravan, w: &mut dyn World) {
    // They are fighting at the battle site.
    if c.trip.battle.as_ref().is_some_and(|b| b.live) {
        return;
    }
    let party = living(camp, c);
    if c.trip.muster.is_none() {
        // They come back where the one nearest the border stood.
        c.trip.muster = party
            .iter()
            .filter_map(|&i| w.colonist_pos(camp.colonists[i].id).map(block_of))
            .min_by_key(|&p| manhattan(p, c.assembly));
    }
    let members = party
        .iter()
        .map(|&i| (camp.colonists[i].uuid, Some(camp.colonists[i].id)));
    let all: Vec<_> = members
        .chain(c.animals.iter().map(|&a| (a, None)))
        .collect();
    for (uuid, colonist) in all {
        // A straggler is taken by `bring_home`, which also lets its chunk go.
        if !c.trip.stranded.iter().any(|s| s.uuid == uuid) && w.stow_entity(uuid) {
            keep_stowed(c, uuid, colonist);
        }
    }
}

/// Queues everyone the game keeps for this party to be put back at home.
fn queue_stowed(c: &mut Caravan) {
    let home = c.trip.muster.unwrap_or(c.assembly);
    for s in &c.trip.stowed {
        if !c.trip.stranded.iter().any(|x| x.uuid == s.uuid) {
            c.trip.stranded.push(Straggler {
                uuid: s.uuid,
                colonist: s.colonist,
                last: home,
                held: false,
                until: 0,
            });
        }
    }
}

/// Moves followers home: at once when loaded, else after loading the chunk each was last seen in.
/// Those of a party still on the road alone are taken out of the world instead.
/// Returns the colonists whose entity was put back.
fn bring_home(camp: &Camp, c: &mut Caravan, w: &mut dyn World, now: u64) -> Vec<ColonistId> {
    let home = c.trip.muster.unwrap_or(c.assembly);
    let away = c.mode == TravelMode::Autonomous && c.state.is_away();
    let mut restored = Vec::new();
    let mut waiting = Vec::new();
    let mut release = Vec::new();
    for mut s in std::mem::take(&mut c.trip.stranded) {
        let stowed = c.trip.stowed.iter().any(|x| x.uuid == s.uuid);
        let done = if gone(camp, c.id, &s, stowed) {
            true
        } else if away {
            if stowed {
                true
            } else if w.stow_entity(s.uuid) {
                keep_stowed(c, s.uuid, s.colonist);
                true
            } else {
                false
            }
        } else if stowed {
            let back = w.restore_entity(s.uuid, centre(home));
            if back {
                restored.extend(s.colonist);
            }
            back
        } else {
            match s.colonist {
                Some(who) => {
                    let loaded = w.colonist_pos(who).is_some();
                    if loaded {
                        w.place_colonist(who, centre(home));
                    }
                    loaded
                }
                None => {
                    let loaded = w.animal_pos(s.uuid).is_some();
                    if loaded {
                        w.escort_animal(s.uuid, centre(home), true);
                    }
                    loaded
                }
            }
        };
        if done {
            if !away {
                c.trip.stowed.retain(|x| x.uuid != s.uuid);
            }
            if s.held {
                release.push(s.last);
            }
            continue;
        }
        if now >= s.until {
            if s.held {
                w.hold_chunk(s.last, false);
                s.held = false;
                s.until = now + FETCH_AGAIN;
            } else {
                s.held = w.hold_chunk(s.last, true);
                s.until = now + if s.held { FETCH_WAIT } else { HOUR };
            }
        }
        waiting.push(s);
    }
    for at in release {
        // A chunk another straggler still waits in passes to it.
        match waiting
            .iter_mut()
            .find(|s| !s.held && chunk(s.last) == chunk(at))
        {
            Some(heir) => {
                heir.held = true;
                heir.until = now + FETCH_WAIT;
            }
            None => {
                w.hold_chunk(at, false);
            }
        }
    }
    c.trip.stranded = waiting;
    restored
}

/// Puts returned goods into the open stock, each lot as old as it is. What finds no room in a store waits
/// with the caravan; with no store at all it is dropped at the town hall.
fn unload(camp: &mut Camp, w: &mut dyn World, now: u64) {
    let hall = camp.hall.unwrap_or(camp.center);
    // A store is a stockpile container or the network, loaded, powered or not. Without one the goods go on the
    // ground, once everywhere a store could be has been looked at.
    let network = camp.hubbed() && camp.net.huts.iter().any(|t| t.standing);
    let store = network || camp.net_access().is_some() || !camp.rt.stockpiles.is_empty();
    if store && !home_open(camp, w) || !store && (!camp.rt.stores_seen || w.block(hall) == BlockView::Unloaded) {
        return;
    }
    let resting = camp.rt.caravan.unload_at.is_some_and(|t| now < t && t - now <= UNLOAD_RETRY);
    for idx in 0..camp.caravans.len() {
        let c = &mut camp.caravans[idx];
        if !c.trip.unload || resting && c.trip.waiting {
            continue;
        }
        let first = !c.trip.waiting;
        let mut goods = std::mem::take(&mut c.cargo);
        // The report keeps showing the loot, so it joins the goods only once.
        for (item, &n) in c.trip.loot.iter().filter(|_| first) {
            *goods.entry(item.clone()).or_default() += n;
        }
        let mut lots = std::mem::take(&mut c.perishables);
        let (id, mut dropped) = (c.id, 0);
        let mut rest = BTreeMap::new();
        for (item, n) in goods {
            let mut held = lots.remove(&item).unwrap_or_default();
            let aged: u32 = held.iter().map(|l| l.n).sum();
            if aged < n {
                perish::merge_into(&mut held, vec![perish::Lot::fresh(n - aged, now, 0)]);
            }
            let mut left = n;
            for p in camp.open_stock(w, &item) {
                if left == 0 {
                    break;
                }
                let given = camp.put_stock(w, p, &item, left);
                if given == 0 {
                    continue;
                }
                left -= given;
                camp.rt.drops_landed = true;
                let moved = perish::take_oldest(&mut held, given);
                if !camp.is_terminal(p) {
                    camp.ledger.put(p, &item, moved, now);
                }
            }
            // With no store at all the goods go on the ground; what the world refuses waits like the rest.
            if left > 0 && !store {
                let landed = w.stock_spill(hall, &item, left).min(left);
                dropped += landed;
                left -= landed;
            }
            if left > 0 {
                if perish::tracked_item(&item) {
                    lots.insert(item.clone(), held);
                }
                rest.insert(item, left);
            }
        }
        lots.retain(|item, _| rest.contains_key(item));
        let waits = !rest.is_empty();
        let c = &mut camp.caravans[idx];
        (c.cargo, c.perishables) = (rest, lots);
        (c.trip.unload, c.trip.waiting) = (waits, waits);
        if waits {
            let note = waits_line(c);
            camp.rt.caravan.unload_at = Some(now + UNLOAD_RETRY);
            if first && store {
                camp.rt.jail.notes.push(note);
            }
        }
        if dropped > 0 {
            camp.rt.jail.notes.push(line!(
                "message.foundry_settlements.expedition_goods_dropped",
                "Expedition #%s: %s items could not be stored and lie at the town hall.",
                id,
                dropped
            ));
        }
    }
}

pub(super) fn waits_line(c: &Caravan) -> super::Line {
    line!("message.foundry_settlements.caravan_goods_wait", "The goods of expedition #%s wait for a stockpile with room that the settlement may use.", c.id)
}

fn road_ambush(camp: &mut Camp, c: &mut Caravan, w: &mut dyn World, at: u64) {
    let Some(site) = c.trip.at else {
        return;
    };
    let mut rng = Rng::new(at ^ u64::from(c.id).wrapping_mul(0x94D0_49BB_1331_11EB));
    if c.trip.ambush.is_some() || !rng.chance(ambush_chance(camp)) {
        return;
    }
    let spot = [site[0] + RAIDER_DISTANCE, site[1], site[2]];
    if w.spawn_raiders(spot, 2 + (rng.next_u64() % 3) as u32) == 0 {
        return;
    }
    ambushed(camp, c, Some(site), at);
}

fn ambush_chance(camp: &Camp) -> f32 {
    AMBUSH_CHANCE * camp.rt.rules.caravan_ambush_chance_percent.max(0) as f32 / 100.0
}

fn ambushed(camp: &mut Camp, c: &mut Caravan, site: Option<Pos>, at: u64) {
    c.trip.ambush = Some(Ambush { site });
    c.record(at, Event::Ambush, String::new());
    camp.rt.jail.notes.push(line!(
        "message.foundry_settlements.caravan_ambushed",
        "Expedition #%s has been ambushed and cannot move until it wins the fight.",
        c.id
    ));
}

pub(super) fn ambush_won(camp: &mut Camp, c: &mut Caravan, at: u64) {
    c.trip.ambush = None;
    c.record(at, Event::AmbushWon, String::new());
    camp.rt.jail.notes.push(line!(
        "message.foundry_settlements.caravan_ambush_won",
        "Expedition #%s has beaten off its ambush.",
        c.id
    ));
}

/// One abstract round of an autonomous party's fight.
fn skirmish(camp: &mut Camp, c: &mut Caravan, rng: &mut Rng, at: u64) {
    if fight(camp, c, rng, AMBUSH_THREAT, at) && !living(camp, c).is_empty() {
        ambush_won(camp, c, at);
    }
}

fn centre(p: Pos) -> [f64; 3] {
    [
        f64::from(p[0]) + 0.5,
        f64::from(p[1]),
        f64::from(p[2]) + 0.5,
    ]
}

fn send_home(camp: &mut Camp, c: &mut Caravan, now: u64) {
    let from = c.trip.at.unwrap_or(c.origin);
    let whole = distance_2d(c.origin, c.destination).max(1.0);
    let share = (distance_2d(from, c.origin) / whole).min(1.0);
    let left = ((c.travel_ticks as f32 * share) as u64).max(MIN_TRAVEL_TICKS);
    c.mode = TravelMode::Autonomous;
    c.state = CaravanState::Returning;
    c.eta_tick = now.saturating_add(left);
    c.trip.hour_tick = now;
    c.trip.recall = false;
    c.trip.stall = None;
    c.record(now, Event::SentHome, String::new());
    let party = living(camp, c);
    for &i in &party {
        camp.abort(i);
    }
    // Nobody was ever seen leaving, so nobody has to be moved back.
    if c.trip.muster.is_some() {
        let animals = c.animals.clone();
        strand(camp, c, &party, &animals);
    }
}

/// Whether a stockpile is loaded or the network answers, so goods can go in.
fn home_open(camp: &Camp, w: &dyn World) -> bool {
    camp.net_access().is_some() || camp.rt.stockpiles.iter().any(|&p| w.container(p).is_some())
}

/// Whether every place a store of this camp could be is loaded: stockpile zones, warehouses, ice boxes
/// and the ground round the hall that the scan looks through.
pub(super) fn stores_loaded(camp: &Camp, w: &dyn World) -> bool {
    let loaded = |p: Pos| w.block(p) != BlockView::Unloaded;
    let (c, r) = (camp.center, camp.radius.min(16));
    [-r, 0, r].iter().all(|&x| [-r, 0, r].iter().all(|&z| loaded([c[0] + x, c[1], c[2] + z])))
        && camp.zones.iter().filter(|z| z.kind == ZoneKind::Stockpile).all(|z| z.cells().all(loaded))
        && camp.workplaces.iter().filter(|wp| wp.building_id() == "warehouse").all(|wp| loaded(wp.station))
        && camp
            .orders
            .iter()
            .filter(|o| o.done && o.blueprint.building_id().as_deref() == Some("warehouse"))
            .all(|o| (0..o.blueprint.parts.len()).all(|k| loaded(o.part_pos(k))))
        && camp.freezer.boxes.iter().all(|b| loaded(b.pos))
}

fn muster(camp: &Camp, c: &mut Caravan) {
    if c.trip.roster.is_empty() {
        c.trip.roster = c
            .members
            .iter()
            .filter_map(|&m| camp.index(m).map(|i| (m, camp.colonists[i].name.clone())))
            .collect();
        c.trip.hour_tick = c.departed_tick;
    }
}

fn advance(camp: &mut Camp, c: &mut Caravan, w: &dyn World, now: u64) {
    muster(camp, c);
    for _ in 0..MAX_HOURS_PER_PASS {
        note_deaths(camp, c);
        if living(camp, c).is_empty() {
            finish(camp, c, now);
            return;
        }
        let next_hour = c.trip.hour_tick.saturating_add(HOUR);
        if c.trip.ambush.is_some() {
            if next_hour > now {
                return;
            }
            c.trip.hour_tick = next_hour;
            c.eta_tick = c.eta_tick.saturating_add(HOUR);
            hour(camp, c, w, next_hour);
        } else if c.state == CaravanState::AtSite {
            resolve(camp, c, w, c.eta_tick);
            c.state = CaravanState::Returning;
            c.eta_tick = c.eta_tick.saturating_add(c.travel_ticks);
        } else if next_hour <= now.min(c.eta_tick) {
            c.trip.hour_tick = next_hour;
            hour(camp, c, w, next_hour);
        } else if c.eta_tick > now {
            return;
        } else if c.state == CaravanState::Outbound {
            c.state = CaravanState::AtSite;
            c.record(c.eta_tick, Event::Arrived, String::new());
        } else {
            // Home with or without a stockpile: `unload` sees to the goods.
            finish(camp, c, now);
            return;
        }
    }
}

pub(super) fn living(camp: &Camp, c: &Caravan) -> Vec<usize> {
    c.members
        .iter()
        .filter_map(|&m| camp.index(m))
        .filter(|&i| camp.colonists[i].body.death().is_none())
        .collect()
}

fn note_deaths(camp: &Camp, c: &mut Caravan) {
    for (id, name) in &c.trip.roster {
        let dead = camp
            .index(*id)
            .is_none_or(|i| camp.colonists[i].body.death().is_some());
        if dead && !c.trip.dead.contains(name) {
            c.trip.dead.push(name.clone());
        }
    }
}

fn hour(camp: &mut Camp, c: &mut Caravan, w: &dyn World, at: u64) {
    let mut rng = Rng::new(
        at ^ u64::from(c.id).wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ c.formed_tick.rotate_left(32),
    );
    spoil(c, at);
    // In the air there is no road: no meals, ambushes, delays or traders.
    if c.trip.flown && c.state == CaravanState::Outbound {
        tend(camp, c);
        return;
    }
    eat(camp, c, at);
    tend(camp, c);
    // A led party meets its dangers in the world.
    if matches!(c.mode, TravelMode::PlayerLed { .. }) {
        return;
    }
    if c.trip.ambush.is_some() {
        // A fight going on in the world is not also rolled here.
        if !c.trip.battle.as_ref().is_some_and(|b| b.live) {
            skirmish(camp, c, &mut rng, at);
        }
        return;
    }
    if rng.chance(ambush_chance(camp)) {
        ambushed(camp, c, None, at);
        caravan_battle::caught(camp, c, at);
        if !caravan_battle::watched(c, w) {
            skirmish(camp, c, &mut rng, at);
        }
        if c.trip.ambush.is_some() {
            return;
        }
    }
    if rng.chance(DELAY_CHANCE) {
        c.eta_tick = c.eta_tick.saturating_add(HOUR);
        c.record(at, Event::Delay, String::new());
    }
    if rng.chance(INJURY_CHANCE) {
        let party = living(camp, c);
        if !party.is_empty() {
            let i = party[(rng.next_u64() % party.len() as u64) as usize];
            hurt(camp, c, i, &mut rng, 3.0, at);
        }
    }
    if rng.chance(TRADER_CHANCE) && buy(c) {
        stow(c, "minecraft:bread", 3, at);
        c.record(at, Event::Trader, String::new());
    }
}

fn buy(c: &mut Caravan) -> bool {
    for purse in [&mut c.trip.loot, &mut c.cargo] {
        if purse.get(SILVER).is_some_and(|&n| n >= TRADER_PRICE) {
            take(purse, SILVER, TRADER_PRICE);
            return true;
        }
    }
    false
}

pub(crate) fn take(counts: &mut BTreeMap<String, u32>, item: &str, n: u32) {
    if let Some(have) = counts.get_mut(item) {
        *have = have.saturating_sub(n);
        if *have == 0 {
            counts.remove(item);
        }
    }
}

pub(crate) fn stow(c: &mut Caravan, item: &str, n: u32, at: u64) {
    *c.cargo.entry(item.to_owned()).or_default() += n;
    if perish::tracked_item(item) {
        perish::merge_into(
            c.perishables.entry(item.to_owned()).or_default(),
            vec![perish::Lot::fresh(n, at, 0)],
        );
    }
}

fn spoil(c: &mut Caravan, at: u64) {
    let mut ledger = perish::BoxLedger::new([0, 0, 0], at);
    std::mem::swap(&mut ledger.lots, &mut c.perishables);
    let roofed = super::deteriorate::Site {
        roofed: true,
        ..Default::default()
    };
    let (spoiled, _) = ledger.advance(TRAIL_TEMP_C, roofed, HOUR);
    std::mem::swap(&mut ledger.lots, &mut c.perishables);
    for s in spoiled {
        let packed = c.cargo.get(&s.item).copied().unwrap_or(0).min(s.n);
        take(&mut c.cargo, &s.item, packed);
        take(&mut c.trip.loot, &s.item, s.n - packed);
        c.trip.spoiled += s.n;
        c.record(at, Event::Spoiled, s.item);
    }
}

fn days_left(c: &Caravan, item: &str) -> f32 {
    let Some(days) = perish::rot_days(item) else {
        return f32::INFINITY;
    };
    let oldest = c
        .perishables
        .get(item)
        .map_or(0.0, |lots| lots.iter().map(|l| l.rot).fold(0.0, f32::max));
    (1.0 - oldest) * days
}

fn eat(camp: &mut Camp, c: &mut Caravan, at: u64) {
    let per_hour = food::hunger_per_tick(&camp.rt.rules) * HOUR as f32;
    let rebalance = camp.rt.rules.food_rebalance;
    let saturation = super::research_effects::saturation_mult(camp);
    // A led colonist's hunger already drains in the colony step.
    let per_hour = if c.mode == TravelMode::Autonomous {
        per_hour
    } else {
        0.0
    };
    // What the courier is to hand over is nobody's meal.
    let due = match c.purpose {
        Purpose::Delivery { quest } => super::quests::goods_due(camp, quest),
        _ => None,
    };
    for i in living(camp, c) {
        let drain = per_hour * camp.colonists[i].hunger_mult();
        camp.colonists[i].hunger = (camp.colonists[i].hunger - drain).max(0.0);
        let next = c
            .cargo
            .iter()
            .filter(|(k, n)| due.as_ref().is_none_or(|(item, due)| *k != item || *n > due))
            .map(|(k, _)| k)
            .filter(|k| food::colonist_nutrition(k, rebalance).is_some())
            .min_by(|a, b| days_left(c, a).total_cmp(&days_left(c, b)))
            .cloned();
        let Some(item) = next else {
            if !c.trip.hungry && camp.colonists[i].hunger < 25.0 {
                c.trip.hungry = true;
                c.record(at, Event::Hungry, String::new());
            }
            continue;
        };
        let gain = food::colonist_hunger_gain(&item, rebalance, saturation);
        if camp.colonists[i].hunger + gain <= 100.0 {
            camp.colonists[i].hunger += gain;
            take(&mut c.cargo, &item, 1);
            if let Some(lots) = c.perishables.get_mut(&item) {
                perish::take_oldest(lots, 1);
            }
            c.trip.eaten += 1;
        }
    }
}

fn tend(camp: &mut Camp, c: &mut Caravan) {
    let party = living(camp, c);
    let min_skill = camp.rt.rules.self_tend_min_skill.max(0) as u32;
    for &i in &party {
        let policy = camp.medicine_policy_of(&camp.colonists[i]);
        if policy == MedicinePolicy::NoCare || camp.colonists[i].body.needing_tend().is_empty() {
            continue;
        }
        // The most skilled member on their feet tends; another wins a tie with the patient.
        // A patient below the self-tend gate leaves it to the next best member.
        let best = |own_allowed: bool| {
            party
                .iter()
                .copied()
                .filter(|&j| !camp.colonists[j].body.capacities().is_downed() && !camp.colonists[j].incapable(Work::Doctor))
                .filter(|&j| own_allowed || j != i)
                .max_by_key(|&j| (camp.colonists[j].skill(Work::Doctor), j != i))
        };
        let gated = camp.colonists[i].skill(Work::Doctor) < min_skill;
        let Some(doctor) = best(!gated).or_else(|| best(true)) else {
            // Nobody who can care for others: they stop their own bleeding.
            if !camp.colonists[i].body.capacities().is_downed() {
                camp.colonists[i].body.bandage();
            }
            continue;
        };
        let skill = camp.colonists[doctor].skill(Work::Doctor);
        let own = doctor == i;
        if own && skill < min_skill {
            camp.colonists[i].body.bandage();
            continue;
        }
        let wounds = if own {
            super::self_tend::own_wounds(&camp.colonists[i].body)
        } else {
            camp.colonists[i].body.needing_tend()
        };
        // The patient's medicine rule holds on the road too.
        let carried = |m: &str| if is_pack_medicine(m) { c.cargo.get(m).copied().unwrap_or(0) } else { 0 };
        let pick = choose_medicine_for(&camp.colonists[i].body, policy, &carried);
        let carried = pick.and_then(|p| p.item);
        let medicine = pick.map_or(Medicine::None, |p| p.medicine);
        let ctx = TendCtx {
            self_tend: own,
            ..Default::default()
        };
        let who = &mut camp.colonists[i];
        let mut tended = false;
        for w in wounds {
            // An attack needs a doctor at a bedside.
            if w.injury != super::heart_attack::CARDIAC {
                tended |= who
                    .body
                    .tend(&mut who.body_rng, w.part, w.injury, skill, medicine, ctx)
                    .is_some();
            }
        }
        if let Some(item) = carried.filter(|_| tended) {
            take(&mut c.cargo, item, 1);
            if let Some(lots) = c.perishables.get_mut(item) {
                perish::take_oldest(lots, 1);
            }
        }
    }
}

fn strength(camp: &Camp, c: &Caravan) -> f32 {
    caravan_gear::strength(camp, c, &living(camp, c))
}

fn hurt(camp: &mut Camp, c: &mut Caravan, i: usize, rng: &mut Rng, amount: f32, at: u64) {
    camp.colonists[i].body.damage(rng, amount, Damage::Cut);
    let name = camp.colonists[i].name.clone();
    c.record(at, Event::Injury, name.clone());
    if !c.trip.injured.contains(&name) {
        c.trip.injured.push(name);
    }
}

/// Returns whether the party held the field.
pub(super) fn fight(camp: &mut Camp, c: &mut Caravan, rng: &mut Rng, threat: f32, at: u64) -> bool {
    let strength = strength(camp, c);
    let risk = threat / (threat + strength);
    for i in living(camp, c) {
        if rng.chance(risk) {
            let amount = 4.0 + 8.0 * rng.f32();
            hurt(camp, c, i, rng, amount, at);
        }
    }
    note_deaths(camp, c);
    rng.chance(1.0 - risk * 0.5)
}

fn resolve(camp: &mut Camp, c: &mut Caravan, w: &dyn World, at: u64) {
    let mut rng = Rng::new(at ^ u64::from(c.id).wrapping_mul(0xBF58_476D_1CE4_E5B9));
    if let Purpose::PeaceTalks { faction } = c.purpose {
        if let Some(&i) = living(camp, c).first() {
            super::peace_talks::conclude(camp, i, faction, rng.next_u64(), at);
        }
        c.record(at, Event::Visited, String::new());
        return;
    }
    if let Purpose::Delivery { quest } = c.purpose {
        c.record(at, Event::Visited, String::new());
        let due = super::quests::goods_due(camp, quest).filter(|(item, n)| c.cargo.get(item).is_some_and(|have| have >= n));
        if let Some((item, n)) = due.filter(|_| !living(camp, c).is_empty()) {
            take(&mut c.cargo, &item, n);
            if let Some(lots) = c.perishables.get_mut(&item) {
                perish::take_oldest(lots, n);
            }
            super::quests::delivered(camp, quest, at);
        }
        return;
    }
    if c.purpose == Purpose::DormantArk {
        super::endgame::board(camp, c, w, at);
        return;
    }
    if let Purpose::Rescue { captive_id } = c.purpose {
        super::caravan_rescue::resolve(camp, c, captive_id, &mut rng, at);
        return;
    }
    if c.purpose.is_trade() {
        let party = living(camp, c);
        c.record(at, Event::Visited, String::new());
        super::caravan_trade::settle(camp, c, &party, at);
        return;
    }
    let Purpose::Expedition { kind, .. } = c.purpose else {
        c.record(at, Event::Visited, String::new());
        return;
    };
    let (threat, table): (f32, &[(&str, u32)]) = match kind {
        ExpeditionKind::Scout => (0.5, &[]),
        ExpeditionKind::Resource => (
            1.0,
            &[
                ("minecraft:coal", 8),
                ("minecraft:raw_iron", 6),
                ("minecraft:cobblestone", 16),
            ],
        ),
        ExpeditionKind::Event => (2.0, &[(SILVER, 40), ("minecraft:bread", 4)]),
        ExpeditionKind::Ruins => (3.0, &[(SILVER, 60), ("minecraft:iron_ingot", 6)]),
    };
    let won = c.mode != TravelMode::Autonomous || fight(camp, c, &mut rng, threat, at);
    let party = living(camp, c);
    if !won || party.is_empty() {
        c.record(at, Event::Repelled, String::new());
        return;
    }
    let mut free = party_capacity(camp, &c.members, &c.animals, None) - total_load(&c.cargo, 0);
    for &(item, each) in table {
        let want = each * party.len() as u32;
        let count = want.min((free / item_weight(item)).max(0.0) as u32);
        if count == 0 {
            continue;
        }
        free -= item_weight(item) * count as f32;
        *c.trip.loot.entry(item.to_owned()).or_default() += count;
        if perish::tracked_item(item) {
            perish::merge_into(
                c.perishables.entry(item.to_owned()).or_default(),
                vec![perish::Lot::fresh(count, at, 0)],
            );
        }
    }
    c.record(at, Event::Loot, String::new());
}

fn finish(camp: &mut Camp, c: &mut Caravan, now: u64) {
    note_deaths(camp, c);
    let survivors = living(camp, c);
    c.trip.unload = !survivors.is_empty();
    c.trip.stall = None;
    c.trip.ambush = None;
    for i in survivors.iter().copied() {
        camp.abort(i);
        camp.colonists[i].on_caravan = None;
        camp.gain(i, Work::Haul, super::caravan::XP_PACK_CARAVAN, now);
    }
    queue_stowed(c);
    super::caravan_rescue::come_home(camp, c, !survivors.is_empty());
    c.state = CaravanState::Returned;
    c.trip.returned_tick = now;
    c.record(now, Event::Returned, String::new());
    camp.chronicle_add(What::Caravan, format!("#{}", c.id), now);
    camp.rt.jail.notes.push(if super::endgame::boarded(c) {
        line!(
            "message.foundry_settlements.expedition_boarded",
            "Expedition #%s woke the dormant ark and left the world with it.",
            c.id
        )
    } else if survivors.is_empty() {
        line!(
            "message.foundry_settlements.expedition_lost",
            "Expedition #%s was lost.",
            c.id
        )
    } else {
        line!(
            "message.foundry_settlements.expedition_returned",
            "Expedition #%s has returned. Its report is in the caravan window.",
            c.id
        )
    });
    camp.rt.replan = true;
}

fn prune(camp: &mut Camp) {
    // A report stays while its goods or its people are still on the way.
    let settled = |c: &Caravan| {
        c.state == CaravanState::Returned
            && !c.trip.unload
            && c.trip.stranded.is_empty()
            && c.trip.stowed.is_empty()
            && c.trip.battle.is_none()
            && c.trip.bagged.is_empty()
    };
    camp.caravans.retain(|c| !(settled(c) && c.cancelled()));
    let mut extra = camp
        .caravans
        .iter()
        .filter(|c| settled(c))
        .count()
        .saturating_sub(REPORTS_KEPT);
    camp.caravans.retain(|c| {
        let drop = extra > 0 && settled(c);
        if drop {
            extra -= 1;
        }
        !drop
    });
}
