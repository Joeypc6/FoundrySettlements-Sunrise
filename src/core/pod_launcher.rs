//! #911 COMMS3: launch tubes send cargo pods, fuelled with volatile oil, to factions as gifts, to the player's own and
//! allied settlements, to open land, or carry a packed caravan. A pod never comes down on anyone else's land.

use serde::{Deserialize, Serialize};

use super::camp::{Camp, KnownState, standable};
use super::caravan::{self, CaravanId, CaravanState, Purpose, TravelMode, distance_2d, item_weight, total_load};
use super::claims::{self, Claim};
use super::comms::{Goods, MAX_COUNT, MAX_KINDS, add_goods, allied, goods_line};
use super::traders::{SILVER, ground, value};
use super::{Line, Pos, World, manhattan};
use crate::line;

pub const LAUNCH_TUBE: &str = "foundry_settlements:launch_tube";
pub const CARGO_POD: &str = "foundry_settlements:cargo_pod";
pub use super::animals::volatile_oil::VOLATILE_OIL as FUEL;

/// What one pod lifts, in the caravans' weight.
pub const POD_MASS: f32 = 150.0;
pub const COLONIST_MASS: f32 = 70.0;
pub const ANIMAL_MASS: f32 = 60.0;
/// Blocks one volatile oil carries one pod.
pub const BLOCKS_PER_FUEL: u32 = 100;
const LAUNCH_TICKS: u64 = 200;
/// Chunks kept free around a claim when a pod is aimed at open land.
const CLAIM_MARGIN: i32 = 1;
/// A caravan waits this close to a Launch Tube, in blocks along the axes.
const TUBE_REACH: u32 = 4;
/// How long a flight waits over land that does not load before it turns back.
pub const HOLDING: u64 = 1_200;
/// The most barrels one landing on open land leaves; what they do not hold flies back.
const MAX_BARRELS: usize = 8;
const BARREL: &str = "minecraft:barrel";

/// Where a load goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Dest {
    Faction(u8),
    Colony(u32),
    Land([i32; 2]),
}

/// Goods in the air; people and animals fly as their caravan.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Flight {
    pub dest: Dest,
    pub goods: Goods,
    pub lands: u64,
    /// It keeps the chunk below loaded.
    #[serde(default)]
    pub held: bool,
}

/// A launch a player asked for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Launch {
    Goods { dest: Dest, goods: Goods },
    Caravan(CaravanId),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cost {
    pub pods: u32,
    pub fuel: u32,
}

pub fn pods_for(mass: f32) -> u32 {
    ((mass / POD_MASS).ceil() as u32).max(1)
}

/// Volatile oil for one pod over `distance` blocks.
pub fn fuel_for(distance: f32) -> u32 {
    ((distance / BLOCKS_PER_FUEL as f32).ceil() as u32).max(1)
}

/// How far `fuel` carries one pod, up to the server's range.
pub fn range_of(fuel: u32, max_range: u32) -> u32 {
    fuel.saturating_mul(BLOCKS_PER_FUEL).min(max_range)
}

pub fn cost(mass: f32, distance: f32) -> Cost {
    let pods = pods_for(mass);
    Cost { pods, fuel: fuel_for(distance).saturating_mul(pods) }
}

pub fn flight_ticks(distance: f32) -> u64 {
    LAUNCH_TICKS + (distance / 4.0) as u64
}

/// What a faction counts a load as: silver as it is, goods by their value.
pub fn gift_value(goods: &Goods) -> u32 {
    goods.iter().map(|(item, &n)| if item == SILVER { n } else { value(item).unwrap_or(0).saturating_mul(n) }).fold(0, u32::saturating_add)
}

fn refuse_claim() -> Line {
    line!("message.foundry_settlements.pod_claim", "Pods never land on another settlement's land.")
}

impl Camp {
    fn pod_rules(&self, player: u128) -> Option<Line> {
        if !self.rt.rules.pods_enabled {
            return Some(line!("message.foundry_settlements.pod_off", "Cargo pods are turned off on this server."));
        }
        self.spend_refusal(player)
    }

    /// The nearest known inhabited place of `faction`.
    pub fn faction_base(&self, faction: u8) -> Option<[i32; 2]> {
        let away = |p: [i32; 2]| distance_2d(self.center, [p[0], 0, p[1]]);
        self.known.iter().filter(|k| k.faction == faction && k.state == KnownState::Inhabited).map(|k| k.pos).min_by(|a, b| away(*a).total_cmp(&away(*b)))
    }

    /// The place `dest` means, if this settlement may send there.
    pub fn pod_target(&self, dest: Dest) -> Result<[i32; 2], Line> {
        match dest {
            Dest::Faction(id) => {
                let f = self.factions.get(id).ok_or_else(|| line!("message.foundry_settlements.gift_nobody", "There is no such faction."))?;
                if f.locked() {
                    return Err(line!("message.foundry_settlements.faction_locked", "%s never changes its mind.", f.name.clone()));
                }
                self.faction_base(id).ok_or_else(|| line!("message.foundry_settlements.pod_no_base", "You know no settlement of %s.", f.name.clone()))
            }
            Dest::Colony(id) => {
                let found = self.rt.caravan.friends.iter().find(|f| f.colony == id);
                found.map(|f| f.pos).ok_or_else(|| line!("message.foundry_settlements.pod_not_friend", "Pods go to your own settlements and allied ones only."))
            }
            Dest::Land(at) => {
                let chunk = claims::chunk([at[0], 0, at[1]]);
                let taken = self.rt.caravan.claims.iter().any(|&(heart, r)| claims::within(claims::chunk(heart), chunk, r + CLAIM_MARGIN));
                if taken { Err(refuse_claim()) } else { Ok(at) }
            }
        }
    }

    fn check_flight(&self, mass: f32, distance: f32) -> Result<Cost, Line> {
        let tubes = self.rt.comms.launch_tubes.len() as u32;
        if tubes == 0 {
            return Err(no_tube());
        }
        let max = self.rt.rules.pod_max_range.max(0) as u32;
        if distance > range_of(fuel_for(distance), max) as f32 {
            return Err(line!("message.foundry_settlements.pod_too_far", "That is out of range (%s blocks at most).", max));
        }
        let away = self.caravans.iter().filter(|c| c.trip.flown && c.state == CaravanState::Outbound).count();
        if self.comms.flights.len() + away >= self.rt.rules.pod_max_flights.max(0) as usize {
            return Err(line!("message.foundry_settlements.pod_busy", "Too many of your pods are in the air."));
        }
        let cost = cost(mass, distance);
        if cost.pods > tubes {
            return Err(line!("message.foundry_settlements.pod_too_heavy", "That weighs %s; your Launch Tubes lift %s.", mass.ceil() as u32, (tubes as f32 * POD_MASS) as u32));
        }
        Ok(cost)
    }

    /// The pods and oil a load of goods needs to get there.
    pub fn pod_cost(&self, dest: Dest, goods: &Goods) -> Result<Cost, Line> {
        let fair = !goods.is_empty() && goods.len() <= MAX_KINDS && goods.values().all(|n| (1..=MAX_COUNT).contains(n));
        if !fair {
            return Err(line!("message.foundry_settlements.pod_empty", "Load something first."));
        }
        let to = self.pod_target(dest)?;
        if let Some(item) = goods.keys().find(|i| matches!(dest, Dest::Faction(_)) && *i != SILVER && value(i).unwrap_or(0) == 0) {
            return Err(line!("message.foundry_settlements.pod_unpriced", "Nobody pays for %s: take it out of the gift.", super::Arg::item(item)));
        }
        self.check_flight(total_load(goods, 0), distance_2d(self.center, [to[0], 0, to[1]]))
    }

    /// What a packed caravan weighs in the pods: people, animals, goods and silver.
    pub fn party_mass(&self, id: CaravanId) -> f32 {
        self.caravan(id).map_or(0.0, |c| c.members.len() as f32 * COLONIST_MASS + c.animals.len() as f32 * ANIMAL_MASS + total_load(&c.cargo, c.silver))
    }

    pub fn party_cost(&self, id: CaravanId) -> Result<Cost, Line> {
        let c = self.caravan(id).ok_or_else(|| caravan::CaravanError::NotFound(id).line())?;
        if c.mode != TravelMode::Autonomous {
            return Err(led());
        }
        if c.state == CaravanState::Packing && !c.trip.by_pod {
            return Err(line!("message.foundry_settlements.pod_not_held", "Tell the caravan to wait for pods first."));
        }
        if c.state != CaravanState::Packing || !c.is_packed() {
            return Err(caravan::CaravanError::NotPacked.line());
        }
        if !c.all_assembled() {
            return Err(gathering());
        }
        // An allied settlement is a claim by nature; any other place must be free land.
        if let Purpose::AllyTrade { colony } = c.purpose {
            self.pod_target(Dest::Colony(colony))?;
        } else {
            self.pod_target(Dest::Land([c.destination[0], c.destination[2]]))?;
        }
        self.check_flight(self.party_mass(id), distance_2d(c.origin, c.destination))
    }

    /// Queues a launch after checking the player's rights and the way there.
    pub fn ask_launch(&mut self, player: u128, launch: Launch) -> Result<Line, Line> {
        if let Some(why) = self.pod_rules(player) {
            return Err(why);
        }
        let cost = match &launch {
            Launch::Goods { dest, goods } => self.pod_cost(*dest, goods)?,
            Launch::Caravan(id) => self.party_cost(*id)?,
        };
        self.rt.comms.launches.push(launch);
        Ok(line!("message.foundry_settlements.pod_ready", "Launching. Cargo Pods: %s, volatile oil: %s.", cost.pods, cost.fuel))
    }
}

impl Camp {
    /// Has a packing caravan wait at the Launch Tubes for its launch, or leave on foot after all.
    pub fn hold_for_pods(&mut self, player: u128, id: CaravanId, wait: bool) -> Result<Line, Line> {
        if let Some(why) = if wait { self.pod_rules(player) } else { self.spend_refusal(player) } {
            return Err(why);
        }
        if wait && self.rt.comms.launch_tubes.is_empty() {
            return Err(no_tube());
        }
        let (center, radius) = (self.center, self.radius);
        let c = self.caravan_mut(id).ok_or_else(|| caravan::CaravanError::NotFound(id).line())?;
        if c.state != CaravanState::Packing {
            return Err(caravan::CaravanError::InvalidState(c.state).line());
        }
        if wait && c.mode != TravelMode::Autonomous {
            return Err(led());
        }
        if c.trip.by_pod != wait {
            c.trip.by_pod = wait;
            c.assembled.clear();
            c.assembly = caravan::assembly_point(center, radius, c.destination);
            self.rt.replan = true;
        }
        Ok(if wait {
            line!("message.foundry_settlements.pod_hold", "The caravan will wait at the Launch Tubes.")
        } else {
            line!("message.foundry_settlements.pod_walk", "The caravan will leave on foot.")
        })
    }

    pub(super) fn near_tubes(&self, w: &dyn World, who: super::ColonistId) -> bool {
        let at = w.colonist_pos(who).map(super::camp::block_of);
        at.is_some_and(|p| self.rt.comms.launch_tubes.iter().any(|&t| manhattan(p, t) <= caravan::ASSEMBLY_RADIUS))
    }

    /// Where a caravan gathers for its pods: standable ground beside a Launch Tube.
    pub(super) fn tube_stand(&self, w: &dyn World, now_at: Pos) -> Option<Pos> {
        let tubes = &self.rt.comms.launch_tubes;
        let close = |p: Pos| tubes.iter().any(|&t| manhattan(p, t) <= TUBE_REACH);
        if close(now_at) && standable(w, now_at) {
            return Some(now_at);
        }
        let around = |t: Pos| (-2..=2).flat_map(move |dx: i32| (-2..=2).flat_map(move |dz: i32| [0, -1, 1].map(move |dy| [t[0] + dx, t[1] + dy, t[2] + dz])));
        tubes.iter().flat_map(|&t| around(t)).find(|&p| close(p) && !tubes.iter().any(|t| (t[0], t[2]) == (p[0], p[2])) && standable(w, p))
    }
}

fn led() -> Line {
    line!("message.foundry_settlements.pod_led", "A caravan led by a player walks.")
}

fn gathering() -> Line {
    line!("message.foundry_settlements.pod_gathering", "The caravan is still gathering at the Launch Tubes.")
}

fn no_tube() -> Line {
    line!("message.foundry_settlements.pod_no_tube", "Build a Launch Tube under the open sky first, within 16 blocks horizontally and 4 vertically of the settlement's center.")
}

/// The tubes under the open sky, when there are enough for the pods.
fn clear_tubes(camp: &Camp, w: &dyn World, pods: u32) -> Option<Vec<Pos>> {
    let open: Vec<Pos> = camp.rt.comms.launch_tubes.iter().copied().filter(|t| w.open_sky([t[0], t[1] + 1, t[2]])).take(pods as usize).collect();
    (open.len() == pods as usize).then_some(open)
}

fn launch(camp: &mut Camp, w: &mut dyn World, what: Launch, now: u64) -> Result<Line, Line> {
    match what {
        Launch::Goods { dest, goods } => {
            let to = camp.pod_target(dest)?;
            let cost = camp.pod_cost(dest, &goods)?;
            let (tubes, _) = fuel_up(camp, w, cost, &goods, now)?;
            w.pod_launch(&tubes);
            let lands = now + flight_ticks(distance_2d(camp.center, [to[0], 0, to[1]]));
            let said = line!("message.foundry_settlements.pod_away", "Cargo pods away: %s.", goods_line(&goods));
            camp.comms.flights.push(Flight { dest, goods, lands, held: false });
            Ok(said)
        }
        Launch::Caravan(id) => {
            let cost = camp.party_cost(id)?;
            if !camp.caravan(id).is_some_and(|c| c.members.iter().all(|&m| camp.near_tubes(w, m))) {
                return Err(gathering());
            }
            let (tubes, used) = fuel_up(camp, w, cost, &Goods::new(), now)?;
            if let Err(why) = camp.depart_caravan(id, Some(w), now) {
                camp.comms.give_back(used, now);
                return Err(why.line());
            }
            if let Some(c) = camp.caravan_mut(id) {
                c.eta_tick = now + flight_ticks(distance_2d(c.origin, c.destination));
                c.trip.flown = true;
            }
            w.pod_launch(&tubes);
            Ok(line!("message.foundry_settlements.pod_party_away", "The caravan is in the air."))
        }
    }
}

/// Takes the goods, pods and oil of a launch at once: the tubes that fire and what was taken.
fn fuel_up(camp: &mut Camp, w: &mut dyn World, cost: Cost, goods: &Goods, now: u64) -> Result<(Vec<Pos>, Goods), Line> {
    let tubes = clear_tubes(camp, w, cost.pods).ok_or_else(|| line!("message.foundry_settlements.pod_roofed", "%s Launch Tubes must stand under the open sky.", cost.pods))?;
    let mut load = goods.clone();
    add_goods(&mut load, &Goods::from([(CARGO_POD.to_owned(), cost.pods), (FUEL.to_owned(), cost.fuel)]));
    if camp.take_goods(w, &load, now) { Ok((tubes, load)) } else { Err(short(&load)) }
}

fn short(load: &Goods) -> Line {
    line!("message.foundry_settlements.comms_cant_pay", "The stockpile does not hold %s.", goods_line(load))
}

/// The launches asked for, and the flights that end at a faction or on open land.
pub(super) fn step(camp: &mut Camp, w: &mut dyn World, now: u64) {
    for what in std::mem::take(&mut camp.rt.comms.launches) {
        let said = launch(camp, w, what, now).unwrap_or_else(|why| why);
        camp.note(said);
    }
    let mut flights = std::mem::take(&mut camp.comms.flights);
    flights.retain_mut(|f| {
        if now < f.lands {
            return true;
        }
        match f.dest {
            Dest::Colony(_) => true,
            Dest::Faction(id) => {
                give(camp, id, f, now);
                false
            }
            Dest::Land(at) => !land(camp, w, at, f, now),
        }
    });
    camp.comms.flights.extend(flights);
}

fn give(camp: &mut Camp, faction: u8, f: &Flight, now: u64) {
    if camp.factions.get(faction).is_none_or(|x| x.locked()) {
        return turn_back(camp, f, now);
    }
    let points = camp.factions.gift_silver(faction, gift_value(&f.goods) as f32, now);
    let name = camp.factions.get(faction).map(|x| x.name.clone()).unwrap_or_default();
    camp.note(line!("message.foundry_settlements.gift_sent", "%s took your gift: %s goodwill.", name, super::line::signed(&format!("{points:+.1}"))));
}

/// Whether the flight to open land is over: landed, or on its way back.
fn land(camp: &mut Camp, w: &mut dyn World, at: [i32; 2], f: &mut Flight, now: u64) -> bool {
    let over = [at[0], camp.center[1], at[1]];
    if w.foreign_claim(over, Claim::of(camp).heart()) || camp.pod_target(f.dest).is_err() {
        release(w, over, f);
        turn_back(camp, f, now);
        return true;
    }
    if !w.chunk_ticking(over) {
        f.held |= w.hold_chunk(over, true);
        if now < f.lands + HOLDING {
            return false;
        }
        release(w, over, f);
        turn_back(camp, f, now);
        return true;
    }
    let base = w.surface(at[0], at[1]).map_or(over, |y| [at[0], y, at[1]]);
    match ground(w, at[0], at[1], base[1]).filter(|&p| w.open_sky(p)).or_else(|| super::orbital_trade::open_ground(camp, w, base)) {
        Some(p) => {
            let down = unload(camp, w, p, &mut f.goods);
            if !down.is_empty() {
                w.pod_land(p);
                camp.note(line!("message.foundry_settlements.pod_landed", "A cargo pod landed at %s: %s.", super::line::coords(p), goods_line(&down)));
            }
            if !f.goods.is_empty() {
                turn_back(camp, f, now);
            }
        }
        None => turn_back(camp, f, now),
    }
    release(w, over, f);
    true
}

/// Leaves `goods` in barrels at `at` and around it, where they do not vanish; what has no barrel stays in `goods`.
fn unload(camp: &mut Camp, w: &mut dyn World, at: Pos, goods: &mut Goods) -> Goods {
    let mut down = Goods::new();
    let mut spot = Some(at);
    let mut used = Vec::new();
    for _ in 0..MAX_BARRELS {
        let Some(p) = spot.filter(|_| !goods.is_empty()) else { break };
        if !w.event_set_block(p, BARREL) {
            break;
        }
        used.push([p[0], p[2]]);
        camp.rt.comms.save = true;
        let mut any = false;
        for (item, left) in goods.iter_mut() {
            let put = w.stock_give(p, item, *left).min(*left);
            if put > 0 {
                any = true;
                *left -= put;
                add_goods(&mut down, &Goods::from([(item.clone(), put)]));
            }
        }
        goods.retain(|_, n| *n > 0);
        if !any {
            break;
        }
        spot = super::orbital_trade::open_ground_beside(camp, w, at, &used);
    }
    down
}

fn release(w: &mut dyn World, over: Pos, f: &mut Flight) {
    if std::mem::take(&mut f.held) {
        w.hold_chunk(over, false);
    }
}

fn turn_back(camp: &mut Camp, f: &Flight, now: u64) {
    camp.note(line!("message.foundry_settlements.pod_back", "Your cargo pods could not land and are coming back."));
    let to = match f.dest {
        Dest::Land(at) => Some(at),
        Dest::Faction(id) => camp.faction_base(id),
        Dest::Colony(id) => camp.rt.caravan.friends.iter().find(|x| x.colony == id).map(|x| x.pos),
    };
    let ticks = flight_ticks(to.map_or(0.0, |p| distance_2d(camp.center, [p[0], 0, p[1]])));
    camp.comms.deliver(f.goods.clone(), now + ticks);
}

/// Hands flights to the settlement they were sent to, if it is still a friend; true when anything moved.
pub(super) fn arrivals(camps: &mut [Camp], now: u64) -> bool {
    let mut changed = false;
    for a in 0..camps.len() {
        if camps[a].clock.paused() {
            continue;
        }
        let due = |f: &Flight| now >= f.lands && matches!(f.dest, Dest::Colony(_));
        let (come, rest): (Vec<_>, Vec<_>) = std::mem::take(&mut camps[a].comms.flights).into_iter().partition(due);
        camps[a].comms.flights = rest;
        for f in come {
            changed = true;
            let Dest::Colony(id) = f.dest else { continue };
            let to = camps.iter().position(|c| c.colony_id == id).filter(|&b| b != a && friends(&camps[a], &camps[b]));
            let Some(b) = to else {
                turn_back(&mut camps[a], &f, now);
                continue;
            };
            let from = camps[a].name.clone();
            let there = camps[b].name.clone();
            camps[b].note(line!("message.foundry_settlements.pod_from", "%s sent you cargo pods.", from));
            camps[a].note(line!("message.foundry_settlements.pod_arrived", "Your cargo pods reached %s.", there));
            camps[b].comms.deliver(f.goods, now);
        }
    }
    changed
}

/// Whether pods may go from `a` to `b`: one owner, or both count the other as an ally.
pub fn friends(a: &Camp, b: &Camp) -> bool {
    a.owner == b.owner || allied(a, b)
}

/// The most of `item` that fits a load beside `goods` with `tubes` Launch Tubes.
pub fn room(goods: &Goods, item: &str, tubes: usize) -> u32 {
    let free = tubes as f32 * POD_MASS - total_load(goods, 0);
    (free / item_weight(item)).max(0.0) as u32
}
