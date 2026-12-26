use super::event_structures::is_resource_id;
use super::events::Kind as GuestKind;
use super::narrator_styles::NarratorStyle;
use super::recreation::roll;
use super::rules::Rules;
use super::seasons::Season;
use super::traders::DAY;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fmt;

pub const SHIPPED_EVENTS: [(&str, &str); 50] = [
    ("foundry_settlements:faction_politics", include_str!("../../data/foundry_settlements/foundry_events/faction_politics.json")),
    ("foundry_settlements:wanderer", include_str!("../../data/foundry_settlements/foundry_events/wanderer.json")),
    ("foundry_settlements:refugee", include_str!("../../data/foundry_settlements/foundry_events/refugee.json")),
    ("foundry_settlements:crash", include_str!("../../data/foundry_settlements/foundry_events/crash.json")),
    ("foundry_settlements:visitor", include_str!("../../data/foundry_settlements/foundry_events/visitor.json")),
    ("foundry_settlements:night_lights", include_str!("../../data/foundry_settlements/foundry_events/night_lights.json")),
    ("foundry_settlements:colony_feast", include_str!("../../data/foundry_settlements/foundry_events/colony_feast.json")),
    ("foundry_settlements:animals_join", include_str!("../../data/foundry_settlements/foundry_events/animals_join.json")),
    ("foundry_settlements:animal_self_tame", include_str!("../../data/foundry_settlements/foundry_events/animal_self_tame.json")),
    ("foundry_settlements:supply_crates", include_str!("../../data/foundry_settlements/foundry_events/supply_crates.json")),
    ("foundry_settlements:meteorite", include_str!("../../data/foundry_settlements/foundry_events/meteorite.json")),
    ("foundry_settlements:masterwork", include_str!("../../data/foundry_settlements/foundry_events/masterwork.json")),
    ("foundry_settlements:heat_wave", include_str!("../../data/foundry_settlements/foundry_events/heat_wave.json")),
    ("foundry_settlements:cold_snap", include_str!("../../data/foundry_settlements/foundry_events/cold_snap.json")),
    ("foundry_settlements:eclipse", include_str!("../../data/foundry_settlements/foundry_events/eclipse.json")),
    ("foundry_settlements:power_storm", include_str!("../../data/foundry_settlements/foundry_events/power_storm.json")),
    ("foundry_settlements:short_circuit", include_str!("../../data/foundry_settlements/foundry_events/short_circuit.json")),
    ("foundry_settlements:mad_animal", include_str!("../../data/foundry_settlements/foundry_events/mad_animal.json")),
    ("foundry_settlements:crop_blight", include_str!("../../data/foundry_settlements/foundry_events/crop_blight.json")),
    ("foundry_settlements:social_letter", include_str!("../../data/foundry_settlements/foundry_events/social_letter.json")),
    ("foundry_settlements:eerie_hum", include_str!("../../data/foundry_settlements/foundry_events/eerie_hum.json")),
    ("foundry_settlements:calm_wind", include_str!("../../data/foundry_settlements/foundry_events/calm_wind.json")),
    ("foundry_settlements:ransom_offer", include_str!("../../data/foundry_settlements/foundry_events/ransom_offer.json")),
    ("foundry_settlements:heart_attack", include_str!("../../data/foundry_settlements/foundry_events/heart_attack.json")),
    ("foundry_settlements:long_winter", include_str!("../../data/foundry_settlements/foundry_events/long_winter.json")),
    ("foundry_settlements:tax_collector", include_str!("../../data/foundry_settlements/foundry_events/tax_collector.json")),
    ("foundry_settlements:wild_person", include_str!("../../data/foundry_settlements/foundry_events/wild_person.json")),
    ("foundry_settlements:lightning_storm", include_str!("../../data/foundry_settlements/foundry_events/lightning_storm.json")),
    ("foundry_settlements:drought", include_str!("../../data/foundry_settlements/foundry_events/drought.json")),
    ("foundry_settlements:river_flood", include_str!("../../data/foundry_settlements/foundry_events/river_flood.json")),
    ("foundry_settlements:lava_flow", include_str!("../../data/foundry_settlements/foundry_events/lava_flow.json")),
    ("foundry_settlements:airship_trader", include_str!("../../data/foundry_settlements/foundry_events/airship_trader.json")),
    ("foundry_settlements:prison_break", include_str!("../../data/foundry_settlements/foundry_events/prison_break.json")),
    ("foundry_settlements:ash_fall", include_str!("../../data/foundry_settlements/foundry_events/ash_fall.json")),
    ("foundry_settlements:disease_outbreak", include_str!("../../data/foundry_settlements/foundry_events/disease_outbreak.json")),
    ("foundry_settlements:peace_talks", include_str!("../../data/foundry_settlements/foundry_events/peace_talks.json")),
    ("foundry_settlements:roof_collapse", include_str!("../../data/foundry_settlements/foundry_events/roof_collapse.json")),
    ("foundry_settlements:faction_demand", include_str!("../../data/foundry_settlements/foundry_events/faction_demand.json")),
    ("foundry_settlements:bandit_camp", include_str!("../../data/foundry_settlements/foundry_events/bandit_camp.json")),
    ("foundry_settlements:war_machine", include_str!("../../data/foundry_settlements/foundry_events/war_machine.json")),
    ("foundry_settlements:siege_camp", include_str!("../../data/foundry_settlements/foundry_events/siege_camp.json")),
    ("foundry_settlements:curse_stone", include_str!("../../data/foundry_settlements/foundry_events/curse_stone.json")),
    ("foundry_settlements:sealed_crypt", include_str!("../../data/foundry_settlements/foundry_events/sealed_crypt.json")),
    ("foundry_settlements:field_fortress", include_str!("../../data/foundry_settlements/foundry_events/field_fortress.json")),
    ("foundry_settlements:rampage", include_str!("../../data/foundry_settlements/foundry_events/rampage.json")),
    ("foundry_settlements:insanity", include_str!("../../data/foundry_settlements/foundry_events/insanity.json")),
    ("foundry_settlements:migration", include_str!("../../data/foundry_settlements/foundry_events/migration.json")),
    ("foundry_settlements:sniffer", include_str!("../../data/foundry_settlements/foundry_events/sniffer.json")),
    ("foundry_settlements:undead", include_str!("../../data/foundry_settlements/foundry_events/undead.json")),
    ("foundry_settlements:sunpetal_bloom", include_str!("../../data/foundry_settlements/foundry_events/sunpetal_bloom.json")),
];

pub const KNOWN_EFFECT_TYPES: [&str; 44] = [
    "feast",
    "sky_lights",
    "grass_fire",
    "wild_animal",
    "faction_politics",
    "weather",
    "health",
    "mood",
    "spawn_mobs",
    "spawn_items",
    "temperature_offset",
    "light_offset",
    "power_effect",
    "crop_effect",
    "crates",
    "meteor",
    "faction_goodwill",
    "marker",
    "guest",
    "structure",
    "run_function",
    "ransom_offer",
    "wildlife",
    "tax_collector",
    "lightning_storm",
    "drought",
    "festival_lights",
    "prison_break",
    "ash_fall",
    "hum",
    "disease_outbreak",
    "peace_talks",
    "roof_collapse",
    "faction_demand",
    "bandit_camp",
    "war_machine",
    "siege_camp",
    "sealed_crypt",
    "field_fortress",
    "airship_trader",
    "river_flood",
    "lava_flow",
    "curse_stone",
    "mob_event",
];

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EventCategory {
    ThreatBig,
    ThreatSmall,
    Good,
    Neutral,
    Weather,
}

impl EventCategory {
    pub fn key(self) -> &'static str {
        match self {
            EventCategory::ThreatBig => "threat_big",
            EventCategory::ThreatSmall => "threat_small",
            EventCategory::Good => "good",
            EventCategory::Neutral => "neutral",
            EventCategory::Weather => "weather",
        }
    }

    pub fn is_big_threat(self) -> bool {
        matches!(self, EventCategory::ThreatBig)
    }

    pub fn threat_cost(self) -> f32 {
        match self {
            EventCategory::ThreatBig => 100.0,
            EventCategory::ThreatSmall => 35.0,
            EventCategory::Good | EventCategory::Neutral | EventCategory::Weather => 0.0,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EventDifficulty {
    Easy,
    Normal,
    Hard,
}

impl EventDifficulty {
    pub fn parse(s: &str) -> Option<EventDifficulty> {
        match s.trim().to_ascii_lowercase().as_str() {
            "easy" => Some(EventDifficulty::Easy),
            "normal" => Some(EventDifficulty::Normal),
            "hard" => Some(EventDifficulty::Hard),
            _ => None,
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            EventDifficulty::Easy => "easy",
            EventDifficulty::Normal => "normal",
            EventDifficulty::Hard => "hard",
        }
    }

    pub fn budget_scale(self) -> f32 {
        match self {
            EventDifficulty::Easy => 0.65,
            EventDifficulty::Normal => 1.0,
            EventDifficulty::Hard => 1.45,
        }
    }

    pub fn gap_scale(self) -> f64 {
        match self {
            EventDifficulty::Easy => 1.3,
            EventDifficulty::Normal => 1.0,
            EventDifficulty::Hard => 0.75,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EventSettings {
    pub enabled: bool,
    pub difficulty: EventDifficulty,
    pub min_gap_days: u32,
    pub narrator: NarratorStyle,
}

impl EventSettings {
    pub fn of(r: &Rules) -> EventSettings {
        EventSettings {
            enabled: r.events_enabled,
            difficulty: EventDifficulty::parse(&r.events_difficulty).unwrap_or(EventDifficulty::Normal),
            min_gap_days: r.events_min_gap_days.max(0) as u32,
            narrator: NarratorStyle::parse(&r.events_narrator).unwrap_or_default(),
        }
    }

    pub fn min_gap_ticks(self) -> u64 {
        u64::from(self.min_gap_days) * DAY
    }
}

impl Default for EventSettings {
    fn default() -> EventSettings {
        EventSettings::of(&Rules::default())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum IntRange {
    Fixed(u32),
    Range([u32; 2]),
}

impl IntRange {
    pub fn bounds(self) -> (u32, u32) {
        match self {
            IntRange::Fixed(n) => (n, n),
            IntRange::Range([lo, hi]) => (lo, hi),
        }
    }

    pub fn roll(self, seed: u64) -> u32 {
        let (lo, hi) = self.bounds();
        if hi <= lo {
            return lo;
        }
        lo + (roll(seed) % u64::from(hi - lo + 1)) as u32
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DurationSpec {
    Ticks(IntRange),
    Days(IntRange),
}

impl DurationSpec {
    pub fn validate(self) -> Result<(), String> {
        let (lo, hi) = match self {
            DurationSpec::Ticks(r) | DurationSpec::Days(r) => r.bounds(),
        };
        if lo > hi {
            return Err(format!("duration min ({lo}) exceeds max ({hi})"));
        }
        Ok(())
    }

    pub fn roll_ticks(self, seed: u64) -> u64 {
        match self {
            DurationSpec::Ticks(r) => u64::from(r.roll(seed)),
            DurationSpec::Days(r) => u64::from(r.roll(seed)) * DAY,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LetterKind {
    Good,
    Bad,
    #[default]
    Neutral,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LetterSpec {
    pub key: String,
    #[serde(default)]
    pub fallback: Option<String>,
    #[serde(default)]
    pub kind: LetterKind,
    #[serde(default)]
    pub sound: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct EventRequires {
    pub buildings: Vec<String>,
    pub blocks: Vec<String>,
    pub research: Vec<String>,
    pub rules: Vec<String>,
    pub room: bool,
    pub room_or_jail: bool,
    pub no_active_guest: Option<String>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MoodTargets {
    #[default]
    All,
    Random(u32),
}

/// What a `wild_animal` step does to one wild animal near the colony.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AnimalChange {
    Tame,
    Mad,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MobDisposition {
    #[default]
    Hostile,
    Frenzied,
    Tame,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SpawnAt {
    #[default]
    Edge,
    Point,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FactionTarget {
    #[default]
    RandomFriendly,
    RandomNonHostile,
    RandomAny,
    Named(String),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GuestEventKind {
    Wanderer,
    Refugee,
    Crash,
    Visitor,
    WildPerson,
}

impl GuestEventKind {
    pub fn to_kind(self) -> GuestKind {
        match self {
            GuestEventKind::Wanderer => GuestKind::Wanderer,
            GuestEventKind::Refugee => GuestKind::Refugee,
            GuestEventKind::Crash => GuestKind::Crash,
            GuestEventKind::Visitor => GuestKind::Visitor,
            GuestEventKind::WildPerson => GuestKind::WildPerson,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PowerAction {
    Outage,
    ShortCircuit,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CropAction {
    /// Spreads from plant to plant until harvested.
    Blight,
    /// Kills a patch of planted crops at once.
    Wither,
    /// Planted crops near the spot do not grow for a while.
    GrowthStop,
}

impl CropAction {
    pub fn default_radius(self) -> u32 {
        match self {
            CropAction::Blight | CropAction::Wither => 3,
            CropAction::GrowthStop => 128,
        }
    }

    pub fn max_radius(self) -> u32 {
        match self {
            CropAction::Blight | CropAction::Wither => 32,
            CropAction::GrowthStop => 128,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WeatherKind { Clear, Rain, Thunder }

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HealthKind { FoodPoisoning, Cut, Stab, Bullet, Blunt, Burn, Bite, HeartAttack }

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum EffectStep {
    RansomOffer {},
    TaxCollector {},
    PrisonBreak {},
    DiseaseOutbreak { count: IntRange },
    PeaceTalks {},
    RoofCollapse {},
    FactionDemand {},
    BanditCamp {},
    WarMachine {},
    SiegeCamp {},
    CurseStone {},
    SealedCrypt {},
    FieldFortress {},
    FactionPolitics {},
    AirshipTrader {
        #[serde(default)]
        duration_ticks: Option<u64>,
    },
    Weather { kind: WeatherKind, duration_ticks: IntRange },
    Health { kind: HealthKind, #[serde(default)] amount: Option<f32>, #[serde(default)] targets: MoodTargets },
    Mood {
        thought: String,
        #[serde(default)]
        raw: Option<i32>,
        #[serde(default)]
        raw_range: Option<[i32; 2]>,
        #[serde(default)]
        duration_days: Option<u32>,
        #[serde(default)]
        targets: MoodTargets,
        #[serde(default)]
        area: Option<u32>,
    },
    SpawnMobs {
        entity: String,
        /// Other kinds one of which may come instead of `entity`.
        #[serde(default)]
        also: Vec<String>,
        count: IntRange,
        #[serde(default)]
        disposition: MobDisposition,
        #[serde(default)]
        at: SpawnAt,
    },
    SpawnItems {
        #[serde(default)]
        loot_table: Option<String>,
        #[serde(default)]
        item: Option<String>,
        #[serde(default)]
        count: Option<IntRange>,
        #[serde(default)]
        crates: bool,
        #[serde(default)]
        at: SpawnAt,
    },
    Crates {
        loot_table: String,
        count: IntRange,
        #[serde(default)]
        at: SpawnAt,
    },
    Meteor {
        radius: u32,
        #[serde(default)]
        at: SpawnAt,
    },
    TemperatureOffset {
        delta_c: f32,
        #[serde(default)]
        duration_ticks: Option<u64>,
    },
    LightOffset {
        delta: i8,
        #[serde(default)]
        duration_ticks: Option<u64>,
    },
    Wildlife {
        percent: u8,
        #[serde(default)]
        duration_ticks: Option<u64>,
    },
    PowerEffect {
        action: PowerAction,
        #[serde(default)]
        duration_ticks: Option<u64>,
        #[serde(default)]
        radius: Option<u32>,
    },
    LightningStorm {
        #[serde(default = "default_storm_radius")]
        radius: u32,
        #[serde(default)]
        duration_ticks: Option<u64>,
    },
    Drought {
        #[serde(default)]
        duration_ticks: Option<u64>,
    },
    FestivalLights {
        #[serde(default)]
        duration_ticks: Option<u64>,
    },
    Feast {
        #[serde(default)]
        duration_ticks: Option<u64>,
    },
    SkyLights {
        #[serde(default)]
        duration_ticks: Option<u64>,
    },
    GrassFire {
        chance: u8,
    },
    WildAnimal {
        change: AnimalChange,
        radius: u32,
    },
    AshFall {
        #[serde(default)]
        duration_ticks: Option<u64>,
    },
    Hum {
        kind: super::hazards::HumKind,
        /// Rolled when it starts, if the file does not name it.
        #[serde(default)]
        tier: Option<super::hazards::HumTier>,
        #[serde(default)]
        duration_ticks: Option<u64>,
    },
    LavaFlow {},
    RiverFlood {
        #[serde(default)]
        duration_ticks: Option<u64>,
    },
    CropEffect {
        action: CropAction,
        #[serde(default)]
        radius: Option<u32>,
        #[serde(default)]
        duration_ticks: Option<u64>,
    },
    FactionGoodwill {
        #[serde(default)]
        faction: FactionTarget,
        delta: f32,
    },
    Marker {
        label_key: String,
        #[serde(default)]
        label_fallback: Option<String>,
        #[serde(default)]
        colour: Option<u32>,
        #[serde(default)]
        duration_hours: Option<u32>,
        #[serde(default)]
        at: SpawnAt,
    },
    Guest {
        kind: GuestEventKind,
    },
    MobEvent {
        kind: super::mobs::MobEventKind,
    },
    Structure {
        template: String,
        #[serde(default)]
        min_distance: Option<u32>,
        #[serde(default)]
        max_distance: Option<u32>,
    },
    RunFunction {
        function: String,
    },
}

fn default_storm_radius() -> u32 {
    super::weather_events::STORM_RADIUS
}

impl EffectStep {
    pub fn validate(&self) -> Result<(), String> {
        match self {
            EffectStep::Weather { duration_ticks, .. } => {
                let (lo, hi) = duration_ticks.bounds();
                if lo == 0 || lo > hi || hi > i32::MAX as u32 {
                    return Err("weather duration_ticks must be ordered and within 1..=2147483647".into());
                }
                Ok(())
            }
            EffectStep::Health { kind, amount, targets } => {
                if matches!(targets, MoodTargets::Random(0)) {
                    return Err("health random target count must be at least 1".into());
                }
                match (kind, amount) {
                    (HealthKind::FoodPoisoning, None) => Ok(()),
                    (HealthKind::FoodPoisoning, Some(_)) => Err("food_poisoning does not accept amount".into()),
                    (HealthKind::HeartAttack, None) => Ok(()),
                    (HealthKind::HeartAttack, Some(_)) => Err("heart_attack does not accept amount".into()),
                    (_, Some(n)) if n.is_finite() && *n > 0.0 && *n <= 100.0 => Ok(()),
                    _ => Err("injury amount must be in (0, 100]".into()),
                }
            }
            EffectStep::Mood { thought, raw, raw_range, targets, .. } => {
                if thought.trim().is_empty() {
                    return Err("mood effect requires a non-empty thought id".into());
                }
                if raw.is_some() && raw_range.is_some() {
                    return Err("mood effect cannot set both raw and raw_range".into());
                }
                if raw_range.is_some_and(|[lo, hi]| lo > hi) {
                    return Err("mood effect raw_range must be ordered".into());
                }
                if let MoodTargets::Random(0) = targets {
                    return Err("mood effect random target count must be at least 1".into());
                }
                Ok(())
            }
            EffectStep::Feast { .. } | EffectStep::SkyLights { .. } => Ok(()),
            EffectStep::GrassFire { chance } => {
                if *chance > 100 {
                    return Err(format!("grass_fire chance ({chance}) must be in 0..=100"));
                }
                Ok(())
            }
            EffectStep::WildAnimal { radius, .. } => {
                if *radius == 0 || *radius > 128 {
                    return Err(format!("wild_animal radius ({radius}) must be in 1..=128"));
                }
                Ok(())
            }
            EffectStep::SpawnMobs { entity, also, count, .. } => {
                if entity.trim().is_empty() || also.iter().any(|e| e.trim().is_empty()) {
                    return Err("spawn_mobs effect requires a non-empty entity id".into());
                }
                let (lo, hi) = count.bounds();
                if lo > hi || hi == 0 {
                    return Err(format!("spawn_mobs count range [{lo}, {hi}] is invalid"));
                }
                Ok(())
            }
            EffectStep::SpawnItems { loot_table, item, count, .. } => {
                let has_table = loot_table.as_deref().is_some_and(|s| !s.trim().is_empty());
                let has_item = item.as_deref().is_some_and(|s| !s.trim().is_empty());
                if !has_table && !has_item {
                    return Err("spawn_items effect requires loot_table or item".into());
                }
                if let Some(c) = count {
                    let (lo, hi) = c.bounds();
                    if lo > hi || hi == 0 {
                        return Err(format!("spawn_items count range [{lo}, {hi}] is invalid"));
                    }
                }
                Ok(())
            }
            EffectStep::Crates { loot_table, count, .. } => {
                let (lo, hi) = count.bounds();
                if loot_table.trim().is_empty() || lo > hi || hi == 0 || hi > 16 {
                    return Err("crates effect requires a loot_table and a count within 1..=16".into());
                }
                Ok(())
            }
            EffectStep::Meteor { radius, .. } => {
                if *radius == 0 || *radius > 8 {
                    return Err(format!("meteor radius ({radius}) must be in 1..=8"));
                }
                Ok(())
            }
            EffectStep::TemperatureOffset { delta_c, .. } => {
                if !delta_c.is_finite() {
                    return Err("temperature_offset delta_c must be finite".into());
                }
                Ok(())
            }
            EffectStep::LightOffset { delta, .. } => {
                if !(-15..=15).contains(delta) {
                    return Err(format!("light_offset delta ({delta}) must be in -15..=15"));
                }
                Ok(())
            }
            EffectStep::Wildlife { percent, .. } => {
                if *percent > 100 {
                    return Err(format!("wildlife percent ({percent}) must be in 0..=100"));
                }
                Ok(())
            }
            EffectStep::PowerEffect { radius, .. } => {
                if radius.is_some_and(|r| r == 0 || r > 64) {
                    return Err("power_effect radius must be in 1..=64".into());
                }
                Ok(())
            }
            EffectStep::LightningStorm { radius, .. } => {
                if *radius == 0 || *radius > super::weather_events::MAX_STORM_RADIUS {
                    return Err(format!("lightning_storm radius ({radius}) must be in 1..=64"));
                }
                Ok(())
            }
            EffectStep::Drought { .. } | EffectStep::FestivalLights { .. } | EffectStep::AshFall { .. } | EffectStep::Hum { .. } | EffectStep::RiverFlood { .. } | EffectStep::LavaFlow {} => Ok(()),
            EffectStep::DiseaseOutbreak { count } => {
                let (lo, hi) = count.bounds();
                if lo == 0 || lo > hi {
                    return Err(format!("disease_outbreak count range [{lo}, {hi}] is invalid"));
                }
                Ok(())
            }
            EffectStep::CropEffect { action, radius, duration_ticks } => {
                let max = action.max_radius();
                if let Some(r) = radius.filter(|&r| r == 0 || r > max) {
                    return Err(format!("crop_effect radius ({r}) must be in 1..={max}"));
                }
                if duration_ticks.is_some() && *action != CropAction::GrowthStop {
                    return Err("crop_effect duration_ticks only applies to growth_stop".into());
                }
                Ok(())
            }
            EffectStep::FactionGoodwill { delta, .. } => {
                if !delta.is_finite() {
                    return Err("faction_goodwill delta must be finite".into());
                }
                Ok(())
            }
            EffectStep::Marker { label_key, .. } => {
                if label_key.trim().is_empty() {
                    return Err("marker effect requires a non-empty label_key".into());
                }
                Ok(())
            }
            EffectStep::Structure { template, min_distance, max_distance } => {
                if !super::event_structures::is_resource_id(template) {
                    return Err(format!("structure template '{template}' must be one namespace:path id"));
                }
                let lo = min_distance.unwrap_or(super::event_structures::DEFAULT_MIN_DISTANCE);
                let hi = max_distance.unwrap_or(super::event_structures::DEFAULT_MAX_DISTANCE);
                if lo > hi || hi == 0 || hi > super::event_structures::MAX_DISTANCE {
                    return Err(format!("structure distances [{lo}, {hi}] must be ordered and within 1..={}", super::event_structures::MAX_DISTANCE));
                }
                Ok(())
            }
            EffectStep::RunFunction { function } => {
                if !super::event_structures::is_resource_id(function) {
                    return Err(format!("run_function '{function}' must be one namespace:path function id"));
                }
                Ok(())
            }
            EffectStep::Guest { .. } | EffectStep::MobEvent { .. } | EffectStep::RansomOffer {} | EffectStep::TaxCollector {} | EffectStep::PrisonBreak {} | EffectStep::PeaceTalks {} | EffectStep::RoofCollapse {} | EffectStep::FactionDemand {} | EffectStep::BanditCamp {} | EffectStep::WarMachine {} | EffectStep::FieldFortress {} | EffectStep::SealedCrypt {} | EffectStep::CurseStone {} | EffectStep::SiegeCamp {} | EffectStep::FactionPolitics {} | EffectStep::AirshipTrader { .. } => Ok(()),
        }
    }
}

fn default_weight() -> f64 {
    1.0
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EventFile {
    pub category: EventCategory,
    #[serde(default = "default_weight")]
    pub weight: f64,
    #[serde(default)]
    pub cooldown_days: u32,
    #[serde(default)]
    pub min_colonists: u32,
    #[serde(default)]
    pub min_wealth: f32,
    #[serde(default)]
    pub seasons: Vec<String>,
    #[serde(default)]
    pub biomes: Vec<String>,
    #[serde(default)]
    pub dimensions: Vec<String>,
    #[serde(default)]
    pub requires: EventRequires,
    #[serde(default)]
    pub duration: Option<DurationSpec>,
    #[serde(default)]
    pub letter: Option<LetterSpec>,
    pub effects: Vec<EffectStep>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct EventDef {
    pub id: String,
    pub category: EventCategory,
    pub weight: f64,
    pub cooldown_days: u32,
    pub min_colonists: u32,
    pub min_wealth: f32,
    pub seasons: Vec<String>,
    pub biomes: Vec<String>,
    pub dimensions: Vec<String>,
    pub requires: EventRequires,
    pub duration: Option<DurationSpec>,
    pub letter: Option<LetterSpec>,
    pub effects: Vec<EffectStep>,
}

impl EventDef {
    pub fn short_id(&self) -> &str {
        self.id.strip_prefix("foundry_settlements:").unwrap_or(&self.id)
    }

    pub fn cooldown_ticks(&self) -> u64 {
        u64::from(self.cooldown_days) * DAY
    }

    pub fn mob_kind(&self) -> Option<super::mobs::MobEventKind> {
        self.effects.iter().find_map(|step| match step {
            EffectStep::MobEvent { kind } => Some(*kind),
            _ => None,
        })
    }

    pub fn guest_kind(&self) -> Option<GuestKind> {
        self.effects.iter().find_map(|step| match step {
            EffectStep::Guest { kind } => Some(kind.to_kind()),
            _ => None,
        })
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EventLoadError {
    InvalidJson { id: String, detail: String },
    UnknownEffect { id: String, effect_type: String },
    Validation { id: String, detail: String },
}

impl fmt::Display for EventLoadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            EventLoadError::InvalidJson { id, detail } => write!(f, "event '{id}': invalid JSON: {detail}"),
            EventLoadError::UnknownEffect { id, effect_type } => {
                write!(f, "event '{id}': unknown effect type '{effect_type}' (known: {})", KNOWN_EFFECT_TYPES.join(", "))
            }
            EventLoadError::Validation { id, detail } => write!(f, "event '{id}': {detail}"),
        }
    }
}

impl std::error::Error for EventLoadError {}

pub fn parse_event(id: &str, json: &str) -> Result<EventDef, EventLoadError> {
    if id.trim().is_empty() {
        return Err(EventLoadError::Validation { id: id.to_owned(), detail: "event id must not be empty".into() });
    }
    let raw: serde_json::Value = serde_json::from_str(json).map_err(|e| EventLoadError::InvalidJson {
        id: id.to_owned(),
        detail: e.to_string(),
    })?;
    // Check effect types before typed deserialization so unknown types get a clear diagnostic.
    if let Some(arr) = raw.get("effects").and_then(|v| v.as_array()) {
        for item in arr {
            if let Some(ty) = item.get("type").and_then(|v| v.as_str()) {
                if !KNOWN_EFFECT_TYPES.contains(&ty) {
                    return Err(EventLoadError::UnknownEffect { id: id.to_owned(), effect_type: ty.to_owned() });
                }
            }
        }
    }
    let file: EventFile = serde_json::from_value(raw).map_err(|e| EventLoadError::InvalidJson {
        id: id.to_owned(),
        detail: e.to_string(),
    })?;
    if !file.weight.is_finite() || file.weight < 0.0 {
        return Err(EventLoadError::Validation { id: id.to_owned(), detail: "weight must be finite and >= 0".into() });
    }
    if !file.min_wealth.is_finite() || file.min_wealth < 0.0 {
        return Err(EventLoadError::Validation { id: id.to_owned(), detail: "min_wealth must be finite and >= 0".into() });
    }
    if let Some(dur) = file.duration {
        dur.validate().map_err(|detail| EventLoadError::Validation { id: id.to_owned(), detail })?;
    }
    if let Some(letter) = &file.letter {
        if letter.key.trim().is_empty() {
            return Err(EventLoadError::Validation { id: id.to_owned(), detail: "letter.key must not be empty".into() });
        }
    }
    let invalid = |detail: String| EventLoadError::Validation { id: id.to_owned(), detail };
    if let Some(s) = file.seasons.iter().find(|s| Season::ALL.iter().all(|k| k.key() != s.as_str())) {
        return Err(invalid(format!("unknown season '{s}' (known: spring, summer, autumn, winter)")));
    }
    if let Some(b) = file.biomes.iter().find(|b| !is_resource_id(b.strip_prefix('#').unwrap_or(b))) {
        return Err(invalid(format!("biome '{b}' must be a namespace:path id or a #namespace:path tag")));
    }
    if let Some(b) = file.requires.blocks.iter().find(|b| !is_resource_id(b)) {
        return Err(invalid(format!("required block '{b}' must be one namespace:path id")));
    }
    if file.effects.is_empty() {
        return Err(EventLoadError::Validation { id: id.to_owned(), detail: "effects must not be empty".into() });
    }
    for (idx, step) in file.effects.iter().enumerate() {
        step.validate().map_err(|detail| EventLoadError::Validation {
            id: id.to_owned(),
            detail: format!("effects[{idx}]: {detail}"),
        })?;
    }
    Ok(EventDef {
        id: id.to_owned(),
        category: file.category,
        weight: file.weight,
        cooldown_days: file.cooldown_days,
        min_colonists: file.min_colonists,
        min_wealth: file.min_wealth,
        seasons: file.seasons,
        biomes: file.biomes,
        dimensions: file.dimensions,
        requires: file.requires,
        duration: file.duration,
        letter: file.letter,
        effects: file.effects,
    })
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct EventRegistry {
    events: BTreeMap<String, EventDef>,
}

impl EventRegistry {
    pub fn empty() -> EventRegistry {
        EventRegistry { events: BTreeMap::new() }
    }

    pub fn shipped() -> EventRegistry {
        let mut reg = EventRegistry::empty();
        for (id, json) in SHIPPED_EVENTS {
            let def = parse_event(id, json).expect("shipped event JSON must be valid");
            reg.insert(def);
        }
        reg
    }

    pub fn insert(&mut self, def: EventDef) {
        self.events.insert(def.id.clone(), def);
    }

    pub fn load_json(&mut self, id: &str, json: &str) -> Result<&EventDef, EventLoadError> {
        let def = parse_event(id, json)?;
        Ok(self.keep(def))
    }

    /// [`load_json`](Self::load_json) that also refuses a letter sound `sound_known` does not hold.
    pub fn load_json_checked(&mut self, id: &str, json: &str, sound_known: &dyn Fn(&str) -> bool) -> Result<&EventDef, EventLoadError> {
        let def = parse_event(id, json)?;
        if let Some(sound) = def.letter.as_ref().and_then(|l| l.sound.as_deref()) {
            if !is_resource_id(sound) || !(is_own_sound(sound) || sound_known(sound)) {
                return Err(EventLoadError::Validation { id: id.to_owned(), detail: format!("unknown letter sound '{sound}'") });
            }
        }
        Ok(self.keep(def))
    }

    fn keep(&mut self, def: EventDef) -> &EventDef {
        let key = def.id.clone();
        self.events.insert(key.clone(), def);
        self.events.get(&key).expect("just inserted")
    }

    pub fn get(&self, id: &str) -> Option<&EventDef> {
        if let Some(def) = self.events.get(id) {
            return Some(def);
        }
        // Accept bare names (`wanderer`) and default-namespaced command ids (`minecraft:wanderer`).
        let bare = id.strip_prefix("minecraft:").unwrap_or(id);
        let qualified = format!("foundry_settlements:{bare}");
        self.events.get(&qualified).or_else(|| {
            self.events.values().find(|e| e.short_id().eq_ignore_ascii_case(bare) || e.id.eq_ignore_ascii_case(id))
        })
    }

    pub fn all(&self) -> impl Iterator<Item = &EventDef> {
        self.events.values()
    }

    pub fn len(&self) -> usize {
        self.events.len()
    }

    pub fn is_empty(&self) -> bool {
        self.events.is_empty()
    }
}

/// Whether `id` is one of this mod's `sounds.json` events, which the game's sound registry does not list.
pub fn is_own_sound(id: &str) -> bool {
    static OWN: std::sync::OnceLock<std::collections::BTreeSet<String>> = std::sync::OnceLock::new();
    let own = OWN.get_or_init(|| {
        serde_json::from_str::<BTreeMap<String, serde_json::Value>>(include_str!("../../assets/foundry_settlements/sounds.json"))
            .expect("shipped sounds.json must be valid")
            .into_keys()
            .collect()
    });
    id.strip_prefix("foundry_settlements:").is_some_and(|path| own.contains(path))
}

/// Converts a resource id like `mymod:foundry_events/cold_snap.json` into `mymod:cold_snap`.
pub fn resource_to_event_id(namespace: &str, path: &str) -> Option<String> {
    let trimmed = path.strip_prefix("foundry_events/")?.strip_suffix(".json")?;
    if trimmed.is_empty() {
        return None;
    }
    Some(format!("{namespace}:{trimmed}"))
}

/// Threat budget grows with population, colony wealth, and days survived, scaled by difficulty.
pub fn threat_budget(colonists: u32, wealth: f32, days_survived: u64, difficulty: EventDifficulty) -> f32 {
    let pop_pts = colonists as f32 * 18.0;
    let wealth_pts = (wealth.max(0.0) / 100.0).min(500.0) * 1.5;
    let day_pts = (days_survived.min(365) as f32) * 2.5;
    (pop_pts + wealth_pts + day_pts) * difficulty.budget_scale()
}

pub fn can_schedule_big_threat(last_big_threat_at: Option<u64>, now: u64, settings: EventSettings) -> bool {
    match last_big_threat_at {
        None => true,
        Some(prev) => now >= prev.saturating_add(settings.min_gap_ticks()),
    }
}

/// Weighted deterministic pick among eligible events, enforcing the big-threat gap and budget.
pub fn pick_weighted<'a>(candidates: &[&'a EventDef], budget: f32, last_big_threat_at: Option<u64>, now: u64, settings: EventSettings, seed: u64) -> Option<&'a EventDef> {
    pick_weighted_scaled(candidates, budget, last_big_threat_at, now, settings, seed, |_| 1.0)
}

/// [`pick_weighted`] with each event's weight scaled (a colony direction makes some kinds likelier).
pub fn pick_weighted_scaled<'a>(
    candidates: &[&'a EventDef],
    budget: f32,
    last_big_threat_at: Option<u64>,
    now: u64,
    settings: EventSettings,
    seed: u64,
    scale: impl Fn(&EventDef) -> f64,
) -> Option<&'a EventDef> {
    let big_ok = can_schedule_big_threat(last_big_threat_at, now, settings);
    let filtered: Vec<&EventDef> = candidates
        .iter()
        .copied()
        .filter(|e| e.weight > 0.0)
        .filter(|e| !e.category.is_big_threat() || big_ok)
        .filter(|e| e.category.threat_cost() <= budget || e.category.threat_cost() == 0.0)
        .collect();
    if filtered.is_empty() {
        return None;
    }
    let weight = |e: &EventDef| e.weight * scale(e) * settings.narrator.category_weight(e.category, last_big_threat_at, now);
    let total: f64 = filtered.iter().map(|e| weight(e)).sum();
    if total <= 0.0 {
        return None;
    }
    let unit = (roll(seed) % 1_000_000) as f64 / 1_000_000.0;
    let mut target = unit * total;
    for def in &filtered {
        target -= weight(def);
        if target < 0.0 {
            return Some(*def);
        }
    }
    filtered.last().copied()
}

/// Ticks until the next event pass after one fires: the narrator's gap, scaled by difficulty.
pub fn next_event_delay(seed: u64, settings: EventSettings, last_big_threat_at: Option<u64>, now: u64) -> u64 {
    let base = settings.narrator.base_delay(seed, last_big_threat_at, now);
    ((base as f64) * settings.difficulty.gap_scale()).round().max((DAY / 2) as f64) as u64
}
