//! Body parts (BP1) and surgery (BP2): the per-part health model that will replace the single health
//! value, the colony sim's rules.
//!
//! A [`Body`] is a tree of [`Part`]s (head, brain, eyes, ears, jaw, torso, heart, lungs, liver, kidneys,
//! stomach, spine, arms, hands, fingers, legs, feet, toes). Hits land on parts by coverage, injuries
//! accumulate per part, a part at zero health is destroyed (missing) or, for the vital core, kills.
//! Capacities (consciousness, sight, hearing, moving, manipulation, breathing, blood pumping,
//! filtration) are computed from the part efficiencies and drive work speed and move speed.
//!
//! Plain Rust, no engine type. WIRING (later, not done here): `camp.rs::social` replaces
//! `c.health = w.health(c.id)` by `c.body.health_fraction()` (and the `World::health` hit by
//! `Body::damage`), `Camp::tick` calls `Body::tick` once per game hour with the bed's rest factor
//! (hospital bed 2.0, RC4), the doctor job (`work.rs` `Detail::Treat`) loops `Body::needing_tend` and
//! `Body::tend`, the dispatcher scales a colonist's work speed by `Body::work_speed_factor` and the
//! engine its walk speed by `Body::move_speed_factor`, and the hospital flow calls [`surgery`].

use super::damage_types::ArmourCategory;
use serde::{Deserialize, Serialize};

/// The mod's namespace for item ids.
pub const NS: &str = "foundry_settlements";
/// A removed natural part is useless after this many days in the open (the colony sim organs rot fast).
pub const ROT_DAYS: f32 = 4.0;
/// Vanilla damage is multiplied by this before it reaches a body: 20 hit points are 60 body points.
pub const DAMAGE_SCALE: f32 = 3.0;
/// The vanilla damage a burning arrow adds, as a burn on the part it struck.
pub const FLAME_BURN: f32 = 2.0;
/// Open wounds of this many hit points leave no health (BP1: 20 vanilla hit points x [`DAMAGE_SCALE`]).
pub const LOAD_FOR_ZERO: f32 = 60.0;
/// Below this consciousness a person is down (the colony sim: 30%).
pub const DOWNED_BELOW: f32 = 0.3;

// ------------------------------------------------------------------------------------------- Rng

/// A tiny deterministic generator (splitmix64), so tests and saves replay exactly.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Rng(pub u64);

impl Rng {
    pub fn new(seed: u64) -> Rng {
        Rng(seed)
    }
    pub fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }
    /// A number in [0, 1).
    pub fn f32(&mut self) -> f32 {
        (self.next_u64() >> 40) as f32 / (1u64 << 24) as f32
    }
    /// True with probability `p`.
    pub fn chance(&mut self, p: f32) -> bool {
        self.f32() < p
    }
}

// ------------------------------------------------------------------------------------------- parts

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Kind {
    Head,
    Brain,
    Eye,
    Ear,
    Jaw,
    Torso,
    Heart,
    Lung,
    Liver,
    Kidney,
    Stomach,
    Spine,
    Arm,
    Hand,
    Finger,
    Leg,
    Foot,
    Toe,
    /// BN2: the nose (a missing nose is drawn as a patch on the face; no prosthetic exists for it).
    Nose,
    Neck,
}

impl Kind {
    /// Part health (the colony sim's humanlike body).
    pub fn base_hp(self) -> f32 {
        match self {
            Kind::Head => 25.0,
            Kind::Brain => 10.0,
            Kind::Eye => 10.0,
            Kind::Ear => 12.0,
            Kind::Jaw => 20.0,
            Kind::Torso => 40.0,
            Kind::Heart => 15.0,
            Kind::Lung => 15.0,
            Kind::Liver => 20.0,
            Kind::Kidney => 15.0,
            Kind::Stomach => 20.0,
            Kind::Spine => 25.0,
            Kind::Arm => 30.0,
            Kind::Hand => 20.0,
            Kind::Finger => 8.0,
            Kind::Leg => 30.0,
            Kind::Foot => 25.0,
            Kind::Toe => 8.0,
            Kind::Nose => 10.0,
            Kind::Neck => 25.0,
        }
    }

    /// Blood loss multiplier of a wound on this part (the colony sim: the heart bleeds five times as much).
    pub fn bleed_mult(self) -> f32 {
        match self {
            Kind::Heart => 5.0,
            Kind::Neck => 3.5,
            _ => 1.0,
        }
    }

    /// How much a wound here hurts: eyes, hands and the trunk feel it more.
    pub fn pain_mult(self) -> f32 {
        match self {
            Kind::Eye => 1.5,
            Kind::Hand => 1.3,
            Kind::Finger | Kind::Torso | Kind::Stomach | Kind::Liver | Kind::Kidney => 1.2,
            _ => 1.0,
        }
    }

    /// Limbs, digits and the head's outer parts: they drop off (go missing) when destroyed. Organs
    /// destroyed also go missing; only head, brain and torso at zero kill.
    pub fn is_extremity(self) -> bool {
        matches!(self, Kind::Arm | Kind::Hand | Kind::Finger | Kind::Leg | Kind::Foot | Kind::Toe | Kind::Eye | Kind::Ear | Kind::Jaw | Kind::Nose)
    }

    /// Whether surgery may take the natural part out of a living body (the rest is not removable).
    pub fn is_removable(self) -> bool {
        !matches!(self, Kind::Head | Kind::Brain | Kind::Torso | Kind::Spine | Kind::Neck)
    }

    /// The natural part's item id (head, brain, torso and spine are not items).
    pub fn natural_item(self) -> Option<&'static str> {
        Some(match self {
            Kind::Heart => "foundry_settlements:part_heart",
            Kind::Lung => "foundry_settlements:part_lung",
            Kind::Kidney => "foundry_settlements:part_kidney",
            Kind::Liver => "foundry_settlements:part_liver",
            Kind::Stomach => "foundry_settlements:part_stomach",
            Kind::Eye => "foundry_settlements:part_eye",
            Kind::Ear => "foundry_settlements:part_ear",
            Kind::Jaw => "foundry_settlements:part_jaw",
            Kind::Arm => "foundry_settlements:part_arm",
            Kind::Hand => "foundry_settlements:part_hand",
            Kind::Leg => "foundry_settlements:part_leg",
            Kind::Foot => "foundry_settlements:part_foot",
            Kind::Finger => "foundry_settlements:part_finger",
            Kind::Toe => "foundry_settlements:part_toe",
            Kind::Nose => "foundry_settlements:part_nose",
            Kind::Head | Kind::Brain | Kind::Torso | Kind::Spine | Kind::Neck => return None,
        })
    }

    /// The kind a natural part item stands for.
    pub fn of_item(id: &str) -> Option<Kind> {
        NATURAL_KINDS.iter().copied().find(|k| k.natural_item() == Some(id))
    }

    /// Lang key of the part's name.
    pub fn lang_key(self) -> String {
        format!("body.{NS}.{}", format!("{self:?}").to_lowercase())
    }
}

/// Every kind with a natural part item.
pub const NATURAL_KINDS: [Kind; 15] = [
    Kind::Heart,
    Kind::Lung,
    Kind::Kidney,
    Kind::Liver,
    Kind::Stomach,
    Kind::Eye,
    Kind::Ear,
    Kind::Jaw,
    Kind::Arm,
    Kind::Hand,
    Kind::Leg,
    Kind::Foot,
    Kind::Finger,
    Kind::Toe,
    Kind::Nose,
];

/// The ids of all natural part items (heart, lung, kidney, liver, stomach, eye, ear, jaw, arm, hand,
/// leg, foot, finger, toe, nose), for registration.
pub fn natural_part_items() -> Vec<&'static str> {
    NATURAL_KINDS.iter().filter_map(|k| k.natural_item()).collect()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Side {
    Center,
    Left,
    Right,
}

/// What happened to a part.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum State {
    Natural,
    /// Destroyed or removed.
    Missing,
    /// A prosthetic or bionic stands in: its item id and efficiency (peg leg 0.6, bionic 1.25 ...).
    /// Everything below it in the tree is replaced with it.
    Fitted { item: String, efficiency: f32 },
}

/// What hurt.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Damage {
    Cut,
    Stab,
    Bullet,
    Blunt,
    Burn,
    /// An animal's bite: bleeds like a cut (its infection rule is BP1-infection's).
    Bite,
    /// A claw or thorn: shallow, never reaches an organ.
    Scratch,
    /// Cold injury: picks the extremities, does not bleed.
    Frostbite,
    /// Blast and shrapnel.
    Bomb,
    /// Shock and lightning.
    Electric,
}

impl Damage {
    /// The armour rating a plain injury of this kind is checked against.
    pub fn armour_category(self) -> ArmourCategory {
        match self {
            Damage::Cut | Damage::Stab | Damage::Bullet | Damage::Bite | Damage::Scratch | Damage::Bomb => ArmourCategory::Sharp,
            Damage::Blunt => ArmourCategory::Blunt,
            Damage::Burn | Damage::Frostbite | Damage::Electric => ArmourCategory::Heat,
        }
    }

    /// Blood lost per hour, as a share of all blood, per point of untended injury.
    fn bleed_rate(self) -> f32 {
        match self {
            Damage::Cut | Damage::Bite => 0.0020,
            Damage::Stab => 0.0016,
            Damage::Bullet => 0.0012,
            Damage::Scratch => 0.0012,
            Damage::Bomb => 0.0018,
            Damage::Blunt | Damage::Burn | Damage::Frostbite | Damage::Electric => 0.0,
        }
    }
    /// Hours in which a small untended wound's bleeding falls to 1/e (see [`Injury::clot_tau`]).
    pub fn clot_hours(self) -> f32 {
        match self {
            Damage::Cut | Damage::Blunt | Damage::Burn | Damage::Frostbite | Damage::Electric => 1.5,
            Damage::Scratch => 1.0,
            Damage::Bite | Damage::Bomb => 2.0,
            Damage::Stab => 3.0,
            Damage::Bullet => 4.0,
        }
    }
    /// The chance a hit on the torso or head goes through to an organ.
    pub(crate) fn inside_chance(self) -> f32 {
        match self {
            Damage::Stab | Damage::Bullet => 0.35,
            Damage::Cut | Damage::Bite | Damage::Bomb => 0.2,
            Damage::Blunt => 0.15,
            Damage::Burn | Damage::Scratch | Damage::Frostbite | Damage::Electric => 0.0,
        }
    }
    pub fn depth_factor(self) -> f32 {
        match self {
            Damage::Bullet => 1.35,
            Damage::Stab => 1.0,
            Damage::Cut => 0.55,
            Damage::Bite => 0.50,
            Damage::Blunt => 0.35,
            Damage::Bomb => 0.45,
            Damage::Scratch => 0.15,
            Damage::Burn | Damage::Frostbite | Damage::Electric => 0.0,
        }
    }
}

/// A cracked wound's pain and healing factors.
pub const CRACK_PAIN_MULT: f32 = 1.5;
pub const CRACK_HEAL_MULT: f32 = 0.5;
/// A blow taking at least this share of a part's health may destroy or crack it.
pub const HEAVY_BLOW: f32 = 0.4;

pub const DEPTH_PER_HP: f32 = 0.022;
pub const MAX_PENETRATION_DEPTH: f32 = 0.45;

pub fn penetration_depth(kind: Damage, remaining_damage: f32, cos_angle: f32) -> f32 {
    if !remaining_damage.is_finite() || remaining_damage <= 0.0 || !cos_angle.is_finite() {
        return 0.0;
    }
    let angle = cos_angle.clamp(0.0, 1.0);
    (remaining_damage * DEPTH_PER_HP * kind.depth_factor() * angle).clamp(0.0, MAX_PENETRATION_DEPTH)
}

/// One wound on one part.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Injury {
    pub kind: Damage,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub cold_visual: bool,
    /// Health still lost to it.
    pub hp: f32,
    /// What it was at first (a big one leaves a scar).
    pub original: f32,
    /// Blood loss per hour per point while untended.
    pub rate: f32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pain_mult: Option<f32>,
    /// Quality of the treatment (None: untended).
    pub tended: Option<f32>,
    /// An emergency bandage: no more bleeding, but still waiting for a real tending.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub bandaged: bool,
    /// A cracked part: the wound hurts more and heals half as fast.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub cracked: bool,
    /// FILTH-FL3: the infection factor of the room it was first tended in (None: never tended since; a
    /// surgical cut has 1.0, its room already counted).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tend_room: Option<f32>,
    /// BP1-infection: base chance this wound gets infected (0 for blunt, stumps, prosthetics).
    #[serde(default)]
    pub infect_p: f32,
    /// Stable slot for this wound's visual variation; values 0..15 fit the wound wire seed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub visual_seed: Option<u8>,
    /// Hours until the infection roll (None: rolled or never).
    #[serde(default)]
    pub infect_in: Option<f32>,
    /// The infection, once it took hold.
    #[serde(default)]
    pub infection: Option<Infection>,
    /// Hours since the wound was made: an untended wound's bleeding falls with it (coagulation).
    #[serde(default)]
    pub age: f32,
    /// A stump: the index of the part torn off here. It never clots and does not close until tended.
    #[serde(default)]
    pub stump_of: Option<usize>,
}

/// Blood a stump loses per hour per point (four times a cut).
pub const STUMP_BLEED: f32 = 0.008;
/// A wound of at most this many hit points is small; a bigger one clots `(hp / this)^3` times slower.
pub const SMALL_WOUND_HP: f32 = 3.0;
/// Once a wound's bleeding has fallen to this share of its first rate it has clotted and stops.
pub const CLOTTED_BELOW: f32 = 0.1;
/// Above this share a wound reads as bleeding, at or under it as clotting.
const CLOTTING_BELOW: f32 = 0.75;

/// What a wound's blood is doing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Flow {
    /// Never bled (blunt, burn, a prosthetic).
    Dry,
    Bleeding,
    /// Still losing blood, but noticeably less than at first.
    Clotting,
    Clotted,
    /// Bound up, but no doctor has tended it.
    Bandaged,
    Tended,
}

/// BP1-infection: an infected wound (rules in `infection.rs`).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Infection {
    pub severity: f32,
    pub immunity: f32,
    pub tended_q: Option<f32>,
    /// Hours the last tending still holds.
    pub tended_left: f32,
}

impl Injury {
    /// A wound with no infection chance.
    pub fn new(kind: Damage, hp: f32, rate: f32) -> Injury {
        Injury { kind, cold_visual: false, hp, original: hp, rate, pain_mult: None, tended: None, bandaged: false, cracked: false, tend_room: None, infect_p: 0.0, visual_seed: None, infect_in: None, infection: None, age: 0.0, stump_of: None }
    }

    /// The clotting time constant in hours; `None` for a stump, which never clots.
    pub fn clot_tau(&self) -> Option<f32> {
        self.stump_of.is_none().then(|| self.kind.clot_hours() * (self.original / SMALL_WOUND_HP).max(1.0).powi(3))
    }

    /// The share of its first rate the wound still bleeds at: `exp(-age / tau)`, 0 once clotted.
    pub fn clot_factor(&self) -> f32 {
        let Some(tau) = self.clot_tau() else { return 1.0 };
        let f = (-self.age.max(0.0) / tau).exp();
        if f <= CLOTTED_BELOW { 0.0 } else { f }
    }

    /// Blood lost per hour now.
    pub fn bleeding(&self) -> f32 {
        if self.tended.is_some() || self.bandaged { 0.0 } else { self.hp * self.rate * self.clot_factor() }
    }

    /// Blood lost over the next `hours` (the curve's area, up to the moment it clots).
    fn blood_over(&self, hours: f32) -> f32 {
        if self.tended.is_some() || self.bandaged {
            return 0.0;
        }
        let full = self.hp * self.rate;
        let Some(tau) = self.clot_tau() else { return full * hours };
        let clotted_at = tau * -CLOTTED_BELOW.ln();
        let from = self.age.max(0.0).min(clotted_at);
        let to = (self.age.max(0.0) + hours).min(clotted_at);
        full * tau * ((-from / tau).exp() - (-to / tau).exp())
    }

    pub fn flow(&self) -> Flow {
        let f = self.clot_factor();
        if self.rate <= 0.0 {
            Flow::Dry
        } else if self.tended.is_some() {
            Flow::Tended
        } else if self.bandaged {
            Flow::Bandaged
        } else if f <= 0.0 {
            Flow::Clotted
        } else if f <= CLOTTING_BELOW {
            Flow::Clotting
        } else {
            Flow::Bleeding
        }
    }
}

/// The colony sim's blood-loss stages, by the share of blood lost.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum BloodLoss {
    /// 15% lost: consciousness -10%.
    Minor,
    /// 30% lost: consciousness -20%.
    Moderate,
    /// 45% lost: consciousness -40%.
    Severe,
    /// 60% lost: consciousness at most 10% (down).
    Extreme,
}

impl BloodLoss {
    /// The stage with `blood` left (1.0 full); `None` under 15% lost.
    pub fn of(blood: f32) -> Option<BloodLoss> {
        let lost = 1.0 - blood + 1e-4;
        match lost {
            l if l >= 0.60 => Some(BloodLoss::Extreme),
            l if l >= 0.45 => Some(BloodLoss::Severe),
            l if l >= 0.30 => Some(BloodLoss::Moderate),
            l if l >= 0.15 => Some(BloodLoss::Minor),
            _ => None,
        }
    }

    /// Consciousness after this stage's blood loss.
    pub fn apply(self, consciousness: f32) -> f32 {
        match self {
            BloodLoss::Minor => consciousness - 0.1,
            BloodLoss::Moderate => consciousness - 0.2,
            BloodLoss::Severe => consciousness - 0.4,
            BloodLoss::Extreme => consciousness.min(0.1),
        }
    }
}

/// One part of the body.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Part {
    pub kind: Kind,
    pub side: Side,
    /// Which finger or toe (0 for the rest).
    pub index: u8,
    pub parent: Option<usize>,
    pub max_hp: f32,
    /// Its share of the parent's surface when hit from outside.
    pub coverage: f32,
    /// Only hit when a blow goes through the parent (organs, brain).
    pub inside: bool,
    pub state: State,
    pub injuries: Vec<Injury>,
    /// Permanent loss of efficiency (0 to 0.5) from scars.
    pub scar: f32,
    /// Healed cut and burn marks shown on the skin, independent of scar efficiency.
    #[serde(default)]
    pub scar_marks: u8,
    /// The visual slot of the wound behind each scar mark (cut, burn), so the scar stays where the wound was.
    #[serde(default = "old_scar_seeds")]
    pub scar_seeds: [u8; 2],
}

/// The slots scars were drawn in before they were saved.
fn old_scar_seeds() -> [u8; 2] {
    [0, 1]
}

impl Part {
    /// First 16 injuries per part get unique slots; later injuries can share a visual slot.
    pub(crate) fn visual_seeds(&self) -> Vec<u8> {
        let mut seeds = vec![None; self.injuries.len()];
        let mut used = [false; 16];
        for (index, injury) in self.injuries.iter().enumerate() {
            if let Some(seed) = injury.visual_seed {
                let slot = seed & 15;
                if !used[usize::from(slot)] {
                    seeds[index] = Some(slot);
                    used[usize::from(slot)] = true;
                }
            }
        }
        for (index, seed) in seeds.iter_mut().enumerate() {
            if seed.is_some() { continue; }
            let slot = used.iter().position(|occupied| !occupied).map(|slot| slot as u8).unwrap_or((index & 15) as u8);
            *seed = Some(slot);
            used[usize::from(slot)] = true;
        }
        seeds.into_iter().map(Option::unwrap).collect()
    }

    pub(crate) fn normalize_visual_seeds(&mut self) {
        let seeds = self.visual_seeds();
        for (injury, seed) in self.injuries.iter_mut().zip(seeds) {
            injury.visual_seed = Some(seed);
        }
    }

    pub fn hp(&self) -> f32 {
        (self.max_hp - self.injuries.iter().map(|i| i.hp).sum::<f32>()).max(0.0)
    }
    pub fn hp_frac(&self) -> f32 {
        self.hp() / self.max_hp
    }
}

/// Where a hit landed.
#[derive(Clone, Debug, PartialEq)]
pub struct Blow {
    pub part: usize,
    pub damage: f32,
    /// Parts destroyed by it (the part and what hung off it).
    pub destroyed: Vec<usize>,
    pub death: Option<Death>,
}

/// Why a body is dead.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Death {
    Brain,
    Torso,
    Neck,
    Heart,
    Breathing,
    Filtration,
    Blood,
    /// An infection reached full severity (BP1-infection).
    Infection,
    /// An illness reached full severity (EV12).
    Disease,
    /// Not a wound: the world or a command killed it outright.
    Other,
}

impl Death {
    /// What the camp's memorial keeps as the cause (`people::cause_line`).
    pub fn code(self) -> &'static str {
        match self {
            Death::Brain => "brain",
            Death::Torso => "torso",
            Death::Neck => "neck",
            Death::Heart => "heart",
            Death::Breathing => "breathing",
            Death::Filtration => "filtration",
            Death::Blood => "blood",
            Death::Infection => "infection",
            Death::Disease => "disease",
            Death::Other => "unknown",
        }
    }

    /// The cause as it reads after "died of", in the death message and the memorial.
    pub fn line(self) -> super::Line {
        super::people::cause_line(self.code()).unwrap_or_default()
    }
}

/// Dedicated Foundry medicine item IDs (issue #89).
pub const HERBAL_MEDICINE: &str = "foundry_settlements:herbal_medicine";
pub const INDUSTRIAL_MEDICINE: &str = "foundry_settlements:medicine";
pub const ADVANCED_MEDICINE: &str = "foundry_settlements:advanced_medicine";

/// How well one treatment goes, up to the medicine's cap.
pub fn tend_quality(rng: &mut Rng, skill: u32, medicine: Medicine, own: f32, bonus: f32) -> f32 {
    ((0.2 + 0.09 * skill.min(10) as f32) * medicine.potency() * (0.75 + 0.5 * rng.f32()) * own + bonus).clamp(0.0, medicine.max_q())
}

/// The medicine a doctor uses.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Medicine {
    None,
    Herbal,
    Medicine,
    Advanced,
}

impl Medicine {
    /// How much of a doctor's skill the medicine carries into a treatment (medical potency).
    pub fn potency(self) -> f32 {
        match self {
            Medicine::None => 0.3,
            Medicine::Herbal => 0.6,
            Medicine::Medicine => 1.0,
            Medicine::Advanced => 1.6,
        }
    }
    /// The best quality a treatment with it can reach.
    pub fn max_q(self) -> f32 {
        match self {
            Medicine::None => 0.7,
            Medicine::Herbal => 1.0,
            Medicine::Medicine => 1.3,
            Medicine::Advanced => 1.5,
        }
    }
    /// The dedicated Foundry item ID for this tier (`None` for bare hands).
    pub fn item_id(self) -> Option<&'static str> {
        match self {
            Medicine::None => None,
            Medicine::Herbal => Some(HERBAL_MEDICINE),
            Medicine::Medicine => Some(INDUSTRIAL_MEDICINE),
            Medicine::Advanced => Some(ADVANCED_MEDICINE),
        }
    }
    /// The medicine a stock item counts as (`work::MEDICINES`' items).
    pub fn of_item(id: &str) -> Medicine {
        match id {
            HERBAL_MEDICINE | "minecraft:glow_berries" | "minecraft:honey_bottle" => Medicine::Herbal,
            INDUSTRIAL_MEDICINE | "minecraft:glistering_melon_slice" => Medicine::Medicine,
            ADVANCED_MEDICINE | "minecraft:golden_apple" | "minecraft:enchanted_golden_apple" => Medicine::Advanced,
            _ => Medicine::None,
        }
    }
}

/// A medicine item's tooltip: potency and best treatment quality (empty for anything else).
pub fn medicine_tooltip_lines(item: &str) -> Vec<super::Line> {
    let medicine = Medicine::of_item(item);
    if medicine.item_id() != Some(item) {
        return Vec::new();
    }
    let percent = |share: f32| (share * 100.0).round() as u32;
    vec![
        crate::line!("tooltip.foundry_settlements.medicine_potency", "Potency: %s%%", percent(medicine.potency())),
        crate::line!("tooltip.foundry_settlements.medicine_quality_cap", "Quality cap: %s%%", percent(medicine.max_q())),
    ]
}

/// The capacities, 1.0 = a healthy human (prosthetics can exceed it).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Capacities {
    pub consciousness: f32,
    pub sight: f32,
    pub hearing: f32,
    pub moving: f32,
    pub manipulation: f32,
    pub breathing: f32,
    pub blood_pumping: f32,
    pub filtration: f32,
}

/// What a job needs of the body.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WorkClass {
    /// Most jobs.
    General,
    /// Doctoring, smithing, cooking: hands and eyes.
    Careful,
    /// Carrying and walking.
    Hauling,
}

impl Capacities {
    /// Whether the person lies unconscious.
    pub fn is_downed(&self) -> bool {
        self.consciousness < DOWNED_BELOW
    }

    /// How fast the person works a class of job (1.0 normal, at most 1.5).
    pub fn work_speed(&self, class: WorkClass) -> f32 {
        if self.is_downed() {
            return 0.0;
        }
        let c = self.consciousness.min(1.0);
        let v = match class {
            WorkClass::General => 0.6 * self.manipulation + 0.25 * self.sight.min(1.5) + 0.15 * self.moving.min(1.5),
            WorkClass::Careful => 0.55 * self.manipulation + 0.4 * self.sight.min(1.5) + 0.05 * self.moving.min(1.5),
            WorkClass::Hauling => 0.35 * self.manipulation + 0.65 * self.moving.min(1.5),
        };
        (c * v).clamp(0.0, 1.5)
    }

    /// Walk speed relative to a healthy person (0 when down or without legs).
    pub fn move_speed(&self) -> f32 {
        if self.is_downed() {
            return 0.0;
        }
        self.moving.clamp(0.0, 1.5)
    }
}

// ------------------------------------------------------------------------------------------- body

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(from = "StoredBody")]
pub struct Body {
    pub parts: Vec<Part>,
    /// Blood left, 1.0 = full.
    pub blood: f32,
    /// Killed outright, not by a wound (`Death::Other`).
    #[serde(default)]
    pub slain: bool,
    /// Temporary post-revival sickness (revival serum).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub revival_sickness: Option<super::revival::RevivalSickness>,
    /// Decay-scaled side effects from revival serum.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub revival_effects: Vec<super::revival::RevivalSideEffect>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub heart_attack: Option<super::heart_attack::HeartAttack>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub disease: Option<super::disease_outbreak::Disease>,
    /// Hours the last preventive dose still protects.
    #[serde(default, skip_serializing_if = "none_left")]
    pub dosed_left: f32,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub conditions: Vec<super::chronic::Condition>,
    /// The share of pain a draught takes away, and the consciousness an overdose costs (`tonics`).
    #[serde(default, skip_serializing_if = "is_zero")]
    pub numb: f32,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub stupor: f32,
}

fn is_zero(x: &f32) -> bool {
    *x == 0.0
}

#[derive(Deserialize)]
struct StoredBody {
    parts: Vec<Part>,
    blood: f32,
    #[serde(default)]
    slain: bool,
    #[serde(default)]
    revival_sickness: Option<super::revival::RevivalSickness>,
    #[serde(default)]
    revival_effects: Vec<super::revival::RevivalSideEffect>,
    #[serde(default)]
    heart_attack: Option<super::heart_attack::HeartAttack>,
    #[serde(default)]
    disease: Option<super::disease_outbreak::Disease>,
    #[serde(default)]
    dosed_left: f32,
    #[serde(default)]
    conditions: Vec<super::chronic::Condition>,
    #[serde(default)]
    numb: f32,
    #[serde(default)]
    stupor: f32,
}

fn none_left(hours: &f32) -> bool {
    *hours <= 0.0
}

impl From<StoredBody> for Body {
    fn from(s: StoredBody) -> Self {
        let mut body = Body {
            parts: s.parts,
            blood: s.blood,
            slain: s.slain,
            revival_sickness: s.revival_sickness,
            revival_effects: s.revival_effects,
            heart_attack: s.heart_attack,
            disease: s.disease,
            dosed_left: s.dosed_left,
            conditions: s.conditions,
            numb: s.numb,
            stupor: s.stupor,
        };
        body.ensure_neck();
        body
    }
}

impl Default for Body {
    fn default() -> Self {
        Body::new()
    }
}

/// One wound a doctor can treat.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Wound {
    pub part: usize,
    pub injury: usize,
    pub hp: f32,
    pub bleeding: f32,
}

/// The attacker's top against the victim's height, from their boxes: 1.0 is level and the same size.
pub fn attacker_height(attacker: [[f64; 3]; 2], victim: [[f64; 3]; 2]) -> Option<f32> {
    let tall = victim[1][1] - victim[0][1];
    (tall > 0.0).then(|| ((attacker[1][1] - victim[0][1]) / tall) as f32)
}

/// [`attacker_height`] on a humanoid; a victim lying down has no up and down to weigh.
pub fn standing_height(attacker: [[f64; 3]; 2], victim: [[f64; 3]; 2]) -> Option<f32> {
    (victim[1][1] - victim[0][1] > victim[1][0] - victim[0][0]).then(|| attacker_height(attacker, victim)).flatten()
}

/// How much more or less often a part is struck: a low attacker finds the legs, a tall one the head.
pub fn height_weight(kind: Kind, height: Option<f32>) -> f32 {
    let Some(h) = height.filter(|h| h.is_finite()) else { return 1.0 };
    let h = h.clamp(0.25, 1.75);
    match kind {
        Kind::Head | Kind::Brain | Kind::Eye | Kind::Ear | Kind::Jaw | Kind::Nose | Kind::Neck => h * h,
        Kind::Leg | Kind::Foot | Kind::Toe => (2.0 - h) * (2.0 - h),
        _ => 1.0,
    }
}

fn weighted(rng: &mut Rng, weights: &[f32]) -> usize {
    let total: f32 = weights.iter().sum();
    let mut r = rng.f32() * total;
    for (i, w) in weights.iter().enumerate() {
        if r < *w {
            return i;
        }
        r -= w;
    }
    weights.len().saturating_sub(1)
}

impl Body {
    /// A healthy human.
    pub fn new() -> Body {
        let mut parts: Vec<Part> = Vec::new();
        let mut add = |kind: Kind, side: Side, index: u8, parent: Option<usize>, coverage: f32, inside: bool| -> usize {
            parts.push(Part { kind, side, index, parent, max_hp: kind.base_hp(), coverage, inside, state: State::Natural, injuries: Vec::new(), scar: 0.0, scar_marks: 0, scar_seeds: old_scar_seeds() });
            parts.len() - 1
        };
        let head = add(Kind::Head, Side::Center, 0, None, 0.08, false);
        add(Kind::Brain, Side::Center, 0, Some(head), 1.0, true);
        for s in [Side::Left, Side::Right] {
            add(Kind::Eye, s, 0, Some(head), 0.05, false);
            add(Kind::Ear, s, 0, Some(head), 0.05, false);
        }
        add(Kind::Jaw, Side::Center, 0, Some(head), 0.10, false);
        let torso = add(Kind::Torso, Side::Center, 0, None, 0.46, false);
        add(Kind::Heart, Side::Center, 0, Some(torso), 0.12, true);
        add(Kind::Liver, Side::Center, 0, Some(torso), 0.17, true);
        add(Kind::Stomach, Side::Center, 0, Some(torso), 0.15, true);
        add(Kind::Spine, Side::Center, 0, Some(torso), 0.10, true);
        for s in [Side::Left, Side::Right] {
            add(Kind::Lung, s, 0, Some(torso), 0.16, true);
            add(Kind::Kidney, s, 0, Some(torso), 0.07, true);
        }
        for s in [Side::Left, Side::Right] {
            let arm = add(Kind::Arm, s, 0, None, 0.09, false);
            let hand = add(Kind::Hand, s, 0, Some(arm), 0.30, false);
            for i in 0..5 {
                add(Kind::Finger, s, i, Some(hand), 0.08, false);
            }
        }
        for s in [Side::Left, Side::Right] {
            let leg = add(Kind::Leg, s, 0, None, 0.14, false);
            let foot = add(Kind::Foot, s, 0, Some(leg), 0.28, false);
            for i in 0..5 {
                add(Kind::Toe, s, i, Some(foot), 0.10, false);
            }
        }
        // BN2: the nose, last, so the indexes of every older body stay as they were.
        add(Kind::Nose, Side::Center, 0, Some(head), 0.04, false);
        add(Kind::Neck, Side::Center, 0, Some(torso), 0.05, false);
        Body { parts, blood: 1.0, slain: false, revival_sickness: None, revival_effects: Vec::new(), heart_attack: None, disease: None, dosed_left: 0.0, conditions: Vec::new(), numb: 0.0, stupor: 0.0 }
    }

    pub fn ensure_neck(&mut self) {
        if self.find(Kind::Neck, Side::Center).is_some() {
            return;
        }
        let torso = self.find(Kind::Torso, Side::Center);
        self.parts.push(Part {
            kind: Kind::Neck,
            side: Side::Center,
            index: 0,
            parent: torso,
            max_hp: Kind::Neck.base_hp(),
            coverage: 0.05,
            inside: false,
            state: State::Natural,
            injuries: Vec::new(),
            scar: 0.0,
            scar_marks: 0,
            scar_seeds: old_scar_seeds(),
        });
    }

    // ---- lookup

    /// The first part of a kind (and side).
    pub fn find(&self, kind: Kind, side: Side) -> Option<usize> {
        self.parts.iter().position(|p| p.kind == kind && p.side == side)
    }

    /// Every part of a kind.
    pub fn all(&self, kind: Kind) -> Vec<usize> {
        (0..self.parts.len()).filter(|&i| self.parts[i].kind == kind).collect()
    }

    pub fn children(&self, idx: usize) -> Vec<usize> {
        (0..self.parts.len()).filter(|&i| self.parts[i].parent == Some(idx)).collect()
    }

    fn descendants(&self, idx: usize) -> Vec<usize> {
        let mut out = Vec::new();
        let mut stack = vec![idx];
        while let Some(i) = stack.pop() {
            for c in self.children(i) {
                out.push(c);
                stack.push(c);
            }
        }
        out
    }

    /// Whether the part is gone, or hidden under a missing or fitted ancestor.
    pub fn is_missing(&self, idx: usize) -> bool {
        matches!(self.parts[idx].state, State::Missing)
    }

    /// Whether a prosthetic above stands in for the part.
    pub fn is_covered(&self, idx: usize) -> bool {
        let mut cur = self.parts[idx].parent;
        while let Some(p) = cur {
            if matches!(self.parts[p].state, State::Fitted { .. }) {
                return true;
            }
            cur = self.parts[p].parent;
        }
        false
    }

    /// The part's own efficiency: health share with scars, 0 when missing, the prosthetic's own when
    /// fitted.
    pub fn eff(&self, idx: usize) -> f32 {
        let p = &self.parts[idx];
        match &p.state {
            State::Missing => 0.0,
            State::Natural => p.hp_frac() * (1.0 - p.scar),
            State::Fitted { efficiency, .. } => efficiency * p.hp_frac(),
        }
    }

    fn avg_children(&self, idx: usize, kind: Kind) -> f32 {
        let kids: Vec<usize> = self.children(idx).into_iter().filter(|&c| self.parts[c].kind == kind).collect();
        if kids.is_empty() {
            return 1.0;
        }
        kids.iter().map(|&c| self.chain(c)).sum::<f32>() / kids.len() as f32
    }

    /// A limb's usefulness: its own efficiency times what hangs off it. A fitted part stands for all of
    /// it.
    pub fn chain(&self, idx: usize) -> f32 {
        let own = self.eff(idx);
        let p = &self.parts[idx];
        if !matches!(p.state, State::Natural) {
            return own;
        }
        match p.kind {
            Kind::Arm => own * self.children(idx).into_iter().find(|&c| self.parts[c].kind == Kind::Hand).map_or(1.0, |h| self.chain(h)),
            Kind::Hand => own * (0.6 + 0.4 * self.avg_children(idx, Kind::Finger)),
            Kind::Leg => own * self.children(idx).into_iter().find(|&c| self.parts[c].kind == Kind::Foot).map_or(1.0, |f| self.chain(f)),
            Kind::Foot => own * (0.8 + 0.2 * self.avg_children(idx, Kind::Toe)),
            _ => own,
        }
    }

    /// Walking usefulness of one leg, including its foot and fitted replacements.
    pub fn leg_efficiency(&self, side: Side) -> f32 {
        self.find(Kind::Leg, side).map_or(0.0, |leg| self.chain(leg))
    }

    /// Whether at least one leg and its foot can contribute to walking.
    pub fn has_working_leg(&self) -> bool {
        [Side::Left, Side::Right].into_iter().any(|side| self.leg_efficiency(side) > 0.0)
    }

    /// Limb requirements for choosing swimming and climbing routes.
    pub fn traversal(&self) -> super::pathing::Traversal {
        let arms = [Side::Left, Side::Right].into_iter().filter(|&side| {
            self.find(Kind::Arm, side).is_some_and(|arm| self.chain(arm) >= 0.5)
        }).count();
        let legs = [Side::Left, Side::Right].into_iter().filter(|&side| self.leg_efficiency(side) >= 0.5).count();
        super::pathing::Traversal { swim: arms + legs >= 2, climb: arms == 2 && legs >= 1 }
    }

    /// Sprinting needs two legs and feet with at least half health and usable shared leg efficiency.
    pub fn can_sprint(&self) -> bool {
        [Side::Left, Side::Right].into_iter().all(|side| {
            let Some(leg) = self.find(Kind::Leg, side) else { return false };
            if self.parts[leg].hp_frac() < 0.5 {
                return false;
            }
            if matches!(&self.parts[leg].state, State::Fitted { item, .. } if item.ends_with(":peg_leg") || item == "peg_leg") {
                return false;
            }
            if matches!(self.parts[leg].state, State::Natural)
                && self.children(leg).into_iter().find(|&i| self.parts[i].kind == Kind::Foot).is_some_and(|foot| {
                    matches!(self.parts[foot].state, State::Natural) && self.parts[foot].hp_frac() < 0.5
                })
            {
                return false;
            }
            self.leg_efficiency(side) >= 0.5
        })
    }

    /// The worse side and its visual impairment (0 to 1), with ties going to the left.
    pub fn limp(&self) -> Option<(Side, f32)> {
        let left = (1.0 - self.leg_efficiency(Side::Left)).clamp(0.0, 1.0);
        let right = (1.0 - self.leg_efficiency(Side::Right)).clamp(0.0, 1.0);
        let (side, severity) = if left >= right { (Side::Left, left) } else { (Side::Right, right) };
        (severity > 0.0).then_some((side, severity))
    }

    fn sum_eff(&self, kind: Kind) -> f32 {
        self.all(kind).into_iter().map(|i| self.eff(i)).sum()
    }

    // ---- damage

    fn present_children(&self, idx: usize, inside: bool) -> Vec<usize> {
        if !matches!(self.parts[idx].state, State::Natural) {
            return Vec::new();
        }
        self.children(idx).into_iter().filter(|&c| self.parts[c].inside == inside && !self.is_missing(c)).collect()
    }

    /// The part a hit lands on: by coverage from the outside in; torso and head sometimes let it
    /// through to an organ.
    pub fn pick(&self, rng: &mut Rng, kind: Damage) -> usize {
        self.pick_with_organ_reach(rng, kind, None)
    }

    pub fn pick_with_organ_reach(&self, rng: &mut Rng, kind: Damage, organ_reach: Option<bool>) -> usize {
        self.pick_at_height(rng, kind, organ_reach, None)
    }

    /// [`Body::pick_with_organ_reach`] with the attacker's height weighing the parts.
    pub fn pick_at_height(&self, rng: &mut Rng, kind: Damage, organ_reach: Option<bool>, height: Option<f32>) -> usize {
        if let Some(idx) = (kind == Damage::Frostbite).then(|| self.pick_extremity(rng)).flatten() {
            return idx;
        }
        let roots: Vec<usize> = (0..self.parts.len()).filter(|&i| self.parts[i].parent.is_none() && !self.is_missing(i)).collect();
        if roots.is_empty() {
            return 0;
        }
        let w: Vec<f32> = roots.iter().map(|&i| self.parts[i].coverage * height_weight(self.parts[i].kind, height)).collect();
        let mut cur = roots[weighted(rng, &w)];
        loop {
            let kids = self.present_children(cur, false);
            let used: f32 = kids.iter().map(|&c| self.parts[c].coverage).sum();
            let own = (1.0 - used).max(0.05);
            let mut w: Vec<f32> = vec![own * height_weight(self.parts[cur].kind, height)];
            w.extend(kids.iter().map(|&c| self.parts[c].coverage * height_weight(self.parts[c].kind, height)));
            let pick = weighted(rng, &w);
            if pick == 0 {
                break;
            }
            cur = kids[pick - 1];
        }
        let inner = self.present_children(cur, true);
        if !inner.is_empty() && rng.chance(if organ_reach == Some(false) { 0.0 } else { kind.inside_chance() }) {
            let w: Vec<f32> = inner.iter().map(|&c| self.parts[c].coverage).collect();
            return inner[weighted(rng, &w)];
        }
        cur
    }

    /// Where cold bites: hands, feet, digits, ears and the nose.
    fn pick_extremity(&self, rng: &mut Rng) -> Option<usize> {
        let found: Vec<(usize, f32)> = (0..self.parts.len())
            .filter(|&i| matches!(self.parts[i].state, State::Natural) && !self.is_covered(i))
            .filter_map(|i| {
                let weight = match self.parts[i].kind {
                    Kind::Finger | Kind::Toe => 1.0,
                    Kind::Hand | Kind::Foot => 2.0,
                    Kind::Ear | Kind::Nose => 3.0,
                    _ => return None,
                };
                Some((i, weight))
            })
            .collect();
        if found.is_empty() {
            return None;
        }
        let weights: Vec<f32> = found.iter().map(|f| f.1).collect();
        Some(found[weighted(rng, &weights)].0)
    }

    /// A hit of `amount` damage on a part picked by coverage.
    pub fn damage(&mut self, rng: &mut Rng, amount: f32, kind: Damage) -> Blow {
        let idx = self.pick(rng, kind);
        let ctx = HurtCtx::roll(rng, 1.0);
        self.hurt_ctx(idx, amount, kind, ctx)
    }

    /// Where a blow aimed at `idx` lands: a missing part takes nothing, its nearest present ancestor does.
    pub fn landing(&self, idx: usize) -> usize {
        let mut idx = idx;
        while self.is_missing(idx) {
            match self.parts[idx].parent {
                Some(p) => idx = p,
                None => break,
            }
        }
        idx
    }

    pub fn route_deep_hit(
        &self,
        outer: usize,
        ray: &super::hitboxes::HitRay,
        kind: Damage,
        remaining_damage: f32,
        organ_reach: Option<bool>,
    ) -> usize {
        let depth = penetration_depth(kind, remaining_damage, ray.cos_angle);
        if organ_reach != Some(false) && matches!(self.parts[outer].state, State::Natural) && depth > 0.0 {
            for (organ, _) in super::hitboxes::organs_along_ray(ray, depth) {
                if let Some(idx) = self.find(organ.kind, organ.side) {
                    if self.parts[idx].inside && self.parts[idx].parent == Some(outer) && !self.is_missing(idx) {
                        return idx;
                    }
                }
            }
        }
        super::hitboxes::surface_part(ray)
            .and_then(|part| self.find(part.kind, part.side))
            .filter(|&idx| self.parts[idx].parent == Some(outer) && !self.is_missing(idx))
            .unwrap_or(outer)
    }

    /// A blow spread over three picked parts, no bleeding (drowning, cold, magic).
    pub fn damage_diffuse(&mut self, rng: &mut Rng, amount: f32) -> Vec<Blow> {
        self.damage_diffuse_cold(rng, amount, false)
    }

    pub(crate) fn damage_diffuse_cold(&mut self, rng: &mut Rng, amount: f32, cold: bool) -> Vec<Blow> {
        (0..3)
            .map(|_| {
                let idx = self.pick(rng, Damage::Blunt);
                let before = self.parts[idx].injuries.len();
                let blow = self.hurt(idx, amount / 3.0, Damage::Blunt);
                let part = &mut self.parts[blow.part];
                if cold && matches!(part.state, State::Natural) && part.injuries.len() == before + 1 {
                    part.injuries.last_mut().unwrap().cold_visual = true;
                }
                blow
            })
            .collect()
    }

    /// Whether nothing has touched it: no wound, no blood lost, every part natural and unscarred. Lasting conditions are
    /// no injury.
    pub fn is_unhurt(&self) -> bool {
        !self.slain && self.heart_attack.is_none() && self.disease.is_none() && self.blood >= 0.999 && self.parts.iter().all(|p| p.injuries.is_empty() && p.scar == 0.0 && matches!(p.state, State::Natural))
    }

    /// Kills outright, without a wound.
    pub fn slay(&mut self) {
        self.slain = true;
    }

    /// A cure: every wound, the blood lost and the infections are gone and the vital organs a death
    /// destroyed are whole again. Lost limbs and bionics stay as they are.
    pub fn revive(&mut self) {
        self.slain = false;
        self.heart_attack = None;
        self.disease = None;
        self.blood = 1.0;
        for p in &mut self.parts {
            p.injuries.clear();
            if p.state == State::Missing
                && matches!(
                    p.kind,
                    Kind::Head | Kind::Brain | Kind::Torso | Kind::Neck | Kind::Heart | Kind::Lung | Kind::Liver | Kind::Kidney | Kind::Stomach
                )
            {
                p.state = State::Natural;
            }
        }
    }

    /// Revives a dead body with a revival serum: heals lethal wounds, regenerates missing vital
    /// organs, sets blood to the recovery floor, applies [`RevivalSickness`], and optionally rolls
    /// a decay-scaled [`RevivalSideEffect`]. Non-vital scars, missing limbs and prosthetics stay.
    pub fn revive_with_serum(
        &mut self,
        rot: f32,
        side_effects_enabled: bool,
        rng: &mut Rng,
    ) -> Option<super::revival::SideEffectKind> {
        self.revive();
        self.blood = super::revival::RECOVERY_BLOOD;
        self.revival_sickness = Some(super::revival::RevivalSickness::new());
        if !side_effects_enabled {
            return None;
        }
        let eff = super::revival::roll_side_effect(rot, rng)?;
        if let Some(existing) = self.revival_effects.iter_mut().find(|e| e.kind == eff.kind) {
            existing.severity = existing.severity.max(eff.severity);
        } else {
            self.revival_effects.push(eff);
        }
        Some(eff.kind)
    }

    /// Learning/XP multiplier from revival side effects and conditions (1.0 when unaffected).
    pub fn learning_mult(&self) -> f32 {
        self.revival_effects.iter().fold(1.0_f32, |acc, e| acc * e.learning_mult()) * self.condition_learning()
    }

    /// A hit on a given part.
    pub fn hurt(&mut self, idx: usize, amount: f32, kind: Damage) -> Blow {
        self.hurt_ctx(idx, amount, kind, HurtCtx::default())
    }

    /// A hit on a given part, with what the surroundings add (BP1-infection: room cleanliness, timer).
    pub fn hurt_ctx(&mut self, idx: usize, amount: f32, kind: Damage, ctx: HurtCtx) -> Blow {
        self.hurt_ctx_profile(idx, amount, kind, ctx, None, None)
    }

    pub fn hurt_ctx_profile(&mut self, idx: usize, amount: f32, kind: Damage, ctx: HurtCtx, bleed: Option<f32>, pain: Option<f32>) -> Blow {
        let idx = self.landing(idx);
        let fitted = matches!(self.parts[idx].state, State::Fitted { .. });
        let left = self.parts[idx].hp();
        let dealt = amount.max(0.0).min(left);
        let mut destroyed = Vec::new();
        if dealt > 0.0 {
            let rate = if fitted { 0.0 } else { kind.bleed_rate() * self.parts[idx].kind.bleed_mult() * bleed.unwrap_or(1.0) };
            let mut inj = Injury::new(kind, dealt, rate);
            inj.pain_mult = pain;
            inj.infect_p = super::infection::roll_chance(kind, fitted, false, ctx.cleanliness_factor);
            if inj.infect_p > 0.0 {
                inj.infect_in = Some(ctx.timer_hours);
            }
            inj.tend_room = ctx.room_counted.then_some(1.0);
            self.parts[idx].injuries.push(inj);
            self.parts[idx].normalize_visual_seeds();
        }
        if self.parts[idx].hp() <= 0.0 && !matches!(self.parts[idx].kind, Kind::Head | Kind::Brain | Kind::Torso | Kind::Neck) {
            destroyed = self.destroy(idx, true);
        }
        Blow { part: idx, damage: dealt, destroyed, death: self.death() }
    }

    /// A heavy blow of a damage type with a destroy chance: an extremity is torn off, any other part cracks. A blunt blow only cracks.
    pub(crate) fn destroy_or_crack(&mut self, rng: &mut Rng, blow: &mut Blow, chance: f32) {
        let idx = blow.part;
        if chance <= 0.0 || !blow.destroyed.is_empty() || !matches!(self.parts[idx].state, State::Natural) {
            return;
        }
        if blow.damage < self.parts[idx].max_hp * HEAVY_BLOW || !rng.chance(chance) {
            return;
        }
        let blunt = self.parts[idx].injuries.last().is_some_and(|i| i.kind == Damage::Blunt);
        if self.parts[idx].kind.is_extremity() && !blunt {
            blow.destroyed = self.destroy(idx, true);
        } else if let Some(injury) = self.parts[idx].injuries.last_mut() {
            injury.cracked = true;
        }
        blow.death = self.death();
    }

    /// Makes a part and all it carries missing. `torn` (a loss, not surgery) leaves a stump that bleeds
    /// until tended: on the parent, or the torso for a whole arm or leg. A surgeon's cut is a small
    /// ordinary wound on the parent, as a lost prosthetic's is.
    fn destroy(&mut self, idx: usize, torn: bool) -> Vec<usize> {
        let flesh = matches!(self.parts[idx].state, State::Natural);
        let mut gone = vec![idx];
        gone.extend(self.descendants(idx));
        for &g in &gone {
            self.parts[g].state = State::Missing;
            self.parts[g].injuries.clear();
            self.parts[g].scar = 0.0;
            self.parts[g].scar_marks = 0;
        }
        self.drop_partless_conditions();
        let torn = torn && flesh;
        // What bleeds: limbs and digits, and torn-off eyes, ears, nose or jaw. Organs leave none.
        let stump = match self.parts[idx].kind {
            Kind::Finger | Kind::Toe => 0.5,
            Kind::Arm | Kind::Hand | Kind::Leg | Kind::Foot => 2.0,
            Kind::Eye | Kind::Ear | Kind::Nose | Kind::Jaw if torn => 0.5,
            _ => 0.0,
        };
        let on = self.parts[idx].parent.or_else(|| if torn { self.find(Kind::Torso, Side::Center) } else { None });
        if let Some(p) = on {
            if stump > 0.0 && self.parts[p].hp() > 3.0 && matches!(self.parts[p].state, State::Natural) {
                let rate = if torn { STUMP_BLEED } else { Damage::Cut.bleed_rate() };
                let mut wound = Injury::new(Damage::Cut, stump, rate);
                wound.stump_of = torn.then_some(idx);
                self.parts[p].injuries.push(wound);
                self.parts[p].normalize_visual_seeds();
            }
        }
        gone
    }

    /// Drops the stump left where part `idx` was torn off (it is back, or replaced).
    pub(crate) fn close_stump(&mut self, idx: usize) {
        for p in self.parts.iter_mut() {
            p.normalize_visual_seeds();
            p.injuries.retain(|i| i.stump_of != Some(idx));
        }
    }

    /// Debug: sets a part to missing (as a loss does), natural again (it and what it carries, and any missing or
    /// fitted ancestor, come back unwounded) or fitted with `item` at `efficiency` (what hangs off it goes missing,
    /// as in surgery).
    pub fn force_state(&mut self, idx: usize, state: State) {
        if state != State::Missing {
            let mut cur = Some(idx);
            while let Some(i) = cur {
                self.close_stump(i);
                cur = self.parts[i].parent;
            }
        }
        match state {
            State::Missing => {
                self.destroy(idx, true);
            }
            State::Natural => {
                let mut cur = Some(idx);
                while let Some(i) = cur {
                    if !matches!(self.parts[i].state, State::Natural) || i == idx {
                        self.parts[i].state = State::Natural;
                        self.parts[i].injuries.clear();
                        self.parts[i].scar = 0.0;
                        self.parts[i].scar_marks = 0;
                    }
                    cur = self.parts[i].parent;
                }
                for g in self.descendants(idx) {
                    self.parts[g].state = State::Natural;
                    self.parts[g].injuries.clear();
                    self.parts[g].scar = 0.0;
                    self.parts[g].scar_marks = 0;
                }
            }
            fitted => {
                let mut cur = self.parts[idx].parent;
                while let Some(i) = cur {
                    if !matches!(self.parts[i].state, State::Natural) {
                        self.parts[i].state = State::Natural;
                        self.parts[i].injuries.clear();
                    }
                    cur = self.parts[i].parent;
                }
                for g in self.descendants(idx) {
                    self.parts[g].state = State::Missing;
                    self.parts[g].injuries.clear();
                }
                self.parts[idx].state = fitted;
                self.parts[idx].injuries.clear();
                self.parts[idx].scar = 0.0;
                self.parts[idx].scar_marks = 0;
            }
        }
    }

    // ---- state

    /// BP1-infection: the worst infection's severity (0 when none).
    pub fn infection_load(&self) -> f32 {
        self.parts.iter().flat_map(|p| p.injuries.iter()).filter_map(|i| i.infection).map(|f| f.severity).fold(0.0, f32::max)
    }

    /// BP1-infection: whether an infection keeps the colonist in bed.
    pub fn needs_bed(&self) -> bool {
        self.disease.is_some() || self.parts.iter().flat_map(|p| p.injuries.iter()).any(|i| i.infection.is_some())
    }

    /// BP2 seam: a new wound (e.g. a surgery cut) may get infected. `base` is the base chance
    /// (see `infection::base_chance`; 0 for a surgery on a prosthetic), `cleanliness_factor` the room's
    /// ([`infection::cleanliness_factor`]). Sets the chance and the 6 to 18 hour timer on injury
    /// `injury` of part `part`; false when there is no such wound.
    pub fn add_infection_check(&mut self, rng: &mut Rng, part: usize, injury: usize, base: f32, cleanliness_factor: f32) -> bool {
        let Some(inj) = self.parts.get_mut(part).and_then(|p| p.injuries.get_mut(injury)) else { return false };
        inj.infect_p = (base * cleanliness_factor).clamp(0.0, 1.0);
        inj.tend_room = Some(1.0);
        inj.infect_in = (inj.infect_p > 0.0).then(|| super::infection::timer(rng));
        true
    }

    /// Pain, 0 to 1: open wounds on living flesh (a prosthetic feels nothing); treatment halves it.
    pub fn pain(&self) -> f32 {
        let mut p = 0.0;
        for part in &self.parts {
            if !matches!(part.state, State::Natural) {
                continue;
            }
            for i in &part.injuries {
                let kind_mult = if i.kind == Damage::Burn { super::burns::BURN_PAIN_MULT } else { 1.0 };
                let cracked = if i.cracked { CRACK_PAIN_MULT } else { 1.0 };
                p += i.hp * 0.01 * part.kind.pain_mult() * kind_mult * cracked * i.pain_mult.unwrap_or(1.0) * if i.tended.is_some() { 0.5 } else { 1.0 };
                p += super::infection::PAIN * i.infection.map_or(0.0, |f| f.severity);
            }
        }
        (p + self.condition_pain()).min(1.0) * (1.0 - self.numb)
    }

    /// Wounds not infected yet stay clean.
    pub fn ward_wounds(&mut self) {
        self.parts.iter_mut().flat_map(|p| &mut p.injuries).for_each(|i| i.infect_in = None);
    }

    /// Closes the deepest scar of the living flesh.
    pub fn heal_worst_scar(&mut self) {
        let scarred = self.parts.iter_mut().filter(|p| p.scar > 0.0 && matches!(p.state, State::Natural));
        if let Some(p) = scarred.max_by(|a, b| a.scar.total_cmp(&b.scar)) {
            (p.scar, p.scar_marks) = (0.0, 0);
        }
    }

    /// Blood lost per hour now.
    pub fn bleed_rate(&self) -> f32 {
        // A fold from +0.0: `Sum` for floats starts at -0.0, which printed "-0.0%/day" with no wound bleeding (bleeding-1672).
        self.parts.iter().flat_map(|p| p.injuries.iter()).map(Injury::bleeding).fold(0.0, |a, b| a + b)
    }

    /// The blood-loss stage, if any.
    pub fn blood_loss(&self) -> Option<BloodLoss> {
        BloodLoss::of(self.blood)
    }

    /// Consciousness before blood loss is counted: the brain, the vital organs and pain.
    pub(crate) fn consciousness_unbled(&self) -> f32 {
        let vital = |x: f32| 0.5 + 0.5 * x.min(1.0);
        let filtration = self.sum_eff(Kind::Liver) * self.sum_eff(Kind::Kidney).min(1.0);
        (self.sum_eff(Kind::Brain) * vital(self.sum_eff(Kind::Heart)) * vital(self.sum_eff(Kind::Lung) / 2.0) * vital(filtration) * (1.0 - self.pain())).clamp(0.0, 1.0)
    }

    pub fn capacities(&self) -> Capacities {
        let pumping = self.sum_eff(Kind::Heart);
        let breathing = self.sum_eff(Kind::Lung) / 2.0;
        let filtration = self.sum_eff(Kind::Liver) * self.sum_eff(Kind::Kidney).min(1.0);
        let vital = (0.5 + 0.5 * pumping.min(1.0)) * (0.5 + 0.5 * breathing.min(1.0));
        let unbled = self.consciousness_unbled();
        let mut consciousness = self.blood_loss().map_or(unbled, |s| s.apply(unbled)).clamp(0.0, 1.0);
        if let Some(sick) = self.revival_sickness {
            consciousness = (consciousness - sick.consciousness_penalty()).clamp(0.0, 1.0);
        }
        for eff in &self.revival_effects {
            consciousness = (consciousness * eff.consciousness_mult()).clamp(0.0, 1.0);
        }
        if let Some(d) = self.disease {
            consciousness = (consciousness - super::disease_outbreak::CONSCIOUSNESS_LOSS * d.severity.clamp(0.0, 1.0)).max(0.0);
        }
        consciousness = (consciousness - self.stupor).max(0.0);
        if self.heart_attack.is_some() {
            consciousness = consciousness.min(super::heart_attack::CONSCIOUSNESS);
        }
        let c = consciousness.min(1.0);
        let sight_mult = self.revival_effects.iter().fold(1.0_f32, |acc, e| acc * e.sight_mult());
        let sight = self.sum_eff(Kind::Eye) / 2.0 * c * sight_mult;
        let hearing = self.sum_eff(Kind::Ear) / 2.0 * c;
        let legs: Vec<usize> = self.all(Kind::Leg);
        let leg_avg = legs.iter().map(|&l| self.chain(l)).sum::<f32>() / legs.len().max(1) as f32;
        let spine = self.sum_eff(Kind::Spine);
        let sick_move = self.revival_sickness.map_or(1.0, |s| s.moving_mult());
        let sick_manip = self.revival_sickness.map_or(1.0, |s| s.manipulation_mult());
        let moving = leg_avg * spine * c * vital * sick_move;
        let arms: Vec<usize> = self.all(Kind::Arm);
        let arm_avg = arms.iter().map(|&a| self.chain(a)).sum::<f32>() / arms.len().max(1) as f32;
        let manipulation = arm_avg * c * vital * sick_manip;
        let mut caps = Capacities { consciousness, sight, hearing, moving, manipulation, breathing, blood_pumping: pumping, filtration };
        self.apply_conditions(&mut caps);
        caps
    }

    pub fn work_speed_factor(&self) -> f32 {
        self.capacities().work_speed(WorkClass::General)
    }

    pub fn work_speed_for(&self, class: WorkClass) -> f32 {
        self.capacities().work_speed(class)
    }

    pub fn move_speed_factor(&self) -> f32 {
        self.capacities().move_speed()
    }

    /// Why the body is dead, if it is.
    pub fn death(&self) -> Option<Death> {
        if self.slain {
            return Some(Death::Other);
        }
        if self.heart_attack.is_some_and(|a| a.failed) {
            return Some(Death::Heart);
        }
        let head = self.find(Kind::Head, Side::Center)?;
        let torso = self.find(Kind::Torso, Side::Center)?;
        let brain = self.find(Kind::Brain, Side::Center)?;
        if self.parts[head].hp() <= 0.0 || self.eff(brain) <= 0.0 {
            return Some(Death::Brain);
        }
        if self.parts[torso].hp() <= 0.0 {
            return Some(Death::Torso);
        }
        if let Some(neck) = self.find(Kind::Neck, Side::Center) {
            if self.parts[neck].hp() <= 0.0 || self.is_missing(neck) {
                return Some(Death::Neck);
            }
        }
        if self.blood <= 0.0 {
            return Some(Death::Blood);
        }
        if self.infection_load() >= 1.0 {
            return Some(Death::Infection);
        }
        if self.disease.is_some_and(|d| d.severity >= 1.0) {
            return Some(Death::Disease);
        }
        if self.revival_effects.iter().any(|e| e.kind == super::revival::SideEffectKind::RevivalPsychosis && e.severity >= 1.0) {
            return Some(Death::Brain);
        }
        let c = self.capacities();
        if c.blood_pumping <= 0.0 {
            return Some(Death::Heart);
        }
        if c.breathing <= 0.0 {
            return Some(Death::Breathing);
        }
        if c.filtration <= 0.0 {
            return Some(Death::Filtration);
        }
        None
    }

    pub fn is_dead(&self) -> bool {
        self.death().is_some()
    }

    /// The old single health value as a share (what RC4's "under 70%" reads): open wounds against a
    /// body's worth of health, and consciousness.
    pub fn health_fraction(&self) -> f32 {
        let load: f32 = self.parts.iter().flat_map(|p| p.injuries.iter()).map(|i| i.hp).sum();
        let c = self.capacities().consciousness.min(1.0);
        if self.is_dead() {
            return 0.0;
        }
        (1.0 - load / LOAD_FOR_ZERO).clamp(0.0, 1.0).min(c)
    }

    // ---- treatment and time

    /// The wounds still untended, worst bleeders first (what a doctor works through).
    pub fn needing_tend(&self) -> Vec<Wound> {
        let mut out = Vec::new();
        for (pi, p) in self.parts.iter().enumerate() {
            for (ii, i) in p.injuries.iter().enumerate() {
                if !matches!(p.state, State::Missing) && ((i.tended.is_none() && i.hp > 0.0) || i.infection.is_some_and(|f| f.tended_left <= 0.0)) {
                    out.push(Wound { part: pi, injury: ii, hp: i.hp, bleeding: i.bleeding() });
                }
            }
        }
        out.sort_by(|a, b| b.bleeding.partial_cmp(&a.bleeding).unwrap_or(std::cmp::Ordering::Equal).then(b.hp.partial_cmp(&a.hp).unwrap_or(std::cmp::Ordering::Equal)));
        out.extend(self.condition_wounds());
        if self.disease.is_some_and(|d| d.needs_tend()) {
            let part = self.find(Kind::Torso, Side::Center).unwrap_or(0);
            out.insert(0, Wound { part, injury: super::disease_outbreak::SICKNESS, hp: 0.0, bleeding: 0.0 });
        }
        // A failed attack is not listed: nothing can tend it, so a doctor would be sent for it forever.
        if self.heart_attack.is_some_and(|a| !a.failed) {
            let part = self.find(Kind::Heart, Side::Center).unwrap_or(0);
            out.insert(0, Wound { part, injury: super::heart_attack::CARDIAC, hp: 0.0, bleeding: 0.0 });
        }
        out
    }

    /// Stops every bleeding wound without tending it.
    pub fn bandage(&mut self) {
        for p in self.parts.iter_mut().filter(|p| !matches!(p.state, State::Missing)) {
            for i in p.injuries.iter_mut().filter(|i| i.bleeding() > 0.0) {
                i.bandaged = true;
            }
        }
    }

    /// Whether this wound's infection is waiting for a tending.
    pub fn infection_due(&self, w: &Wound) -> bool {
        self.parts.get(w.part).and_then(|p| p.injuries.get(w.injury)).is_some_and(|i| i.infection.is_some_and(|f| f.tended_left <= 0.0))
    }

    /// A doctor of skill `skill` (0 to 10) tends one wound; the quality stops the bleeding and speeds
    /// healing (the colony sim: skill 20% at 0 to 110% at 10, x medicine potency, random 0.75 to 1.25, x0.7 on
    /// oneself, plus the bed's bonus, never above what the medicine allows). None when the wound is gone
    /// or already tended.
    pub fn tend(&mut self, rng: &mut Rng, part: usize, injury: usize, skill: u32, medicine: Medicine, ctx: TendCtx) -> Option<f32> {
        if injury == super::heart_attack::CARDIAC {
            return self.heart_attack.take_if(|a| !a.failed).map(|_| medicine.max_q());
        }
        let own = if ctx.self_tend { 0.7 } else { 1.0 };
        if injury == super::disease_outbreak::SICKNESS {
            let d = self.disease.as_mut().filter(|d| d.needs_tend())?;
            let q = tend_quality(rng, skill, medicine, own, ctx.bed_bonus);
            d.tended_q = Some(q);
            d.tended_left = super::disease_outbreak::TEND_HOURS;
            return Some(q);
        }
        if let Some(n) = super::chronic::condition_of(&Wound { part, injury, hp: 0.0, bleeding: 0.0 }) {
            let c = self.conditions.get_mut(n).filter(|c| c.needs_tend())?;
            let q = tend_quality(rng, skill, medicine, own, ctx.bed_bonus);
            c.tended(q);
            return Some(q);
        }
        let inj = self.parts.get_mut(part)?.injuries.get_mut(injury)?;
        let infection_due = inj.infection.is_some_and(|f| f.tended_left <= 0.0);
        if inj.tended.is_some() && !infection_due {
            return None;
        }
        let q = tend_quality(rng, skill, medicine, own, ctx.bed_bonus);
        if inj.tended.is_none() {
            inj.tended = Some(q);
            inj.tend_room = inj.tend_room.or(ctx.room_factor);
        }
        if let Some(f) = inj.infection.as_mut().filter(|f| f.tended_left <= 0.0) {
            f.tended_q = Some(q);
            f.tended_left = super::infection::TEND_HOURS;
        }
        Some(q)
    }

    /// Tends everything (a full visit); the worst quality is returned.
    pub fn tend_all(&mut self, rng: &mut Rng, skill: u32, medicine: Medicine, ctx: TendCtx) -> Option<f32> {
        let mut worst: Option<f32> = None;
        for w in self.needing_tend() {
            // Bulk tending (captors) treats wounds only: an attack needs a doctor's `tend`.
            if w.injury == super::heart_attack::CARDIAC {
                continue;
            }
            if let Some(q) = self.tend(rng, w.part, w.injury, skill, medicine, ctx) {
                worst = Some(worst.map_or(q, |x| x.min(q)));
            }
        }
        worst
    }

    /// `hours` pass for wounds and illnesses alike.
    pub fn tick(&mut self, rng: &mut Rng, hours: f32, rest: Rest) {
        self.heal(rng, hours, rest);
        self.sicken(hours, rest);
    }

    /// `hours` pass for illnesses and conditions; faster healing of wounds never speeds these up.
    pub fn sicken(&mut self, hours: f32, rest: Rest) {
        if let Some(mut d) = self.disease {
            self.disease = d.step(hours, 1.0 + rest.bonus() / 100.0).then_some(d);
        }
        self.dosed_left = (self.dosed_left - hours).max(0.0);
        self.step_conditions(hours);
    }

    /// `hours` pass: wounds heal (the colony sim: 8 hit points a day, plus the rest bonus, plus 4 to 12 when
    /// tended; an untended stump does not), blood drains along each wound's clotting curve or returns;
    /// big healed wounds may leave a scar.
    pub fn heal(&mut self, rng: &mut Rng, hours: f32, rest: Rest) {
        let lost: f32 = self.parts.iter().flat_map(|p| p.injuries.iter()).map(|i| i.blood_over(hours)).sum();
        if lost > 0.0 {
            self.blood = (self.blood - lost).max(0.0);
        } else {
            self.blood = (self.blood + 0.02 * hours).min(1.0);
        }
        for p in self.parts.iter_mut() {
            if matches!(p.state, State::Missing) {
                continue;
            }
            p.normalize_visual_seeds();
            let natural = matches!(p.state, State::Natural);
            let brain = p.kind == Kind::Brain;
            // BN1-relic: a fitted relic part also repairs itself.
            let repair = match &p.state {
                State::Fitted { item, .. } if super::bionics::def(item).is_some_and(|d| d.tier == super::bionics::Tier::Relic) => RELIC_REPAIR_PER_HOUR * hours,
                _ => 0.0,
            };
            let mut scar = 0.0;
            for i in p.injuries.iter_mut() {
                super::infection::step(i, hours, rng);
                let was_open = i.hp > 0.0;
                i.age += hours;
                let crack = if i.cracked { CRACK_HEAL_MULT } else { 1.0 };
                let per_day = if i.stump_of.is_some() && i.tended.is_none() { 0.0 } else { heal_per_day(rest, i.tended) * crack };
                i.hp = (i.hp - per_day / 24.0 * hours - repair).max(0.0);
                let scar_p = if matches!(i.kind, Damage::Burn | Damage::Electric) { super::burns::burn_scar_chance(i.original, i.tended) } else { scar_chance(i.original) };
                if was_open && i.hp <= 0.0 && natural && (brain || rng.chance(scar_p)) {
                    scar += 0.05;
                    let mark = match i.kind {
                        Damage::Cut | Damage::Bomb => Some((1_u8, 0)),
                        Damage::Burn | Damage::Electric => Some((2_u8, 1)),
                        _ => None,
                    };
                    if let Some((bit, slot)) = mark.filter(|(bit, _)| p.scar_marks & bit == 0) {
                        p.scar_marks |= bit;
                        p.scar_seeds[slot] = i.visual_seed.unwrap_or(p.scar_seeds[slot]);
                    }
                }
            }
            p.injuries.retain(|i| i.hp > 0.0 || i.infection.is_some());
            p.scar = (p.scar + scar).min(0.5);
        }
        if let Some(mut sick) = self.revival_sickness {
            self.revival_sickness = sick.tick(hours).then_some(sick);
        }
        for eff in &mut self.revival_effects {
            eff.tick(hours);
        }
    }
}

/// Hit points an hour a wound of a fitted relic part closes on top of ordinary healing.
pub const RELIC_REPAIR_PER_HOUR: f32 = 0.5;

/// How well a sickbed rests its patient (hit points a day, the colony sim).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Rest {
    Active,
    Ground,
    Bed,
    Hospital,
}

impl Rest {
    pub fn bonus(self) -> f32 {
        match self {
            Rest::Active => 0.0,
            Rest::Ground => 4.0,
            Rest::Bed => 8.0,
            Rest::Hospital => 14.0,
        }
    }
}

/// Healing of one wound a day: 8 base, the rest bonus, and 4 + 8 x quality (to 1) when tended.
pub fn heal_per_day(rest: Rest, tended: Option<f32>) -> f32 {
    8.0 + rest.bonus() + tended.map_or(0.0, |q| 4.0 + 8.0 * q.min(1.0))
}

/// The chance a healed wound of `original` hit points leaves a scar: none under 5, 2% from 14 up.
pub fn scar_chance(original: f32) -> f32 {
    if original < 5.0 {
        return 0.0;
    }
    0.02 * ((original - 4.0) / 10.0).clamp(0.0, 1.0)
}

/// What the surroundings add to a new wound (BP1-infection).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HurtCtx {
    /// 1.0 outdoors or unknown, 0.5 indoors, 0.32 sterile (`infection::cleanliness_factor`).
    pub cleanliness_factor: f32,
    /// Hours until the infection roll.
    pub timer_hours: f32,
    /// FILTH-FL3: the factor already holds the room (surgery), so tending does not count it again.
    pub room_counted: bool,
}

impl Default for HurtCtx {
    fn default() -> HurtCtx {
        HurtCtx { cleanliness_factor: 1.0, timer_hours: 12.0, room_counted: false }
    }
}

impl HurtCtx {
    /// With a random 6 to 18 hour timer.
    pub fn roll(rng: &mut Rng, cleanliness_factor: f32) -> HurtCtx {
        HurtCtx { cleanliness_factor, timer_hours: super::infection::timer(rng), room_counted: false }
    }

    /// A surgical cut: the factor holds the operating room.
    pub fn surgery(rng: &mut Rng, cleanliness_factor: f32) -> HurtCtx {
        HurtCtx { room_counted: true, ..HurtCtx::roll(rng, cleanliness_factor) }
    }
}

/// What the doctor's surroundings add to a treatment.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct TendCtx {
    /// What the bed and its light add to quality (hospital bed 0.1, vitals monitor 0.07, dark -0.15).
    pub bed_bonus: f32,
    /// The doctor tends their own wound.
    pub self_tend: bool,
    /// FILTH-FL3: [`super::surgery::infect_room`] of the patient's room (None: not known).
    pub room_factor: Option<f32>,
}

/// What a kind of work asks of the body.
pub fn work_class(work: super::Work) -> WorkClass {
    use super::Work as W;
    match work {
        W::Doctor | W::Smith | W::Cook | W::Tailor | W::Craft | W::Art | W::Research => WorkClass::Careful,
        W::Haul | W::Mine | W::Lumber => WorkClass::Hauling,
        _ => WorkClass::General,
    }
}

// ------------------------------------------------------------------------------------------- hits

/// What a vanilla hit does to a body.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum HitKind {
    /// One wound of this kind on a picked part.
    Wound(Damage),
    Profiled(super::damage_types::Profile),
    /// Spread over three parts without bleeding.
    Diffuse,
    /// Not a wound: death.
    Instant,
}

/// Maps a vanilla damage type (and the attacker's weapon and type) to what it does to a body.
pub fn damage_kind(source: &str, weapon: Option<&str>, attacker: Option<&str>) -> HitKind {
    let short = |s: &str| s.rsplit(':').next().unwrap_or(s).to_owned();
    let src = short(source);
    match src.as_str() {
        "mob_attack" | "player_attack" | "mob_attack_no_aggro" => {
            if attacker.is_some_and(|a| matches!(short(a).as_str(), "wolf" | "spider" | "cave_spider" | "fox" | "polar_bear" | "bee" | "phantom" | "endermite")) {
                return HitKind::Wound(Damage::Bite);
            }
            let w = weapon.map(short);
            HitKind::Wound(match w.as_deref() {
                Some(w) if w.ends_with("_axe") || w.ends_with("_sword") => Damage::Cut,
                Some(w) if w.ends_with("_pickaxe") || w.ends_with("_shovel") || w == "trident" || w.ends_with("spear") => Damage::Stab,
                _ => Damage::Blunt,
            })
        }
        "arrow" | "trident" | "thrown" | "spit" | "mob_projectile" => HitKind::Wound(Damage::Stab),
        "lightning_bolt" | "static_surge" => HitKind::Wound(Damage::Electric),
        "freeze" => HitKind::Wound(Damage::Frostbite),
        "explosion" | "player_explosion" => HitKind::Wound(Damage::Bomb),
        "in_fire" | "on_fire" | "lava" | "hot_floor" | "fireball" | "unattributed_fireball" | "campfire" => HitKind::Wound(Damage::Burn),
        "fall" | "fly_into_wall" | "falling_block" | "falling_anvil" | "cactus" | "sweet_berry_bush" | "thorns" | "stalagmite" | "cramming" => HitKind::Wound(Damage::Blunt),
        "drown" | "starve" | "magic" | "wither" | "dragon_breath" | "indirect_magic" | "sonic_boom" => HitKind::Diffuse,
        "generic_kill" | "out_of_world" | "outside_border" => HitKind::Instant,
        _ => HitKind::Wound(Damage::Blunt),
    }
}

// ------------------------------------------------------------------------------------------- items

/// Where a part item lies; rot runs in the open, slower in a chest, not at all in the cold.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Storage {
    Open,
    Container,
    Cold,
}

impl Storage {
    fn rot_rate(self) -> f32 {
        match self {
            Storage::Open => 1.0,
            Storage::Container => 0.5,
            Storage::Cold => 0.0,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Condition {
    Fresh,
    Stale,
    Rotten,
}

/// A body part as an item: natural (carried hp, ages) or artificial (never ages).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PartItem {
    /// The registry id (`foundry_settlements:part_heart`, `...:bionic_arm`).
    pub item: String,
    /// Health share it was taken with (0 to 1).
    pub hp: f32,
    pub age_days: f32,
}

impl PartItem {
    pub fn natural(kind: Kind, hp: f32) -> Option<PartItem> {
        Some(PartItem { item: kind.natural_item()?.to_owned(), hp: hp.clamp(0.0, 1.0), age_days: 0.0 })
    }
    pub fn artificial(id: &str, hp: f32) -> PartItem {
        PartItem { item: id.to_owned(), hp: hp.clamp(0.0, 1.0), age_days: 0.0 }
    }
    pub fn is_natural(&self) -> bool {
        Kind::of_item(&self.item).is_some()
    }
    /// The body slot it fits.
    pub fn slot(&self) -> Option<Kind> {
        Kind::of_item(&self.item).or_else(|| super::bionics::slot_of(&self.item))
    }
    pub fn condition(&self) -> Condition {
        if !self.is_natural() {
            Condition::Fresh
        } else if self.age_days >= ROT_DAYS {
            Condition::Rotten
        } else if self.age_days >= ROT_DAYS / 2.0 {
            Condition::Stale
        } else {
            Condition::Fresh
        }
    }
    /// `days` pass in a storage; natural parts age (rot) unless kept cold.
    pub fn tick_days(&mut self, days: f32, storage: Storage) {
        if self.is_natural() {
            self.age_days += days * storage.rot_rate();
        }
    }
}

// ------------------------------------------------------------------------------------------- surgery

/// BP2: surgery lives in `surgery.rs`; the old `body::surgery::` paths keep working.
pub use super::surgery;

impl Body {
    /// A part's health share for an item taken from it.
    pub(crate) fn eff_hp(&self, idx: usize) -> f32 {
        let p = &self.parts[idx];
        p.hp_frac() * (1.0 - p.scar)
    }

    /// Takes a part and what it carries away (surgery: a clean cut, a small stump wound, no scar).
    pub(crate) fn destroy_for_surgery(&mut self, idx: usize) {
        self.destroy(idx, false);
    }
}
