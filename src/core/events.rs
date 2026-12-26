//! Random events with possible recruits (RC3), after the colony sim's wanderer, refugee and pod-crash
//! incidents: a wanderer joins, a refugee flees raiders (shelter them and fight), a crash survivor lies
//! downed (a colonist carries them to a hospital bed, where they may join, or to a prison cell as a
//! captive), and a Tavern visitor can be recruited after a stay. Events fire on a seeded schedule with
//! per-kind cooldowns (`/foundry event <kind>` forces one). The people are *guests*: `colonist` entities
//! that are no colonists until they join, the same way traders walk in (`traders.rs`).

use super::animals::data::{AnimalDef, is_hostile};
use super::camp::{Camp, block_of};
use super::event_log::{self, Outcome};
use super::event_registry::{
    self, CropAction, EffectStep, EventCategory, EventDef, EventRegistry, EventSettings, FactionTarget, MoodTargets,
    PowerAction, SpawnAt,
};
use super::factions::{FactionKind, Status as FactionStatus, Why};
use super::jail::Duty;
use super::people::EventKind;
use super::prison;
use super::recreation::roll;
use super::thoughts::{self, DEFAULT_MULT};
use super::traders::{DAY, Kind as TraderKind, centre, pick_name};
use super::weather_events::{DROUGHT_TICKS, DroughtEffect, STORM_TICKS, StormEffect};
use super::{ColonistId, Line, Pos, WORKS, Work, World, dist2};
use crate::line;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::sync::{Arc, OnceLock};

/// No random event in the colony's first days.
pub const FIRST_EVENT_DAY: u64 = 3;
/// How long a Tavern visitor must stay before joining for free.
pub const TAVERN_STAY: u64 = DAY;
/// How long a rescued survivor rests before deciding.
pub const HEAL_FOR: u64 = 6_000;
/// How long a downed survivor lasts without help.
pub const DOWNED_FOR: u64 = 2 * DAY;
/// How long a hireling or a wanderer waits around.
pub const STAY_MAX: u64 = 3 * DAY;
/// A refugee in shelter and out of danger asks to join after this.
pub const SHELTER_FOR: u64 = 1_000;
/// Squared distance that counts as "there".
const THERE2: f64 = 6.0 * 6.0;
pub(crate) const NEAR2: f64 = 3.0 * 3.0;
/// A carry that takes longer than this is given up.
pub(crate) const CARRY_TIMEOUT: u64 = 6_000;

/// The random events.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum Kind {
    Wanderer,
    Refugee,
    Crash,
    Visitor,
    WildPerson,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EventTarget {
    Recruit(Kind),
    Mob(super::mobs::MobEventKind),
}

impl Kind {
    pub const ALL: [Kind; 5] = [Kind::Wanderer, Kind::Refugee, Kind::Crash, Kind::Visitor, Kind::WildPerson];

    pub fn key(self) -> &'static str {
        match self {
            Kind::Wanderer => "wanderer",
            Kind::Refugee => "refugee",
            Kind::Crash => "crash",
            Kind::Visitor => "visitor",
            Kind::WildPerson => "wild_person",
        }
    }

    pub fn parse(s: &str) -> Option<Kind> {
        Kind::ALL.into_iter().find(|k| k.key().eq_ignore_ascii_case(s))
    }

    pub fn parse_command(s: &str) -> Option<EventTarget> {
        if let Some(k) = Kind::parse(s) {
            return Some(EventTarget::Recruit(k));
        }
        super::mobs::MobEventKind::parse(s).map(EventTarget::Mob)
    }

    /// Ticks before the same event may fire again.
    pub fn cooldown(self) -> u64 {
        match self {
            Kind::Wanderer => 3 * DAY,
            Kind::Refugee => 5 * DAY,
            Kind::Crash => 7 * DAY,
            Kind::Visitor => 4 * DAY,
            Kind::WildPerson => 6 * DAY,
        }
    }
}

/// Where a crash survivor is in being rescued.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Rescue {
    /// Lying where they fell.
    Down,
    /// A colonist has them (to a bed or a cell).
    Carried,
    /// A player carries them (Carry On): no entity in the world.
    Held,
    /// In a hospital bed, healing since.
    Resting { since: u64, bed: Pos },
}

/// What a guest is.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub enum Role {
    /// A trader's guard.
    #[default]
    Escort,
    /// Looks for work: for a fee, or free after a stay at the Tavern.
    Hireable { skill: Work, level: u32, fee: u32, tavern: bool },
    /// Walks in and joins.
    Wanderer { skill: Work, level: u32 },
    /// Flees raiders to the camp.
    Refugee { skill: Work, level: u32, sheltered: Option<u64> },
    /// Downed after a transport pod crash.
    Survivor { skill: Work, level: u32, rescue: Rescue, capture: bool },
    // VILLAGES-V2: adopted former villager who never leaves and hires free.
    Settler { skill: Work, level: u32 },
    // VILLAGES-V2: cured former colonist awaiting free re-hire.
    Cured,
    // KIDNAP K7b (begin): rumour messenger walking in with a letter.
    Messenger,
    // KIDNAP K7b (end)
    /// Sent by an allied faction to fight off a raid (`comms.rs`).
    Fighter,
    /// Roams until tamed or knocked down (`wild.rs`).
    Wild { skill: Work, level: u32, next_try: u64 },
}

impl Role {
    /// The skill they join with and its level.
    pub fn offers(&self) -> Option<(Work, u32)> {
        match *self {
            Role::Hireable { skill, level, .. } | Role::Wanderer { skill, level } | Role::Refugee { skill, level, .. } | Role::Survivor { skill, level, .. } | Role::Settler { skill, level } | Role::Wild { skill, level, .. } => Some((skill, level)),
            Role::Escort | Role::Cured | Role::Messenger | Role::Fighter => None,
        }
    }

    pub fn hire_fee(&self) -> Option<u32> {
        match self {
            Role::Hireable { fee, .. } => Some(*fee),
            Role::Settler { .. } | Role::Cured => Some(0),
            Role::Escort | Role::Wanderer { .. } | Role::Refugee { .. } | Role::Survivor { .. } | Role::Messenger | Role::Fighter | Role::Wild { .. } => None,
        }
    }
}

/// A person at the camp who is no colonist (yet).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Guest {
    pub uuid: u128,
    pub name: String,
    pub role: Role,
    pub arrived: u64,
    pub leaves: u64,
    /// Belongs to the caravan and goes with it.
    pub caravan: bool,
    /// Where they came from and go back to.
    pub edge: Pos,
    #[serde(default)]
    pub stay_from: Option<u64>,
    #[serde(default)]
    pub told: bool,
    #[serde(default)]
    pub leaving: bool,
    #[serde(default)]
    pub missing: u32,
    /// The faction they belong to; a wanderer has none.
    #[serde(default)]
    pub faction: Option<u8>,
    /// A refugee or survivor the player sends home instead of letting them join.
    #[serde(default)]
    pub going_home: bool,
    /// Their clothes were taken.
    #[serde(default)]
    pub stripped: bool,
    /// #416: a doctor has tended their wounds.
    #[serde(default)]
    pub tended: bool,
    /// #439: came as a wild person, so mobs cannot finish them off while down.
    #[serde(default)]
    pub wild: bool,
}

/// Whether a tavern visitor has stayed long enough to join free.
pub fn stay_done(g: &Guest, now: u64) -> bool {
    matches!(g.role, Role::Hireable { tavern: true, .. }) && g.stay_from.is_some_and(|s| now >= s + TAVERN_STAY)
}

/// A planned upcoming event shown by `/foundry event next`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlannedEvent {
    pub id: String,
    pub at: u64,
    /// It has already waited once for its hour.
    #[serde(default)]
    pub deferred: bool,
}

/// An active outdoor temperature offset applied by a random event.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TempOffsetEffect {
    pub id: String,
    pub delta_c: f32,
    pub until: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LightOffsetEffect {
    pub id: String,
    pub delta: i8,
    pub until: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PowerOutageEffect {
    pub id: String,
    pub until: u64,
}

/// Where a festive event's lights and company are.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum FestivalKind {
    #[default]
    Lights,
    Sky,
    Feast { at: Pos },
}

/// Planted crops within `radius` blocks of `center` do not grow until `until`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct GrowthStopEffect {
    pub id: String,
    pub center: Pos,
    pub radius: u32,
    pub until: u64,
}

/// Colour-cycling festival light while `until` is in the future.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FestivalEffect {
    pub id: String,
    pub until: u64,
    #[serde(default)]
    pub kind: FestivalKind,
}

/// `percent` is the share of new natural wild animal spawns that still happen.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WildlifeEffect {
    pub id: String,
    pub percent: u8,
    pub until: u64,
}

pub fn is_wild_animal_spawn(animal: bool, def: Option<&AnimalDef>) -> bool {
    animal && !is_hostile(false, def)
}

/// Spawn listeners are replayed, so the roll depends on nothing but its inputs.
pub fn wildlife_roll(pos: Pos, kind: &str, published: u64) -> u64 {
    let place = pos.iter().fold(roll(published), |seed, &v| roll(seed ^ v as u64));
    kind.bytes().fold(place, |seed, b| roll(seed ^ u64::from(b)))
}

pub fn wildlife_spawn_kept(percent: u8, roll: u64) -> bool {
    roll % 100 < u64::from(percent)
}

/// An active map marker placed by a random event.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EventMarker {
    pub id: String,
    pub pos: Pos,
    pub dimension: String,
    pub label_key: String,
    pub label_fallback: String,
    pub colour: u32,
    pub expires_at: u64,
}

fn none_left(n: &u32) -> bool {
    *n == 0
}

/// The event schedule: when the next one rolls, and when each kind last fired.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct EventState {
    pub next_at: u64,
    pub count: u32,
    pub last: BTreeMap<String, u64>,
    #[serde(default)]
    pub last_big_threat_at: Option<u64>,
    #[serde(default)]
    pub planned: Option<PlannedEvent>,
    #[serde(default)]
    pub temp_offsets: Vec<TempOffsetEffect>,
    #[serde(default)]
    pub light_offsets: Vec<LightOffsetEffect>,
    #[serde(default)]
    pub power_outages: Vec<PowerOutageEffect>,
    #[serde(default)]
    pub wildlife: Vec<WildlifeEffect>,
    #[serde(default)]
    pub markers: Vec<EventMarker>,
    #[serde(default)]
    pub storms: Vec<StormEffect>,
    #[serde(default)]
    pub droughts: Vec<DroughtEffect>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub growth_stops: Vec<GrowthStopEffect>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bandit: Option<super::bandit_camp::BanditCamp>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub war_machine: Option<super::war_machine::WarMachine>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub siege: Option<super::siege_camp::SiegeCamp>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub curse: Option<super::curse_stone::CurseStone>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub crypt: Option<super::sealed_crypt::SealedCrypt>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fortress: Option<super::fortress::Fortress>,
    /// Structures on their way into the world.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub structures: Vec<super::event_structures::Pending>,
    #[serde(default)]
    pub festivals: Vec<FestivalEffect>,
    #[serde(default)]
    pub ash: super::ash_fall::AshState,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub hums: Vec<super::hazards::Hum>,
    /// Sleepers freed from a ruin vault who are still on their way here.
    #[serde(default, skip_serializing_if = "none_left")]
    pub sleepers: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub blight: Option<super::easy_events::Blight>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub falling: Vec<super::easy_events::FallingCrate>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub mad: Vec<super::easy_events::MadAnimal>,
    #[serde(default)]
    pub sagging_roof: Option<super::roof_collapse::Sagging>,
    #[serde(default)]
    pub floods: Vec<super::river_flood::FloodEffect>,
    #[serde(default)]
    pub lava: Vec<super::lava_flow::LavaFlow>,
    #[serde(default)]
    pub last_tick: u64,
    #[serde(default)]
    pub log: Vec<super::event_log::Entry>,
    #[serde(default)]
    pub peace_talks: Option<super::peace_talks::Invitation>,
    #[serde(default)]
    pub demand: Option<super::faction_demand::Demand>,
}

impl EventState {
    /// Where the running feast is.
    pub fn feast_at(&self, now: u64) -> Option<Pos> {
        self.festivals.iter().filter(|f| f.until > now).find_map(|f| match f.kind {
            FestivalKind::Feast { at } => Some(at),
            _ => None,
        })
    }
}

fn shipped_registry() -> Arc<EventRegistry> {
    static SHIPPED: OnceLock<Arc<EventRegistry>> = OnceLock::new();
    Arc::clone(SHIPPED.get_or_init(|| Arc::new(EventRegistry::shipped())))
}

/// A skill and level for a newcomer, from a roll.
fn skills(r: u64) -> (Work, u32) {
    (Work::ALL[(r % WORKS as u64) as usize], 2 + ((r >> 12) % 5) as u32)
}

/// Spawns a hireable person at `edge`.
pub fn hireable(camp: &Camp, w: &mut dyn World, now: u64, edge: Pos, caravan: bool, r: u64) -> Result<Guest, ()> {
    let (skill, level) = skills(r);
    let name = pick_name(camp, roll(r ^ 0x4817));
    let uuid = w.guest_spawn(&format!("{name} (looking for work)"), centre(edge)).map_err(|_| ())?;
    let fee = level * 80 + (r >> 20) as u32 % 60;
    let stay = if caravan { super::traders::STAY } else { STAY_MAX };
    let faction = camp.factions.pick_friendly(roll(r ^ 0xFAC), 1);
    Ok(Guest { uuid, name, role: Role::Hireable { skill, level, fee, tavern: !caravan }, arrived: now, leaves: now + stay, caravan, edge, faction, ..Guest::default() })
}

/// Ticks until the hour a scheduled event is held: feasts in the evening, sky lights at night.
pub fn ticks_until_its_hour(def: &EventDef, day_time: u64) -> u64 {
    let hours = def.effects.iter().find_map(|step| match step {
        EffectStep::Feast { .. } => Some((11_000, 16_000)),
        EffectStep::SkyLights { .. } => Some((13_000, 22_000)),
        _ => None,
    });
    let t = day_time % DAY;
    match hours {
        Some((from, to)) if !(from..to).contains(&t) => (from + DAY - t) % DAY,
        _ => 0,
    }
}

/// An event sky offset this low is an eclipse: solar panels stop and the sky is darkened on screen.
pub const ECLIPSE_OFFSET: i32 = -10;

/// Light as colonists see it under an event's sky offset (eclipse, long winter); block light is untouched.
pub fn daylight_level(block: i32, sky: i32, darken: i32, offset: i32) -> u8 {
    block.max(sky - darken + offset).clamp(0, 15) as u8
}

impl Camp {
    pub(super) fn room(&self) -> bool {
        self.colonists.iter().filter(|c| c.prisoner.is_none()).count() < self.cap()
    }

    /// The colony's mood now: the mean of the colonists' moods.
    fn mean_mood(&self) -> i32 {
        let moods: Vec<i32> = self.colonists.iter().filter(|c| c.prisoner.is_none()).map(|c| c.mood).collect();
        if moods.is_empty() { 0 } else { moods.iter().sum::<i32>() / moods.len() as i32 }
    }

    /// A guest becomes a colonist with the skill they came with. `None` at the cap or when they are no hireling.
    pub fn join_guest(&mut self, uuid: u128, now: u64) -> Option<ColonistId> {
        let gi = self.trade.guests.iter().position(|g| g.uuid == uuid)?;
        let g = self.trade.guests[gi].clone();
        if g.role == Role::Cured {
            return super::infected::hire(self, uuid, now);
        }
        let (skill, level) = g.role.offers()?;
        let id = self.recruit(g.uuid, &g.name, now)?;
        self.trade.guests.remove(gi);
        if let Some(i) = self.index(id) {
            let c = &mut self.colonists[i];
            c.begin_offering(skill, level);
            c.memory.record(now, EventKind::Welcomed);
            self.bring_conditions(i);
        }
        self.rt.trade.renames.push((g.uuid, g.name));
        Some(id)
    }

    /// A guest or the lead trader died: the camp notes it. True when it was one of theirs.
    pub fn guest_lost(&mut self, uuid: u128) -> bool {
        if self.caravan_lost(uuid) {
            return true;
        }
        let Some(gi) = self.trade.guests.iter().position(|g| g.uuid == uuid) else { return false };
        let g = self.trade.guests.remove(gi);
        let note = match g.role {
            Role::Refugee { .. } => line!("message.foundry_settlements.refugee_killed", "%s the refugee was killed before they could find shelter.", g.name),
            Role::Survivor { .. } => line!("message.foundry_settlements.survivor_died", "%s the downed survivor died.", g.name),
            _ => line!("message.foundry_settlements.guest_killed", "%s was killed.", g.name),
        };
        self.rt.jail.notes.push(note);
        true
    }

    /// Orders the downed survivors to be taken to a cell instead of a bed (or back).
    pub fn set_survivor_capture(&mut self, capture: bool) -> usize {
        let mut n = 0;
        for g in self.trade.guests.iter_mut() {
            if let Role::Survivor { rescue: Rescue::Down, capture: c, .. } = &mut g.role {
                *c = capture;
                n += 1;
            }
        }
        n
    }

    /// A bed for a rescued survivor: a free hospital bed, else a bed nobody owns.
    fn survivor_bed(&self) -> Option<Pos> {
        let mut held: Vec<Pos> = self.colonists.iter().filter_map(|c| c.sickbed).collect();
        held.extend(self.lain_beds());
        for g in &self.trade.guests {
            if let Role::Survivor { rescue: Rescue::Resting { bed, .. }, .. } = g.role {
                held.push(bed);
            }
        }
        if let Some(b) = self.hospital_beds().into_iter().find(|b| !held.contains(b)) {
            return Some(b);
        }
        let own: Vec<Pos> = self.colonists.iter().filter_map(|c| c.bed).collect();
        let hospital = self.hospital_beds();
        self.rt.beds.iter().copied().find(|b| !held.contains(b) && !own.contains(b) && !hospital.contains(b))
    }

    pub fn event_registry(&self) -> Arc<EventRegistry> {
        self.rt.trade.event_registry.as_ref().map(Arc::clone).unwrap_or_else(shipped_registry)
    }

    pub fn event_settings(&self) -> EventSettings {
        let world = EventSettings::of(&self.rt.rules);
        let (narrator, difficulty) = self.story_event_choice();
        EventSettings { narrator: narrator.unwrap_or(world.narrator), difficulty: difficulty.unwrap_or(world.difficulty), ..world }
    }

    /// Approximate colony wealth from scanned rooms plus colonist baseline.
    pub fn colony_wealth(&self) -> f32 {
        let rooms: f32 = self.rt.rooms.rooms.iter().map(|r| r.stats.wealth).sum();
        let people = self.colonists.iter().filter(|c| c.prisoner.is_none()).count() as f32 * 200.0;
        rooms + people
    }

    /// Sum of active event temperature offsets at `now`.
    pub fn event_temp_offset(&self, now: u64) -> f32 {
        self.trade.events.temp_offsets.iter().filter(|o| o.until > now).map(|o| o.delta_c).sum::<f32>() + super::quests::temp_offset(self, now)
    }

    pub fn event_light_offset(&self, now: u64) -> i32 {
        self.trade.events.light_offsets.iter().filter(|o| o.until > now).map(|o| i32::from(o.delta)).sum()
    }

    pub fn event_wildlife_percent(&self, now: u64) -> Option<u8> {
        self.trade.events.wildlife.iter().filter(|o| o.until > now).map(|o| o.percent).min()
    }

    pub fn event_power_outage(&self, now: u64) -> bool {
        self.trade.events.power_outages.iter().any(|o| o.until > now)
    }

    /// Remaining cooldown ticks for `def` at `now` (0 if ready).
    pub fn event_cooldown_left(&self, def: &EventDef, now: u64) -> u64 {
        let last = self
            .trade
            .events
            .last
            .get(&def.id)
            .or_else(|| self.trade.events.last.get(def.short_id()))
            .copied();
        let Some(t) = last else { return 0 };
        t.saturating_add(def.cooldown_ticks()).saturating_sub(now)
    }

    fn has_active_guest(&self, tag: &str) -> bool {
        self.trade.guests.iter().any(|g| match tag {
            "wanderer" => matches!(g.role, Role::Wanderer { .. }),
            "refugee" => matches!(g.role, Role::Refugee { .. }),
            "survivor" | "crash" => matches!(g.role, Role::Survivor { .. }),
            "visitor" => matches!(g.role, Role::Hireable { tavern: true, .. }),
            "wild_person" => matches!(g.role, Role::Wild { .. }),
            _ => false,
        })
    }

    fn has_building(&self, name: &str) -> bool {
        if name.eq_ignore_ascii_case("tavern") {
            return self.tavern_spot().is_some();
        }
        if name.eq_ignore_ascii_case("townhall") || name.eq_ignore_ascii_case("hall") {
            return self.hall.is_some();
        }
        self.workplaces.iter().any(|wp| {
            wp.work.building().eq_ignore_ascii_case(name) || wp.work.title().eq_ignore_ascii_case(name)
        })
    }

    /// Whether a registered event may fire now under cooldowns and requirements.
    pub fn event_def_ok(&self, def: &EventDef, now: u64) -> bool {
        // Mob events run on their own schedule (`mobs::events`), so this one never picks them.
        if def.mob_kind().is_some() {
            return false;
        }
        let category_enabled = match def.category {
            EventCategory::ThreatBig => self.rt.rules.events_threat_big,
            EventCategory::ThreatSmall => self.rt.rules.events_threat_small,
            EventCategory::Good => self.rt.rules.events_good,
            EventCategory::Neutral => self.rt.rules.events_neutral,
            EventCategory::Weather => self.rt.rules.events_weather,
        };
        category_enabled && self.event_conditions_ok(def, now)
    }

    /// Cooldown and requirements of `def`, without the category switches.
    pub(crate) fn event_conditions_ok(&self, def: &EventDef, now: u64) -> bool {
        // A bandit camp costs no threat points, but its spawners are one.
        let hostile = def.category.threat_cost() > 0.0 || def.effects.iter().any(|step| matches!(step, EffectStep::BanditCamp {}));
        if hostile && !self.has_free_colonist() {
            return false;
        }
        let threat = matches!(def.category, EventCategory::ThreatBig | EventCategory::ThreatSmall);
        if threat && !self.has_room(super::scheduler::Cap::Threats, self.active_threats()) {
            return false;
        }
        if def.effects.iter().any(|step| matches!(step, EffectStep::RansomOffer {}))
            && !self.kidnapped.iter().any(|rec| super::ransom::event_offer_eligible(self, rec))
        {
            return false;
        }
        if def.effects.iter().any(|step| matches!(step, EffectStep::AirshipTrader { .. }))
            && (self.trade.caravan.is_some() || self.airship_sender(0).is_none())
        {
            return false;
        }
        if def.effects.iter().any(|step| matches!(step, EffectStep::TaxCollector {}))
            && (self.trade.caravan.is_some() || self.tax_faction().is_none())
        {
            return false;
        }
        if def.effects.iter().any(|step| matches!(step, EffectStep::PrisonBreak {})) && !self.can_plot_break() {
            return false;
        }
        if def.effects.iter().any(|step| matches!(step, EffectStep::PeaceTalks {}))
            && !super::peace_talks::can_invite(self)
        {
            return false;
        }
        if def.effects.iter().any(|step| matches!(step, EffectStep::RoofCollapse {})) && !self.roof_can_sag() {
            return false;
        }
        if def.effects.iter().any(|step| matches!(step, EffectStep::FactionDemand {})) && !super::faction_demand::eligible(self) {
            return false;
        }
        if self.trade.events.bandit.is_some() && def.effects.iter().any(|step| matches!(step, EffectStep::BanditCamp {})) {
            return false;
        }
        if self.trade.events.war_machine.is_some() && def.effects.iter().any(|step| matches!(step, EffectStep::WarMachine {})) {
            return false;
        }
        if def.effects.iter().any(|step| matches!(step, EffectStep::SiegeCamp {})) && !super::siege_camp::eligible(self) {
            return false;
        }
        if self.trade.events.curse.is_some() && def.effects.iter().any(|step| matches!(step, EffectStep::CurseStone {})) {
            return false;
        }
        if (self.trade.events.crypt.is_some() || self.rt.crypt_elsewhere) && def.effects.iter().any(|step| matches!(step, EffectStep::SealedCrypt {})) {
            return false;
        }
        if self.trade.events.fortress.is_some() && def.effects.iter().any(|step| matches!(step, EffectStep::FieldFortress {})) {
            return false;
        }
        if !self.rt.politics_ready && def.effects.iter().any(|step| matches!(step, EffectStep::FactionPolitics {})) {
            return false;
        }
        if self.event_drought(now) && def.effects.iter().any(|step| matches!(step, EffectStep::Weather { kind: event_registry::WeatherKind::Rain | event_registry::WeatherKind::Thunder, .. })) {
            return false;
        }
        if self.event_cooldown_left(def, now) > 0 {
            return false;
        }
        let living = self.colonists.iter().filter(|c| c.prisoner.is_none()).count() as u32;
        if living < def.min_colonists {
            return false;
        }
        if def.min_wealth > 0.0 && self.colony_wealth() < def.min_wealth {
            return false;
        }
        if !def.dimensions.is_empty() && !def.dimensions.iter().any(|d| d == "minecraft:overworld") {
            return false;
        }
        if !self.event_ground_ok(def, now) {
            return false;
        }
        if def.requires.room && !self.room() {
            return false;
        }
        if def.requires.room_or_jail && !(self.room() || !self.jail_cells().is_empty()) {
            return false;
        }
        if let Some(tag) = &def.requires.no_active_guest {
            if self.has_active_guest(tag) {
                return false;
            }
        }
        for b in &def.requires.buildings {
            if !self.has_building(b) {
                return false;
            }
        }
        for r in &def.requires.research {
            if !self.research.done.contains(r) {
                return false;
            }
        }
        for rule in &def.requires.rules {
            if self.rt.rules.get(rule).as_deref() != Some("true") {
                return false;
            }
        }
        true
    }

    /// #174's "empire" maps to the civil settlement until an empire faction exists.
    fn tax_faction(&self) -> Option<u8> {
        let friendly = |f: &&super::factions::Faction| f.kind == FactionKind::CivilSettlement && f.status != FactionStatus::Hostile;
        self.factions.list.iter().find(friendly).map(|f| f.id)
    }

    /// Next planned event id, category, and scheduled tick (for `/foundry event next`).
    pub fn next_planned_event(&self, now: u64) -> Option<(String, EventCategory, u64)> {
        let reg = self.event_registry();
        if let Some(p) = &self.trade.events.planned {
            if let Some(def) = reg.get(&p.id) {
                return Some((def.id.clone(), def.category, p.at));
            }
        }
        let at = if self.trade.events.next_at > 0 { self.trade.events.next_at } else { now + FIRST_EVENT_DAY * DAY };
        let seed = self.seed() ^ u64::from(self.trade.events.count).wrapping_mul(0x9E37) ^ at;
        let def = self.pick_scheduled_event(&reg, at, seed, |_| true)?;
        Some((def.id.clone(), def.category, at))
    }

    /// The budget of random events; a settlement that just lost people has less to fear.
    fn event_budget(&self, now: u64, settings: EventSettings) -> f32 {
        let living = self.colonists.iter().filter(|c| c.prisoner.is_none()).count() as u32;
        let budget = event_registry::threat_budget(living, self.colony_wealth(), now / DAY, settings.difficulty);
        if self.rt.rules.storyteller { budget * self.story.adaptation } else { budget }
    }

    /// Fires the big event the storyteller has planned, or puts it off when none fits here now.
    fn story_event(&mut self, w: &mut dyn World, now: u64, reg: &EventRegistry) {
        let seed = self.seed() ^ now;
        let day_time = w.day_time();
        let fits = |d: &EventDef| d.category.is_big_threat() && ticks_until_its_hour(d, day_time) == 0;
        let fired = match self.pick_event(reg, now, seed, fits).cloned() {
            Some(def) => self.fire_event_def(w, now, &def, None, false),
            None => false,
        };
        if !fired {
            self.story_postpone(now);
        }
    }

    /// An event for the schedule; big threats are the storyteller's while there is one.
    fn pick_scheduled_event<'a>(&self, reg: &'a EventRegistry, now: u64, seed: u64, fits: impl Fn(&EventDef) -> bool) -> Option<&'a EventDef> {
        let told = self.rt.rules.storyteller;
        self.pick_event(reg, now, seed, |d| !(told && d.category.is_big_threat()) && fits(d))
    }

    fn pick_event<'a>(&self, reg: &'a EventRegistry, now: u64, seed: u64, fits: impl Fn(&EventDef) -> bool) -> Option<&'a EventDef> {
        let settings = self.event_settings();
        let budget = self.event_budget(now, settings);
        let eligible: Vec<&EventDef> = reg.all().filter(|d| self.event_def_ok(d, now) && fits(d)).collect();
        event_registry::pick_weighted_scaled(&eligible, budget, self.trade.events.last_big_threat_at, now, settings, seed, |d| super::colonist_requests::direction::event_scale(self, d.category.key()))
    }

    fn plan_next(&mut self, reg: &EventRegistry, at: u64, seed: u64) {
        self.trade.events.planned = self
            .pick_scheduled_event(reg, at, seed ^ at, |_| true)
            .map(|def| PlannedEvent { id: def.id.clone(), at, deferred: false });
    }

    /// Test aid (`/foundry debug event due`): the schedule rolls at the next pass, as if its time had come.
    pub fn event_due_now(&mut self, now: u64) {
        self.trade.events.next_at = now.max(1);
    }

    /// The random events: forced ones, then the schedule.
    pub(crate) fn events_step(&mut self, w: &mut dyn World, now: u64) {
        self.trade.events.last_tick = now;
        self.trade.events.temp_offsets.retain(|o| o.until > now);
        self.trade.events.light_offsets.retain(|o| o.until > now);
        self.trade.events.growth_stops.retain(|o| o.until > now);
        self.refresh_event_biomes(w);
        self.trade.events.festivals.retain(|f| f.until > now);
        self.gathering_step(w, now);
        self.blight_step(w, now);
        self.crate_step(w, now);
        self.mad_animal_step(w, now);
        self.trade.events.power_outages.retain(|o| o.until > now);
        self.trade.events.wildlife.retain(|o| o.until > now);
        self.trade.events.markers.retain(|m| m.expires_at > now);
        for (uuid, name) in std::mem::take(&mut self.rt.trade.renames) {
            w.guest_rename(uuid, &name);
        }
        for uuid in std::mem::take(&mut self.rt.trade.despawn) {
            w.guest_remove(uuid);
        }
        self.weather_events_step(w, now);
        self.hum_step(w, now);
        if self.trade.events.sleepers > 0 && self.room() && !self.has_active_guest("wanderer") && self.begin_guest_event(w, now, Kind::Wanderer) {
            self.trade.events.sleepers -= 1;
        }
        self.roof_collapse_step(w, now);
        self.rescue_scan(w, now);
        // Nobody free, no heart attack: its window pauses until someone is (see `cardiac_pass`).
        if self.has_free_colonist() {
            self.cardiac_pass(w, now);
        }
        super::peace_talks::expire(self, now);
        super::faction_demand::step(self, w, now);
        self.pending_structures_step(w, now);
        self.bandit_camp_step(w, now);
        self.war_machine_step(w, now);
        self.siege_camp_step(w, now);
        self.curse_stone_step(w, now);
        self.sealed_crypt_step(w, now);
        self.field_fortress_step(w);
        if let Some((id, at)) = self.rt.trade.force_event_id.take() {
            let _ = self.fire_event_by_id(w, now, &id, at);
            return;
        }
        if let Some(kind) = self.rt.trade.force_event.take() {
            self.begin_event(w, now, kind);
            return;
        }
        let settings = self.event_settings();
        if !settings.enabled {
            return;
        }
        let reg = self.event_registry();
        let told = self.rt.rules.storyteller;
        if told && self.raids.active.is_none() && self.story.due(now) == Some(super::storyteller::MajorKind::Event) {
            self.story_event(w, now, &reg);
            return;
        }
        let seed = self.seed() ^ u64::from(self.trade.events.count).wrapping_mul(0x9E37);
        if self.trade.events.next_at == 0 {
            let at = now + FIRST_EVENT_DAY * DAY + roll(seed) % DAY;
            self.trade.events.next_at = at;
            self.plan_next(&reg, at, seed);
            return;
        }
        if now < self.trade.events.next_at {
            if self.trade.events.planned.is_none() {
                let at = self.trade.events.next_at;
                self.plan_next(&reg, at, seed);
            }
            return;
        }
        let planned_def = self
            .trade
            .events
            .planned
            .as_ref()
            .and_then(|p| reg.get(&p.id))
            .filter(|d| self.event_def_ok(d, now))
            .filter(|d| !d.category.is_big_threat() || !told && event_registry::can_schedule_big_threat(self.trade.events.last_big_threat_at, now, settings))
            .filter(|d| d.category.threat_cost() == 0.0 || d.category.threat_cost() <= self.event_budget(now, settings));
        // An event waits for its hour once. If the hour never comes (a stopped clock, a night slept through),
        // another event takes its place.
        let day_time = w.day_time();
        let waited = self.trade.events.planned.as_ref().is_some_and(|p| p.deferred);
        let fits = |d: &EventDef| !waited || ticks_until_its_hour(d, day_time) == 0;
        let picked = planned_def.filter(|d| fits(d)).or_else(|| self.pick_scheduled_event(&reg, now, seed ^ now, fits)).cloned();
        let Some(def) = picked else {
            let retry = now + DAY / 2;
            self.trade.events.next_at = retry;
            self.trade.events.planned = None;
            return;
        };
        let wait = ticks_until_its_hour(&def, day_time);
        if wait > 0 {
            let at = now + wait;
            self.trade.events.next_at = at;
            self.trade.events.planned = Some(PlannedEvent { id: def.id.clone(), at, deferred: true });
            return;
        }
        if self.fire_event_def(w, now, &def, None, false) {
            self.trade.events.count += 1;
            let next_seed = self.seed() ^ u64::from(self.trade.events.count).wrapping_mul(0x9E37);
            let next_at = now + event_registry::next_event_delay(seed, settings, self.trade.events.last_big_threat_at, now);
            self.trade.events.next_at = next_at;
            self.plan_next(&reg, next_at, next_seed);
        } else {
            // A pick that cannot happen here is dropped, so the retry rolls a fresh one.
            self.trade.events.next_at = now + DAY / 2;
            self.trade.events.planned = None;
        }
    }

    /// Whether the event may fire now: its cooldown is over, nobody of its kind is still here, and there is room.
    pub fn event_ok(&self, kind: Kind, now: u64) -> bool {
        let reg = self.event_registry();
        if let Some(def) = reg.get(kind.key()) {
            return self.event_def_ok(def, now);
        }
        if self.trade.events.last.get(kind.key()).is_some_and(|t| now < t + kind.cooldown()) {
            return false;
        }
        let present = |f: &dyn Fn(&Role) -> bool| self.trade.guests.iter().any(|g| f(&g.role));
        match kind {
            Kind::Wanderer => self.room() && !present(&|r| matches!(r, Role::Wanderer { .. })),
            Kind::Refugee => self.room() && !present(&|r| matches!(r, Role::Refugee { .. })),
            Kind::Crash => (self.room() || !self.jail_cells().is_empty()) && !present(&|r| matches!(r, Role::Survivor { .. })),
            Kind::Visitor => self.tavern_spot().is_some() && self.room() && !present(&|r| matches!(r, Role::Hireable { tavern: true, .. })),
            Kind::WildPerson => self.room() && !present(&|r| matches!(r, Role::Wild { .. })),
        }
    }

    /// Fires a registered event by id (or short name) at an optional position override.
    pub fn fire_event_by_id(&mut self, w: &mut dyn World, now: u64, id: &str, at: Option<Pos>) -> Result<String, String> {
        let reg = self.event_registry();
        let Some(def) = reg.get(id).cloned() else {
            return Err(format!("Unknown event '{id}'"));
        };
        if self.fire_event_def(w, now, &def, at, true) {
            Ok(def.id)
        } else {
            Err(format!("Event '{}' could not spawn here", def.id))
        }
    }

    /// Runs a registered event's effects and records cooldown and pacing state.
    pub fn fire_event_def(&mut self, w: &mut dyn World, now: u64, def: &EventDef, at: Option<Pos>, forced: bool) -> bool {
        // The schedule shows sky lights only at night; a failed pick is retried half a day later.
        if !forced && !w.is_night() && def.effects.iter().any(|step| matches!(step, EffectStep::SkyLights { .. })) {
            return false;
        }
        let seed = self.seed() ^ now.wrapping_mul(31) ^ hash_id(&def.id);
        let rolled_duration = def.duration.map(|d| d.roll_ticks(seed ^ 0xD04A));
        // The impact and its marker share one spot.
        let impact = def.effects.iter().find_map(|step| match step {
            EffectStep::Meteor { radius, .. } => Some(*radius),
            _ => None,
        });
        let at = match impact {
            Some(radius) if at.is_none() => {
                let Some(spot) = self.meteor_spot(w, radius, seed ^ 0xE7E6) else { return false };
                Some(spot)
            }
            _ => at,
        };
        let mut done = 0;
        let waiting = self.trade.events.structures.len();
        for (idx, step) in def.effects.iter().enumerate() {
            let step_seed = roll(seed ^ (idx as u64).wrapping_mul(0x9E37_79B9));
            if self.execute_effect(w, now, def, step, at, rolled_duration, step_seed) {
                done += 1;
            } else if matches!(step, EffectStep::Meteor { .. }) || (done == 0 && matches!(step, EffectStep::Crates { .. })) {
                // Nothing came down: no marker, no letter and no cooldown.
                return false;
            }
        }
        if done == 0 {
            return false;
        }
        self.trade.events.last.insert(def.short_id().to_owned(), now);
        if def.short_id() != def.id {
            self.trade.events.last.insert(def.id.clone(), now);
        }
        // The storyteller's threat has come, even while its structure is still being placed.
        if def.category.is_big_threat() {
            self.story_struck(now);
        }
        let partial = done != def.effects.len();
        let queued = self.trade.events.structures.len() - waiting;
        // A queued structure is told about once it stands.
        if queued == 0 {
            self.announce_event(w, now, def, partial);
        }
        for p in &mut self.trade.events.structures[waiting..] {
            p.announce = Some(super::event_structures::Announce { def: def.id.clone(), partial, others: done > queued });
        }
        true
    }

    /// The log entry, the letter and the big-threat pause of an event that happened.
    fn announce_event(&mut self, w: &mut dyn World, now: u64, def: &EventDef, partial: bool) {
        let outcome = if partial { Outcome::Partial } else { Outcome::Done };
        event_log::record(&mut self.trade.events.log, event_log::Entry::of(def, now, outcome));
        if let Some(letter) = &def.letter {
            let fallback = letter.fallback.clone().unwrap_or_else(|| letter.key.clone());
            self.rt.jail.notes.push(Line::lit(fallback));
            if let Some(sound) = &letter.sound {
                w.event_letter_sound(&super::raid_run::receivers(self), sound);
            }
        }
        if def.category.is_big_threat() {
            self.trade.events.last_big_threat_at = Some(now);
        }
    }

    fn resolve_event_spot(&self, w: &dyn World, at: Option<Pos>, mode: SpawnAt, salt: u64) -> Option<Pos> {
        if let Some(p) = at {
            return Some(p);
        }
        match mode {
            SpawnAt::Edge => self.edge_spot(w, salt),
            SpawnAt::Point => Some(self.hall.unwrap_or(self.center)),
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn execute_effect(
        &mut self,
        w: &mut dyn World,
        now: u64,
        def: &EventDef,
        step: &EffectStep,
        at: Option<Pos>,
        rolled_duration: Option<u64>,
        seed: u64,
    ) -> bool {
        match step {
            EffectStep::DiseaseOutbreak { count } => {
                // Counts as fired even with nobody to strike, or the scheduler retries it every pass.
                self.disease_outbreak(w, now, count.roll(seed), seed);
                true
            }
            EffectStep::FactionPolitics {} => {
                if !std::mem::take(&mut self.rt.politics_ready) {
                    return false;
                }
                self.rt.politics = Some(seed);
                true
            }
            EffectStep::RansomOffer {} => {
                let Some(note) = super::ransom::event_offer(self, seed) else { return false };
                self.rt.jail.notes.push(note);
                true
            }
            EffectStep::PrisonBreak {} => self.plot_break(now),
            EffectStep::RoofCollapse {} => self.begin_roof_collapse(now, seed),
            EffectStep::FactionDemand {} => !w.peaceful() && super::faction_demand::open(self, now, seed),
            EffectStep::TaxCollector {} => {
                let Some(faction) = self.tax_faction() else { return false };
                self.begin_caravan(w, now, TraderKind::TaxCollector, faction)
            }
            EffectStep::PeaceTalks {} => super::peace_talks::invite(self, now, seed),
            EffectStep::Weather { kind, duration_ticks } => {
                use event_registry::WeatherKind;
                let duration = duration_ticks.roll(seed) as i32;
                match kind {
                    WeatherKind::Clear => w.event_set_weather(duration, 0, false, false),
                    WeatherKind::Rain => w.event_set_weather(0, duration, true, false),
                    WeatherKind::Thunder => w.event_set_weather(0, duration, true, true),
                }
            }
            EffectStep::Health { kind, amount, targets } => {
                use event_registry::HealthKind;
                if *kind == HealthKind::HeartAttack {
                    let pool = self.cardiac_candidates(&*w, now);
                    // Counts as fired, or the scheduler retries it every pass and nothing else runs.
                    if pool.is_empty() {
                        return true;
                    }
                    let i = pool[(roll(seed) % pool.len() as u64) as usize];
                    self.start_heart_attack(i, w, now);
                    return true;
                }
                let mut indices: Vec<usize> = (0..self.colonists.len())
                    .filter(|&i| self.colonists[i].prisoner.is_none() && self.colonists[i].leaving.is_none() && !self.colonists[i].body.is_dead())
                    .collect();
                if let MoodTargets::Random(n) = *targets {
                    let keep = (n as usize).min(indices.len());
                    let mut picked = Vec::with_capacity(keep);
                    for k in 0..keep {
                        let j = (roll(seed ^ k as u64) % indices.len() as u64) as usize;
                        picked.push(indices.swap_remove(j));
                    }
                    indices = picked;
                }
                let mut changed = false;
                for i in indices {
                    if *kind == HealthKind::FoodPoisoning {
                        if self.colonists[i].poison.is_some_and(|p| super::poison::stage(&p, now).is_some()) { continue; }
                        self.poison_colonist(i, now);
                        changed = true;
                    } else {
                        let damage = match kind {
                            HealthKind::Cut => super::body::Damage::Cut,
                            HealthKind::Stab => super::body::Damage::Stab,
                            HealthKind::Bullet => super::body::Damage::Bullet,
                            HealthKind::Blunt => super::body::Damage::Blunt,
                            HealthKind::Burn => super::body::Damage::Burn,
                            HealthKind::Bite => super::body::Damage::Bite,
                            HealthKind::FoodPoisoning | HealthKind::HeartAttack => unreachable!(),
                        };
                        let c = &mut self.colonists[i];
                        c.body.damage(&mut c.body_rng, amount.unwrap_or(0.0), damage);
                        changed = true;
                    }
                }
                changed
            }
            EffectStep::Guest { kind } => self.begin_guest_event(w, now, kind.to_kind()),
            EffectStep::MobEvent { kind } => super::mobs::events::force(self, w, *kind),
            EffectStep::RunFunction { function } => w.event_run_function(function),
            EffectStep::Structure { template, min_distance, max_distance } => {
                use super::event_structures as es;
                let center = at.unwrap_or_else(|| self.hall.unwrap_or(self.center));
                let (lo, hi) = (min_distance.unwrap_or(es::DEFAULT_MIN_DISTANCE), max_distance.unwrap_or(es::DEFAULT_MAX_DISTANCE));
                self.place_event_structure(w, now, center, template, lo, hi, seed, super::event_structures::Then::Nothing)
            }
            EffectStep::CurseStone {} => self.open_curse_stone(w, now, at, seed),
            EffectStep::BanditCamp {} => {
                let opened = self.open_bandit_camp(w, now, at, seed);
                // No room: cool down, or the scheduler retries this event every pass.
                if !opened && self.trade.events.bandit.is_none() {
                    self.trade.events.last.insert(def.id.clone(), now);
                }
                opened
            }
            EffectStep::WarMachine {} => {
                let landed = self.land_war_machine(w, now, at, seed);
                // No room: cool down, or the scheduler retries this event every pass.
                if !landed && self.trade.events.war_machine.is_none() {
                    self.trade.events.last.insert(def.id.clone(), now);
                }
                landed
            }
            EffectStep::SiegeCamp {} => {
                let opened = self.open_siege_camp(w, now, at, seed);
                // No room: cool down, or the scheduler retries this event every pass.
                if !opened && self.trade.events.siege.is_none() {
                    self.trade.events.last.insert(def.id.clone(), now);
                }
                opened
            }
            EffectStep::FieldFortress {} => {
                let opened = self.open_field_fortress(w, now, at, seed);
                // No room: cool down, or the scheduler retries this event every pass.
                if !opened && self.trade.events.fortress.is_none() {
                    self.trade.events.last.insert(def.id.clone(), now);
                }
                opened
            }
            EffectStep::SealedCrypt {} => {
                let buried = self.bury_sealed_crypt(w, now, at, seed);
                // No room: cool down, or the scheduler retries this event every pass.
                if !buried && self.trade.events.crypt.is_none() {
                    self.trade.events.last.insert(def.id.clone(), now);
                }
                buried
            }
            EffectStep::Mood { thought, raw, raw_range, duration_days, targets, area } => {
                let origin = at.unwrap_or_else(|| self.hall.unwrap_or(self.center));
                let mut indices: Vec<usize> = (0..self.colonists.len())
                    .filter(|&i| self.colonists[i].prisoner.is_none())
                    .filter(|&i| match area {
                        None => true,
                        Some(r) => w
                            .colonist_pos(self.colonists[i].id)
                            .is_none_or(|p| dist2(p, origin) <= f64::from(*r) * f64::from(*r)),
                    })
                    .collect();
                if let MoodTargets::Random(n) = *targets {
                    let keep = (n as usize).min(indices.len());
                    let mut picked = Vec::with_capacity(keep);
                    for k in 0..keep {
                        let j = (roll(seed ^ k as u64) % indices.len() as u64) as usize;
                        picked.push(indices.swap_remove(j));
                    }
                    indices = picked;
                }
                let known = thoughts::find(thought);
                let span = duration_days
                    .map(|d| u64::from(d) * DAY)
                    .or(rolled_duration)
                    .or_else(|| known.map(|d| d.span))
                    .unwrap_or(DAY);
                let mood_raw = raw_range.map(|[lo, hi]| {
                    let low = i64::from(lo);
                    let width = (i64::from(hi) - low + 1) as u64;
                    (low + (roll(seed) % width) as i64) as i32
                });
                for i in indices {
                    let c = &mut self.colonists[i];
                    if let (Some(kdef), None, None, None) = (known, raw, raw_range, duration_days) {
                        c.thoughts.add(kdef, now, &c.traits);
                    } else {
                        let pts = raw.or(mood_raw).or_else(|| known.map(|d| d.raw)).unwrap_or(0);
                        c.thoughts.add_raw(thought, pts, span, 1, DEFAULT_MULT, now, None);
                    }
                }
                true
            }
            EffectStep::SpawnMobs { entity, also, count, disposition, at: mode } => {
                let Some(pos) = self.resolve_event_spot(w, at, *mode, 0xE7E1 ^ seed) else { return false };
                let n = count.roll(seed ^ 0xA10B);
                let pick = (roll(seed ^ 0x517E) % (also.len() as u64 + 1)) as usize;
                let entity = pick.checked_sub(1).and_then(|k| also.get(k)).unwrap_or(entity);
                if *disposition == event_registry::MobDisposition::Tame {
                    w.event_spawn_herd(self.colony_id, entity, pos, n) > 0
                } else {
                    w.spawn_event_mobs(entity, pos, n, *disposition) > 0
                }
            }
            EffectStep::WildAnimal { change, radius } => {
                let near = at.unwrap_or_else(|| self.hall.unwrap_or(self.center));
                let Some(uuid) = w.event_wild_animal(self.colony_id, near, *radius, *change, seed) else { return false };
                if *change == super::event_registry::AnimalChange::Mad {
                    self.trade.events.mad.push(super::easy_events::MadAnimal { uuid, since: now, saw_day: false });
                }
                true
            }
            EffectStep::SpawnItems { loot_table, item, count, crates, at: mode } => {
                let Some(pos) = self.resolve_event_spot(w, at, *mode, 0xE7E2 ^ seed) else { return false };
                let n = count.map_or(1, |r| r.roll(seed ^ 0x17E3));
                w.spawn_event_items(pos, loot_table.as_deref(), item.as_deref(), n, *crates) > 0
            }
            EffectStep::Crates { loot_table, count, at: mode } => {
                let Some(pos) = self.resolve_event_spot(w, at, *mode, 0xE7E2 ^ seed) else { return false };
                self.drop_crates(w, pos, loot_table, count.roll(seed ^ 0x17E3), now)
            }
            EffectStep::Meteor { radius, at: mode } => {
                let Some(pos) = self.resolve_event_spot(w, at, *mode, 0xE7E6 ^ seed) else { return false };
                self.meteor_strike(w, pos, *radius, seed)
            }
            EffectStep::TemperatureOffset { delta_c, duration_ticks } => {
                let span = duration_ticks.or(rolled_duration).unwrap_or(DAY);
                self.trade.events.temp_offsets.push(TempOffsetEffect {
                    id: def.id.clone(),
                    delta_c: *delta_c,
                    until: now.saturating_add(span),
                });
                true
            }
            EffectStep::LightOffset { delta, duration_ticks } => {
                let span = duration_ticks.or(rolled_duration).unwrap_or(DAY);
                self.trade.events.light_offsets.push(LightOffsetEffect {
                    id: def.id.clone(),
                    delta: *delta,
                    until: now.saturating_add(span),
                });
                true
            }
            EffectStep::FestivalLights { duration_ticks } => {
                let span = duration_ticks.or(rolled_duration).unwrap_or(DAY / 4);
                self.trade.events.festivals.push(FestivalEffect { id: def.id.clone(), until: now.saturating_add(span), kind: FestivalKind::Lights });
                true
            }
            EffectStep::SkyLights { duration_ticks } => {
                let span = duration_ticks.or(rolled_duration).unwrap_or(DAY / 4);
                self.trade.events.festivals.push(FestivalEffect { id: def.id.clone(), until: now.saturating_add(span), kind: FestivalKind::Sky });
                self.gathering_step(w, now);
                true
            }
            EffectStep::Feast { duration_ticks } => {
                let span = duration_ticks.or(rolled_duration).unwrap_or(DAY / 6);
                self.host_feast(w, now, now.saturating_add(span), &def.id, seed)
            }
            EffectStep::GrassFire { chance } => {
                // The edge ring lies inside the claim, so the search starts past it.
                let Some(pos) = at.or_else(|| self.meteor_spot(w, 1, 0xE7E7 ^ seed)) else { return true };
                // A spared colony still had its heat wave.
                super::easy_events::grass_fire(self, w, pos, *chance, seed);
                true
            }
            EffectStep::LightningStorm { radius, duration_ticks } => {
                let Some(pos) = self.resolve_event_spot(w, at, SpawnAt::Edge, 0xE7E6 ^ seed) else { return false };
                let span = duration_ticks.or(rolled_duration).unwrap_or(STORM_TICKS);
                self.trade.events.storms.push(StormEffect {
                    id: def.id.clone(),
                    pos,
                    radius: *radius,
                    until: now.saturating_add(span),
                    next: now,
                    seed,
                });
                true
            }
            EffectStep::AirshipTrader { duration_ticks } => {
                let span = duration_ticks.or(rolled_duration).unwrap_or_else(|| super::orbital_trade::pass_ticks(seed));
                self.begin_airship(now, span, seed)
            }
            EffectStep::Drought { duration_ticks } => {
                let span = duration_ticks.or(rolled_duration).unwrap_or(DROUGHT_TICKS);
                if !w.event_set_weather(span.min(i32::MAX as u64) as i32, 0, false, false) {
                    return false;
                }
                self.trade.events.droughts.push(DroughtEffect { id: def.id.clone(), until: now.saturating_add(span) });
                true
            }
            EffectStep::AshFall { duration_ticks } => {
                let span = duration_ticks.or(rolled_duration).unwrap_or(super::ash_fall::ASH_TICKS);
                self.trade.events.ash.start(now, span);
                true
            }
            EffectStep::Hum { kind, tier, duration_ticks } => {
                let span = duration_ticks.or(rolled_duration).unwrap_or(super::hazards::HUM_TICKS);
                self.start_hum(w, *kind, tier.unwrap_or_else(|| super::hazards::HumTier::rolled(seed)), now, span);
                true
            }
            EffectStep::LavaFlow {} => self.start_lava_flow(w, now, seed, at),
            EffectStep::RiverFlood { duration_ticks } => {
                let span = duration_ticks.or(rolled_duration).unwrap_or(DAY);
                let started = self.start_river_flood(w, now, span);
                // No river to flood: cool down, or the scheduler keeps picking this event.
                if !started && self.trade.events.floods.is_empty() && w.block(self.center) != super::BlockView::Unloaded {
                    self.trade.events.last.insert(def.id.clone(), now);
                }
                started
            }
            EffectStep::Wildlife { percent, duration_ticks } => {
                let span = duration_ticks.or(rolled_duration).unwrap_or(DAY);
                self.trade.events.wildlife.push(WildlifeEffect {
                    id: def.id.clone(),
                    percent: *percent,
                    until: now.saturating_add(span),
                });
                true
            }
            EffectStep::PowerEffect { action, duration_ticks, radius } => match action {
                PowerAction::Outage => {
                    let span = duration_ticks.or(rolled_duration).unwrap_or(DAY / 4);
                    self.trade.events.power_outages.push(PowerOutageEffect {
                        id: def.id.clone(),
                        until: now.saturating_add(span),
                    });
                    true
                }
                PowerAction::ShortCircuit => {
                    let Some(pos) = self.resolve_event_spot(w, at, SpawnAt::Point, 0xE7E4 ^ seed) else { return false };
                    super::easy_events::short_circuit(w, pos, radius.unwrap_or(24), seed)
                }
            },
            EffectStep::CropEffect { action, radius, duration_ticks } => {
                let Some(pos) = self.resolve_event_spot(w, at, SpawnAt::Point, 0xE7E5 ^ seed) else { return false };
                let radius = radius.unwrap_or(action.default_radius());
                match action {
                    CropAction::Blight => self.start_blight(w, pos, radius, seed, now),
                    CropAction::Wither => self.wither_crops(w, pos, radius, seed),
                    CropAction::GrowthStop => {
                        let span = duration_ticks.or(rolled_duration).unwrap_or(DAY);
                        self.trade.events.growth_stops.push(GrowthStopEffect {
                            id: def.id.clone(),
                            center: pos,
                            radius,
                            until: now.saturating_add(span),
                        });
                        true
                    }
                }
            }
            EffectStep::FactionGoodwill { faction, delta } => {
                let target = match faction {
                    FactionTarget::Named(name) => self.factions.find(name).map(|f| f.id),
                    FactionTarget::RandomFriendly => self.factions.pick_friendly(seed, 1),
                    FactionTarget::RandomNonHostile => {
                        let pool: Vec<u8> = self
                            .factions
                            .list
                            .iter()
                            .filter(|f| f.status != FactionStatus::Hostile && !f.locked())
                            .map(|f| f.id)
                            .collect();
                        (!pool.is_empty()).then(|| pool[(roll(seed) % pool.len() as u64) as usize])
                    }
                    FactionTarget::RandomAny => {
                        let pool: Vec<u8> = self.factions.list.iter().filter(|f| !f.locked()).map(|f| f.id).collect();
                        (!pool.is_empty()).then(|| pool[(roll(seed) % pool.len() as u64) as usize])
                    }
                };
                let Some(fid) = target else { return false };
                self.factions.change_goodwill(fid, *delta, Why::Event, now);
                true
            }
            EffectStep::Marker { label_key, label_fallback, colour, duration_hours, at: mode } => {
                let Some(pos) = self.resolve_event_spot(w, at, *mode, 0xE7E3 ^ seed) else { return false };
                let span = duration_hours
                    .map(|h| u64::from(h) * 1_000)
                    .or(rolled_duration)
                    .unwrap_or(DAY);
                let marker_id = format!("event-{}-{}-{}", def.short_id(), pos[0], pos[2]);
                self.trade.events.markers.retain(|m| m.id != marker_id);
                self.trade.events.markers.push(EventMarker {
                    id: marker_id,
                    pos,
                    dimension: "minecraft:overworld".to_owned(),
                    label_key: label_key.clone(),
                    label_fallback: label_fallback.clone().unwrap_or_else(|| def.short_id().to_owned()),
                    colour: colour.unwrap_or(0xF1C40F),
                    expires_at: now.saturating_add(span),
                });
                true
            }
        }
    }

    /// Places `template` on free ground in the claim around `center` and sets `then` up, at once or after the server tick has placed it.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn place_event_structure(&mut self, w: &mut dyn World, now: u64, center: Pos, template: &str, lo: u32, hi: u32, seed: u64, then: super::event_structures::Then) -> bool {
        let p = super::event_structures::Pending {
            then,
            template: template.to_owned(),
            spot: [0; 3],
            size: [0; 3],
            center,
            ring: [lo, hi],
            seed,
            tries: 0,
            announce: None,
            asked: true,
        };
        self.find_structure_spot(w, now, p)
    }

    fn find_structure_spot(&mut self, w: &mut dyn World, now: u64, mut p: super::event_structures::Pending) -> bool {
        use super::event_structures as es;
        let protected = es::protected_boxes(self);
        let (center, [lo, hi]) = (p.center, p.ring);
        for n in 0..es::ATTEMPTS {
            let col = es::candidate(center, lo, hi, p.seed, n);
            let Some(spot) = super::traders::ground(w, col[0], col[2], center[1]) else { continue };
            let Some(size) = w.event_structure_size(&p.template, spot) else { return false };
            if es::in_claim(self, spot, size)
                && es::safe_volume(spot, size, center, hi as i32 + size[0].max(size[2]), &protected, |_| true)
                && w.event_volume_empty(spot, size)
            {
                (p.spot, p.size) = (spot, size);
                return match w.event_place_structure(&p.template, spot) {
                    Some(true) => self.structure_stands(w, now, p),
                    Some(false) => false,
                    None => {
                        self.trade.events.structures.push(p);
                        true
                    }
                };
            }
        }
        log::warn!("Foundry Settlements: no free spot in the claim for event structure '{}'", p.template);
        false
    }

    fn structure_stands(&mut self, w: &mut dyn World, now: u64, p: super::event_structures::Pending) -> bool {
        use super::event_structures::Then;
        let ok = match p.then {
            Then::Nothing => true,
            Then::BanditCamp => self.raise_bandit_camp(w, now, p.spot, p.size),
            Then::SiegeCamp(faction) => self.raise_siege_camp(w, now, faction, p.spot, p.size),
            Then::Fortress(faction) => self.raise_field_fortress(w, faction, p.spot, p.size),
        };
        if let Some(a) = p.announce.filter(|a| ok || a.others) {
            self.announce_structure(w, now, &a, !ok);
        }
        ok
    }

    fn announce_structure(&mut self, w: &mut dyn World, now: u64, a: &super::event_structures::Announce, failed: bool) {
        // Told once, by whichever of the event's structures gets there first.
        for p in &mut self.trade.events.structures {
            if p.announce.as_ref().is_some_and(|o| o.def == a.def) {
                p.announce = None;
            }
        }
        if let Some(def) = self.event_registry().get(&a.def).cloned() {
            self.announce_event(w, now, &def, a.partial || failed);
        }
    }

    /// A refused placement is tried on another spot a few times; then the event ends, and is told only if more of it happened.
    fn structure_refused(&mut self, w: &mut dyn World, now: u64, mut p: super::event_structures::Pending) {
        p.tries += 1;
        if p.tries < super::event_structures::PLACE_TRIES {
            p.seed = roll(p.seed);
            p.asked = true;
            if self.find_structure_spot(w, now, p.clone()) {
                return;
            }
        }
        log::warn!("Foundry Settlements: event structure '{}' could not be placed", p.template);
        if let Some(a) = p.announce.filter(|a| a.others) {
            self.announce_structure(w, now, &a, true);
        }
    }

    fn pending_structures_step(&mut self, w: &mut dyn World, now: u64) {
        for _ in 0..self.trade.events.structures.len() {
            let mut p = self.trade.events.structures.remove(0);
            let placed = if p.asked {
                w.event_structure_result(p.spot)
            } else if !super::event_structures::loaded(w, p.spot, p.size) {
                None
            } else if !w.event_volume_empty(p.spot, p.size) {
                // Read back from a save, and it stands: only its quest was lost.
                Some(true)
            } else {
                // Read back from a save with the ground still empty: the queue did not survive, so it is asked again.
                p.asked = true;
                w.event_place_structure(&p.template, p.spot)
            };
            match placed {
                None => self.trade.events.structures.push(p),
                Some(true) => {
                    self.structure_stands(w, now, p);
                }
                Some(false) => self.structure_refused(w, now, p),
            }
        }
    }

    /// Starts an event. False when there was no place to spawn (it is tried again at the next pass).
    pub fn begin_event(&mut self, w: &mut dyn World, now: u64, kind: Kind) -> bool {
        let reg = self.event_registry();
        if let Some(def) = reg.get(kind.key()).cloned() {
            return self.fire_event_def(w, now, &def, None, true);
        }
        let ok = self.begin_guest_event(w, now, kind);
        if ok {
            self.trade.events.last.insert(kind.key().to_owned(), now);
        }
        ok
    }

    pub(super) fn begin_guest_event(&mut self, w: &mut dyn World, now: u64, kind: Kind) -> bool {
        let seed = self.seed() ^ now.wrapping_mul(31) ^ (kind as u64);
        let Some(edge) = self.edge_spot(w, 0xE7E0 ^ (kind as u64) << 8) else { return false };
        match kind {
            Kind::Visitor => match hireable(self, w, now, edge, false, seed) {
                Ok(g) => {
                    let (name, spot) = (g.name.clone(), self.meeting_spot());
                    w.guest_walk(g.uuid, spot, 0.9);
                    self.trade.guests.push(g);
                    self.rt.jail.notes.push(line!("message.foundry_settlements.visitor_came", "%s came to the Tavern. Stay a day and they may join you free; or pay their fee with /foundry hire.", name));
                    true
                }
                Err(()) => false,
            },
            Kind::Wanderer => {
                let (skill, level) = skills(seed);
                let name = pick_name(self, roll(seed ^ 1));
                match w.guest_spawn(&format!("{name} (wanderer)"), centre(edge)) {
                    Ok(uuid) => {
                        w.guest_walk(uuid, self.meeting_spot(), 0.9);
                        self.rt.jail.notes.push(line!("message.foundry_settlements.wanderer_came", "%s, a level %s %s, wanders toward %s and wants to join.", name.clone(), level, skill.title_line(), self.name.clone()));
                        self.trade.guests.push(Guest { uuid, name, role: Role::Wanderer { skill, level }, arrived: now, leaves: now + STAY_MAX, edge, ..Guest::default() });
                        true
                    }
                    Err(_) => false,
                }
            }
            Kind::WildPerson => {
                let (skill, level) = skills(seed);
                let name = pick_name(self, roll(seed ^ 5));
                match w.guest_spawn(&format!("{name} (wild)"), centre(edge)) {
                    Ok(uuid) => {
                        self.rt.jail.notes.push(line!("message.foundry_settlements.wild_came", "A wild person wanders near %s: %s. A handler (Handling 7+) can tame them, or knock them down and rescue them.", self.name.clone(), name.clone()));
                        self.trade.guests.push(Guest { uuid, name, role: Role::Wild { skill, level, next_try: now }, arrived: now, leaves: now + STAY_MAX, edge, ..Guest::default() });
                        true
                    }
                    Err(_) => false,
                }
            }
            Kind::Refugee => {
                let (skill, level) = skills(seed);
                let name = pick_name(self, roll(seed ^ 2));
                match w.guest_spawn(&format!("{name} (refugee)"), centre(edge)) {
                    Ok(uuid) => {
                        // The raiders start a little behind them, farther out.
                        let (dx, dz) = ((edge[0] - self.center[0]) as f64, (edge[2] - self.center[2]) as f64);
                        let len = (dx * dx + dz * dz).sqrt().max(1.0);
                        let behind = [edge[0] + (dx / len * 14.0) as i32, edge[1], edge[2] + (dz / len * 14.0) as i32];
                        let at = super::traders::ground(w, behind[0], behind[2], edge[1]).unwrap_or(edge);
                        let n = w.spawn_raiders(at, 2 + (roll(seed ^ 3) % 3) as u32);
                        w.guest_walk(uuid, self.meeting_spot(), 1.3);
                        if n > 0 {
                            self.chronicle_add(super::chronicle::What::Raid, n.to_string(), now);
                        }
                        self.rt.jail.notes.push(line!("message.foundry_settlements.refugee_came", "%s is fleeing %s raiders toward %s! Shelter them and fight.", name.clone(), n, self.name.clone()));
                        let faction = self.factions.pick_friendly(roll(seed ^ 0xFAC), 1);
                        self.trade.guests.push(Guest { uuid, name, role: Role::Refugee { skill, level, sheltered: None }, arrived: now, leaves: now + 3 * DAY, edge, faction, ..Guest::default() });
                        true
                    }
                    Err(_) => false,
                }
            }
            Kind::Crash => {
                let (skill, level) = skills(seed);
                let name = pick_name(self, roll(seed ^ 4));
                match w.guest_spawn(&format!("{name} (crash survivor)"), centre(edge)) {
                    Ok(uuid) => {
                        self.rt.jail.notes.push(line!(
                            "message.foundry_settlements.crash_came",
                            "A transport pod crashed near %s %s %s: a survivor lies downed. Carry them to a hospital bed, or /foundry survivor capture.",
                            edge[0],
                            edge[1],
                            edge[2]
                        ));
                        let faction = self.factions.pick_friendly(roll(seed ^ 0xFAC), 1);
                        self.trade.guests.push(Guest { uuid, name, role: Role::Survivor { skill, level, rescue: Rescue::Down, capture: false }, arrived: now, leaves: now + DOWNED_FOR, edge, faction, ..Guest::default() });
                        true
                    }
                    Err(_) => false,
                }
            }
        }
    }

    /// The guests' rounds: arrival, shelter, stays, departures.
    pub(crate) fn guests_step(&mut self, w: &mut dyn World, now: u64) {
        let mut i = 0;
        while i < self.trade.guests.len() {
            let g = self.trade.guests[i].clone();
            let before = self.trade.guests.len();
            match self.guest_step(w, now, g) {
                Some(g) => {
                    if let Some(slot) = self.trade.guests.iter_mut().find(|s| s.uuid == g.uuid) {
                        *slot = g;
                    }
                    i += 1;
                }
                // Removed from the list by the step (joined or gone); never loop on a guest that stayed.
                None if self.trade.guests.len() >= before => i += 1,
                None => {}
            }
        }
    }

    fn guest_step(&mut self, w: &mut dyn World, now: u64, mut g: Guest) -> Option<Guest> {
        let drop_guest = |this: &mut Camp, w: &mut dyn World, uuid: u128| {
            w.guest_remove(uuid);
            this.trade.guests.retain(|x| x.uuid != uuid);
        };
        if g.caravan && self.trade.caravan.is_none() {
            drop_guest(self, w, g.uuid);
            return None;
        }
        if matches!(g.role, Role::Survivor { rescue: Rescue::Held, .. }) {
            return Some(g);
        }
        let never_leaves = matches!(g.role, Role::Settler { .. } | Role::Cured);
        let Some(pos) = w.guest_pos(g.uuid) else {
            if never_leaves {
                return Some(g);
            }
            g.missing += 1;
            if g.missing >= 60 {
                drop_guest(self, w, g.uuid);
                return None;
            }
            return Some(g);
        };
        g.missing = 0;
        if g.leaving && !never_leaves {
            if dist2(pos, g.edge) < 25.0 || now > g.leaves + 8_000 {
                drop_guest(self, w, g.uuid);
                return None;
            }
            w.guest_walk(g.uuid, g.edge, 1.0);
            return Some(g);
        }
        let spot = self.meeting_spot();
        match g.role.clone() {
            Role::Escort => self.walk_with_caravan(w, &g, 1),
            Role::Hireable { tavern, .. } => {
                if tavern {
                    if now >= g.leaves {
                        self.rt.jail.notes.push(line!("message.foundry_settlements.visitor_left", "%s left the Tavern.", g.name.clone()));
                        g.leaving = true;
                    } else {
                        w.guest_walk(g.uuid, spot, 0.8);
                        if g.stay_from.is_none() && dist2(pos, spot) < THERE2 {
                            g.stay_from = Some(now);
                        }
                        if stay_done(&g, now) && !g.told {
                            g.told = true;
                            self.rt.jail.notes.push(line!("message.foundry_settlements.visitor_ready", "%s has stayed a day and would join you free: /foundry hire.", g.name.clone()));
                        }
                    }
                } else {
                    self.walk_with_caravan(w, &g, 2);
                }
            }
            Role::Wanderer { .. } => {
                if now >= g.leaves {
                    g.leaving = true;
                } else if dist2(pos, spot) < THERE2 {
                    match self.join_guest(g.uuid, now) {
                        Some(_) => {
                            self.rt.jail.notes.push(line!("message.foundry_settlements.wanderer_joined", "%s joined the camp.", g.name.clone()));
                            return None;
                        }
                        None => {
                            self.rt.jail.notes.push(line!("message.foundry_settlements.wanderer_full", "%s found the camp full and moved on.", g.name.clone()));
                            g.leaving = true;
                        }
                    }
                } else {
                    w.guest_walk(g.uuid, spot, 0.9);
                }
            }
            Role::Refugee { skill, level, sheltered } => {
                let hostile = w.creatures(block_of(pos), 28).iter().filter(|c| self.is_threat(c)).count();
                if now >= g.leaves && sheltered.is_none() {
                    g.leaving = true;
                } else if let Some(since) = sheltered {
                    if now >= since + SHELTER_FOR {
                        if g.going_home {
                            self.returned_home(&mut g, now);
                        } else if self.join_guest(g.uuid, now).is_some() {
                            self.rt.jail.notes.push(line!("message.foundry_settlements.refugee_joined", "%s thanks the camp for the shelter and joined it.", g.name.clone()));
                            return None;
                        } else {
                            self.rt.jail.notes.push(line!("message.foundry_settlements.refugee_full", "%s is grateful, but the camp is full: they move on.", g.name.clone()));
                            self.returned_home(&mut g, now);
                        }
                    }
                } else if dist2(pos, spot) < THERE2 && hostile == 0 {
                    g.role = Role::Refugee { skill, level, sheltered: Some(now) };
                    self.rt.jail.notes.push(line!("message.foundry_settlements.refugee_safe", "%s is safe in the camp.", g.name.clone()));
                } else {
                    w.guest_walk(g.uuid, spot, 1.2);
                }
            }
            Role::Survivor { skill, level, rescue, capture } => match rescue {
                Rescue::Down => {
                    if now >= g.leaves {
                        self.rt.jail.notes.push(line!("message.foundry_settlements.survivor_died", "%s the downed survivor died.", g.name.clone()));
                        drop_guest(self, w, g.uuid);
                        return None;
                    }
                }
                Rescue::Carried => {
                    // Whoever carries them lost the duty: back on the ground.
                    let carried = self.colonists.iter().any(|c| matches!(c.duty, Some(Duty::Rescue { guest, .. }) if guest == g.uuid));
                    if !carried {
                        g.role = Role::Survivor { skill, level, rescue: Rescue::Down, capture };
                    }
                }
                Rescue::Held => {}
                Rescue::Resting { since, bed } => {
                    if dist2(pos, bed) > 4.0 {
                        w.guest_place(g.uuid, [f64::from(bed[0]) + 0.5, f64::from(bed[1]) + 0.6, f64::from(bed[2]) + 0.5]);
                    }
                    if now >= since + HEAL_FOR {
                        let joins = !g.going_home && prison::recruit_roll(self.seed(), (g.uuid as u64) ^ ((g.uuid >> 64) as u64), self.mean_mood().max(0) + 30, self.colonists.len() as u32, false);
                        if let Some(id) = joins.then(|| self.join_guest(g.uuid, now)).flatten() {
                            // B-4: the survivor who was carried to a bed and healed feels "Rescued".
                            self.on_colonist_rescued(id, now);
                            self.rt.jail.notes.push(line!("message.foundry_settlements.survivor_joined", "%s has healed and asks to stay: they joined the camp.", g.name.clone()));
                            return None;
                        }
                        self.rt.jail.notes.push(line!("message.foundry_settlements.survivor_left", "%s has healed, thanks the camp and moves on.", g.name.clone()));
                        self.returned_home(&mut g, now);
                        g.leaves = now;
                    }
                }
            },
            Role::Settler { .. } => {}
            Role::Cured => {
                if !super::claims::Claim::of(self).holds(block_of(pos)) {
                    w.guest_walk(g.uuid, self.hall.unwrap_or(self.center), 0.9);
                }
            }
            // KIDNAP K7b (begin)
            Role::Messenger => {
                let target = self.hall.unwrap_or(self.center);
                if dist2(pos, target) > THERE2 {
                    w.guest_walk(g.uuid, target, 1.0);
                }
            }
            // KIDNAP K7b (end)
            Role::Fighter => g.leaving = now >= g.leaves || self.fighter_step(w, g.uuid, pos),
            Role::Wild { next_try, .. } => {
                if now >= g.leaves {
                    g.leaving = true;
                } else {
                    self.wild_step(w, now, &g, next_try);
                }
            }
        }
        Some(g)
    }

    /// A rescued guest walks home healthy: its faction is grateful.
    fn returned_home(&mut self, g: &mut Guest, now: u64) {
        g.leaving = true;
        let Some(id) = g.faction else { return };
        if self.factions.record(id, Why::RescuedReturned, now).delta > 0.0 {
            let name = self.factions.get(id).map(|f| f.name.clone()).unwrap_or_default();
            self.rt.jail.notes.push(line!("message.foundry_settlements.returned_home", "%s is grateful that %s came home safe.", name, g.name.clone()));
        }
    }

    /// Refugees and survivors here now are sent home once safe or healed, instead of joining. How many.
    pub fn send_home(&mut self) -> usize {
        let mut n = 0;
        for g in self.trade.guests.iter_mut().filter(|g| !g.leaving && matches!(g.role, Role::Refugee { .. } | Role::Survivor { .. })) {
            g.going_home = true;
            n += 1;
        }
        n
    }

    /// An escort or caravan hireling stands near the trader, or follows them out.
    fn walk_with_caravan(&self, w: &mut dyn World, g: &Guest, k: i32) {
        let Some(car) = self.trade.caravan.as_ref() else { return };
        if car.departing {
            w.guest_walk(g.uuid, car.edge, 1.0);
        } else {
            w.guest_walk(g.uuid, [car.spot[0] + k, car.spot[1], car.spot[2] + 1], 0.9);
        }
    }

    /// Sends the nearest free colonist (a doctor first) to a downed survivor, when a bed or cell waits for them.
    fn rescue_scan(&mut self, w: &mut dyn World, now: u64) {
        let downed: Vec<(u128, String, bool)> = self
            .trade
            .guests
            .iter()
            .filter_map(|g| match g.role {
                Role::Survivor { rescue: Rescue::Down, capture, .. } => Some((g.uuid, g.name.clone(), capture)),
                _ => None,
            })
            .collect();
        for (uuid, name, capture) in downed {
            if self.colonists.iter().any(|c| matches!(c.duty, Some(Duty::Rescue { guest, .. }) if guest == uuid)) {
                continue;
            }
            let Some(at) = w.guest_pos(uuid).map(block_of) else { continue };
            let cells = self.jail_cells();
            let dest = if capture { self.free_cot(&cells) } else { self.survivor_bed() };
            if dest.is_none() {
                if let Some(g) = self.trade.guests.iter_mut().find(|g| g.uuid == uuid).filter(|g| !g.told) {
                    g.told = true;
                    let note = if capture {
                        line!("message.foundry_settlements.survivor_no_cell", "No free prison cell for %s.", name)
                    } else {
                        line!("message.foundry_settlements.survivor_no_bed", "No free bed for %s: build a hospital bed.", name)
                    };
                    self.rt.jail.notes.push(note);
                }
                continue;
            }
            let pick = (0..self.colonists.len())
                .filter(|&i| {
                    let c = &self.colonists[i];
                    c.prisoner.is_none() && c.duty.is_none() && c.leaving.is_none() && !c.asleep && !c.sick && !c.drafted
                })
                .filter_map(|i| Some((i, dist2(w.colonist_pos(self.colonists[i].id)?, at))))
                .filter(|(_, d)| *d < 60.0 * 60.0)
                .min_by(|a, b| {
                    let doc = |i: usize| !(self.colonists[i].hired == Some(Work::Doctor) || self.colonists[i].priorities.get(Work::Doctor).is_some());
                    (doc(a.0), a.1).partial_cmp(&(doc(b.0), b.1)).unwrap_or(std::cmp::Ordering::Equal)
                });
            let Some((i, _)) = pick else { continue };
            self.abort(i);
            self.colonists[i].duty = Some(Duty::Rescue { guest: uuid, since: now });
            self.colonists[i].status = line!("status.foundry_settlements.rescuing", "Rescuing %s", name);
        }
    }

    /// A colonist's rescue: walk to the survivor, carry them to the bed (or cell), lay them down.
    pub(crate) fn rescue_round(&mut self, w: &mut dyn World, i: usize, now: u64, guest: u128, since: u64, pos: Option<[f64; 3]>) -> (bool, Option<Duty>) {
        let id = self.colonists[i].id;
        let keep = Some(Duty::Rescue { guest, since });
        let (Some(pos), Some(gi)) = (pos, self.trade.guests.iter().position(|g| g.uuid == guest)) else { return (true, None) };
        let Role::Survivor { skill, level, rescue, capture } = self.trade.guests[gi].role.clone() else { return (true, None) };
        let set = |this: &mut Camp, r: Rescue| this.trade.guests[gi].role = Role::Survivor { skill, level, rescue: r, capture };
        if now > since + CARRY_TIMEOUT {
            set(self, Rescue::Down);
            return (true, None);
        }
        match rescue {
            Rescue::Down => {
                let Some(at) = w.guest_pos(guest) else { return (true, None) };
                if dist2(pos, block_of(at)) > NEAR2 {
                    super::infest::civil_walk(self, i, w, block_of(at), 1.1);
                    return (false, keep);
                }
                set(self, Rescue::Carried);
                (false, keep)
            }
            Rescue::Carried => {
                let cells = self.jail_cells();
                let dest = if capture { self.free_cot(&cells) } else { self.survivor_bed() };
                let Some(dest) = dest else {
                    set(self, Rescue::Down);
                    return (true, None);
                };
                w.guest_place(guest, [pos[0], pos[1] + 0.1, pos[2]]);
                if dist2(pos, dest) > NEAR2 {
                    super::infest::civil_walk(self, i, w, dest, 1.0);
                    return (false, keep);
                }
                if capture {
                    self.jail_survivor(w, guest, dest, now);
                } else {
                    self.rest_survivor(w, guest, dest, now);
                }
                (true, None)
            }
            Rescue::Held | Rescue::Resting { .. } => (true, None),
        }
    }

    /// To the cell as a captive: the prison takes over.
    pub(crate) fn jail_survivor(&mut self, w: &mut dyn World, guest: u128, cot: Pos, now: u64) {
        let Some(gi) = self.trade.guests.iter().position(|g| g.uuid == guest) else { return };
        w.guest_remove(guest);
        let gone = self.trade.guests.remove(gi);
        let (name, faction) = (gone.name.clone(), gone.faction);
        match w.jail(&name, cot) {
            Ok(uuid) => {
                self.add_guest_prisoner(uuid, &gone, faction, cot, now);
                self.rt.jail.notes.push(line!("message.foundry_settlements.survivor_jailed", "%s was locked in a cell.", name));
            }
            Err(_) => self.rt.jail.notes.push(line!("message.foundry_settlements.survivor_lost", "%s slipped away.", name)),
        }
    }

    pub(crate) fn rest_survivor(&mut self, w: &mut dyn World, guest: u128, bed: Pos, now: u64) {
        let Some(g) = self.trade.guests.iter_mut().find(|g| g.uuid == guest) else { return };
        let Role::Survivor { rescue, .. } = &mut g.role else { return };
        *rescue = Rescue::Resting { since: now, bed };
        g.leaves = now + HEAL_FOR + DAY;
        let name = g.name.clone();
        w.guest_place(guest, [f64::from(bed[0]) + 0.5, f64::from(bed[1]) + 0.6, f64::from(bed[2]) + 0.5]);
        self.rt.jail.notes.push(line!("message.foundry_settlements.survivor_resting", "%s lies in a bed and is healing.", name));
    }
}

/// The line for a kind's debug name list.
pub fn kinds_line() -> Line {
    Line::lit(Kind::ALL.iter().map(|k| k.key()).collect::<Vec<_>>().join(", "))
}

fn hash_id(id: &str) -> u64 {
    id.bytes().fold(0xCBF2_9CE4_8422_2325u64, |h, b| h.wrapping_mul(0x1000_0000_01B3) ^ u64::from(b))
}
