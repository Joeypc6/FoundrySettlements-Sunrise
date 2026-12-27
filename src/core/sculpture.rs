//! Sculptures (RM5): an Art job at a sculptor's table turns stone, wood or metal into a placed
//! sculpture. Its quality is rolled from the sculptor's Art skill (the colony sim's seven grades), its
//! beauty is size x quality x material, and its title and description come from the colony's history.
//!
//! Everything is saved with the camp ([`Studio`]); the placed block carries no data of its own, the
//! studio keeps a [`Placed`] record per sculpture, keyed by its position, and drops it when the block is
//! gone. The decor-request system (RM4) orders sculptures with [`order_sculpture`].

use super::camp::Camp;
use super::jobs::{Action, Detail, Job, JobKey, Stage};
use super::people::EventKind;
use super::sculpture_materials;
use super::{BlockView, ColonistId, Counts, Line, Pos, Reason, Recipe, Work, World};
use crate::line;
use serde::{Deserialize, Serialize};

/// The sculptor's table: the block Art workers carve at.
pub const TABLE: &str = "foundry_settlements:sculptors_table";
/// Orders waiting at once.
pub const MAX_ORDERS: usize = 8;
/// Sculptures a camp keeps records for.
pub const MAX_PLACED: usize = 64;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum Size {
    Small,
    Large,
    Grand,
}

impl Size {
    pub const ALL: [Size; 3] = [Size::Small, Size::Large, Size::Grand];

    pub fn name(self) -> &'static str {
        match self {
            Size::Small => "small",
            Size::Large => "large",
            Size::Grand => "grand",
        }
    }

    pub fn parse(s: &str) -> Option<Size> {
        Size::ALL.into_iter().find(|z| z.name().eq_ignore_ascii_case(s))
    }

    /// The colony sim's base beauty (small 50, large 100, grand 400).
    pub fn base_beauty(self) -> f32 {
        match self {
            Size::Small => 50.0,
            Size::Large => 100.0,
            Size::Grand => 400.0,
        }
    }

    /// Material units, before the material's own volume factor (the colony sim: 50 / 100 / 400, scaled down).
    pub fn cost(self) -> u32 {
        match self {
            Size::Small => 4,
            Size::Large => 8,
            Size::Grand => 16,
        }
    }

    /// Ticks of carving (the colony sim's work 18 000 / 30 000 / 105 000, in Foundry's shorter ticks).
    pub fn work_ticks(self) -> u32 {
        match self {
            Size::Small => 200,
            Size::Large => 340,
            Size::Grand => 1200,
        }
    }

    /// The sculpture's block (and item).
    pub fn block(self) -> &'static str {
        match self {
            Size::Small => "foundry_settlements:sculpture_small",
            Size::Large => "foundry_settlements:sculpture_large",
            Size::Grand => "foundry_settlements:sculpture_grand",
        }
    }

    pub fn of_block(id: &str) -> Option<Size> {
        Size::ALL.into_iter().find(|s| s.block() == id)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum Material {
    Wood,
    Stone,
    Metal,
}

impl Material {
    pub const ALL: [Material; 3] = [Material::Wood, Material::Stone, Material::Metal];

    pub fn name(self) -> &'static str {
        match self {
            Material::Wood => "wood",
            Material::Stone => "stone",
            Material::Metal => "metal",
        }
    }

    pub fn parse(s: &str) -> Option<Material> {
        Material::ALL.into_iter().find(|m| m.name().eq_ignore_ascii_case(s))
    }

    /// The vanilla item the sculpture is carved from.
    pub fn item(self) -> &'static str {
        match self {
            Material::Wood => "minecraft:oak_planks",
            Material::Stone => "minecraft:stone",
            Material::Metal => "minecraft:iron_ingot",
        }
    }

    /// Items per unit of [`Size::cost`] (planks are a quarter of a log's worth of volume).
    pub fn volume(self) -> u32 {
        match self {
            Material::Wood => 2,
            Material::Stone | Material::Metal => 1,
        }
    }

    /// The colony sim's beauty factor for the material (wood and steel 1.0, stone blocks 1.0 to 1.1).
    pub fn beauty_factor(self) -> f32 {
        match self {
            Material::Wood | Material::Metal => 1.0,
            Material::Stone => 1.1,
        }
    }
}

/// The colony sim's quality grades.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum Quality {
    Awful,
    Poor,
    Normal,
    Good,
    Excellent,
    Masterwork,
    Legendary,
}

impl Quality {
    pub const ALL: [Quality; 7] =
        [Quality::Awful, Quality::Poor, Quality::Normal, Quality::Good, Quality::Excellent, Quality::Masterwork, Quality::Legendary];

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

    pub fn line(self) -> Line {
        match self {
            Quality::Awful => line!("quality.foundry_settlements.awful", "awful"),
            Quality::Poor => line!("quality.foundry_settlements.poor", "poor"),
            Quality::Normal => line!("quality.foundry_settlements.normal", "normal"),
            Quality::Good => line!("quality.foundry_settlements.good", "good"),
            Quality::Excellent => line!("quality.foundry_settlements.excellent", "excellent"),
            Quality::Masterwork => line!("quality.foundry_settlements.masterwork", "masterwork"),
            Quality::Legendary => line!("quality.foundry_settlements.legendary", "legendary"),
        }
    }

    /// The colony sim's beauty modifier of the grade.
    pub fn beauty_factor(self) -> f32 {
        match self {
            Quality::Awful => -0.1,
            Quality::Poor => 0.5,
            Quality::Normal => 1.0,
            Quality::Good => 2.0,
            Quality::Excellent => 3.0,
            Quality::Masterwork => 5.0,
            Quality::Legendary => 8.0,
        }
    }
}

fn mix(mut z: u64) -> u64 {
    z = z.wrapping_add(0x9E37_79B9_7F4A_7C15);
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

/// A float in 0..1 from a seed and a stream number.
fn unit(seed: u64, n: u64) -> f32 {
    (mix(seed ^ n.wrapping_mul(0xA24B_AED4_963E_E407)) >> 40) as f32 / (1u64 << 24) as f32
}

/// Rolls a sculpture's quality: a bell curve around a centre that rises with the Art skill (1-10),
/// 1.35 (poor) at level 1 to 4.5 (excellent to masterwork) at level 10, with a standard deviation of one
/// grade, so a master seldom fails and a novice seldom makes a masterwork.
pub fn roll_quality(skill: u32, seed: u64) -> Quality {
    let centre = 1.0 + skill.min(super::people::MAX_LEVEL) as f32 * 0.35;
    // The sum of three uniform rolls, scaled to a standard deviation of one.
    let bell = ((unit(seed, 1) + unit(seed, 2) + unit(seed, 3)) - 1.5) * 2.0;
    let grade = (centre + bell).round().clamp(0.0, 6.0) as usize;
    Quality::ALL[grade]
}

/// Beauty = base (by size) x material x quality, rounded.
pub fn beauty(size: Size, material: Material, quality: Quality) -> i32 {
    (size.base_beauty() * material.beauty_factor() * quality.beauty_factor()).round() as i32
}

/// The material items a sculpture of this size takes.
pub fn cost(size: Size, material: Material) -> u32 {
    size.cost() * material.volume()
}

/// What the sculpture shows: a colonist and what happened to them.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Subject {
    pub name: String,
    pub deed: EventKind,
}

/// A sculpture someone ordered and nobody has carved yet.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Order {
    pub id: u32,
    /// The colonist it should show (any Art worker carves it); `None`: the colony's best-known deed.
    pub about: Option<ColonistId>,
    pub size: Size,
    pub material: Material,
    #[serde(default)]
    pub material_id: Option<String>,
    /// Where it should stand (a decor request's spot in a bedroom, RM4); `None`: open ground.
    #[serde(default)]
    pub at: Option<Pos>,
}

/// A finished, placed sculpture.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Placed {
    pub pos: Pos,
    pub size: Size,
    pub material: Material,
    #[serde(default)]
    pub material_id: Option<String>,
    pub quality: Quality,
    pub beauty: i32,
    /// Who carved it.
    pub sculptor: String,
    pub made: u64,
    pub subject: Option<Subject>,
}

impl Placed {
    /// "Ada's last stand" style title, or a plain one when the colony has no history yet.
    pub fn title(&self) -> Line {
        match &self.subject {
            Some(s) => line!("sculpture.foundry_settlements.title", "%s, in %s", s.name.clone(), self.material_line()),
            None => line!("sculpture.foundry_settlements.title_plain", "Hearth Figure, in %s", self.material_line()),
        }
    }

    fn material_line(&self) -> Line {
        if let Some(id) = self.material_id.as_deref() {
            if let Some(mat) = sculpture_materials::resolve(id) {
                if mat.id != "stone" && mat.id != "oak" && mat.id != "iron" {
                    return Line::lit(mat.label);
                }
            }
        }
        match self.material {
            Material::Wood => line!("sculpture.foundry_settlements.wood", "wood"),
            Material::Stone => line!("sculpture.foundry_settlements.stone", "stone"),
            Material::Metal => line!("sculpture.foundry_settlements.metal", "metal"),
        }
    }

    /// "A good small sculpture depicting Ada, who fought off a zombie. By Bram."
    pub fn description(&self) -> Line {
        let size = match self.size {
            Size::Small => line!("sculpture.foundry_settlements.small", "small"),
            Size::Large => line!("sculpture.foundry_settlements.large", "large"),
            Size::Grand => line!("sculpture.foundry_settlements.grand", "grand"),
        };
        let what = match &self.subject {
            Some(s) => line!("sculpture.foundry_settlements.depicting", "depicting %s, who %s", s.name.clone(), s.deed.describe()),
            None => line!("sculpture.foundry_settlements.depicting_generic", "of the camp's hearth"),
        };
        line!("sculpture.foundry_settlements.description", "A %s %s sculpture %s. By %s.", self.quality.line(), size, what, self.sculptor.clone())
    }
}

/// The camp's sculptures: orders waiting and works standing.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Studio {
    pub orders: Vec<Order>,
    pub placed: Vec<Placed>,
    pub next: u32,
}

impl Studio {
    pub fn is_empty(&self) -> bool {
        self.orders.is_empty() && self.placed.is_empty()
    }

    /// The record of the sculpture at `pos`.
    pub fn at(&self, pos: Pos) -> Option<&Placed> {
        self.placed.iter().find(|p| p.pos == pos)
    }

    /// The camp's total sculpture beauty (what a mood or wealth reading may add up).
    pub fn total_beauty(&self) -> i32 {
        self.placed.iter().map(|p| p.beauty).sum()
    }
}

/// Orders a sculpture for the camp's Art workers. `about` names the colonist it should show; the
/// decor-request system (RM4) calls this too. Returns the order's id.
pub fn order_sculpture(camp: &mut Camp, about: Option<ColonistId>, size: Size, material: Material) -> Result<u32, Line> {
    if let Some(id) = about {
        if !camp.colonists.iter().any(|c| c.id == id) {
            return Err(line!("sculpture.foundry_settlements.no_subject", "No such colonist."));
        }
    }
    if camp.studio.orders.len() >= MAX_ORDERS {
        return Err(line!("sculpture.foundry_settlements.too_many", "%s sculptures are waiting already.", MAX_ORDERS));
    }
    let id = camp.studio.next + 1;
    camp.studio.next = id;
    camp.studio.orders.push(Order { id, about, size, material, material_id: None, at: None });
    Ok(id)
}

/// Orders a sculpture from any data-driven material key (wood type, stone type, metal, or ore).
pub fn order_sculpture_material(camp: &mut Camp, about: Option<ColonistId>, size: Size, material_key: &str) -> Result<u32, Line> {
    let Some(mat) = sculpture_materials::resolve(material_key) else {
        return Err(line!("sculpture.foundry_settlements.unknown_material", "Unknown sculpture material."));
    };
    let id = order_sculpture(camp, about, size, mat.category)?;
    if let Some(o) = camp.studio.orders.iter_mut().find(|o| o.id == id) {
        o.material_id = Some(mat.id);
    }
    Ok(id)
}

/// As [`order_sculpture`], for a sculpture that should stand at `at` (RM4's decor requests).
pub fn order_sculpture_at(camp: &mut Camp, about: Option<ColonistId>, size: Size, material: Material, at: Pos) -> Result<u32, Line> {
    let id = order_sculpture(camp, about, size, material)?;
    if let Some(o) = camp.studio.orders.iter_mut().find(|o| o.id == id) {
        o.at = Some(at);
    }
    Ok(id)
}

/// What a colonist's memory would make a sculpture of, best first: fights, losses, builds and friends
/// over level-ups and gifts. `None` for events that don't make a picture.
fn depicts(kind: &EventKind) -> Option<u32> {
    Some(match kind {
        EventKind::Defended { .. } => 9,
        EventKind::SawDeath { .. } => 8,
        EventKind::Built { .. } => 7,
        EventKind::Friend { .. } => 6,
        EventKind::Rival { .. } => 5,
        EventKind::LevelUp { .. } => 4,
        EventKind::Treated { .. } => 4,
        EventKind::Welcomed => 3,
        EventKind::Revived => 3,
        EventKind::Cured => 3,
        EventKind::Gift { .. } => 3,
        EventKind::Attacked { .. } => 3,
        EventKind::Perk { .. } => 2,
        EventKind::Joined => 1,
        EventKind::Suspended | EventKind::Resumed | EventKind::Broke { .. } | EventKind::OrganHarvest { .. } => return None,
    })
}

impl Camp {
    /// The subject of a new sculpture: the named colonist's best remembered deed, or, without a name,
    /// the best deed in the camp (ties go to the newest; `seed` breaks the rest). `None` when nobody
    /// has anything worth a statue.
    pub fn sculpture_subject(&self, about: Option<ColonistId>, seed: u64) -> Option<Subject> {
        let mut best: Vec<(u32, u64, &str, &EventKind)> = Vec::new();
        for c in self.colonists.iter().filter(|c| about.is_none_or(|a| a == c.id)) {
            for e in &c.memory.recent {
                if let Some(score) = depicts(&e.kind) {
                    best.push((score, e.time, c.name.as_str(), &e.kind));
                }
            }
        }
        let top = best.iter().map(|b| (b.0, b.1)).max()?;
        let tied: Vec<_> = best.iter().filter(|b| (b.0, b.1) == top).collect();
        let pick = tied[(mix(seed) % tied.len() as u64) as usize];
        Some(Subject { name: pick.2.to_owned(), deed: pick.3.clone() })
    }

    /// Plans the next waiting sculpture where a sculptor's table stands.
    pub(crate) fn plan_sculpt(&mut self, w: &dyn World, board: &mut Vec<Job>) {
        // A sculpture whose block is gone loses its record.
        self.studio.placed.retain(|p| match w.block(p.pos) {
            BlockView::Unloaded => true,
            BlockView::Block { id, .. } => Size::of_block(&id) == Some(p.size),
            BlockView::Air => false,
        });
        if self.studio.placed.len() > MAX_PLACED {
            let extra = self.studio.placed.len() - MAX_PLACED;
            self.studio.placed.drain(..extra);
        }
        let Some(&table) = self.rt.sculpt_tables.first() else { return };
        let Some(o) = self.studio.orders.first() else { return };
        board.push(Job { key: JobKey::Sculpt { order: o.id }, at: table, urgent: false, detail: Detail::Sculpt { order: o.id, table } });
    }

    /// Stages: fetch the material, carve at the table, set the piece down on open ground.
    pub(crate) fn stage_sculpt(
        &mut self,
        i: usize,
        order: u32,
        table: Pos,
        w: &dyn World,
        cargo: &Counts,
        stages: &mut Vec<Stage>,
        reserved: &mut Vec<(Pos, String, u32)>,
    ) -> Result<(), Reason> {
        let o = self.studio.orders.iter().find(|o| o.id == order).cloned().ok_or_else(|| Reason::Refused("order withdrawn".into()))?;
        // A decor request's spot if it is still free, else open ground.
        let wanted = o.at.filter(|p| w.block(*p) == BlockView::Air);
        let spot = wanted.or_else(|| self.art_spot(w)).ok_or_else(|| Reason::Refused("no room for a sculpture".into()))?;
        let mat = sculpture_materials::resolve_or_category(o.material_id.as_deref(), o.material);
        if !w.has_material_sculpture(self.colonists[i].id, o.size.block(), &mat.id) {
            let n = o.size.cost() * mat.volume;
            self.fetch(w, &mat.item, n, table, cargo, stages, reserved)?;
            let recipe = Recipe { inputs: vec![(mat.item.clone(), n)], output: o.size.block().to_owned(), count: 1, execution: None };
            stages.push(Stage::timed(table, Action::Craft { recipe }, self.workstation_ticks(table, mat.work_ticks(o.size, &w.material_data()))));
        }
        let props = vec![("material".to_owned(), mat.slot.to_string())];
        stages.push(Stage::timed(spot, Action::Place { pos: spot, item: o.size.block().to_owned(), block: String::new(), yaw: None, props }, 10));
        Ok(())
    }

    /// A sculptor set a sculpture down: roll its quality, give it its subject, record it, and close the
    /// order. Called by the Place action of a `Sculpt` job.
    pub(crate) fn sculpture_placed(&mut self, i: usize, pos: Pos, now: u64, w: &dyn World) {
        let Some(super::camp::TaskKind::Job(JobKey::Sculpt { order })) = self.colonists[i].task.as_ref().map(|t| t.kind.clone()) else { return };
        let Some(k) = self.studio.orders.iter().position(|o| o.id == order) else { return };
        let o = self.studio.orders.remove(k);
        let seed = now ^ (u64::from(order) << 32) ^ u64::from(self.colonists[i].id.0);
        let mut quality = roll_quality(self.colonists[i].skill(Work::Art), seed);
        let table = self.colonists[i].task.as_ref().and_then(|t| t.last_at).filter(|p| self.rt.sculpt_tables.contains(p));
        if let Some(penalty) = table.and_then(|t| self.workstation_penalty(t)) {
            quality = Quality::ALL[penalty.lower(quality as usize)];
        }
        if quality != Quality::Legendary && self.colonists[i].inspired(super::inspirations::Kind::InspiredCreativity, now) {
            quality = Quality::ALL[(quality as usize + super::inspirations::CREATIVITY_STEPS).min(Quality::ALL.len() - 1)];
            self.spend_inspiration(i);
        }
        self.masterwork_made(i, super::garments::Quality::from_index(quality as i32), now);
        let subject = self.sculpture_subject(o.about, seed);
        let mat = sculpture_materials::resolve_or_category(o.material_id.as_deref(), o.material);
        let beauty_val = mat.beauty(o.size, quality, &w.material_data());
        self.studio.placed.retain(|p| p.pos != pos);
        self.studio.placed.push(Placed {
            pos,
            size: o.size,
            material: o.material,
            material_id: Some(mat.id),
            quality,
            beauty: beauty_val,
            sculptor: self.colonists[i].name.clone(),
            made: now,
            subject,
        });
    }
}
