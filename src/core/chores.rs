//! The colony sim's work types Foundry gained (hunting, cleaning, tailoring, crafting, art):
//! what each finds to do and the stages its jobs run as.

use super::camp::{Camp, block_of};
use super::jobs::{Action, Detail, Job, JobKey, Stage};
use super::camp::ZoneKind;
use super::craft_permission::Station;
use super::recipes::jobs::StepKind;
use super::{BlockView, Counts, Pos, Reason, Recipe, Slot, ToolKind, Work, World, manhattan, nutrition};

/// Animals hunters take (vanilla meat animals).
pub const GAME: [&str; 6] = ["minecraft:cow", "minecraft:pig", "minecraft:sheep", "minecraft:chicken", "minecraft:rabbit", "minecraft:goat"];
/// Hunters go out while the camp holds fewer food items than this.
pub const HUNT_BELOW: u32 = 32;
/// Most fishing spots open at once.
pub const FISH_SPOTS: usize = 3;
/// Ticks a fisher casts before the bite rolls start (at base speed; F57).
pub const FISH_TICKS: u32 = 100;
/// Most hunts at once.
pub const HUNTS: usize = 2;
/// Works of art an artist makes, by the crafting grid (3 wide) of bricks that makes them.
pub const ART: [(&str, [&str; 9]); 2] = [
    ("minecraft:decorated_pot", ["", "B", "", "B", "", "B", "", "B", ""]),
    ("minecraft:flower_pot", ["B", "", "B", "", "B", "", "", "", ""]),
];
/// Leather clothes a tailor sews, by slot: item, grid (3 wide, rows top down).
const CLOTHES: [(Slot, &str, [&str; 9]); 4] = [
    (Slot::Head, "minecraft:leather_helmet", ["L", "L", "L", "L", "", "L", "", "", ""]),
    (Slot::Chest, "minecraft:leather_chestplate", ["L", "", "L", "L", "L", "L", "L", "L", "L"]),
    (Slot::Legs, "minecraft:leather_leggings", ["L", "L", "L", "L", "", "L", "L", "", "L"]),
    (Slot::Feet, "minecraft:leather_boots", ["L", "", "L", "L", "", "L", "", "", ""]),
];

/// Whether what `id` lies on decides if it is litter.
pub fn litters_by_floor(id: &str) -> bool {
    id == "minecraft:snow"
}

/// Whether block `id` (on top of `below`) is litter a cleaner clears: cobwebs, and snow lying on a
/// built floor (snow on grass and dirt is weather, not mess).
pub fn is_litter(id: &str, below: Option<&str>) -> bool {
    match id {
        "minecraft:cobweb" => true,
        // RM3: blood, vomit and dirt decals; breaking one is cleaning it.
        id if super::beauty::is_filth_block(id) => true,
        "minecraft:snow" => below.is_some_and(|b| {
            let b = super::short(b);
            !matches!(b, "grass_block" | "dirt" | "podzol" | "mycelium" | "coarse_dirt" | "rooted_dirt" | "snow_block" | "stone" | "sand" | "gravel" | "moss_block")
        }),
        _ => false,
    }
}

/// Ranks up to this are rooms: their filth is urgent (it goes ahead of the colonist's other work).
const CLEAN_ROOMS: u8 = 4;
/// [`clean_rank`] of the rest of the claim near the camp: only when everywhere else is clean.
const CLEAN_REST: u8 = 6;
/// How far from the camp's centre the rest of the claim is still cleaned.
const REST_RADIUS: i32 = 32;
/// The home area reaches this far around finished buildings.
const HOME_MARGIN: i32 = 2;
/// Cleaning jobs on the board at once.
pub const CLEAN_BOARD: usize = 12;
/// Ticks a cleaner takes for a cobweb or snow on a floor.
pub const CLEAN_TICKS: u32 = 30;

/// How early a cleaner goes to litter (smaller is sooner): hospital, kitchen, dining, sleeping, other rooms, home, rest.
pub fn clean_rank(role: Option<super::rooms::Role>, home: bool) -> u8 {
    use super::rooms::Role;
    match role {
        Some(Role::Hospital) => 0,
        Some(Role::Kitchen) => 1,
        Some(Role::Dining) => 2,
        Some(Role::Bedroom | Role::Barracks | Role::PrisonCell | Role::PrisonBarracks) => 3,
        Some(_) => CLEAN_ROOMS,
        None if home => 5,
        None => CLEAN_REST,
    }
}

/// The place rank of a cleaning job.
pub fn tidy_rank(job: &Job) -> Option<u8> {
    match job.detail {
        Detail::Tidy { rank, .. } => Some(rank),
        _ => None,
    }
}

/// Ticks to clean one level of `kind` off the floor `floor`, at base speed.
pub fn clean_dwell(kind: super::filth::Kind, floor: Option<&str>) -> u32 {
    let factor = match floor.map(super::short) {
        Some("sterile_tile") => 0.5,
        Some(s) if super::beauty::is_metal_floor(s) => 0.75,
        _ => 1.0,
    };
    (kind.def().work as f32 * super::thoughts::RW_TICKS * factor).round() as u32
}

fn dwell_at(w: &dyn World, pos: Pos, kind: super::filth::Kind) -> u32 {
    clean_dwell(kind, w.block([pos[0], pos[1] - 1, pos[2]]).id())
}

/// Fills a grid's letters with items.
fn grid(cells: &[&str], fill: &[(&str, &str)]) -> Vec<String> {
    cells.iter().map(|c| fill.iter().find(|f| f.0 == *c).map_or("", |f| f.1).to_owned()).collect()
}

impl Camp {
    /// Everything in the stockpile, counted.
    fn stock_all(&self, w: &dyn World) -> Counts {
        let mut all = Counts::new();
        for &p in &self.rt.stockpiles {
            for (k, n) in w.container(p).unwrap_or_default() {
                *all.entry(k).or_default() += n;
            }
        }
        self.add_network(&mut all);
        all
    }

    /// The station of the first hut of `work`, else a crafting table, else a stockpile.
    pub(crate) fn bench(&self, work: Work) -> Option<Pos> {
        self.workplaces
            .iter()
            .find(|p| p.work == work)
            .map(|p| p.station)
            .or_else(|| self.rt.tables.first().copied())
            .or_else(|| self.rt.stockpiles.first().copied())
    }

    /// Hunting, cleaning, tailoring, crafting and art jobs (firefighting is `fire_fighting`'s).
    pub(crate) fn plan_chores(&mut self, w: &dyn World, board: &mut Vec<Job>) {
        self.plan_hunting(w, board);
        self.plan_fishing(w, board);
        self.plan_cleaning(w, board);
        if self.rt.stockpiles.is_empty() {
            return;
        }
        let stock = self.stock_all(w);
        self.plan_tailoring(w, &stock, board);
        self.plan_crafting(w, &stock);
        self.plan_art(w, &stock, board);
        self.plan_sculpt(w, board);
        self.plan_fabricate(w, &stock, board);
        self.plan_furnish(w, board);
    }

    /// FILTH-FL4: ranks known filthy cells (and cobwebs/snow) by place, reading blocks only until the board is full.
    fn plan_cleaning(&mut self, w: &dyn World, board: &mut Vec<Job>) {
        let home: Vec<(Pos, Pos)> = self.orders.iter().filter(|o| o.done).map(|o| {
            let (min, max) = o.bounds();
            (min.map(|v| v - HOME_MARGIN), max.map(|v| v + HOME_MARGIN))
        }).collect();
        let place = |p: Pos| {
            if self.restricted(p) || !self.filth_claim(p) {
                return None;
            }
            let role = self.rt.rooms.room_at(p).map(|r| r.role);
            let at_home = home.iter().any(|(min, max)| (0..3).all(|k| (min[k]..=max[k]).contains(&p[k])))
                || self.zones.iter().any(|z| z.kind == ZoneKind::Stockpile && z.contains(p));
            let rank = clean_rank(role, at_home);
            let (dx, dz) = (p[0] - self.center[0], p[2] - self.center[2]);
            (rank < CLEAN_REST || dx * dx + dz * dz <= REST_RADIUS * REST_RADIUS).then_some(rank)
        };
        let seen = self.rt.litter.iter().filter(|(p, _)| !self.filth.contains(*p)).map(|(p, id)| (*p, Some(id.as_str())));
        let mut found: Vec<(u8, u32, Pos, Option<String>)> = self
            .filth
            .cells()
            .map(|p| (p, None))
            .chain(seen)
            .filter_map(|(p, litter)| Some((place(p)?, manhattan(p, self.center), p, litter.filter(|id| !super::beauty::is_filth_block(id)).map(str::to_owned))))
            .collect();
        found.sort_unstable();
        let (mut jobs, mut homely) = (0, false);
        for (rank, _, pos, litter) in found {
            if jobs == CLEAN_BOARD || rank == CLEAN_REST && homely {
                break;
            }
            let filth = litter.is_none();
            let block = match litter {
                Some(id) => id,
                // The block is the truth: an entry whose filth is gone leaves the index.
                None => match (w.filth_at(pos), w.block(pos)) {
                    (Some(_), BlockView::Block { id, .. }) => id,
                    (_, BlockView::Unloaded) => continue,
                    _ => {
                        self.filth.remove(pos);
                        continue;
                    }
                },
            };
            jobs += 1;
            homely |= rank < CLEAN_REST;
            board.push(Job { key: JobKey::Tidy { pos }, at: pos, urgent: filth && rank <= CLEAN_ROOMS, detail: Detail::Tidy { block, rank } });
        }
    }

    /// FILTH-FL4: one level off the filth at `pos`; the cleaner stays until the cell is clean.
    pub(crate) fn scrub(&mut self, i: usize, w: &mut dyn World, pos: Pos, now: u64) -> Result<bool, Reason> {
        let Some((kind, level)) = w.filth_at(pos) else { return Ok(true) };
        if level <= 1 {
            // The last level's xp comes with the finished job.
            return if self.clear_filth(w, pos) { Ok(true) } else { Err(Reason::Refused("could not clean".into())) };
        }
        w.set_filth(pos, Some((kind, level - 1)))?;
        self.gain(i, Work::Clean, 1, now);
        let dwell = dwell_at(w, pos, kind);
        if let Some(stage) = self.colonists[i].task.as_mut().and_then(|t| t.stages.front_mut()) {
            stage.dwell = dwell;
        }
        Ok(false)
    }

    fn plan_hunting(&self, w: &dyn World, board: &mut Vec<Job>) {
        let food: u32 = self.food_supply_containers(w).into_iter().flat_map(|p| self.contents(w, p).unwrap_or_default()).filter(|(k, _)| nutrition(k).is_some()).map(|(_, n)| n).sum();
        let hungry = food < HUNT_BELOW;
        let marks_on = self.rt.animal_rules.animals;
        let marked = |a: &crate::core::Creature| marks_on && self.herd.iter().any(|h| h.data.owner.is_none() && h.marks.slaughter && super::animals::handle_of(h.uuid) == a.handle);
        let mut wild: Vec<_> = self
            .rt
            .wild
            .iter()
            .filter(|a| {
                !a.tamed
                    && (hungry || marked(a))
                    && !self.restricted(block_of(a.pos))
                    && !self.herd.iter().any(|h| {
                        super::animals::handle_of(h.uuid) == a.handle && (h.data.owner.is_some() || h.pen.is_some() || self.animal_on_caravan(h.uuid))
                    })
            })
            .collect();
        wild.sort_by_key(|a| (!marked(a), manhattan(block_of(a.pos), self.center)));
        for a in wild.into_iter().take(HUNTS) {
            board.push(Job { key: JobKey::Hunt { target: a.handle }, at: block_of(a.pos), urgent: false, detail: Detail::Hunt { kind: a.kind.clone() } });
        }
    }

    /// Ponds to fish (F57): the known ponds nearest the fisherman's hut (or the camp's centre), a few at a
    /// time, each with a standing spot within three blocks of the water. A fisher fishes whatever the larder
    /// holds: he stops at ten items and walks them home.
    fn plan_fishing(&mut self, w: &dyn World, board: &mut Vec<Job>) {
        let hut = self.workplaces.iter().find(|p| p.work == Work::Fish).map(|p| p.origin);
        // Nothing to fish for without a fisher on the roster or a hut.
        if hut.is_none() && !self.colonists.iter().any(|c| c.hired == Some(Work::Fish) || c.priorities.get(Work::Fish).is_some_and(|p| p <= 2)) {
            self.rt.pond_dist = None;
            return;
        }
        let home = hut.unwrap_or(self.center);
        self.refresh_ponds(w, home);
        let mut ponds: Vec<Pos> = self.rt.ponds.iter().copied().filter(|p| !self.restricted(*p)).collect();
        ponds.sort_by_key(|p| manhattan(*p, home));
        self.rt.pond_dist = ponds.first().map(|p| manhattan(*p, home) as i32);
        self.rt.fish_water = ponds.first().map_or_else(Default::default, |p| w.water_life_near(*p));
        let fishers: Vec<usize> = (0..self.colonists.len()).filter(|i| self.colonists[*i].hired == Some(Work::Fish)).collect();
        self.rt.fish_rod = fishers.iter().any(|i| self.has_rod(w, *i));
        self.rt.fish_carry = fishers.iter().map(|i| super::fishing::carried(&w.cargo(self.colonists[*i].id))).max().unwrap_or(0);
        for water in ponds.into_iter().take(FISH_SPOTS) {
            let Some(stand) = super::fishing::stand_near(w, water, home) else { continue };
            board.push(Job { key: JobKey::Fish { pos: water }, at: water, urgent: false, detail: Detail::Fish { stand } });
        }
    }

    /// Leather clothes for colonists bare in a slot (none of that slot in stock), and wool from string.
    fn plan_tailoring(&self, w: &dyn World, stock: &Counts, board: &mut Vec<Job>) {
        let Some(first) = self.bench(Work::Tailor) else { return };
        // A walled-in station gives way to another; all walled in: the job says why it waits.
        let others = self.workplaces.iter().filter(|p| p.work == Work::Tailor).map(|p| p.station).chain(self.rt.tables.iter().copied());
        let at = std::iter::once(first).chain(others).find(|p| !self.bench_walled(w, *p)).unwrap_or(first);
        // The player's orders go on the board first (a tailor takes the first of equal jobs), and
        // their materials are not for the unasked work.
        let stock = &self.plan_sew_orders(at, stock, board);
        let leather = stock.get("minecraft:leather").copied().unwrap_or(0);
        for (slot, item, cells) in CLOTHES {
            let bare = self.colonists.iter().filter(|c| !w.equipment(c.id).contains_key(&slot)).count() as u32;
            let spare: u32 = stock.iter().filter(|(k, _)| Slot::of_armour(k) == Some(slot)).map(|(_, n)| n).sum();
            if bare <= spare {
                continue;
            }
            let need = cells.iter().filter(|c| **c == "L").count() as u32;
            if leather < need {
                continue;
            }
            let g = grid(&cells, &[("L", "minecraft:leather")]);
            let g: Vec<&str> = g.iter().map(String::as_str).collect();
            if let Some(recipe) = w.recipe("crafting", &g, 3).filter(|r| r.output == item) {
                board.push(Job { key: JobKey::Sew { item: item.to_owned() }, at, urgent: false, detail: Detail::Prepare { recipe, times: 1 } });
                return; // one garment at a time: the leather is shared
            }
        }
        // Armour first; then shirts, trousers, jackets and caps for those short of them.
        if self.plan_sewing(at, stock, board) {
            return;
        }
        let string = stock.get("minecraft:string").copied().unwrap_or(0);
        if string >= 4 && stock.get("minecraft:white_wool").copied().unwrap_or(0) < 16 {
            let s = "minecraft:string";
            if let Some(recipe) = w.recipe("crafting", &[s, s, s, s], 2).filter(|r| r.output == "minecraft:white_wool") {
                let times = (string / 4).min(4);
                board.push(Job { key: JobKey::Sew { item: recipe.output.clone() }, at, urgent: false, detail: Detail::Prepare { recipe, times } });
            }
        }
    }

    /// Planks from logs, sticks from planks, torches from coal and sticks: only what build orders, the
    /// camp's stock targets and wanted tools are short of (a crafter never turns stock nobody asked
    /// for into something else). Torches short ask for sticks, sticks short ask for planks.
    fn plan_crafting(&mut self, w: &dyn World, stock: &Counts) {
        let Some(at) = self.bench(Work::Craft) else { return };
        let mut demand = self.rt.build_need.clone();
        for (item, n) in &self.rt.needs {
            *demand.entry(item.clone()).or_default() += n;
        }
        let tools = self.rt.tool_demand.values().filter(|n| **n > 0).count() as u32;
        *demand.entry("minecraft:stick".into()).or_default() += 2 * tools;
        let have = |item: &str| stock.get(item).copied().unwrap_or(0);
        let short = |demand: &Counts, item: &str| demand.get(item).copied().unwrap_or(0).saturating_sub(have(item));
        let spare = |demand: &Counts, item: &str| have(item).saturating_sub(demand.get(item).copied().unwrap_or(0));
        // Torches: coal or charcoal over a stick.
        let torches = short(&demand, "minecraft:torch");
        if torches > 0 {
            let times = torches.div_ceil(4).min(4);
            let coal = ["minecraft:coal", "minecraft:charcoal"].into_iter().find(|c| spare(&demand, c) > 0);
            let can = coal.map_or(0, |c| spare(&demand, c)).min(spare(&demand, "minecraft:stick")).min(times);
            // Sticks it lacks are asked for.
            *demand.entry("minecraft:stick".into()).or_default() += times;
            if let (Some(coal), true) = (coal, can > 0) {
                if let Some(recipe) = w.recipe("crafting", &[coal, "minecraft:stick"], 1).filter(|r| r.count > 0) {
                    self.start_bench_craft(w, at, recipe, can);
                }
            }
        }
        // Sticks: two planks of one wood, stacked.
        let sticks = short(&demand, "minecraft:stick");
        if sticks > 0 {
            let times = sticks.div_ceil(4).min(4);
            let wood = stock.keys().filter(|k| k.ends_with("_planks")).max_by_key(|k| spare(&demand, k)).cloned();
            let wood = wood.unwrap_or_else(|| "minecraft:oak_planks".into());
            let can = (spare(&demand, &wood) / 2).min(times);
            // Planks it lacks are asked for.
            *demand.entry(wood.clone()).or_default() += 2 * times;
            if can > 0 {
                if let Some(recipe) = w.recipe("crafting", &[wood.as_str(), wood.as_str()], 1).filter(|r| r.count > 0) {
                    self.start_bench_craft(w, at, recipe, can);
                }
            }
        }
        // Planks: one log of the same wood.
        let planks: Vec<(String, u32)> = demand.keys().filter(|k| k.ends_with("_planks")).map(|k| (k.clone(), short(&demand, k))).filter(|(_, n)| *n > 0).collect();
        for (wood, n) in planks {
            let log = format!("{}_log", wood.trim_end_matches("_planks"));
            let times = n.div_ceil(4).min(4).min(spare(&demand, &log));
            if let Some(recipe) = w.recipe("crafting", &[log.as_str()], 1).filter(|r| r.output == wood && times > 0) {
                self.start_bench_craft(w, at, recipe, times);
            }
        }
    }

    /// A crafter's own job at the bench, unless one already makes this.
    fn start_bench_craft(&mut self, w: &dyn World, bench: Pos, recipe: Recipe, times: u32) {
        if self.craft_jobs.iter().any(|j| j.item == recipe.output) {
            return;
        }
        let key = JobKey::Make { item: recipe.output.clone() };
        self.start_direct_craft(w, vec![StepKind::Direct { key, station: Station::Table, spot: Some(bench), recipe, times, tool: false }]);
    }

    /// One work of art at a time, on open ground around the camp's centre, up to a few per colonist.
    fn plan_art(&self, w: &dyn World, stock: &Counts, board: &mut Vec<Job>) {
        if self.rt.art.len() >= (self.colonists.len() / 2 + 2).min(8) {
            return;
        }
        let bricks = stock.get("minecraft:brick").copied().unwrap_or(0);
        let Some(recipe) = ART.iter().find_map(|(item, cells)| {
            let need = cells.iter().filter(|c| **c == "B").count() as u32;
            let g = grid(cells, &[("B", "minecraft:brick")]);
            let g: Vec<&str> = g.iter().map(String::as_str).collect();
            (bricks >= need).then(|| w.recipe("crafting", &g, 3)).flatten().filter(|r| r.output == *item)
        }) else {
            return;
        };
        let Some(pos) = self.art_spot(w) else { return };
        board.push(Job { key: JobKey::Decorate { pos }, at: pos, urgent: false, detail: Detail::Decorate { recipe } });
    }

    /// Open ground for a work of art: air with a solid block under it and air on all four sides, in a
    /// ring 3 to 7 blocks out from the centre, outside every zone, apart from other art.
    pub(crate) fn art_spot(&self, w: &dyn World) -> Option<Pos> {
        let c = self.center;
        let solid = |p: Pos| matches!(w.block(p), BlockView::Block { .. }) && !super::hazard(w.block(p).id().unwrap_or(""));
        for d in [3, 5, 7] {
            for (dx, dz) in [(1, 0), (0, 1), (-1, 0), (0, -1), (1, 1), (-1, 1), (-1, -1), (1, -1)] {
                for dy in [0, 1, -1, 2, -2] {
                    let p = [c[0] + dx * d, c[1] + dy, c[2] + dz * d];
                    if w.block(p) != BlockView::Air || !solid([p[0], p[1] - 1, p[2]]) {
                        continue;
                    }
                    let open = [(1, 0), (-1, 0), (0, 1), (0, -1)].iter().all(|(x, z)| w.block([p[0] + x, p[1], p[2] + z]) == BlockView::Air);
                    let free = !self.zones.iter().any(|z| z.contains(p)) && !self.rt.art.iter().any(|a| manhattan(*a, p) < 3);
                    if open && free {
                        return Some(p);
                    }
                    break;
                }
            }
        }
        None
    }

    /// Stages for the jobs planned here; `Ok(false)` when `job` isn't one of them.
    pub(crate) fn stage_chore(
        &mut self,
        i: usize,
        job: &Job,
        w: &dyn World,
        cargo: &Counts,
        stages: &mut Vec<Stage>,
        reserved: &mut Vec<(Pos, String, u32)>,
    ) -> Result<bool, Reason> {
        let at = job.at;
        match (&job.key, &job.detail) {
            (JobKey::Tidy { pos }, Detail::Tidy { .. }) => {
                let stand = self.stand_spot(w, *pos, [pos[0] + 1, pos[1], pos[2]], i);
                stages.push(match w.filth_at(*pos) {
                    Some((kind, _)) => Stage::timed(stand, Action::Clean { pos: *pos }, dwell_at(w, *pos, kind)),
                    None => Stage::timed(stand, Action::Break { pos: *pos, tool: None }, CLEAN_TICKS),
                });
            }
            (JobKey::Hunt { target }, Detail::Hunt { .. }) => {
                // A sword if the stock has one; bare hands otherwise.
                let armed = cargo.keys().any(|k| ToolKind::Sword.matches(k)) || w.equipment(self.colonists[i].id).get(&Slot::MainHand).is_some_and(|k| ToolKind::Sword.matches(k));
                if !armed && self.stock_all(w).keys().any(|k| ToolKind::Sword.matches(k)) {
                    self.fetch_tool(i, w, ToolKind::Sword, cargo, stages, reserved)?;
                }
                let p = self.rt.wild.iter().find(|a| a.handle == *target).map_or(at, |a| block_of(a.pos));
                stages.push(Stage::new(p, Action::Attack { target: *target }));
            }
            (JobKey::Fish { pos }, Detail::Fish { stand }) => {
                // A rod from stock if he has none; the cast then rolls for a bite every 5 ticks (F57).
                self.fetch_tool(i, w, ToolKind::Rod, cargo, stages, reserved)?;
                let c = &self.colonists[i];
                let seed = w.time() ^ (u64::from(c.id.0) << 24) ^ ((pos[0] as u64) << 40) ^ (pos[2] as u64);
                let counts = w.water_life_near(*pos);
                let ticks = super::fishing::cast_ticks_with(FISH_TICKS, c.level(), counts, self.rt.rules.fisher_water_life, seed);
                stages.push(Stage::timed(*stand, Action::Fish { water: *pos }, ticks));
            }
            (JobKey::Decorate { pos }, Detail::Decorate { recipe }) => {
                let bench = self.bench(Work::Art).unwrap_or(*pos);
                for (item, n) in &recipe.inputs {
                    self.fetch(w, item, *n, bench, cargo, stages, reserved)?;
                }
                stages.push(Stage::timed(bench, Action::Craft { recipe: recipe.clone() }, 60));
                stages.push(Stage::timed(*pos, Action::Place { pos: *pos, item: recipe.output.clone(), block: String::new(), yaw: None, props: Vec::new() }, 10));
            }
            (JobKey::Fabricate { bench }, Detail::Fabricate { bill, .. }) => {
                self.stage_fabricate(i, *bill, *bench, w, cargo, stages, reserved)?;
            }
            (JobKey::Bill { bill, .. }, Detail::Bill { work }) => {
                self.stage_bill(i, *bill, at, work, w, cargo, stages, reserved)?;
            }
            (JobKey::Sculpt { order }, Detail::Sculpt { table, .. }) => {
                self.stage_sculpt(i, *order, *table, w, cargo, stages, reserved)?;
            }
            (JobKey::Furnish { order }, Detail::Furnish { item, .. }) => {
                self.stage_furnish(i, *order, item, w, cargo, stages, reserved)?;
            }
            (JobKey::Refuel { pos }, Detail::Refuel { fuel }) => {
                self.stage_refuel(*pos, fuel, w, cargo, stages, reserved)?;
            }
            (JobKey::Supply { station, .. }, Detail::Supply { item, count }) => {
                self.stage_supply(*station, item, *count, w, cargo, stages, reserved)?;
            }
            (JobKey::Chill { from, to, .. }, Detail::Chill { item, count }) => {
                self.stage_chill(*from, *to, item, *count, w, reserved, stages)?;
            }
            (JobKey::ChillPart { from, to }, Detail::ChillPart { .. }) => {
                self.stage_chill_part(*from, *to, w, stages)?;
            }
            _ => return Ok(false),
        }
        Ok(true)
    }
}

/// Whether `recipe` makes art.
pub fn is_art(recipe: &Recipe) -> bool {
    ART.iter().any(|a| a.0 == recipe.output)
}
