//! Garments: layered clothing with quality, wear, taint and outfit policies (MINECOLONIES-PLAN.md
//! rows AP1-AP3).
//!
//! Pure rules, free of any engine type. Underwear (AP0, `core::apparel`) is a separate always-worn
//! layer: nothing here models it, removes it or can name it, so no rule in this file can undress a
//! colonist below it ([`strip_corpse`], [`choose_outfit`] and [`on_death`] only ever see garments).
//!
//! Interface: [`choose_outfit`] (what to put on or take off), [`wear_tick`] and [`hit`] (wear and
//! damage), [`on_death`] (taint) and [`strip_corpse`], [`mood_offset`] (worn-out and tainted
//! penalties), [`tailor_recipes`] and [`craft_quality`] (the Tailor's output).

use super::body::Kind as BodyKind;
use super::damage_types::ArmourCategory;
use super::{Recipe, Slot};
pub use super::armour_data::{ArmourEntry, ArmourRegistry, estimate_from_points};
use serde::{Deserialize, Serialize};
use std::sync::OnceLock;

pub const MAX_ARMOUR_RATING: f32 = 2.0;

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ArmourRating {
    pub sharp: f32,
    pub blunt: f32,
    pub heat: f32,
}

impl ArmourRating {
    pub fn for_category(self, category: ArmourCategory) -> f32 {
        match category {
            ArmourCategory::Sharp => self.sharp,
            ArmourCategory::Blunt => self.blunt,
            ArmourCategory::Heat => self.heat,
        }
    }

    pub fn scaled(self, factor: f32) -> ArmourRating {
        let f = if factor.is_finite() { factor.max(0.0) } else { 0.0 };
        ArmourRating {
            sharp: (self.sharp * f).clamp(0.0, MAX_ARMOUR_RATING),
            blunt: (self.blunt * f).clamp(0.0, MAX_ARMOUR_RATING),
            heat: (self.heat * f).clamp(0.0, MAX_ARMOUR_RATING),
        }
    }
}

/// Ticks in a Minecraft day.
pub const DAY: u64 = 24_000;
/// Hit points a garment loses per day worn (doubled while its wearer works hard).
pub const WEAR_PER_DAY: f32 = 1.0;
/// Multiplier on wear while the wearer works.
pub const WORK_WEAR: f32 = 2.0;
/// Share of a hit's damage each covering garment takes.
pub const HIT_SHARE: f32 = 0.5;
/// A garment at or under this share of its hit points is worn out.
pub const WORN_OUT: f32 = 0.25;
/// Mood per worn-out garment, and its floor.
pub const WORN_OUT_MOOD: i32 = -2;
pub const WORN_OUT_FLOOR: i32 = -6;
/// Tainted apparel mood by the number of tainted pieces worn, from the colony-sim wiki ("Apparel":
/// -5 / -8 / -11 / -14 for 1 / 2 / 3 / 4+ pieces), doubled for Foundry's mood scale.
pub const TAINTED_MOOD: i32 = -10;
pub const TAINTED_FLOOR: i32 = -28;

/// The mood penalty of `n` tainted pieces worn: 0, -10, -16, -22, then -28 for 4 or more.
pub fn tainted_mood(n: i32) -> i32 {
    if n <= 0 { 0 } else { (2 * (-5 - 3 * (n.min(4) - 1))).max(TAINTED_FLOOR) }
}

/// Which layer of the body a garment sits in. One garment per layer and covered body part.
/// (Underwear is not a layer here: it is always worn and never touched; see `core::apparel`.)
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum Layer {
    Skin,
    Middle,
    Outer,
    Headgear,
}

/// Body parts a garment covers, as a bit set.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Coverage(pub u8);

impl Coverage {
    pub const EMPTY: Coverage = Coverage(0);
    pub const TORSO: Coverage = Coverage(1);
    pub const ARMS: Coverage = Coverage(2);
    pub const LEGS: Coverage = Coverage(4);
    pub const HEAD: Coverage = Coverage(8);
    pub const FEET: Coverage = Coverage(16);

    pub const fn or(self, o: Coverage) -> Coverage {
        Coverage(self.0 | o.0)
    }
    pub fn overlaps(self, o: Coverage) -> bool {
        self.0 & o.0 != 0
    }
    /// Whether this covers everything `o` does.
    pub fn contains(self, o: Coverage) -> bool {
        self.0 & o.0 == o.0
    }
    pub fn parts(self) -> u32 {
        self.0.count_ones()
    }
    pub fn from_part_name(name: &str) -> Option<Coverage> {
        match name {
            "torso" => Some(Coverage::TORSO),
            "arms" => Some(Coverage::ARMS),
            "legs" => Some(Coverage::LEGS),
            "head" => Some(Coverage::HEAD),
            "feet" => Some(Coverage::FEET),
            _ => None,
        }
    }
    pub fn for_slot(slot: Slot) -> Option<Coverage> {
        match slot {
            Slot::Head => Some(Coverage::HEAD),
            Slot::Chest => Some(Coverage::TORSO.or(Coverage::ARMS)),
            Slot::Legs => Some(Coverage::LEGS),
            Slot::Feet => Some(Coverage::FEET),
            Slot::MainHand | Slot::OffHand => None,
        }
    }
    pub fn covers_body_part(self, kind: BodyKind) -> bool {
        let region = match kind {
            BodyKind::Head | BodyKind::Brain | BodyKind::Eye | BodyKind::Ear | BodyKind::Nose | BodyKind::Jaw => Coverage::HEAD,
            BodyKind::Torso | BodyKind::Heart | BodyKind::Lung | BodyKind::Liver | BodyKind::Kidney | BodyKind::Stomach | BodyKind::Spine => Coverage::TORSO,
            BodyKind::Arm => Coverage::ARMS,
            BodyKind::Leg => Coverage::LEGS,
            BodyKind::Foot | BodyKind::Toe => Coverage::FEET,
            BodyKind::Neck | BodyKind::Hand | BodyKind::Finger => return false,
        };
        self.overlaps(region)
    }
}

/// Quality, awful to legendary. Scales hit points, insulation, armour and value.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum Quality {
    Awful,
    Poor,
    #[default]
    Normal,
    Good,
    Excellent,
    Masterwork,
    Legendary,
}

impl Quality {
    pub const ALL: [Quality; 7] = [Quality::Awful, Quality::Poor, Quality::Normal, Quality::Good, Quality::Excellent, Quality::Masterwork, Quality::Legendary];

    /// Multiplier on hit points, insulation, armour and value.
    pub fn factor(self) -> f32 {
        match self {
            Quality::Awful => 0.5,
            Quality::Poor => 0.75,
            Quality::Normal => 1.0,
            Quality::Good => 1.15,
            Quality::Excellent => 1.3,
            Quality::Masterwork => 1.6,
            Quality::Legendary => 2.0,
        }
    }
    pub fn name(self) -> &'static str {
        match self {
            Quality::Awful => "awful",
            Quality::Poor => "poor",
            Quality::Normal => "normal",
            Quality::Good => "good",
            Quality::Excellent => "excellent",
            Quality::Masterwork => "masterwork",
            Quality::Legendary => "legendary",
        }
    }
    pub fn from_index(i: i32) -> Quality {
        Quality::ALL[i.clamp(0, 6) as usize]
    }
    /// 0 (awful) to 6 (legendary); the inverse of [`Quality::from_index`].
    pub fn index(self) -> u8 {
        self as u8
    }
    /// Multiplier on insulation (the colony sim Apparel page); separate from [`Quality::factor`].
    pub fn insulation(self) -> f32 {
        match self {
            Quality::Awful => 0.8,
            Quality::Poor => 0.9,
            Quality::Normal => 1.0,
            Quality::Good => 1.1,
            Quality::Excellent => 1.2,
            Quality::Masterwork => 1.5,
            Quality::Legendary => 1.8,
        }
    }
}

/// Comfort range of an unclothed human, in degrees C (the colony sim Insulation page).
pub const BASE_COMFORT_MIN: f32 = 16.0;
pub const BASE_COMFORT_MAX: f32 = 26.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum Material {
    /// Woven from string.
    Cloth,
    Wool,
    Leather,
}

impl Material {
    pub const ALL: [Material; 3] = [Material::Cloth, Material::Wool, Material::Leather];

    pub fn id(self) -> &'static str {
        match self {
            Material::Cloth => "cloth",
            Material::Wool => "wool",
            Material::Leather => "leather",
        }
    }
    /// Multiplier on hit points.
    fn hp_factor(self) -> f32 {
        match self {
            Material::Cloth => 1.0,
            Material::Wool => 1.2,
            Material::Leather => 1.6,
        }
    }
    /// Base insulation of a normal-quality piece in this material: (cold, heat) degrees C.
    pub fn insulation_c(self) -> (f32, f32) {
        match self {
            Material::Cloth => (18.0, 18.0),
            Material::Wool => (28.0, 12.0),
            Material::Leather => (30.0, 12.0),
        }
    }
    pub fn armour_base(self) -> ArmourRating {
        match self {
            Material::Cloth => ArmourRating { sharp: 0.36, blunt: 0.0, heat: 0.18 },
            Material::Wool => ArmourRating { sharp: 0.36, blunt: 0.0, heat: 0.24 },
            Material::Leather => ArmourRating { sharp: 0.64, blunt: 0.24, heat: 0.36 },
        }
    }
    /// Small bonus in the choice score: leather for soldiers, wool for warmth.
    fn pref(self, policy: &Policy) -> i32 {
        match (self, policy.leather_first) {
            (Material::Leather, true) => 6,
            (Material::Wool, _) => 1,
            _ => 0,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum GarmentKind {
    Thermals,
    Shirt,
    Trousers,
    Jacket,
    Duster,
    Parka,
    Hat,
    Cap,
}

impl GarmentKind {
    pub const ALL: [GarmentKind; 8] = [
        GarmentKind::Thermals,
        GarmentKind::Shirt,
        GarmentKind::Trousers,
        GarmentKind::Jacket,
        GarmentKind::Duster,
        GarmentKind::Parka,
        GarmentKind::Hat,
        GarmentKind::Cap,
    ];

    pub fn layer(self) -> Layer {
        match self {
            GarmentKind::Thermals => Layer::Skin,
            GarmentKind::Shirt | GarmentKind::Trousers => Layer::Middle,
            GarmentKind::Jacket | GarmentKind::Duster | GarmentKind::Parka => Layer::Outer,
            GarmentKind::Hat | GarmentKind::Cap => Layer::Headgear,
        }
    }
    pub fn coverage(self) -> Coverage {
        let (t, a, l, h) = (Coverage::TORSO, Coverage::ARMS, Coverage::LEGS, Coverage::HEAD);
        match self {
            GarmentKind::Thermals => t.or(a).or(l),
            GarmentKind::Shirt => t.or(a),
            GarmentKind::Trousers => l,
            GarmentKind::Jacket => t.or(a),
            GarmentKind::Duster | GarmentKind::Parka => t.or(a).or(l),
            GarmentKind::Hat | GarmentKind::Cap => h,
        }
    }
    /// Hit points of a normal-quality cloth one.
    pub fn base_hp(self) -> f32 {
        match self {
            GarmentKind::Thermals => 50.0,
            GarmentKind::Shirt => 60.0,
            GarmentKind::Trousers => 60.0,
            GarmentKind::Jacket => 90.0,
            GarmentKind::Duster => 110.0,
            GarmentKind::Parka => 120.0,
            GarmentKind::Hat => 40.0,
            GarmentKind::Cap => 30.0,
        }
    }
    /// Share of the material's base insulation this kind gives: (cold, heat).
    pub fn insulation_factors(self) -> (f32, f32) {
        match self {
            GarmentKind::Thermals => (0.30, 0.10),
            GarmentKind::Shirt => (0.26, 0.10),
            GarmentKind::Trousers => (0.20, 0.08),
            GarmentKind::Jacket => (0.80, 0.30),
            GarmentKind::Duster => (0.60, 0.85),
            GarmentKind::Parka => (2.00, 0.00),
            GarmentKind::Hat => (0.10, 0.50),
            GarmentKind::Cap => (0.50, 0.00),
        }
    }
    pub fn armour_factor(self) -> f32 {
        match self {
            GarmentKind::Thermals | GarmentKind::Cap => 0.15,
            GarmentKind::Shirt | GarmentKind::Trousers | GarmentKind::Parka | GarmentKind::Hat => 0.20,
            GarmentKind::Jacket | GarmentKind::Duster => 0.30,
        }
    }
    pub fn id(self) -> &'static str {
        match self {
            GarmentKind::Thermals => "thermals",
            GarmentKind::Shirt => "shirt",
            GarmentKind::Trousers => "trousers",
            GarmentKind::Jacket => "jacket",
            GarmentKind::Duster => "duster",
            GarmentKind::Parka => "parka",
            GarmentKind::Hat => "hat",
            GarmentKind::Cap => "cap",
        }
    }
    /// The item id of this kind in `material`, e.g. `foundry_settlements:leather_jacket`.
    pub fn item_id(self, material: Material) -> String {
        format!("foundry_settlements:{}_{}", material.id(), self.id())
    }
}

/// The kind and material of a garment item id made by [`GarmentKind::item_id`]. Anything else
/// (underwear included) is not a garment and gives `None`.
pub fn parse_item_id(item: &str) -> Option<(GarmentKind, Material)> {
    let name = item.strip_prefix("foundry_settlements:")?;
    let (m, k) = name.split_once('_')?;
    let material = Material::ALL.into_iter().find(|x| x.id() == m)?;
    let kind = GarmentKind::ALL.into_iter().find(|x| x.id() == k)?;
    Some((kind, material))
}

/// Summed insulation of everything worn (all layers stack): (cold, heat) degrees C.
pub fn total_insulation(worn: &[Garment]) -> (f32, f32) {
    worn.iter().map(Garment::insulation).fold((0.0, 0.0), |a, i| (a.0 + i.0, a.1 + i.1))
}

/// Comfortable temperature range with `worn` on: (min, max) degrees C.
pub fn comfort_range(worn: &[Garment]) -> (f32, f32) {
    let (cold, heat) = total_insulation(worn);
    (BASE_COMFORT_MIN - cold, BASE_COMFORT_MAX + heat)
}

/// One piece of clothing, worn or in stock.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Garment {
    /// Identity of this piece (a stack in stock, a worn slot); stable across saves.
    pub id: u32,
    pub kind: GarmentKind,
    pub layer: Layer,
    pub coverage: Coverage,
    pub quality: Quality,
    pub hp: f32,
    pub max_hp: f32,
    pub material: Material,
    /// Worn by someone who died.
    #[serde(default)]
    pub tainted: bool,
}

impl Garment {
    /// A new, undamaged garment; layer, coverage and hit points follow from kind, material, quality.
    pub fn new(id: u32, kind: GarmentKind, material: Material, quality: Quality) -> Garment {
        let max_hp = (kind.base_hp() * material.hp_factor() * quality.factor()).round();
        Garment { id, kind, layer: kind.layer(), coverage: kind.coverage(), quality, hp: max_hp, max_hp, material, tainted: false }
    }
    /// Comfort-range shift of this piece, degrees C: (cold, heat). Hit points and taint do not matter.
    pub fn insulation(&self) -> (f32, f32) {
        let (mc, mh) = self.material.insulation_c();
        let (kc, kh) = self.kind.insulation_factors();
        let q = self.quality.insulation();
        (mc * kc * q, mh * kh * q)
    }
    pub fn armour(&self) -> ArmourRating {
        self.material.armour_base().scaled(self.kind.armour_factor() * self.quality.factor())
    }
    pub fn worn_out(&self) -> bool {
        self.hp <= self.max_hp * WORN_OUT
    }
    pub fn destroyed(&self) -> bool {
        self.hp <= 0.0
    }
    pub fn health(&self) -> f32 {
        if self.max_hp <= 0.0 { 0.0 } else { (self.hp / self.max_hp).clamp(0.0, 1.0) }
    }
    /// Two garments clash when they share a layer and cover a common part.
    pub fn clashes(&self, o: &Garment) -> bool {
        self.layer == o.layer && self.coverage.overlaps(o.coverage)
    }
    /// Value, scaled by quality and condition.
    pub fn value(&self) -> f32 {
        self.kind.base_hp() * self.material.hp_factor() * self.quality.factor() * (0.4 + 0.6 * self.health())
    }
    /// The label shown to the player: tainted pieces are marked in the name.
    pub fn name(&self) -> String {
        let t = if self.tainted { "tainted " } else { "" };
        format!("{t}{} {} {}", self.quality.name(), self.material.id(), self.kind.id())
    }
}

// ---------------------------------------------------------------------------------------- wear

/// Wear the worn garments by `ticks` (`working`: hard work doubles it). Returns the garments that wore
/// through (removed from `worn`).
pub fn wear_tick(worn: &mut Vec<Garment>, ticks: u64, working: bool) -> Vec<Garment> {
    let per = WEAR_PER_DAY * ticks as f32 / DAY as f32 * if working { WORK_WEAR } else { 1.0 };
    for g in worn.iter_mut() {
        g.hp = (g.hp - per).max(0.0);
    }
    take_destroyed(worn)
}

/// The outermost garment over the struck part takes [`HIT_SHARE`] of `damage`; returns the destroyed.
pub fn hit(worn: &mut Vec<Garment>, part: BodyKind, damage: f32) -> Vec<Garment> {
    if let Some(g) = worn.iter_mut().filter(|g| g.coverage.covers_body_part(part)).max_by_key(|g| g.layer) {
        g.hp = (g.hp - damage.max(0.0) * HIT_SHARE).max(0.0);
    }
    take_destroyed(worn)
}

fn take_destroyed(worn: &mut Vec<Garment>) -> Vec<Garment> {
    let mut gone = Vec::new();
    let mut i = 0;
    while i < worn.len() {
        if worn[i].destroyed() {
            gone.push(worn.remove(i));
        } else {
            i += 1;
        }
    }
    gone
}

// ---------------------------------------------------------------------------- taint and mood

/// The wearer died: everything it wore is tainted.
pub fn on_death(worn: &mut [Garment]) {
    for g in worn {
        g.tainted = true;
    }
}

/// Strip a corpse: all its garments come off (tainted when it died wearing them). Underwear is not a
/// garment and stays on the body.
pub fn strip_corpse(worn: &mut Vec<Garment>) -> Vec<Garment> {
    on_death(worn);
    std::mem::take(worn)
}

/// Mood from what is worn: a penalty per worn-out garment and per tainted garment or armour piece, each capped.
pub fn mood_offset(worn: &[Garment], tainted_armour: usize) -> i32 {
    let out = worn.iter().filter(|g| g.worn_out()).count() as i32;
    (out * WORN_OUT_MOOD).max(WORN_OUT_FLOOR) + tainted_mood(tainted_count(worn, tainted_armour) as i32)
}

/// The tainted pieces worn: garments and armour.
pub fn tainted_count(worn: &[Garment], tainted_armour: usize) -> usize {
    worn.iter().filter(|g| g.tainted).count() + tainted_armour
}

// ------------------------------------------------------------------------------------- outfits

/// Which kinds a colonist may wear and how it picks.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Preset {
    Anything,
    Worker,
    Soldier,
    Custom,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Policy {
    pub preset: Preset,
    pub allowed: Vec<GarmentKind>,
    pub min_quality: Quality,
    /// Wear tainted clothes when nothing else fits (never the first choice).
    pub allow_tainted: bool,
    /// Prefer leather over cloth.
    pub leather_first: bool,
}

impl Policy {
    pub fn anything() -> Policy {
        Policy { preset: Preset::Anything, allowed: GarmentKind::ALL.to_vec(), min_quality: Quality::Awful, allow_tainted: true, leather_first: false }
    }
    /// Light work clothes: nothing heavy that gets in the way.
    pub fn worker() -> Policy {
        Policy {
            preset: Preset::Worker,
            allowed: vec![GarmentKind::Shirt, GarmentKind::Trousers, GarmentKind::Jacket, GarmentKind::Hat, GarmentKind::Cap],
            min_quality: Quality::Awful,
            allow_tainted: true,
            leather_first: false,
        }
    }
    /// Sturdy gear, leather first, never tainted, no poor stuff.
    pub fn soldier() -> Policy {
        Policy {
            preset: Preset::Soldier,
            allowed: vec![GarmentKind::Shirt, GarmentKind::Trousers, GarmentKind::Jacket, GarmentKind::Duster, GarmentKind::Cap],
            min_quality: Quality::Poor,
            allow_tainted: false,
            leather_first: true,
        }
    }
    pub fn custom(allowed: Vec<GarmentKind>, min_quality: Quality, allow_tainted: bool) -> Policy {
        Policy { preset: Preset::Custom, allowed, min_quality, allow_tainted, leather_first: false }
    }
    pub fn allows(&self, g: &Garment) -> bool {
        self.allowed.contains(&g.kind) && g.quality >= self.min_quality && (self.allow_tainted || !g.tainted)
    }
}

impl Default for Policy {
    fn default() -> Policy {
        Policy::anything()
    }
}

/// A garment's rank under a policy: untainted beats tainted outright, then condition and quality.
fn score(g: &Garment, p: &Policy) -> i32 {
    let taint = if g.tainted { -1000 } else { 0 };
    let worn_out = if g.worn_out() { -200 } else { 0 };
    taint + worn_out + g.quality as i32 * 20 + (g.health() * 10.0) as i32 + g.material.pref(p) + g.coverage.parts() as i32
}

/// One change to a colonist's clothes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Swap {
    /// Take `item` from stock and put it on, taking off the worn garments in `replaces` (their ids).
    Equip { item: u32, replaces: Vec<u32> },
    /// Take a worn garment off (the policy no longer allows it).
    Strip { item: u32 },
}

/// What a colonist should change: first strip worn pieces its policy forbids, then fill each layer from
/// stock, best first (untainted before tainted, then quality and condition, leather for soldiers), and
/// replace a worn piece only by a better one that covers all it did. A tainted or worn-out piece with
/// nothing better in stock stays on. Underwear is never listed: it is not a garment.
pub fn choose_outfit(worn: &[Garment], stock: &[Garment], policy: &Policy) -> Vec<Swap> {
    let mut out = Vec::new();
    let mut now: Vec<Garment> = Vec::new();
    for g in worn {
        if policy.allows(g) {
            now.push(g.clone());
        } else {
            out.push(Swap::Strip { item: g.id });
        }
    }
    let mut cands: Vec<&Garment> = stock.iter().filter(|g| policy.allows(g) && !g.destroyed()).collect();
    cands.sort_by(|a, b| score(b, policy).cmp(&score(a, policy)).then(a.id.cmp(&b.id)));
    for c in cands {
        let clash: Vec<&Garment> = now.iter().filter(|w| w.clashes(c)).collect();
        if clash.is_empty() {
            out.push(Swap::Equip { item: c.id, replaces: vec![] });
            now.push(c.clone());
            continue;
        }
        let covers = clash.iter().all(|w| c.coverage.contains(w.coverage));
        let better = clash.iter().all(|w| score(c, policy) > score(w, policy));
        if covers && better {
            let replaces: Vec<u32> = clash.iter().map(|w| w.id).collect();
            now.retain(|w| !replaces.contains(&w.id));
            now.push(c.clone());
            out.push(Swap::Equip { item: c.id, replaces });
        }
    }
    out
}

// -------------------------------------------------------------------------------- the Tailor

/// Skill (0..=20) and a roll to the quality of a crafted garment: from poor at skill 0 up a step every
/// five points, nudged a step by the roll; masterwork needs skill 10 and legendary 15.
pub fn craft_quality(skill: u32, roll: u64) -> Quality {
    let base = 1 + (skill.min(20) / 5) as i32;
    let r = roll % 100;
    let nudge = match r {
        0..=14 => -1,
        85..=97 => 1,
        98..=99 => 2,
        _ => 0,
    };
    let mut q = (base + nudge).clamp(0, 6);
    if skill < 10 {
        q = q.min(Quality::Excellent as i32);
    }
    if skill < 15 {
        q = q.min(Quality::Masterwork as i32);
    }
    Quality::from_index(q)
}

/// The Tailor's recipes: cloth from string, wool from wool, leather from leather. The output is the
/// item id of the kind in that material ([`GarmentKind::item_id`]); its quality is rolled on crafting.
pub fn tailor_recipes() -> &'static [Recipe] {
    static R: OnceLock<Vec<Recipe>> = OnceLock::new();
    R.get_or_init(|| {
        let mut v = Vec::new();
        for kind in GarmentKind::ALL {
            // Pieces of material the kind takes: about one per body part covered, headgear two.
            let n = kind.coverage().parts().max(1) * 2 + if kind.layer() == Layer::Outer { 2 } else { 0 };
            for (material, input) in [(Material::Cloth, "minecraft:string"), (Material::Wool, "minecraft:white_wool"), (Material::Leather, "minecraft:leather")] {
                // Cloth takes four string to a piece of cloth; wool and leather are used as they are.
                let count = if material == Material::Cloth { n * 2 } else { (n / 2).max(1) };
                v.push(Recipe { inputs: vec![(input.to_string(), count)], output: kind.item_id(material), count: 1, execution: None });
            }
        }
        v
    })
}

#[cfg(test)]
#[path = "tests/insulation_tests.rs"]
mod insulation_tests;
