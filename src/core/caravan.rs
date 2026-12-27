use super::animals::{HerdAnimal, Owner};
use super::camp::{Camp, Colonist, FETCH_STACK, block_of, standable};
use super::caravan_route::route_factor;
use super::jobs::{Action, Detail, Job, JobKey, Stage};
use super::mobs::pack::{effective_pack_slots, eligible_for_haul};
use super::perish::{self, Lot};
use super::rules::Rules;
use super::sites::SiteKey;
use super::{BlockView, ColonistId, Counts, Line, Pos, Reason, Vec3, Work, World, manhattan, short};
use crate::line;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};

pub type CaravanId = u32;
pub type AnimalId = u128;

pub const TICKS_PER_HOUR: f32 = 1000.0;
pub const TICKS_PER_DAY: f32 = 24_000.0;
pub const BLOCKS_PER_HOUR: f32 = 128.0;
pub const MIN_TRAVEL_TICKS: u64 = 500;
pub const COLONIST_BASE_CARRY: f32 = 35.0;
pub const PACK_BASE_CARRY: f32 = 20.0;
pub const PACK_PER_SLOT_CARRY: f32 = 15.0;
pub const SILVER_WEIGHT: f32 = 0.005;
pub const EMERALD_WEIGHT: f32 = 0.05;
pub const ASSEMBLY_RADIUS: u32 = 8;
pub const PACK_DWELL: u32 = 10;
pub const XP_PACK_CARAVAN: u32 = 2;
const SITE_MARGIN_DAYS: f32 = 0.25;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum ExpeditionKind {
    #[default]
    Event,
    Ruins,
    Resource,
    Scout,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Purpose {
    Trade {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        site: Option<SiteKey>,
        faction: u8,
    },
    Expedition {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        site: Option<SiteKey>,
        kind: ExpeditionKind,
    },
    Rescue {
        captive_id: u32,
    },
    Travel {
        target: Pos,
    },
    PeaceTalks {
        faction: u8,
    },
    /// The dormant ark: whoever gets there leaves the world with it (#928).
    DormantArk,
    /// Trade with an allied player colony.
    AllyTrade {
        colony: u32,
    },
    /// A courier with the goods of a trade quest (#914).
    Delivery {
        quest: u32,
    },
}

impl Purpose {
    pub fn is_trade(self) -> bool {
        matches!(self, Purpose::Trade { .. } | Purpose::AllyTrade { .. })
    }
}

impl Default for Purpose {
    fn default() -> Self {
        Purpose::Expedition { site: None, kind: ExpeditionKind::Scout }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum TravelMode {
    #[default]
    Autonomous,
    PlayerLed { player_uuid: u128 },
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum CaravanState {
    #[default]
    Packing,
    Outbound,
    AtSite,
    Returning,
    Returned,
}

impl CaravanState {
    pub fn is_active(self) -> bool {
        !matches!(self, CaravanState::Returned)
    }

    pub fn is_away(self) -> bool {
        matches!(self, CaravanState::Outbound | CaravanState::AtSite | CaravanState::Returning)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Terrain {
    #[default]
    Plains,
    Road,
    Forest,
    Desert,
    Mountain,
    Swamp,
    Snow,
}

impl Terrain {
    pub fn speed_factor(self, has_camel: bool) -> f32 {
        match self {
            Terrain::Plains => 1.0,
            Terrain::Road => 1.25,
            Terrain::Forest => 0.85,
            Terrain::Desert => if has_camel { 1.0 } else { 0.85 },
            Terrain::Mountain => 0.65,
            Terrain::Swamp => 0.70,
            Terrain::Snow => 0.75,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TradeOrder {
    pub item: String,
    pub count: u32,
    pub buy: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum CaravanEventKind {
    Formed,
    Packed,
    Departed,
    Arrived,
    Returned,
    Cancelled,
    Note,
    Ambush,
    Delay,
    Injury,
    Trader,
    Spoiled,
    Hungry,
    Visited,
    Repelled,
    Loot,
    SentHome,
    AmbushWon,
    Bought,
    Sold,
    NoDeal,
    /// The captive was freed and comes home with the party.
    Rescued,
    /// Nobody was held where the party went.
    Missed,
    /// The party left with the dormant ark.
    Boarded,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CaravanEvent {
    pub tick: u64,
    pub kind: CaravanEventKind,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub detail: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Caravan {
    pub id: CaravanId,
    pub home_camp: u32,
    pub purpose: Purpose,
    pub mode: TravelMode,
    pub members: Vec<ColonistId>,
    pub animals: Vec<AnimalId>,
    pub manifest: BTreeMap<String, u32>,
    pub cargo: BTreeMap<String, u32>,
    pub perishables: BTreeMap<String, Vec<Lot>>,
    #[serde(alias = "emeralds")]
    pub silver: u32,
    pub origin: Pos,
    pub assembly: Pos,
    pub destination: Pos,
    pub terrain: Terrain,
    pub state: CaravanState,
    pub formed_tick: u64,
    pub departed_tick: u64,
    pub eta_tick: u64,
    pub travel_ticks: u64,
    pub trade_orders: Vec<TradeOrder>,
    pub assembled: Vec<ColonistId>,
    pub log: Vec<CaravanEvent>,
    pub trip: super::caravan_travel::Trip,
    /// #345: the pack medicine the colony added to the manifest.
    pub auto_medicine: BTreeMap<String, u32>,
    pub medicine_planned: bool,
    /// The land on each leg of the way, sampled once.
    pub route: Vec<Terrain>,
}

impl Default for Caravan {
    fn default() -> Self {
        Caravan {
            id: 0,
            home_camp: 0,
            purpose: Purpose::default(),
            mode: TravelMode::Autonomous,
            members: Vec::new(),
            animals: Vec::new(),
            manifest: BTreeMap::new(),
            cargo: BTreeMap::new(),
            perishables: BTreeMap::new(),
            silver: 0,
            origin: [0, 64, 0],
            assembly: [0, 64, 0],
            destination: [0, 64, 0],
            terrain: Terrain::Plains,
            state: CaravanState::Packing,
            formed_tick: 0,
            departed_tick: 0,
            eta_tick: 0,
            travel_ticks: MIN_TRAVEL_TICKS,
            trade_orders: Vec::new(),
            assembled: Vec::new(),
            log: Vec::new(),
            trip: Default::default(),
            auto_medicine: BTreeMap::new(),
            medicine_planned: false,
            route: Vec::new(),
        }
    }
}

impl Caravan {
    pub fn remaining_to_pack(&self) -> Vec<(String, u32)> {
        self.manifest
            .iter()
            .filter_map(|(item, &want)| {
                let have = self.cargo.get(item).copied().unwrap_or(0);
                (have < want).then(|| (item.clone(), want - have))
            })
            .collect()
    }

    pub fn is_packed(&self) -> bool {
        self.manifest.iter().all(|(item, &want)| self.cargo.get(item).copied().unwrap_or(0) >= want)
    }

    pub fn all_assembled(&self) -> bool {
        !self.members.is_empty() && self.members.iter().all(|id| self.assembled.contains(id))
    }

    pub fn cancelled(&self) -> bool {
        self.log.iter().any(|e| e.kind == CaravanEventKind::Cancelled)
    }

    pub fn record(&mut self, tick: u64, kind: CaravanEventKind, detail: impl Into<String>) {
        self.log.push(CaravanEvent { tick, kind, detail: detail.into() });
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct CaravanDraft {
    pub purpose: Purpose,
    pub mode: TravelMode,
    pub destination: Pos,
    pub terrain: Terrain,
    pub members: Vec<ColonistId>,
    pub animals: Vec<AnimalId>,
    pub manifest: BTreeMap<String, u32>,
    #[serde(alias = "emeralds")]
    pub silver: u32,
    pub trade_orders: Vec<TradeOrder>,
    /// It waits at the Launch Tubes for its pods.
    pub by_pod: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct RationForecast {
    pub food_days: f32,
    pub required_days: f32,
    pub low_food: bool,
    pub spoilage_warning: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct CaravanSummary {
    pub load: f32,
    pub capacity: f32,
    pub overweight: bool,
    pub speed: f32,
    pub travel_ticks: u64,
    pub rations: RationForecast,
}

#[derive(Clone, Debug, PartialEq)]
pub enum CaravanError {
    NoMembers,
    CapReached { max: usize },
    MemberUnavailable(ColonistId),
    AnimalUnavailable(AnimalId),
    Overweight { load: f32, capacity: f32 },
    NotFound(CaravanId),
    InvalidState(CaravanState),
    NotPacked,
    NoMarket,
    TooFar { max: i32 },
    InClaim,
    NoTarget,
    NoCaptive,
    OwnerOnly,
}

impl CaravanError {
    pub fn line(&self) -> Line {
        match self {
            CaravanError::NoMembers => line!("error.foundry_settlements.caravan_no_members", "Select at least one colonist."),
            CaravanError::CapReached { max } => line!("error.foundry_settlements.caravan_cap", "Maximum active caravans (%s) reached.", *max),
            CaravanError::MemberUnavailable(_) => line!("error.foundry_settlements.caravan_member_busy", "A selected colonist is not available."),
            CaravanError::AnimalUnavailable(_) => line!("error.foundry_settlements.caravan_animal_busy", "A selected pack animal is not available."),
            CaravanError::Overweight { .. } => line!("error.foundry_settlements.caravan_overweight", "Caravan load exceeds carry capacity."),
            CaravanError::NotFound(_) => line!("error.foundry_settlements.caravan_missing", "Caravan not found."),
            CaravanError::InvalidState(_) => line!("error.foundry_settlements.caravan_bad_state", "Caravan cannot do that in its current state."),
            CaravanError::NotPacked => line!("error.foundry_settlements.caravan_not_packed", "Caravan is still packing."),
            CaravanError::NoMarket => line!("error.foundry_settlements.caravan_no_market", "A trading caravan needs a friendly settlement or an allied colony to visit."),
            CaravanError::TooFar { max } => line!("error.foundry_settlements.caravan_too_far", "That is more than %s blocks away.", *max),
            CaravanError::InClaim => line!("error.foundry_settlements.caravan_in_claim", "A caravan cannot be sent into a colony's land."),
            CaravanError::NoTarget => line!("error.foundry_settlements.caravan_no_target", "There is no event or ruin of that kind there."),
            CaravanError::NoCaptive => line!("error.foundry_settlements.caravan_no_captive", "No captive of yours is known to be held there."),
            CaravanError::OwnerOnly => line!("message.foundry_settlements.ark_owner_only", "Only the settlement's owner may do that."),
        }
    }
}

pub fn default_pack_slots(kind: &str) -> u8 {
    match kind {
        "minecraft:camel" => 7,
        "minecraft:donkey" | "minecraft:mule" => 6,
        "minecraft:llama" | "minecraft:trader_llama" => 5,
        "minecraft:horse" => 4,
        _ => 0,
    }
}

pub fn animal_pack_slots(animal: &HerdAnimal, w: Option<&dyn World>) -> u8 {
    let slots = w
        .and_then(|world| world.animal_def(&animal.kind))
        .map_or_else(|| default_pack_slots(&animal.kind), |def| effective_pack_slots(&def, animal.data.breed));
    if eligible_for_haul(&animal.kind, slots) { slots } else { 0 }
}

pub fn animal_base_speed(kind: &str) -> f32 {
    match kind {
        "minecraft:horse" => 1.25,
        "minecraft:mule" => 1.15,
        "minecraft:camel" => 1.10,
        "minecraft:donkey" => 0.95,
        "minecraft:llama" | "minecraft:trader_llama" => 0.90,
        _ => 0.95,
    }
}

pub fn colonist_carry_capacity(c: &Colonist) -> f32 {
    let cap = c.capacities();
    if cap.moving <= 0.05 || cap.consciousness <= 0.05 {
        return 0.0;
    }
    let scale = (0.6 * cap.manipulation + 0.4 * cap.moving).clamp(0.0, 1.5);
    COLONIST_BASE_CARRY * scale
}

pub fn colonist_base_speed(c: &Colonist) -> f32 {
    let cap = c.capacities();
    if cap.moving <= 0.05 || cap.consciousness <= 0.05 {
        return 0.0;
    }
    cap.moving.clamp(0.1, 1.5)
}

pub fn pack_animal_carry_capacity(kind: &str, slots: u8) -> f32 {
    if !eligible_for_haul(kind, slots) {
        return 0.0;
    }
    PACK_BASE_CARRY + PACK_PER_SLOT_CARRY * f32::from(slots)
}

pub fn item_weight(item: &str) -> f32 {
    let s = short(item);
    if s == "silver" {
        return SILVER_WEIGHT;
    }
    if let Some(mass) = super::goods::mass(item) {
        return mass;
    }
    if s == "emerald" || s == "gold_nugget" || s == "iron_nugget" {
        return EMERALD_WEIGHT;
    }
    if super::food::colonist_nutrition(item, true).is_some() || perish::is_food(item) {
        return 0.5;
    }
    if s.contains("medicine") || s == "paper" || s == "arrow" || s.ends_with("_seeds") {
        return 0.25;
    }
    if s.ends_with("_sword") || s.ends_with("_pickaxe") || s.ends_with("_axe") || s.ends_with("_shovel") || s.ends_with("_hoe") || s.ends_with("_bow") || s == "bow" || s == "crossbow" || s == "shield" {
        return 2.5;
    }
    if s.ends_with("_helmet") || s.ends_with("_chestplate") || s.ends_with("_leggings") || s.ends_with("_boots") {
        return 3.0;
    }
    1.0
}

pub fn total_load(items: &BTreeMap<String, u32>, silver: u32) -> f32 {
    let goods: f32 = items.iter().map(|(item, &count)| item_weight(item) * count as f32).sum();
    goods + silver as f32 * SILVER_WEIGHT
}

pub fn party_capacity(camp: &Camp, members: &[ColonistId], animals: &[AnimalId], w: Option<&dyn World>) -> f32 {
    let people: f32 = members
        .iter()
        .filter_map(|id| camp.index(*id).map(|i| colonist_carry_capacity(&camp.colonists[i])))
        .sum();
    let beasts: f32 = animals
        .iter()
        .filter_map(|uuid| camp.herd.iter().find(|h| h.uuid == *uuid))
        .map(|h| pack_animal_carry_capacity(&h.kind, animal_pack_slots(h, w)))
        .sum();
    people + beasts
}

pub fn party_speed(
    camp: &Camp,
    members: &[ColonistId],
    animals: &[AnimalId],
    load: f32,
    capacity: f32,
    terrain: Terrain,
    route: &[Terrain],
    rules: &Rules,
) -> f32 {
    let mut slowest = f32::INFINITY;
    for id in members {
        if let Some(i) = camp.index(*id) {
            slowest = slowest.min(colonist_base_speed(&camp.colonists[i]));
        }
    }
    let mut has_camel = false;
    for uuid in animals {
        if let Some(h) = camp.herd.iter().find(|h| h.uuid == *uuid) {
            slowest = slowest.min(animal_base_speed(&h.kind));
            if h.kind == "minecraft:camel" {
                has_camel = true;
            }
        }
    }
    if !slowest.is_finite() || slowest <= 0.0 {
        return 0.0;
    }
    let ratio = if capacity > 0.0 { (load / capacity).clamp(0.0, 1.0) } else { 1.0 };
    let load_factor = 1.0 - 0.35 * ratio;
    let rule_scale = (rules.caravan_speed_percent.max(10) as f32) / 100.0;
    (slowest * load_factor * route_factor(route, terrain, has_camel) * rule_scale).max(0.05)
}

pub fn distance_2d(a: Pos, b: Pos) -> f32 {
    let dx = (b[0] - a[0]) as f64;
    let dz = (b[2] - a[2]) as f64;
    (dx * dx + dz * dz).sqrt() as f32
}

pub fn travel_ticks_for(origin: Pos, destination: Pos, speed: f32) -> u64 {
    if speed <= 0.0 {
        return MIN_TRAVEL_TICKS;
    }
    let dist = distance_2d(origin, destination);
    let ticks = (dist / (BLOCKS_PER_HOUR * speed)) * TICKS_PER_HOUR;
    (ticks.round() as u64).max(MIN_TRAVEL_TICKS)
}

pub fn ration_forecast(
    camp: &Camp,
    members: &[ColonistId],
    items: &BTreeMap<String, u32>,
    travel_ticks: u64,
    rules: &Rules,
) -> RationForecast {
    let mut food_points = 0.0f32;
    let round_trip_days = (travel_ticks.saturating_mul(2) as f32 / TICKS_PER_DAY) + SITE_MARGIN_DAYS;
    let mut spoilage_warning = false;
    for (item, &count) in items {
        if count == 0 {
            continue;
        }
        if let Some(n) = super::food::colonist_nutrition(item, rules.food_rebalance) {
            food_points += n * 5.0 * count as f32;
            if let Some(days) = perish::rot_days(item) {
                if days < round_trip_days {
                    spoilage_warning = true;
                }
            }
        }
    }
    food_points *= super::research_effects::saturation_mult(camp);
    let per_tick = super::food::hunger_per_tick(rules);
    let daily_drain: f32 = members
        .iter()
        .filter_map(|id| camp.index(*id).map(|i| &camp.colonists[i]))
        .map(|c| per_tick * TICKS_PER_DAY * c.hunger_mult())
        .sum();
    let food_days = if daily_drain > 0.0 { food_points / daily_drain } else { 0.0 };
    RationForecast {
        food_days,
        required_days: round_trip_days,
        low_food: daily_drain > 0.0 && food_days + 0.001 < round_trip_days,
        spoilage_warning,
    }
}

pub fn summarize_draft(camp: &Camp, draft: &CaravanDraft, w: Option<&dyn World>) -> CaravanSummary {
    summarize_route(camp, draft, &[], w)
}

pub fn summarize_route(camp: &Camp, draft: &CaravanDraft, route: &[Terrain], w: Option<&dyn World>) -> CaravanSummary {
    let capacity = party_capacity(camp, &draft.members, &draft.animals, w);
    let load = total_load(&draft.manifest, draft.silver);
    let overweight = load > capacity + 0.001;
    let speed = party_speed(camp, &draft.members, &draft.animals, load, capacity, draft.terrain, route, &camp.rt.rules);
    let travel_ticks = travel_ticks_for(camp.center, draft.destination, speed);
    let rations = ration_forecast(camp, &draft.members, &draft.manifest, travel_ticks, &camp.rt.rules);
    CaravanSummary { load, capacity, overweight, speed, travel_ticks, rations }
}

pub fn assembly_point(center: Pos, radius: i32, destination: Pos) -> Pos {
    let dx = (destination[0] - center[0]) as f64;
    let dz = (destination[2] - center[2]) as f64;
    let len = (dx * dx + dz * dz).sqrt();
    let step = radius.clamp(4, 32) as f64;
    if len < 1.0 {
        return [center[0] + step as i32, center[1], center[2]];
    }
    [
        center[0] + (dx / len * step).round() as i32,
        center[1],
        center[2] + (dz / len * step).round() as i32,
    ]
}

/// The point is worked out at the hall's height: one inside a hill or over a drop moves back to standable ground.
fn standing_point(w: &dyn World, center: Pos, at: Pos) -> Pos {
    if w.block(at) == BlockView::Unloaded || standable(w, at) {
        return at;
    }
    for quarters in (1..=4).rev() {
        let [x, z] = [0, 2].map(|i| center[i] + (at[i] - center[i]) * quarters / 4);
        if let Some(p) = [0, -1, 1].into_iter().map(|dy| [x, at[1] + dy, z]).find(|&p| standable(w, p)) {
            return p;
        }
    }
    center
}

/// How long until a packing party's point is tried for a way to it again.
const LOOK_AGAIN: u64 = 200;

/// A free point can still be cut off, by a wall or a ravine: then the first one toward the hall that `from` can walk
/// to, or where `from` stands. A way the colonists' own search gives up on counts as none.
fn walkable_point(w: &dyn World, center: Pos, at: Pos, from: Vec3) -> Pos {
    if w.block(at) == BlockView::Unloaded {
        return at;
    }
    let read = super::reach::reader(w);
    let reaches = |p: &Pos| standable(w, *p) && super::pathing::find(&read, from, *p).is_some_and(|path| path.complete);
    std::iter::once(at)
        .chain((0..=3).rev().flat_map(|quarters| {
            let [x, z] = [0, 2].map(|i| center[i] + (at[i] - center[i]) * quarters / 4);
            [0, -1, 1].map(|dy| [x, at[1] + dy, z])
        }))
        .chain([block_of(from)])
        .find(reaches)
        .unwrap_or(at)
}

pub fn eligible_colonist(camp: &Camp, c: &Colonist, now: u64) -> bool {
    c.prisoner.is_none()
        && c.leaving.is_none()
        && c.on_caravan.is_none()
        && !camp.stowed(c.uuid)
        && !camp.pvp.outgoing.as_ref().is_some_and(|r| r.party.contains(&c.id))
        && !c.is_child(now)
        && !camp.rt.downed.contains(&c.id)
        && !camp.rt.banished.contains(&c.id)
        && colonist_base_speed(c) > 0.0
}

pub fn eligible_pack_animal(camp: &Camp, animal: &HerdAnimal, w: Option<&dyn World>) -> bool {
    if animal.data.corpse.is_some() || animal.marks.slaughter || animal.baby == Some(true) {
        return false;
    }
    if let Some(Owner::Colony(cid)) = animal.data.owner {
        if cid != camp.colony_id {
            return false;
        }
    } else if animal.data.owner.is_some() {
        return false;
    }
    if camp.animal_on_caravan(animal.uuid) {
        return false;
    }
    animal_pack_slots(animal, w) > 0
}

impl Camp {
    pub fn active_caravans(&self) -> impl Iterator<Item = &Caravan> {
        self.caravans.iter().filter(|c| c.state.is_active())
    }

    pub fn caravan(&self, id: CaravanId) -> Option<&Caravan> {
        self.caravans.iter().find(|c| c.id == id)
    }

    pub fn caravan_mut(&mut self, id: CaravanId) -> Option<&mut Caravan> {
        self.caravans.iter_mut().find(|c| c.id == id)
    }

    /// Whether the entity `uuid` is out of the world with a caravan.
    pub(crate) fn stowed(&self, uuid: u128) -> bool {
        self.caravans.iter().any(|c| c.trip.stowed.iter().any(|s| s.uuid == uuid))
    }

    /// Whether herd animal `uuid` is with a caravan: never to be sold, slaughtered or released.
    pub(crate) fn animal_on_caravan(&self, uuid: u128) -> bool {
        self.stowed(uuid) || self.active_caravans().any(|c| c.animals.contains(&uuid))
    }

    pub(crate) fn colonist_away_on_caravan(&self, i: usize) -> bool {
        self.stowed(self.colonists[i].uuid)
            || self.colonists[i]
                .on_caravan
                .and_then(|cid| self.caravan(cid))
                .is_some_and(|c| c.state.is_away() && c.mode == TravelMode::Autonomous)
    }

    /// The player whom colonist `i` is following on an expedition.
    pub(crate) fn caravan_leader(&self, i: usize) -> Option<u128> {
        let c = self.caravan(self.colonists[i].on_caravan?)?;
        match c.mode {
            TravelMode::PlayerLed { player_uuid } if c.state.is_away() => Some(player_uuid),
            _ => None,
        }
    }

    pub(crate) fn caravan_ambush_site(&self, i: usize) -> Option<Pos> {
        self.caravan(self.colonists[i].on_caravan?)?.trip.ambush?.site
    }

    /// Asks a led party to go home alone; the camp tick carries it out.
    pub fn recall_caravan(&mut self, id: CaravanId) -> Result<(), CaravanError> {
        let Some(c) = self.caravan_mut(id) else {
            return Err(CaravanError::NotFound(id));
        };
        if !matches!(c.mode, TravelMode::PlayerLed { .. }) || !c.state.is_away() {
            return Err(CaravanError::InvalidState(c.state));
        }
        c.trip.recall = true;
        Ok(())
    }

    pub fn form_caravan(&mut self, w: Option<&dyn World>, draft: CaravanDraft, now: u64) -> Result<CaravanId, CaravanError> {
        let max = self.rt.rules.max_active_caravans_per_camp.max(1) as usize;
        if self.active_caravans().count() >= max {
            return Err(CaravanError::CapReached { max });
        }
        if draft.members.is_empty() {
            return Err(CaravanError::NoMembers);
        }
        let mut seen_members = HashSet::new();
        for &id in &draft.members {
            if !seen_members.insert(id) {
                continue;
            }
            let Some(i) = self.index(id) else {
                return Err(CaravanError::MemberUnavailable(id));
            };
            if !eligible_colonist(self, &self.colonists[i], now) {
                return Err(CaravanError::MemberUnavailable(id));
            }
        }
        let members: Vec<ColonistId> = draft.members.into_iter().filter(|id| seen_members.remove(id)).collect();
        let mut seen_animals = HashSet::new();
        let mut animals = Vec::new();
        for uuid in draft.animals {
            if !seen_animals.insert(uuid) {
                continue;
            }
            let Some(animal) = self.herd.iter().find(|h| h.uuid == uuid) else {
                return Err(CaravanError::AnimalUnavailable(uuid));
            };
            if !eligible_pack_animal(self, animal, w) {
                return Err(CaravanError::AnimalUnavailable(uuid));
            }
            animals.push(uuid);
        }
        if draft.purpose.is_trade() && super::caravan_trade::market(self, draft.purpose).is_none() {
            return Err(CaravanError::NoMarket);
        }
        let manifest: BTreeMap<String, u32> = draft.manifest.into_iter().filter(|(_, n)| *n > 0).collect();
        let capacity = party_capacity(self, &members, &animals, w);
        let load = total_load(&manifest, draft.silver);
        if load > capacity + 0.001 {
            return Err(CaravanError::Overweight { load, capacity });
        }
        let speed = party_speed(self, &members, &animals, load, capacity, draft.terrain, &[], &self.rt.rules);
        let travel_ticks = travel_ticks_for(self.center, draft.destination, speed);
        let assembly = assembly_point(self.center, self.radius, draft.destination);
        // One picked to be sold leaves the trade cart: it is hidden there now.
        self.rt.trade.cart.sell_animals.retain(|a| !animals.contains(a));
        self.next_caravan_id = self.next_caravan_id.wrapping_add(1).max(1);
        let id = self.next_caravan_id;
        for &member in &members {
            if let Some(i) = self.index(member) {
                self.abort(i);
                self.colonists[i].on_caravan = Some(id);
                self.colonists[i].status = line!("status.foundry_settlements.packing_caravan", "Packing caravan");
            }
        }
        let mut caravan = Caravan {
            id,
            home_camp: self.colony_id,
            purpose: draft.purpose,
            mode: draft.mode,
            members,
            animals,
            manifest,
            cargo: BTreeMap::new(),
            perishables: BTreeMap::new(),
            silver: draft.silver,
            origin: self.center,
            assembly,
            destination: draft.destination,
            terrain: draft.terrain,
            state: CaravanState::Packing,
            formed_tick: now,
            departed_tick: 0,
            eta_tick: 0,
            travel_ticks,
            trade_orders: if draft.purpose.is_trade() { draft.trade_orders } else { Vec::new() },
            assembled: Vec::new(),
            log: Vec::new(),
            trip: super::caravan_travel::Trip { by_pod: draft.by_pod && draft.mode == TravelMode::Autonomous && !self.rt.comms.launch_tubes.is_empty(), ..Default::default() },
            auto_medicine: BTreeMap::new(),
            medicine_planned: false,
            route: Vec::new(),
        };
        caravan.record(now, CaravanEventKind::Formed, String::new());
        self.caravans.push(caravan);
        self.rt.replan = true;
        Ok(id)
    }

    pub fn depart_caravan(&mut self, id: CaravanId, w: Option<&dyn World>, now: u64) -> Result<(), CaravanError> {
        let Some(idx) = self.caravans.iter().position(|c| c.id == id) else {
            return Err(CaravanError::NotFound(id));
        };
        if self.caravans[idx].state != CaravanState::Packing {
            return Err(CaravanError::InvalidState(self.caravans[idx].state));
        }
        if !self.caravans[idx].is_packed() {
            return Err(CaravanError::NotPacked);
        }
        let members = self.caravans[idx].members.clone();
        let animals = self.caravans[idx].animals.clone();
        let capacity = party_capacity(self, &members, &animals, w);
        let load = total_load(&self.caravans[idx].cargo, self.caravans[idx].silver);
        if load > capacity + 0.001 {
            return Err(CaravanError::Overweight { load, capacity });
        }
        let terrain = self.caravans[idx].terrain;
        let speed = party_speed(self, &members, &animals, load, capacity, terrain, &self.caravans[idx].route, &self.rt.rules);
        let travel_ticks = travel_ticks_for(self.caravans[idx].origin, self.caravans[idx].destination, speed);
        let caravan = &mut self.caravans[idx];
        caravan.state = CaravanState::Outbound;
        caravan.trip.by_pod = false;
        caravan.departed_tick = now;
        caravan.travel_ticks = travel_ticks;
        caravan.eta_tick = now.saturating_add(travel_ticks);
        caravan.record(now, CaravanEventKind::Departed, String::new());
        for &member in &members {
            if let Some(i) = self.index(member) {
                self.abort(i);
                self.colonists[i].on_caravan = Some(id);
                self.colonists[i].status = line!("status.foundry_settlements.on_caravan", "On caravan");
            }
        }
        self.rt.replan = true;
        Ok(())
    }

    pub fn cancel_caravan(&mut self, id: CaravanId, now: u64) -> Result<(), CaravanError> {
        let Some(idx) = self.caravans.iter().position(|c| c.id == id) else {
            return Err(CaravanError::NotFound(id));
        };
        if self.caravans[idx].state != CaravanState::Packing {
            return Err(CaravanError::InvalidState(self.caravans[idx].state));
        }
        let members = self.caravans[idx].members.clone();
        self.caravans[idx].record(now, CaravanEventKind::Cancelled, String::new());
        if self.caravans[idx].cargo.is_empty() {
            self.caravans.remove(idx);
        } else {
            // What was already packed goes back into the stockpile.
            let caravan = &mut self.caravans[idx];
            caravan.state = CaravanState::Returned;
            caravan.trip.unload = true;
        }
        for member in members {
            if let Some(i) = self.index(member) {
                self.abort(i);
                self.colonists[i].on_caravan = None;
            }
        }
        self.rt.replan = true;
        Ok(())
    }

    /// The expedition led by `player` that the pack animal `animal` walks with.
    pub fn led_pack_animal(&self, player: u128, animal: AnimalId) -> Option<CaravanId> {
        let led = TravelMode::PlayerLed { player_uuid: player };
        self.caravans
            .iter()
            .find(|c| c.state.is_away() && c.mode == led && c.animals.contains(&animal))
            .map(|c| c.id)
    }

    /// How many of `item` the party can still carry, up to `count`.
    pub fn caravan_room(&self, id: CaravanId, item: &str, count: u32) -> u32 {
        let Some(c) = self.caravan(id) else {
            return 0;
        };
        let carried = total_load(&c.cargo, c.silver) + total_load(&c.trip.loot, 0);
        let free = party_capacity(self, &c.members, &c.animals, None) - carried;
        count.min((free / item_weight(item)).max(0.0) as u32)
    }

    /// The leader puts goods on the pack animals by hand; returns how many went on.
    pub fn load_caravan(&mut self, id: CaravanId, item: &str, count: u32, now: u64) -> u32 {
        let fits = self.caravan_room(id, item, count);
        if let Some(c) = self.caravan_mut(id).filter(|_| fits > 0) {
            super::caravan_travel::stow(c, item, fits, now);
        }
        fits
    }
}

pub(crate) fn plan(camp: &Camp, _w: &dyn World, board: &mut Vec<Job>) {
    for caravan in camp.caravans.iter().filter(|c| c.state == CaravanState::Packing) {
        let remaining = caravan.remaining_to_pack();
        if !remaining.is_empty() {
            for (item, need) in remaining {
                let count = need.min(FETCH_STACK);
                board.push(Job {
                    key: JobKey::PackCaravan { caravan: caravan.id, item: item.clone() },
                    at: caravan.assembly,
                    urgent: true,
                    detail: Detail::PackCaravan { caravan: caravan.id, item, count, assembly: caravan.assembly },
                });
            }
        } else {
            for &member in &caravan.members {
                if !caravan.assembled.contains(&member) {
                    board.push(Job {
                        key: JobKey::PackCaravan { caravan: caravan.id, item: format!("#{}", member.0) },
                        at: caravan.assembly,
                        urgent: true,
                        detail: Detail::PackCaravan { caravan: caravan.id, item: String::new(), count: 0, assembly: caravan.assembly },
                    });
                }
            }
        }
    }
}

pub(crate) fn permitted(_camp: &Camp, c: &Colonist, job: &Job) -> bool {
    match &job.key {
        JobKey::PackCaravan { caravan, item } => {
            if c.on_caravan != Some(*caravan) {
                return false;
            }
            if let Some(id_str) = item.strip_prefix('#') {
                return id_str.parse::<u32>().ok() == Some(c.id.0);
            }
            true
        }
        _ => true,
    }
}

pub(crate) fn stage(
    camp: &mut Camp,
    _i: usize,
    job: &Job,
    w: &dyn World,
    cargo: &Counts,
    stages: &mut Vec<Stage>,
    reserved: &mut Vec<(Pos, String, u32)>,
) -> Result<(), Reason> {
    let Detail::PackCaravan { caravan, item, count, assembly } = &job.detail else {
        return Err(Reason::Refused("not a caravan pack job".into()));
    };
    if !camp.caravan(*caravan).is_some_and(|c| c.state == CaravanState::Packing) {
        return Err(Reason::Refused("caravan no longer packing".into()));
    }
    let mut count = *count;
    if count > 0 && !item.is_empty() {
        count = count.min(camp.seed_spare(w, item));
        if count == 0 {
            return Err(Reason::WaitingFor(item.clone()));
        }
        camp.fetch(w, item, count, *assembly, cargo, stages, reserved)?;
    }
    stages.push(Stage::timed(
        *assembly,
        Action::PackCaravan { caravan: *caravan, item: item.clone(), count },
        if count > 0 { PACK_DWELL } else { 5 },
    ));
    Ok(())
}

pub(crate) fn act(camp: &mut Camp, i: usize, w: &mut dyn World, action: &Action, now: u64) -> Result<bool, Reason> {
    let Action::PackCaravan { caravan, item, count } = action else {
        return Ok(true);
    };
    let cid = camp.colonists[i].id;
    let Some(idx) = camp.caravans.iter().position(|c| c.id == *caravan && c.state == CaravanState::Packing) else {
        return Ok(true);
    };
    if *count > 0 && !item.is_empty() {
        let mut packed = 0u32;
        for _ in 0..*count {
            if w.consume(cid, item).is_ok() {
                packed += 1;
            } else {
                break;
            }
        }
        if packed == 0 {
            return Err(Reason::WaitingFor(item.clone()));
        }
        *camp.caravans[idx].cargo.entry(item.clone()).or_default() += packed;
        if perish::tracked_item(item) {
            // The age the food had in the stockpile travels with it.
            let carried = camp.carried_lots(cid, item, packed, now);
            let lots = camp.caravans[idx].perishables.entry(item.clone()).or_default();
            perish::merge_into(lots, carried);
        }
        camp.gain(i, Work::Haul, XP_PACK_CARAVAN, now);
        if camp.caravans[idx].is_packed() && !camp.caravans[idx].log.iter().any(|e| e.kind == CaravanEventKind::Packed) {
            camp.caravans[idx].record(now, CaravanEventKind::Packed, String::new());
        }
    }
    if camp.caravans[idx].is_packed() && !camp.caravans[idx].assembled.contains(&cid) {
        camp.caravans[idx].assembled.push(cid);
    }
    if camp.caravans[idx].is_packed() && camp.caravans[idx].all_assembled() && !camp.caravans[idx].trip.by_pod {
        let _ = camp.depart_caravan(*caravan, Some(&*w), now);
    }
    Ok(true)
}

pub(crate) fn tick(camp: &mut Camp, w: &dyn World, now: u64) {
    super::caravan_route::sample(camp, w, now);
    super::caravan_travel::tick(camp, w, now);
    for idx in 0..camp.caravans.len() {
        if camp.caravans[idx].state == CaravanState::Packing {
            let at = camp.caravans[idx].assembly;
            let tube = camp.caravans[idx].trip.by_pod.then(|| camp.tube_stand(w, at)).flatten();
            camp.caravans[idx].assembly = tube.unwrap_or_else(|| standing_point(w, camp.center, at));
            if tube.is_some() {
                let mut assembled = std::mem::take(&mut camp.caravans[idx].assembled);
                assembled.retain(|&m| camp.near_tubes(w, m));
                camp.caravans[idx].assembled = assembled;
            } else {
                look_for_a_way(camp, idx, w, now);
            }
            camp.pack_caravan_medicine(idx, w);
        }
    }
    let ready: Vec<CaravanId> = camp
        .caravans
        .iter()
        .filter(|c| c.state == CaravanState::Packing && c.is_packed() && !c.trip.by_pod)
        .filter_map(|c| {
            let near = c.members.iter().all(|id| {
                c.assembled.contains(id)
                    || w.colonist_pos(*id).is_some_and(|p| manhattan(block_of(p), c.assembly) <= ASSEMBLY_RADIUS)
            });
            near.then_some(c.id)
        })
        .collect();
    for id in ready {
        let _ = camp.depart_caravan(id, Some(w), now);
    }
}

fn look_for_a_way(camp: &mut Camp, idx: usize, w: &dyn World, now: u64) {
    let c = &camp.caravans[idx];
    if c.trip.looked != 0 && now < c.trip.looked + LOOK_AGAIN {
        return;
    }
    let hall = camp.center;
    let far = |p: &Vec3| manhattan(block_of(*p), hall);
    let Some(from) = c.members.iter().filter_map(|&m| w.colonist_pos(m)).min_by_key(far) else { return };
    let at = walkable_point(w, hall, c.assembly, from);
    camp.caravans[idx].trip.looked = now.max(1);
    if at != camp.caravans[idx].assembly {
        camp.caravans[idx].assembly = at;
        camp.rt.replan = true;
    }
}

pub(crate) fn describe(job: &Job) -> Line {
    match &job.detail {
        Detail::PackCaravan { item, count, .. } if *count > 0 && !item.is_empty() => {
            line!("job.foundry_settlements.pack_caravan", "Pack %s for caravan", super::Arg::item(item))
        }
        _ => line!("job.foundry_settlements.assemble_caravan", "Assemble for caravan departure"),
    }
}
