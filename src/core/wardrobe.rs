//! Garments in the camp (MINECOLONIES-PLAN.md AP1-AP3, wired to the game).
//!
//! `core::garments` holds the rules; this is how the camp uses them:
//! - the **wardrobe** is a ledger of the garments in the stockpile (and in colonists' cargo): items in
//!   the world are only ids and counts, so the camp remembers each piece's quality, condition and
//!   taint and reconciles with the real counts each dispatch ([`Camp::sync_wardrobe`]);
//! - colonists put on and swap garments from the stockpile by their outfit policy
//!   ([`Camp::plan_outfit`], [`Action::Dress`], [`Action::Undress`]);
//! - clothes wear with time and work and with hits; a death taints them and the corpse's garments
//!   drop for the haulers to return to a stockpile (the underwear stays on the body);
//! - the Tailor sews garments for those short of them and rolls their quality by its skill.

use super::camp::{Camp, Task, TaskKind, block_of};
use super::body::Kind;
use super::garments::{self, Garment, GarmentKind, Material, Policy, Quality, Swap};
use super::inspirations::{CREATIVITY_STEPS, Kind as Inspired};
use super::jobs::{Action, Detail, Job, JobKey, Stage};
use super::quality_stack;
use super::{ColonistId, Counts, Pos, Reason, Work, World};
use std::collections::{BTreeMap, HashSet};

/// Garments awaiting their item's return to the stockpile (dropped by the dead) kept at most.
pub const LIMBO_MAX: usize = 64;
/// Ticks a colonist leaves its wardrobe alone after finding nothing to change.
pub const OUTFIT_RECHECK: u64 = 200;
/// Garments one outfitting trip puts on at most.
pub const MAX_EQUIPS: usize = 3;
/// What the Tailor sews unasked, in order: a shirt, trousers, a jacket and a cap each.
pub const AUTO_KINDS: [GarmentKind; 4] = [GarmentKind::Shirt, GarmentKind::Trousers, GarmentKind::Jacket, GarmentKind::Cap];

/// The item id of a garment.
pub fn item_of(g: &Garment) -> String {
    g.kind.item_id(g.material)
}

/// The garment kind and material an item id stands for, if it is a garment.
pub fn is_garment_item(item: &str) -> bool {
    garments::parse_item_id(item).is_some()
}

/// The outfit policy a name asks for (`anything`, `worker`, `soldier`).
pub fn policy_named(name: &str) -> Option<Policy> {
    match name.to_ascii_lowercase().as_str() {
        "anything" => Some(Policy::anything()),
        "worker" => Some(Policy::worker()),
        "soldier" => Some(Policy::soldier()),
        _ => None,
    }
}

/// A policy's name.
pub fn policy_name(p: &Policy) -> &'static str {
    preset_name(p.preset)
}

/// A preset's name, as [`policy_named`] reads it.
pub fn preset_name(preset: garments::Preset) -> &'static str {
    match preset {
        garments::Preset::Anything => "anything",
        garments::Preset::Worker => "worker",
        garments::Preset::Soldier => "soldier",
        garments::Preset::Custom => "custom",
    }
}

impl Camp {
    fn new_garment_id(&mut self) -> u32 {
        self.next_garment += 1;
        self.next_garment
    }

    /// Reconciles the wardrobe ledger with the real items: for each garment item and quality, the
    /// stockpiles and the colonists' cargo hold so many. Pieces beyond that are dropped (taken out by
    /// someone) and items beyond the ledger are given a record: a dead colonist's tainted piece when
    /// one waits in limbo, else a new piece of the stack's quality (`foundry_settlements:quality`;
    /// no component is Normal). See [`quality_stack::reconcile`] for how a piece and a stack of
    /// different quality are told apart.
    pub(crate) fn sync_wardrobe(&mut self, w: &dyn World) {
        let crew: Vec<ColonistId> = self.colonists.iter().map(|c| c.id).collect();
        let mut have: BTreeMap<String, BTreeMap<Quality, u32>> = BTreeMap::new();
        let mut marked: BTreeMap<(String, Quality), u32> = BTreeMap::new();
        for (item, q, tainted, n) in w.garment_stock(&self.rt.stockpiles, &crew) {
            if is_garment_item(&item) {
                if tainted {
                    *marked.entry((item.clone(), q)).or_default() += n;
                }
                *have.entry(item).or_default().entry(q).or_default() += n;
            }
        }
        let none = BTreeMap::new();
        for kind in GarmentKind::ALL {
            for material in Material::ALL {
                let item = kind.item_id(material);
                let real = have.get(&item).unwrap_or(&none);
                let held: Vec<(u32, Quality)> = self.wardrobe.iter().filter(|g| g.kind == kind && g.material == material).map(|g| (g.id, g.quality)).collect();
                let plan = quality_stack::reconcile(&held, real);
                if !plan.remove.is_empty() {
                    let gone: HashSet<u32> = plan.remove.iter().copied().collect();
                    self.wardrobe.retain(|g| !gone.contains(&g.id));
                }
                for q in plan.add {
                    let at = self.limbo.iter().position(|g| g.kind == kind && g.material == material && g.quality == q).or_else(|| self.limbo.iter().position(|g| g.kind == kind && g.material == material));
                    let g = match at {
                        Some(at) => self.limbo.remove(at),
                        None => {
                            let id = self.new_garment_id();
                            Garment::new(id, kind, material, q)
                        }
                    };
                    self.wardrobe.push(g);
                }
                // Stacks marked by component (a command's) have no limbo record to carry the taint.
                let mut unpaired = real.clone();
                let mut backing: Vec<(&mut Garment, Quality)> = Vec::new();
                for g in self.wardrobe.iter_mut().filter(|g| g.kind == kind && g.material == material) {
                    // A record without a stack of its own quality stands for a plain (Normal) stack.
                    let stack = match unpaired.get_mut(&g.quality) {
                        Some(n) if *n > 0 => {
                            *n -= 1;
                            g.quality
                        }
                        _ => Quality::Normal,
                    };
                    backing.push((g, stack));
                }
                for q in Quality::ALL {
                    let want = marked.get(&(item.clone(), q)).copied().unwrap_or(0) as usize;
                    let known = backing.iter().filter(|(g, s)| *s == q && g.tainted).count();
                    for (g, _) in backing.iter_mut().rev().filter(|(g, s)| *s == q && !g.tainted).take(want.saturating_sub(known)) {
                        g.tainted = true;
                    }
                }
            }
        }
    }

    /// Wardrobe garments some outfitting task already goes for.
    fn claimed_garments(&self) -> HashSet<u32> {
        self.colonists
            .iter()
            .filter_map(|c| c.task.as_ref())
            .flat_map(|t| t.stages.iter())
            .filter_map(|s| match s.action {
                Action::Dress { garment } => Some(garment),
                _ => None,
            })
            .collect()
    }

    /// Clothes `i` should change into by its outfit policy: take better garments from the stockpile and
    /// put them on, take off what the policy forbids. Starting colonists wear only underwear until
    /// the stock or the Tailor has something for them.
    pub(crate) fn plan_outfit(&mut self, i: usize, w: &dyn World, now: u64) -> Option<Task> {
        let c = &self.colonists[i];
        if c.prisoner.is_some() || c.leaving.is_some() || c.duty.is_some() {
            return None;
        }
        let id = c.id;
        let worn = c.apparel.worn().to_vec();
        let policy = c.outfit.clone();
        // Nothing in stock and nothing worn that is forbidden: nothing to do (no world lookups).
        if self.wardrobe.is_empty() && worn.iter().all(|g| policy.allows(g)) {
            return None;
        }
        if self.rt.outfit_checked.get(&id).is_some_and(|t| now < t + OUTFIT_RECHECK) {
            return None;
        }
        let here = w.colonist_pos(id).map(block_of).unwrap_or(self.center);
        let claimed = self.claimed_garments();
        // One look per garment item, not per piece: the stockpile is only searched for each id.
        let mut found: std::collections::HashMap<String, bool> = std::collections::HashMap::new();
        let mut stock: Vec<Garment> = Vec::new();
        for g in self.wardrobe.iter().filter(|g| !claimed.contains(&g.id)) {
            let item = item_of(g);
            let there = *found.entry(item.clone()).or_insert_with(|| self.source(w, &item, here, &[]).is_some());
            if there {
                stock.push(g.clone());
            }
        }
        let swaps = garments::choose_outfit(&worn, &stock, &policy);
        let mut stages = Vec::new();
        let mut reserved = Vec::new();
        let mut equips = 0;
        for swap in swaps {
            match swap {
                Swap::Strip { item } => stages.push(Stage::new(here, Action::Undress { garment: item })),
                Swap::Equip { item, .. } => {
                    if equips >= MAX_EQUIPS {
                        continue;
                    }
                    let Some(g) = stock.iter().find(|g| g.id == item) else { continue };
                    let name = item_of(g);
                    let Some((src, _)) = self.source(w, &name, here, &[]) else { continue };
                    self.reserve(src, &name, 1);
                    reserved.push((src, name.clone(), 1));
                    stages.push(self.supply_take_stage(w, src, name, 1));
                    stages.push(Stage::new(src, Action::Dress { garment: item }));
                    equips += 1;
                }
            }
        }
        if stages.is_empty() {
            self.rt.outfit_checked.insert(id, now);
            return None;
        }
        super::infest::hive_free(self, i, Task::new(TaskKind::Gear, stages.into_iter().collect(), reserved, now))
    }

    /// The colonist puts on the wardrobe garment `garment`, carried; what it clashes with comes off.
    pub(crate) fn do_dress(&mut self, i: usize, w: &mut dyn World, garment: u32) -> Result<bool, Reason> {
        let id = self.colonists[i].id;
        let Some(at) = self.wardrobe.iter().position(|g| g.id == garment) else { return Ok(true) };
        let item = item_of(&self.wardrobe[at]);
        let clash: Vec<u32> = self.colonists[i].apparel.worn().iter().filter(|x| x.clashes(&self.wardrobe[at])).map(|x| x.id).collect();
        for old in clash {
            self.take_off(i, w, old)?;
        }
        w.consume(id, &item)?;
        let g = self.wardrobe.remove(at);
        self.colonists[i].apparel.dress(g);
        Ok(true)
    }

    /// The colonist takes the worn garment `garment` off into its cargo (the stockpile gets it when it
    /// next has nothing to do).
    pub(crate) fn do_undress(&mut self, i: usize, w: &mut dyn World, garment: u32) -> Result<bool, Reason> {
        self.take_off(i, w, garment)?;
        Ok(true)
    }

    fn take_off(&mut self, i: usize, w: &mut dyn World, garment: u32) -> Result<(), Reason> {
        let id = self.colonists[i].id;
        let Some(g) = self.colonists[i].apparel.worn().iter().find(|g| g.id == garment) else { return Ok(()) };
        let label = g.tainted.then(|| g.name());
        w.give_quality(id, &item_of(g), g.quality, label.as_deref())?;
        let g = self.colonists[i].apparel.undress(garment).expect("garment remained worn");
        self.wardrobe.push(g);
        Ok(())
    }

    /// The Tailor finished crafting `output` at colonist `i`: a garment gets the quality its skill rolls,
    /// and the stack the crafting made in its cargo is swapped for one carrying it (Normal stays the
    /// plain item).
    pub(crate) fn garment_crafted(&mut self, i: usize, w: &mut dyn World, output: &str, now: u64) {
        let Some((kind, material)) = garments::parse_item_id(output) else { return };
        let id = self.new_garment_id();
        // Skill levels run 1-10; the quality scale takes points 0-20.
        let skill = self.colonists[i].skill(Work::Tailor).saturating_sub(1) * 2;
        let roll = (now ^ u64::from(id).wrapping_mul(0x9E37_79B9_7F4A_7C15)).wrapping_mul(0x9E37_79B9_7F4A_7C15) >> 33;
        let mut quality = garments::craft_quality(skill, roll);
        let inspired = quality < Quality::Legendary && self.colonists[i].inspired(Inspired::InspiredCreativity, now);
        if inspired {
            quality = Quality::from_index(i32::from(quality.index()) + CREATIVITY_STEPS as i32);
        }
        let who = self.colonists[i].id;
        if quality_stack::quality_component(quality).is_some() && w.replace_garment_quality(who, output, quality).is_err() {
            quality = Quality::Normal;
        } else if inspired {
            self.spend_inspiration(i);
        }
        self.wardrobe.push(Garment::new(id, kind, material, quality));
        self.masterwork_made(i, quality, now);
    }

    /// A hit of `damage` on `part` of colonist `id`: the outermost garment over it takes its share.
    pub fn garments_hit(&mut self, id: ColonistId, part: Kind, damage: f32) {
        let Some(i) = self.index(id) else { return };
        // FILTH-FL2: what wears through leaves trash.
        let gone = garments::hit(self.colonists[i].apparel.worn_mut(), part, damage);
        self.rt.filth.sources.broken.extend(gone.iter().map(|_| id));
    }

    /// Clothes wear with the time since the last pass, double while their wearer works.
    pub(crate) fn wear_garments(&mut self, now: u64) {
        let last = self.rt.last_wear.replace(now);
        let dt = last.map_or(0, |t| now.saturating_sub(t)).min(2 * super::camp::SOCIAL_EVERY);
        if dt == 0 {
            return;
        }
        for c in &mut self.colonists {
            if c.apparel.worn().is_empty() {
                continue;
            }
            let working = matches!(c.task.as_ref().map(|t| &t.kind), Some(TaskKind::Job(_)));
            let gone = garments::wear_tick(c.apparel.worn_mut(), dt, working);
            self.rt.filth.sources.broken.extend(gone.iter().map(|_| c.id));
        }
    }

    /// Garments off a body: they wait in limbo until their items are back in a stockpile.
    pub(crate) fn keep_in_limbo(&mut self, garments: Vec<Garment>) {
        self.limbo.extend(garments);
        while self.limbo.len() > LIMBO_MAX {
            self.limbo.remove(0);
        }
    }

    /// Sets a colonist's outfit policy by name; whether the name was one. It looks at its clothes again
    /// at once.
    pub fn set_outfit(&mut self, id: ColonistId, name: &str) -> bool {
        let (Some(i), Some(p)) = (self.index(id), policy_named(name)) else { return false };
        self.colonists[i].outfit = p;
        self.rt.outfit_checked.remove(&id);
        true
    }

    /// A shirt, trousers, jacket or cap for each colonist short of one: the Tailor's job, from the
    /// materials in stock (cloth, then wool, then leather; leather first when a soldier is short).
    pub(crate) fn plan_sewing(&self, at: Pos, stock: &Counts, board: &mut Vec<Job>) -> bool {
        let people: Vec<_> = self.colonists.iter().filter(|c| c.prisoner.is_none()).collect();
        for kind in AUTO_KINDS {
            let want = people.iter().filter(|c| c.outfit.allowed.contains(&kind)).count();
            let worn = people.iter().flat_map(|c| c.apparel.worn()).filter(|g| g.kind == kind).count();
            let held = self.wardrobe.iter().filter(|g| g.kind == kind).count();
            if worn + held >= want {
                continue;
            }
            let leather_first = people.iter().any(|c| c.outfit.leather_first && c.outfit.allowed.contains(&kind));
            let mut order = Material::ALL.to_vec();
            if leather_first {
                order.reverse();
            }
            for m in order {
                let item = kind.item_id(m);
                let Some(recipe) = garments::tailor_recipes().iter().find(|r| r.output == item) else { continue };
                if recipe.inputs.iter().all(|(i, n)| stock.get(i).copied().unwrap_or(0) >= *n) {
                    board.push(Job { key: JobKey::Sew { item }, at, urgent: false, detail: Detail::Prepare { recipe: recipe.clone(), times: 1 } });
                    return true;
                }
            }
        }
        false
    }
}
