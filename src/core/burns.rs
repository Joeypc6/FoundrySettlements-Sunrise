//! Burn injuries from fire and lava contact for colonists and players (issue #87).
//!
//! Pure simulation logic, no engine types:
//! - Colonists reuse `core::body::Body` (`Damage::Burn`), `core::infection` (30% burn infection base),
//!   and `Camp.fires.burns` (`BURNS_QUIT = 20.0` in `core::fire_fighting`).
//! - Players use a compact [`PlayerBurns`] record saved per player UUID in `world.json`, reusing
//!   `core::body::Infection`, `core::body::Medicine`, `core::body::heal_per_day`, and `core::infection`.

use super::body::{Blow, Body, DAMAGE_SCALE, Damage, Death, HurtCtx, Infection, Kind, Medicine, Rest, Rng, State, heal_per_day};
use super::body_armour::{Armour, PartWear, armour_roll, part_wear};
use super::damage_types::ArmourCategory;
use super::infection::{self, InfectionEvent};
use super::rules::Rules;
use serde::{Deserialize, Serialize};

/// Surface burn pain multiplier per HP compared to cuts/blunt wounds.
pub const BURN_PAIN_MULT: f32 = 1.5;

/// Minimum original burn HP for elevated burn scarring.
pub const BURN_SCAR_MIN_HP: f32 = 6.0;
/// Base untended scar chance at [`BURN_SCAR_MIN_HP`].
pub const BURN_SCAR_BASE: f32 = 0.06;
/// Maximum untended burn scar chance at high severity (`original >= 16.0`).
pub const BURN_SCAR_MAX: f32 = 0.20;
/// Fraction of burn scar chance removed by a quality-1.0 tending.
pub const BURN_SCAR_TEND_REDUCTION: f32 = 0.75;

/// Minimum ticks between separate player burn wound entries (1 s at 20 TPS).
pub const CONTACT_THROTTLE_TICKS: u64 = 20;
/// Ticks after a fresh burn during which water cooling trims initial severity (10 s at 20 TPS).
pub const COOL_WINDOW_TICKS: u32 = 200;
/// Fraction of fresh burn severity removed by immediate water cooling.
pub const COOL_REDUCTION: f32 = 0.35;
/// Maximum active burn wounds tracked on one player.
pub const MAX_PLAYER_WOUNDS: usize = 12;
/// Maximum severity for a single player burn wound.
pub const MAX_PLAYER_WOUND_SEVERITY: f32 = 30.0;
/// Maximum scar penalty per player burn zone.
pub const MAX_PLAYER_SCAR: f32 = 0.25;
/// Maximum transient speed/work debuff magnitude from player burns.
pub const MAX_PLAYER_DEBUFF: f64 = 0.35;

/// World burn settings derived from [`Rules`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Settings {
    pub fire_burns: bool,
    pub player_burns: bool,
    pub severity_percent: i32,
}

impl Default for Settings {
    fn default() -> Self {
        Self { fire_burns: true, player_burns: true, severity_percent: 100 }
    }
}

impl Settings {
    pub fn of(r: &Rules) -> Self {
        Self { fire_burns: r.fire_burns, player_burns: r.player_burns, severity_percent: r.burn_severity_percent }
    }

    pub fn severity_scale(self) -> f32 {
        (self.severity_percent.clamp(0, 300) as f32) / 100.0
    }
}

/// Heat / fire contact source mapped from vanilla damage types.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum BurnSource {
    Campfire,
    HotFloor,
    InFire,
    OnFire,
    Lava,
    Fireball,
    Lightning,
}

impl BurnSource {
    /// Parses a vanilla damage type id (namespaced or short) into a [`BurnSource`].
    pub fn from_damage_type(source: &str) -> Option<BurnSource> {
        let short = source.rsplit(':').next().unwrap_or(source);
        match short {
            "campfire" => Some(BurnSource::Campfire),
            "hot_floor" => Some(BurnSource::HotFloor),
            "in_fire" => Some(BurnSource::InFire),
            "on_fire" => Some(BurnSource::OnFire),
            "lava" => Some(BurnSource::Lava),
            "fireball" | "unattributed_fireball" => Some(BurnSource::Fireball),
            "lightning_bolt" => Some(BurnSource::Lightning),
            _ => None,
        }
    }

    /// Severity multiplier by heat source.
    pub fn severity_mult(self) -> f32 {
        match self {
            BurnSource::Campfire | BurnSource::HotFloor => 0.60,
            BurnSource::OnFire => 0.85,
            BurnSource::InFire | BurnSource::Fireball => 1.00,
            BurnSource::Lightning => 1.25,
            BurnSource::Lava => 1.60,
        }
    }

    /// Number of body parts struck per contact event (lava causes multi-part burns).
    pub fn hit_count(self) -> usize {
        match self {
            BurnSource::Lava => 2,
            _ => 1,
        }
    }
}

/// Elevated scar chance for healed burn wounds.
///
/// Burns under [`BURN_SCAR_MIN_HP`] do not scar. Severe burns (`original >= 6.0`) scale from 6% up
/// to 20% when untended; tending reduces the chance by up to 75% at quality 1.0.
pub fn burn_scar_chance(original: f32, tended: Option<f32>) -> f32 {
    if original < BURN_SCAR_MIN_HP {
        return 0.0;
    }
    let t = ((original - BURN_SCAR_MIN_HP) / 10.0).clamp(0.0, 1.0);
    let untended = BURN_SCAR_BASE + (BURN_SCAR_MAX - BURN_SCAR_BASE) * t;
    match tended {
        Some(q) => untended * (1.0 - BURN_SCAR_TEND_REDUCTION * q.clamp(0.0, 1.0)),
        None => untended,
    }
}

/// Picks an outer living/present body part for a burn, biased by heat source and firefighting role.
pub fn pick_burn_part(body: &Body, rng: &mut Rng, source: BurnSource, firefighting: bool) -> usize {
    let mut candidates: Vec<(usize, f32)> = Vec::new();
    for (idx, part) in body.parts.iter().enumerate() {
        if part.inside || body.is_missing(idx) || body.is_covered(idx) {
            continue;
        }
        let bias = if firefighting && !matches!(source, BurnSource::Lava | BurnSource::HotFloor) {
            match part.kind {
                Kind::Hand => 4.5,
                Kind::Arm => 3.0,
                Kind::Finger => 2.0,
                Kind::Torso => 1.2,
                Kind::Foot | Kind::Leg => 1.0,
                _ => 0.4,
            }
        } else {
            match source {
                BurnSource::HotFloor | BurnSource::Lava => match part.kind {
                    Kind::Foot => 5.0,
                    Kind::Leg => 3.0,
                    Kind::Toe => 2.5,
                    Kind::Torso => 1.0,
                    Kind::Hand | Kind::Arm => 0.8,
                    _ => 0.3,
                },
                BurnSource::Campfire => match part.kind {
                    Kind::Foot => 4.0,
                    Kind::Hand => 3.5,
                    Kind::Leg | Kind::Arm => 2.0,
                    Kind::Toe | Kind::Finger => 1.5,
                    Kind::Torso => 1.0,
                    _ => 0.3,
                },
                BurnSource::InFire | BurnSource::OnFire | BurnSource::Fireball | BurnSource::Lightning => match part.kind {
                    Kind::Torso => 2.0,
                    Kind::Arm | Kind::Leg => 1.8,
                    Kind::Hand | Kind::Foot => 1.5,
                    Kind::Head => 0.8,
                    _ => 0.4,
                },
            }
        };
        let w = (part.coverage.max(0.04) * bias).max(0.01);
        candidates.push((idx, w));
    }
    if candidates.is_empty() {
        return 0;
    }
    let total: f32 = candidates.iter().map(|(_, w)| *w).sum();
    let mut roll = rng.f32() * total;
    for &(idx, w) in &candidates {
        if roll < w {
            return idx;
        }
        roll -= w;
    }
    candidates.last().map_or(0, |&(idx, _)| idx)
}

/// Result of applying a fire/lava contact burn to a colonist [`Body`].
#[derive(Clone, Debug, PartialEq)]
pub struct ColonistBurnOutcome {
    pub blows: Vec<Blow>,
    /// Total body HP of burn wounds dealt (added to `Camp.fires.burns`).
    pub burn_points: f32,
    pub death: Option<Death>,
    /// What the gear over the burned parts wears, one entry per part.
    pub wear: Vec<PartWear>,
}

/// Applies a scaled fire/lava contact burn to a colonist [`Body`].
///
/// Reuses `Body::hurt_ctx` (`Damage::Burn`, 0 bleeding, 0 inside chance) and `infection::roll_chance`
/// (30% base infection chance for burns).
#[allow(clippy::too_many_arguments)]
pub fn apply_colonist_burn(
    body: &mut Body,
    rng: &mut Rng,
    source: BurnSource,
    raw_damage: f32,
    armour: Option<&Armour>,
    cleanliness_factor: f32,
    settings: Settings,
    firefighting: bool,
) -> ColonistBurnOutcome {
    if raw_damage <= 0.0 || settings.severity_percent <= 0 {
        return ColonistBurnOutcome { blows: Vec::new(), burn_points: 0.0, death: body.death(), wear: Vec::new() };
    }
    let total = raw_damage * source.severity_mult() * settings.severity_scale() * DAMAGE_SCALE;
    let hits = source.hit_count();
    let per_hit = total / hits as f32;
    let mut blows = Vec::with_capacity(hits);
    let mut burn_points = 0.0;
    let mut wear: Vec<PartWear> = Vec::new();
    for _ in 0..hits {
        let picked = pick_burn_part(body, rng, source, firefighting);
        let idx = body.landing(picked);
        let part = &body.parts[idx];
        let amount = armour.map_or(per_hit, |a| armour_roll(rng, a, (part.kind, &part.state), ArmourCategory::Heat, per_hit, 0.0).0);
        if let Some(piece) = part_wear(part.kind, &part.state, per_hit / DAMAGE_SCALE, (per_hit - amount) / DAMAGE_SCALE, 0.0) {
            match wear.iter_mut().find(|w| w.kind == piece.kind) {
                Some(w) => w.damage += piece.damage,
                None => wear.push(piece),
            }
        }
        if amount <= 0.0 {
            continue;
        }
        let ctx = HurtCtx::roll(rng, cleanliness_factor);
        let hit = body.hurt_spill(idx, amount, Damage::Burn, ctx, None, None);
        burn_points += hit.iter().map(|b| b.damage).sum::<f32>();
        blows.extend(hit);
        if body.is_dead() {
            break;
        }
    }
    ColonistBurnOutcome { blows, burn_points, death: body.death(), wear }
}

impl super::camp::Camp {
    /// The worn armour and the garments over each burned part take their wear.
    pub(crate) fn wear_burned(&mut self, w: &mut dyn super::World, id: super::ColonistId, wear: &[PartWear]) {
        for piece in wear {
            self.garments_hit(id, piece.kind, piece.damage);
            w.wear_armour(id, piece.kind, piece.damage);
        }
    }
}

// ------------------------------------------------------------------------------------- player burns

/// Compact body zones tracked for player burns.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum BurnZone {
    Hands,
    Feet,
    Torso,
    Face,
}

impl BurnZone {
    pub const ALL: [BurnZone; 4] = [BurnZone::Hands, BurnZone::Feet, BurnZone::Torso, BurnZone::Face];

    pub fn index(self) -> usize {
        match self {
            BurnZone::Hands => 0,
            BurnZone::Feet => 1,
            BurnZone::Torso => 2,
            BurnZone::Face => 3,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            BurnZone::Hands => "hands",
            BurnZone::Feet => "feet",
            BurnZone::Torso => "torso",
            BurnZone::Face => "face",
        }
    }
}

/// One burn wound on a player.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PlayerBurn {
    pub zone: BurnZone,
    /// Remaining burn severity (body-HP scale).
    pub severity: f32,
    /// Initial severity when burned (governs scar probability).
    pub original: f32,
    /// Tending quality if treated (`None` = untended).
    #[serde(default)]
    pub tended: Option<f32>,
    /// Game hours until the infection roll (`None` = already rolled).
    #[serde(default)]
    pub infect_in: Option<f32>,
    /// Active infection, reusing [`core::body::Infection`] and [`core::infection`].
    #[serde(default)]
    pub infection: Option<Infection>,
    /// Game hours since the burn occurred.
    #[serde(default)]
    pub age: f32,
    /// Game ticks remaining in the immediate water-cooling window.
    #[serde(default)]
    pub cool_ticks: u32,
    /// Whether water cooling has already been applied to this burn.
    #[serde(default)]
    pub cooled: bool,
}

/// Transient attribute modifiers applied to a burned player (AddMultipliedTotal values, <= 0.0).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PlayerBurnModifiers {
    pub move_speed: f64,
    pub break_speed: f64,
    pub attack_speed: f64,
}

/// Summary of events from one [`PlayerBurns::tick`] step.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PlayerBurnTick {
    pub infection_started: bool,
    pub infection_cured: bool,
    /// Damage to apply to the player from a severe active burn infection (0.0 when none).
    pub infection_damage: f32,
}

/// Compact per-player burn state, saved per player UUID in `world.json`.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct PlayerBurns {
    pub wounds: Vec<PlayerBurn>,
    /// Permanent scar penalties per [`BurnZone`] (`[Hands, Feet, Torso, Face]`), capped at [`MAX_PLAYER_SCAR`].
    pub scars: [f32; 4],
    /// Last game tick a fire/lava contact was recorded (for contact throttling).
    pub last_contact_tick: u64,
    pub rng: u64,
}

impl PlayerBurns {
    pub fn with_seed(seed: u64) -> Self {
        Self { rng: if seed == 0 { 0xB041_5EED } else { seed }, ..Default::default() }
    }

    fn rng(&mut self) -> Rng {
        if self.rng == 0 {
            self.rng = 0xB041_5EED;
        }
        Rng(self.rng)
    }

    pub fn is_empty(&self) -> bool {
        self.wounds.is_empty() && self.scars.iter().all(|&s| s <= 0.0)
    }

    /// Whether the player has any untended burn, untended infection, or (with advanced medicine) a scar.
    pub fn needs_tend(&self, medicine: Medicine) -> bool {
        let wound_due = self.wounds.iter().any(|w| (w.tended.is_none() && w.severity > 0.0) || w.infection.is_some_and(|f| f.tended_left <= 0.0));
        let scar_due = medicine == Medicine::Advanced && self.scars.iter().any(|&s| s > 0.0);
        wound_due || scar_due
    }

    /// Whether any burn is still inside its immediate water-cooling window.
    pub fn has_coolable_burn(&self) -> bool {
        self.wounds.iter().any(|w| w.cool_ticks > 0 && !w.cooled && w.severity > 0.0)
    }

    /// Picks a player burn zone biased by the heat source.
    fn pick_zone(rng: &mut Rng, source: BurnSource) -> BurnZone {
        let r = rng.f32();
        match source {
            BurnSource::HotFloor | BurnSource::Lava => {
                if r < 0.65 {
                    BurnZone::Feet
                } else if r < 0.90 {
                    BurnZone::Torso
                } else {
                    BurnZone::Hands
                }
            }
            BurnSource::Campfire => {
                if r < 0.50 {
                    BurnZone::Hands
                } else if r < 0.85 {
                    BurnZone::Feet
                } else {
                    BurnZone::Torso
                }
            }
            BurnSource::InFire | BurnSource::OnFire | BurnSource::Fireball | BurnSource::Lightning => {
                if r < 0.40 {
                    BurnZone::Torso
                } else if r < 0.65 {
                    BurnZone::Hands
                } else if r < 0.85 {
                    BurnZone::Feet
                } else {
                    BurnZone::Face
                }
            }
        }
    }

    /// Records a fire/lava damage contact on the player, respecting `settings` and contact throttling.
    pub fn record_contact(&mut self, source: BurnSource, raw_damage: f32, now: u64, settings: Settings) -> Option<BurnZone> {
        if !settings.player_burns || settings.severity_percent <= 0 || raw_damage <= 0.0 {
            return None;
        }
        let mut rng = self.rng();
        let zone = Self::pick_zone(&mut rng, source);
        let scaled = (raw_damage * source.severity_mult() * settings.severity_scale() * DAMAGE_SCALE).min(MAX_PLAYER_WOUND_SEVERITY);
        let throttled = self.last_contact_tick > 0 && now >= self.last_contact_tick && now - self.last_contact_tick < CONTACT_THROTTLE_TICKS;
        if throttled {
            // Escalate an existing burn in this zone (or the most recent wound) rather than spamming entries.
            let idx = self.wounds.iter().rposition(|w| w.zone == zone).or_else(|| self.wounds.len().checked_sub(1));
            if let Some(i) = idx {
                let w = &mut self.wounds[i];
                let add = scaled * 0.5;
                w.severity = (w.severity + add).min(MAX_PLAYER_WOUND_SEVERITY);
                w.original = (w.original + add).min(MAX_PLAYER_WOUND_SEVERITY);
                w.cool_ticks = COOL_WINDOW_TICKS;
                w.cooled = false;
                let z = w.zone;
                self.rng = rng.0;
                return Some(z);
            }
        }
        self.last_contact_tick = now;
        if self.wounds.len() >= MAX_PLAYER_WOUNDS {
            if let Some(w) = self.wounds.iter_mut().min_by(|a, b| a.severity.total_cmp(&b.severity)) {
                w.severity = (w.severity + scaled).min(MAX_PLAYER_WOUND_SEVERITY);
                w.original = (w.original + scaled).min(MAX_PLAYER_WOUND_SEVERITY);
                w.cool_ticks = COOL_WINDOW_TICKS;
                w.cooled = false;
                self.rng = rng.0;
                return Some(w.zone);
            }
        }
        let timer = infection::timer(&mut rng);
        self.wounds.push(PlayerBurn {
            zone,
            severity: scaled,
            original: scaled,
            tended: None,
            infect_in: Some(timer),
            infection: None,
            age: 0.0,
            cool_ticks: COOL_WINDOW_TICKS,
            cooled: false,
        });
        self.rng = rng.0;
        Some(zone)
    }

    /// Immediate water cooling: trims [`COOL_REDUCTION`] off fresh burns still inside [`COOL_WINDOW_TICKS`].
    /// Returns the total severity trimmed.
    pub fn cool_with_water(&mut self) -> f32 {
        let mut trimmed = 0.0;
        for w in &mut self.wounds {
            if w.cool_ticks > 0 && !w.cooled && w.severity > 0.0 {
                let cut = w.severity * COOL_REDUCTION;
                w.severity = (w.severity - cut).max(0.0);
                w.original = (w.original - cut * 0.5).max(w.severity);
                w.cooled = true;
                trimmed += cut;
            }
        }
        trimmed
    }

    /// Self-tending with a [`Medicine`] item: tends all untended burns and due infections, and
    /// with [`Medicine::Advanced`] also heals scars. Returns tending quality if anything was treated.
    pub fn self_tend(&mut self, medicine: Medicine) -> Option<f32> {
        if medicine == Medicine::None || !self.needs_tend(medicine) {
            return None;
        }
        let q = (0.75 * medicine.potency()).clamp(0.25, medicine.max_q());
        for w in &mut self.wounds {
            if w.tended.is_none() && w.severity > 0.0 {
                w.tended = Some(q);
            }
            if let Some(f) = w.infection.as_mut().filter(|f| f.tended_left <= 0.0) {
                f.tended_q = Some(q);
                f.tended_left = infection::TEND_HOURS;
            }
        }
        if medicine == Medicine::Advanced {
            for s in &mut self.scars {
                *s = (*s - 0.05).max(0.0);
            }
        }
        Some(q)
    }

    /// Colony Doctor tending a burned player resting near/in a hospital bed.
    pub fn doctor_tend(&mut self, doctor_skill: u32, medicine: Medicine, hospital_bed: bool) -> Option<f32> {
        if !self.needs_tend(medicine) {
            return None;
        }
        let skill_base = 0.40 + 0.03 * (doctor_skill.min(20) as f32);
        let bed_bonus = if hospital_bed { 0.10 } else { 0.0 };
        let pot = if medicine == Medicine::None { 0.50 } else { medicine.potency() };
        let q = ((skill_base + bed_bonus) * pot).clamp(0.25, medicine.max_q());
        for w in &mut self.wounds {
            if w.tended.is_none() && w.severity > 0.0 {
                w.tended = Some(q);
            }
            if let Some(f) = w.infection.as_mut().filter(|f| f.tended_left <= 0.0) {
                f.tended_q = Some(q);
                f.tended_left = infection::TEND_HOURS;
            }
        }
        if medicine == Medicine::Advanced {
            for s in &mut self.scars {
                *s = (*s - 0.05).max(0.0);
            }
        }
        Some(q)
    }

    pub fn clear(&mut self) {
        self.wounds.clear();
        self.scars = [0.0; 4];
        self.last_contact_tick = 0;
    }

    /// Compact summary synced to the owning client for the burn HUD.
    pub fn summary(&self, enabled: bool) -> PlayerBurnSummary {
        if !enabled || self.is_empty() {
            return PlayerBurnSummary::default();
        }
        let worst_sev = self.wounds.iter().map(|w| w.severity).fold(0.0f32, f32::max);
        let worst_degree = if worst_sev > 0.0 { BurnDegree::of_severity(worst_sev).as_u8() } else { 0 };
        let untended = self
            .wounds
            .iter()
            .filter(|w| (w.tended.is_none() && w.severity > 0.0) || w.infection.is_some_and(|f| f.tended_left <= 0.0))
            .count()
            .min(u8::MAX as usize) as u8;
        let tended = !self.wounds.is_empty() && untended == 0;
        let pain_pct = (self.pain() * 100.0).round().clamp(0.0, 100.0) as u8;
        let infection_pct = (self.worst_infection() * 100.0).round().clamp(0.0, 100.0) as u8;
        let worst_scar = self.scars.iter().copied().fold(0.0f32, f32::max);
        let scar_pct = (worst_scar * 100.0).round().clamp(0.0, 100.0) as u8;
        PlayerBurnSummary {
            worst_severity_x10: (worst_sev * 10.0).round().clamp(0.0, f32::from(u16::MAX)) as u16,
            worst_degree,
            pain_pct,
            untended,
            tended,
            infection_pct,
            scar_pct,
        }
    }

    /// Active burn pain in `[0.0, 1.0]` (reusing [`BURN_PAIN_MULT`] and [`infection::PAIN`]).
    pub fn pain(&self) -> f32 {
        let mut p = 0.0;
        for w in &self.wounds {
            p += w.severity * 0.01 * BURN_PAIN_MULT * if w.tended.is_some() { 0.5 } else { 1.0 };
            p += infection::PAIN * w.infection.map_or(0.0, |f| f.severity);
        }
        p.min(1.0)
    }

    /// Worst active burn infection severity in `[0.0, 1.0]`.
    pub fn worst_infection(&self) -> f32 {
        self.wounds.iter().filter_map(|w| w.infection).map(|f| f.severity).fold(0.0, f32::max)
    }

    /// Transient attribute modifiers driven by active burn pain and scars.
    /// Returns all zeros when `enabled` is false (e.g. `player_burns` rule off).
    pub fn modifiers(&self, enabled: bool) -> PlayerBurnModifiers {
        if !enabled {
            return PlayerBurnModifiers::default();
        }
        let mut feet_torso_pain = 0.0f32;
        let mut hands_pain = 0.0f32;
        for w in &self.wounds {
            let wp = w.severity * 0.01 * BURN_PAIN_MULT * if w.tended.is_some() { 0.5 } else { 1.0 };
            match w.zone {
                BurnZone::Feet | BurnZone::Torso => feet_torso_pain += wp,
                BurnZone::Hands => hands_pain += wp,
                BurnZone::Face => {
                    feet_torso_pain += wp * 0.25;
                    hands_pain += wp * 0.25;
                }
            }
        }
        let inf_pain = infection::PAIN * self.worst_infection();
        let move_scar = self.scars[BurnZone::Feet.index()] + self.scars[BurnZone::Torso.index()] * 0.5;
        let hand_scar = self.scars[BurnZone::Hands.index()];
        let move_debuff = (f64::from(feet_torso_pain * 0.45 + inf_pain * 0.25 + move_scar * 0.4)).min(MAX_PLAYER_DEBUFF);
        let hand_debuff = (f64::from(hands_pain * 0.45 + inf_pain * 0.25 + hand_scar * 0.4)).min(MAX_PLAYER_DEBUFF);
        let snap = |v: f64| if v < 1e-4 { 0.0 } else { -((v * 1000.0).round() / 1000.0) };
        PlayerBurnModifiers {
            move_speed: snap(move_debuff),
            break_speed: snap(hand_debuff),
            attack_speed: snap(hand_debuff),
        }
    }

    /// Advances cooling timers, healing, infection rolls/course, and scarring.
    pub fn tick(&mut self, ticks: u32, hours: f32) -> PlayerBurnTick {
        let mut out = PlayerBurnTick::default();
        let mut rng = self.rng();
        let base_p = infection::base_chance(Damage::Burn);
        for w in &mut self.wounds {
            w.cool_ticks = w.cool_ticks.saturating_sub(ticks);
            match infection::step_fields(base_p, w.tended, None, &mut w.infect_in, &mut w.infection, hours, &mut rng) {
                InfectionEvent::Started => out.infection_started = true,
                InfectionEvent::Cured => out.infection_cured = true,
                InfectionEvent::Lethal => out.infection_damage = out.infection_damage.max(2.0),
                InfectionEvent::None => {}
            }
            if let Some(f) = w.infection {
                if f.severity >= infection::LIFE_THREATENING && f.immunity <= f.severity {
                    out.infection_damage = out.infection_damage.max(1.0);
                }
            }
            let was_open = w.severity > 0.0;
            w.age += hours;
            let per_day = heal_per_day(Rest::Active, w.tended);
            w.severity = (w.severity - per_day / 24.0 * hours).max(0.0);
            if was_open && w.severity <= 0.0 && rng.chance(burn_scar_chance(w.original, w.tended)) {
                let slot = &mut self.scars[w.zone.index()];
                *slot = (*slot + 0.05).min(MAX_PLAYER_SCAR);
            }
        }
        self.wounds.retain(|w| w.severity > 0.0 || w.infection.is_some());
        self.rng = rng.0;
        out
    }
}

/// Burn severity classification shared by colonist body sheets and the player burn HUD.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum BurnDegree {
    Minor,
    Moderate,
    Severe,
}

impl BurnDegree {
    pub fn of_severity(hp: f32) -> Self {
        if hp >= 12.0 {
            Self::Severe
        } else if hp >= BURN_SCAR_MIN_HP {
            Self::Moderate
        } else {
            Self::Minor
        }
    }

    pub fn as_u8(self) -> u8 {
        match self {
            Self::Minor => 1,
            Self::Moderate => 2,
            Self::Severe => 3,
        }
    }

    pub fn from_u8(v: u8) -> Option<Self> {
        match v {
            1 => Some(Self::Minor),
            2 => Some(Self::Moderate),
            3 => Some(Self::Severe),
            _ => None,
        }
    }
}

/// True when a colonist carries an untended severe burn (drives subtle smoke/ember cues).
pub fn has_severe_fresh_burn(body: &Body) -> bool {
    body.parts
        .iter()
        .flat_map(|p| p.injuries.iter())
        .any(|i| i.kind == Damage::Burn && i.tended.is_none() && i.hp >= 12.0)
}

/// Compact server-to-client summary for the player burn HUD and edge tint.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PlayerBurnSummary {
    pub worst_severity_x10: u16,
    pub worst_degree: u8,
    pub pain_pct: u8,
    pub untended: u8,
    pub tended: bool,
    pub infection_pct: u8,
    pub scar_pct: u8,
}

impl PlayerBurnSummary {
    pub fn is_active(&self) -> bool {
        self.worst_degree > 0 || self.infection_pct > 0 || self.scar_pct > 0
    }

    pub fn degree(&self) -> Option<BurnDegree> {
        BurnDegree::from_u8(self.worst_degree)
    }

    /// Subtle edge-tint alpha (`0` when calm, `16..=56` for untended moderate/severe burns or infection).
    pub fn tint_alpha(&self) -> u8 {
        let untended_bad = self.untended > 0 && self.worst_degree >= BurnDegree::Moderate.as_u8();
        if !untended_bad && self.infection_pct == 0 {
            return 0;
        }
        let intensity = self.pain_pct.max(self.infection_pct);
        16 + ((u16::from(intensity) * 40) / 100) as u8
    }
}

#[cfg(test)]
#[path = "tests/burns_tests.rs"]
mod tests;
