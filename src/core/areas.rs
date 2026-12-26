//! #854: named allowed areas for colonists and animals, the panic switch and the home area.

use std::sync::Arc;

use serde::{Deserialize, Deserializer, Serialize, Serializer};

use super::camp::{Camp, Colonist, DirectOrder, STARVING, Task, TaskKind, ZoneKind, block_of, standable};
use super::jobs::{Action, JobKey, Stage};
use super::screens::Screen;
use super::{ColonistId, Line, Pos, Reason, Vec3, Work, World, claims, manhattan, zone_tool};
use crate::line;

pub const MAX_AREAS: usize = 8;
/// The most boxes one named area is stored as.
pub const AREA_BOXES: usize = 64;
/// The most boxes the hand-painted and the erased part of the home area are each stored as.
pub const HOME_BOXES: usize = 256;
/// How far the automatic home area reaches past what it surrounds.
pub const HOME_MARGIN: i32 = 4;
const HEART_MARGIN: i32 = 8;
pub const LOWEST: i32 = -2032;
pub const HIGHEST: i32 = 2031;
/// How long a colonist waits between two walks back to its area.
pub const BACK_EVERY: u64 = 200;
/// The end of the walk back is held this long, so it steps in and not just near.
const SETTLE_TICKS: u32 = 40;
const STAND_REACH: i32 = 3;
const STAND_BOXES: usize = 8;

/// An inclusive box: low corner, high corner.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Cuboid(pub i32, pub i32, pub i32, pub i32, pub i32, pub i32);

impl Cuboid {
    pub fn new(a: Pos, b: Pos) -> Cuboid {
        let (min, max) = zone_tool::normalize_box(a, b);
        Cuboid(min[0], min[1], min[2], max[0], max[1], max[2])
    }

    pub fn grown(min: Pos, max: Pos, by: i32) -> Cuboid {
        Cuboid(min[0] - by, min[1] - by, min[2] - by, max[0] + by, max[1] + by, max[2] + by)
    }

    pub fn min(self) -> Pos {
        [self.0, self.1, self.2]
    }

    pub fn max(self) -> Pos {
        [self.3, self.4, self.5]
    }

    pub fn contains(self, p: Pos) -> bool {
        (0..3).all(|k| (self.min()[k]..=self.max()[k]).contains(&p[k]))
    }

    pub fn volume(self) -> i64 {
        zone_tool::box_volume(self.min(), self.max())
    }

    pub fn clamp(self, p: Pos) -> Pos {
        std::array::from_fn(|k| p[k].clamp(self.min()[k], self.max()[k]))
    }

    /// What is left of the box without `cut`: at most six boxes.
    fn less(self, cut: Cuboid, out: &mut Vec<Cuboid>) {
        let (mut min, mut max) = (self.min(), self.max());
        let (low, high) = (cut.min(), cut.max());
        if (0..3).any(|k| high[k] < min[k] || low[k] > max[k]) {
            out.push(self);
            return;
        }
        for k in [1, 0, 2] {
            if min[k] < low[k] {
                let mut top = max;
                top[k] = low[k] - 1;
                out.push(Cuboid::new(min, top));
                min[k] = low[k];
            }
            if max[k] > high[k] {
                let mut bottom = min;
                bottom[k] = high[k] + 1;
                out.push(Cuboid::new(bottom, max));
                max[k] = high[k];
            }
        }
    }

    /// The two boxes as one when they share a whole side.
    fn joined(self, other: Cuboid) -> Option<Cuboid> {
        let (a, b, c, d) = (self.min(), self.max(), other.min(), other.max());
        (0..3)
            .any(|k| (0..3).all(|o| o == k || (a[o] == c[o] && b[o] == d[o])) && (b[k] + 1 == c[k] || d[k] + 1 == a[k]))
            .then(|| Cuboid::new(std::array::from_fn(|k| a[k].min(c[k])), std::array::from_fn(|k| b[k].max(d[k]))))
    }
}

/// A painted set of cells, kept as boxes that never overlap.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Cells(Vec<Cuboid>);

impl Cells {
    pub fn boxes(&self) -> &[Cuboid] {
        &self.0
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn contains(&self, p: Pos) -> bool {
        self.0.iter().any(|b| b.contains(p))
    }

    pub fn volume(&self) -> i64 {
        self.0.iter().map(|b| b.volume()).sum()
    }

    #[must_use]
    pub fn without(&self, cut: Cuboid) -> Cells {
        let mut out = Vec::with_capacity(self.0.len());
        for b in &self.0 {
            b.less(cut, &mut out);
        }
        Cells(out).merged()
    }

    #[must_use]
    pub fn with(&self, add: Cuboid) -> Cells {
        let Cells(mut boxes) = self.without(add);
        boxes.push(add);
        Cells(boxes).merged()
    }

    /// Everything in `whole` that is not in the set.
    #[must_use]
    pub fn inverted(&self, whole: Cuboid) -> Cells {
        self.0.iter().fold(Cells(vec![whole]), |left, b| left.without(*b))
    }

    fn merged(mut self) -> Cells {
        let mut again = true;
        while again {
            again = false;
            let mut i = 0;
            while i < self.0.len() {
                if let Some((k, one)) = (i + 1..self.0.len()).find_map(|k| Some((k, self.0[i].joined(self.0[k])?))) {
                    self.0[i] = one;
                    self.0.swap_remove(k);
                    again = true;
                } else {
                    i += 1;
                }
            }
        }
        self
    }
}

/// Shared with the walkers: an edit makes a new one, which is how they notice.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SharedCells(pub Arc<Cells>);

impl Serialize for SharedCells {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        self.0.serialize(s)
    }
}

impl<'de> Deserialize<'de> for SharedCells {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        Cells::deserialize(d).map(|c| SharedCells(Arc::new(c)))
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AllowedArea {
    pub id: u32,
    pub name: String,
    #[serde(default)]
    pub cells: SharedCells,
}

impl AllowedArea {
    pub fn contains(&self, p: Pos) -> bool {
        self.cells.0.contains(p)
    }
}

/// Where cleaning, repairs and firefighting happen: what the colony built, plus painted, less erased cells.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Home {
    pub auto: bool,
    pub added: Cells,
    pub erased: Cells,
}

impl Default for Home {
    fn default() -> Self {
        Home { auto: true, added: Cells::default(), erased: Cells::default() }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Areas {
    pub list: Vec<AllowedArea>,
    pub home: Home,
    /// Where everyone but the guards goes while `panic` is on.
    pub safe: Option<u32>,
    pub panic: bool,
}

impl Areas {
    pub fn is_default(&self) -> bool {
        *self == Areas::default()
    }

    pub fn get(&self, id: u32) -> Option<&AllowedArea> {
        self.list.iter().find(|a| a.id == id)
    }

    pub fn by_name(&self, name: &str) -> Option<&AllowedArea> {
        self.list.iter().find(|a| a.name.eq_ignore_ascii_case(name))
    }

    fn get_mut(&mut self, id: u32) -> Result<&mut AllowedArea, Line> {
        self.list.iter_mut().find(|a| a.id == id).ok_or_else(gone)
    }
}

/// The home area as it is now, for one pass over many cells.
pub struct HomeArea<'a> {
    auto: Vec<Cuboid>,
    home: &'a Home,
}

impl HomeArea<'_> {
    pub fn contains(&self, p: Pos) -> bool {
        !self.home.erased.contains(p) && (self.home.added.contains(p) || self.auto.iter().any(|b| b.contains(p)))
    }
}

/// The box the paint tool makes of two clicked blocks: from just under the ground to over a head.
pub fn tool_box(a: Pos, b: Pos) -> Cuboid {
    let mut cut = Cuboid::new(a, b);
    cut.1 -= 1;
    cut.4 += 4;
    cut
}

/// What the paint tool and the commands draw on.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Target {
    Home,
    Area(u32),
}

fn gone() -> Line {
    line!("error.foundry_settlements.area_gone", "That area no longer exists.")
}

fn too_many_boxes() -> Line {
    line!("error.foundry_settlements.area_too_complex", "That shape is too complex; paint fewer, larger boxes.")
}

fn empty(name: &str) -> Line {
    line!("error.foundry_settlements.area_empty", "%s has no blocks yet; paint it first.", name)
}

fn capped(cells: Cells, most: usize) -> Result<Cells, Line> {
    if cells.boxes().len() > most { Err(too_many_boxes()) } else { Ok(cells) }
}

/// The settlement's whole claim, top to bottom.
fn whole_claim(camp: &Camp) -> Cuboid {
    let claim = claims::Claim::of(camp);
    let [cx, cz] = claims::chunk(claim.heart());
    let r = claim.radius;
    Cuboid((cx - r) * 16, LOWEST, (cz - r) * 16, (cx + r) * 16 + 15, HIGHEST, (cz + r) * 16 + 15)
}

impl Camp {
    pub fn home_area(&self) -> HomeArea<'_> {
        HomeArea { auto: if self.areas.home.auto { self.built_boxes() } else { Vec::new() }, home: &self.areas.home }
    }

    /// Boxes round everything the colony stands on: its heart, buildings, rooms, storage, crops and stations.
    fn built_boxes(&self) -> Vec<Cuboid> {
        let heart = self.hall.unwrap_or(self.center);
        let around = |p: Pos| Cuboid::grown(p, p, HOME_MARGIN);
        let mut out = vec![Cuboid::grown(heart, heart, HEART_MARGIN)];
        out.extend(self.orders.iter().filter(|o| !o.ghosts).map(|o| {
            let (min, max) = o.bounds();
            Cuboid::grown(min, max, HOME_MARGIN)
        }));
        out.extend(self.zones.iter().filter(|z| matches!(z.kind, ZoneKind::Stockpile | ZoneKind::Farm)).map(|z| Cuboid::grown(z.min, z.max, HOME_MARGIN)));
        out.extend(self.rt.stockpiles.iter().copied().chain(self.workplaces.iter().map(|p| p.station)).map(around));
        out.extend(self.rt.rooms.rooms.iter().map(|r| Cuboid::grown(r.min, r.max, HOME_MARGIN)));
        out
    }

    fn fresh_area_name(&self, name: Option<&str>) -> Result<String, Line> {
        let Some(name) = name else {
            return Ok((1..).map(|n| format!("Area {n}")).find(|n| self.areas.by_name(n).is_none()).unwrap_or_default());
        };
        let name = zone_tool::clean_zone_name(name).ok_or_else(|| line!("error.foundry_settlements.area_name_bad", "A name is 1 to 48 characters long."))?;
        if self.areas.by_name(&name).is_some() || name.eq_ignore_ascii_case("home") || name.eq_ignore_ascii_case("unrestricted") {
            return Err(line!("error.foundry_settlements.area_name_taken", "The name %s is already used.", name));
        }
        Ok(name)
    }

    pub fn area_add(&mut self, name: Option<&str>) -> Result<u32, Line> {
        if self.areas.list.len() >= MAX_AREAS {
            return Err(line!("error.foundry_settlements.area_limit", "A settlement has at most %s areas.", MAX_AREAS));
        }
        let name = self.fresh_area_name(name)?;
        let id = self.next();
        self.areas.list.push(AllowedArea { id, name, cells: SharedCells::default() });
        Ok(id)
    }

    pub fn area_rename(&mut self, id: u32, name: &str) -> Result<(), Line> {
        let same = self.areas.get(id).ok_or_else(gone)?.name.eq_ignore_ascii_case(name.trim());
        let name = if same { zone_tool::clean_zone_name(name).unwrap_or_default() } else { self.fresh_area_name(Some(name))? };
        self.areas.get_mut(id)?.name = name;
        Ok(())
    }

    /// Deletes the area; whoever was kept in it is unrestricted again.
    pub fn area_delete(&mut self, id: u32) -> Result<(), Line> {
        self.areas.get(id).ok_or_else(gone)?;
        self.areas.list.retain(|a| a.id != id);
        if self.areas.safe == Some(id) {
            self.areas.safe = None;
            self.areas.panic = false;
        }
        for c in self.colonists.iter_mut().filter(|c| c.area == Some(id)) {
            c.area = None;
        }
        for row in self.herd.iter_mut().filter(|r| r.area == Some(id)) {
            row.area = None;
        }
        Ok(())
    }

    pub fn area_copy(&mut self, id: u32) -> Result<u32, Line> {
        let cells = self.areas.get(id).ok_or_else(gone)?.cells.0.as_ref().clone();
        let copy = self.area_add(None)?;
        self.areas.get_mut(copy)?.cells = SharedCells(Arc::new(cells));
        Ok(copy)
    }

    pub fn area_invert(&mut self, id: u32) -> Result<(), Line> {
        let whole = whole_claim(self);
        let area = self.areas.get_mut(id)?;
        let cells = capped(area.cells.0.inverted(whole), AREA_BOXES)?;
        area.cells = SharedCells(Arc::new(cells));
        Ok(())
    }

    /// Paints the box between `a` and `b` onto `target`, or erases it.
    pub fn area_paint(&mut self, target: Target, a: Pos, b: Pos, erase: bool) -> Result<(), Line> {
        let mut cut = Cuboid::new(a, b);
        (cut.1, cut.4) = (cut.1.clamp(LOWEST, HIGHEST), cut.4.clamp(LOWEST, HIGHEST));
        let claim = claims::Claim::of(self);
        if !zone_tool::claim_holds_box(claim.heart(), claim.radius, cut.min(), cut.max()) {
            return Err(line!("error.foundry_settlements.area_outside_claim", "Areas stay inside the settlement's land."));
        }
        match target {
            Target::Home => {
                let home = &mut self.areas.home;
                let (added, erased) = if erase { (home.added.without(cut), home.erased.with(cut)) } else { (home.added.with(cut), home.erased.without(cut)) };
                let (added, erased) = (capped(added, HOME_BOXES)?, capped(erased, HOME_BOXES)?);
                (home.added, home.erased) = (added, erased);
            }
            Target::Area(id) => {
                let area = self.areas.get_mut(id)?;
                let cells = capped(if erase { area.cells.0.without(cut) } else { area.cells.0.with(cut) }, AREA_BOXES)?;
                area.cells = SharedCells(Arc::new(cells));
            }
        }
        self.rt.last_plan = None;
        Ok(())
    }

    fn usable_area(&self, id: u32) -> Result<(), Line> {
        let area = self.areas.get(id).ok_or_else(gone)?;
        if area.cells.0.is_empty() { Err(empty(&area.name)) } else { Ok(()) }
    }

    pub fn area_assign(&mut self, who: ColonistId, area: Option<u32>) -> Result<(), Line> {
        if let Some(id) = area {
            self.usable_area(id)?;
        }
        let i = self.index(who).filter(|&i| self.colonists[i].prisoner.is_none()).ok_or_else(|| line!("error.foundry_settlements.area_no_colonist", "That colonist can't be given an area."))?;
        self.colonists[i].area = area;
        self.rt.area_back.remove(&who);
        Ok(())
    }

    pub fn area_assign_animal(&mut self, uuid: u128, area: Option<u32>) -> Result<(), Line> {
        if let Some(id) = area {
            self.usable_area(id)?;
        }
        let row = self.herd.iter_mut().find(|r| r.uuid == uuid && matches!(r.data.owner, Some(super::animals::Owner::Colony(_))));
        row.ok_or_else(|| line!("error.foundry_settlements.area_no_animal", "Only a tamed animal of this settlement can be given an area."))?.area = area;
        Ok(())
    }

    pub fn area_safe(&mut self, id: Option<u32>) -> Result<(), Line> {
        if let Some(id) = id {
            self.areas.get(id).ok_or_else(gone)?;
        }
        self.areas.safe = id;
        self.areas.panic &= id.is_some();
        Ok(())
    }

    /// The panic switch: everyone but the guards keeps to the safe area until it is turned off.
    pub fn area_panic(&mut self, on: bool) -> Result<(), Line> {
        if on {
            let safe = self.areas.safe.ok_or_else(|| line!("error.foundry_settlements.area_no_safe", "Choose a safe area first."))?;
            self.usable_area(safe)?;
        }
        self.areas.panic = on;
        self.rt.area_back.clear();
        Ok(())
    }

    /// Turning the automatic part off keeps what it covers now as painted cells.
    pub fn home_auto(&mut self, on: bool) -> Result<(), Line> {
        if !on && self.areas.home.auto {
            let added = self.built_boxes().into_iter().fold(self.areas.home.added.clone(), |cells, b| cells.with(b));
            self.areas.home.added = capped(added, HOME_BOXES)?;
        }
        self.areas.home.auto = on;
        self.rt.last_plan = None;
        Ok(())
    }
}

/// The area `c` must keep to now, if any.
pub(crate) fn of<'a>(camp: &'a Camp, c: &Colonist) -> Option<&'a AllowedArea> {
    if camp.areas.list.is_empty() || c.drafted || c.on_caravan.is_some() || c.prisoner.is_some() || c.leaving.is_some() || camp.on_pvp_party(c.id) || camp.rt.downed.contains(&c.id) {
        return None;
    }
    let id = if camp.areas.panic && c.hired != Some(Work::Guard) { camp.areas.safe } else { c.area };
    id.and_then(|id| camp.areas.get(id)).filter(|a| !a.cells.0.is_empty())
}

pub(crate) fn outside(camp: &Camp, c: &Colonist, at: Pos) -> bool {
    of(camp, c).is_some_and(|a| !a.contains(at))
}

/// Why `c` may not go somewhere: its area where it has one, else a hive.
pub(crate) fn reason(camp: &Camp, c: &Colonist) -> Reason {
    if of(camp, c).is_some() { Reason::OutsideArea } else { Reason::HiveNearby }
}

/// Work done wherever it is: a fight, and outside a panic a rescue.
pub(crate) fn anywhere(camp: &Camp, key: &JobKey) -> bool {
    match key {
        JobKey::Defend { .. } => true,
        JobKey::Rescue { .. } => !camp.areas.panic,
        _ => false,
    }
}

/// Whether what `c` does now may take it out of its area.
pub(crate) fn lifted(camp: &Camp, c: &Colonist) -> bool {
    match c.task.as_ref().map(|t| &t.kind) {
        Some(TaskKind::Flee | TaskKind::Order | TaskKind::Draft | TaskKind::Post) => true,
        Some(TaskKind::Eat) => c.hunger < STARVING,
        Some(TaskKind::Job(key)) => anywhere(camp, key),
        _ => false,
    }
}

/// The nearest cell of `cells` to stand on, looked for near the closest point of its nearest boxes.
pub(crate) fn nearest_stand(cells: &Cells, w: &dyn World, from: Pos, open: impl Fn(Pos) -> bool) -> Option<Pos> {
    let mut near: Vec<(u32, Cuboid)> = cells.boxes().iter().map(|b| (manhattan(b.clamp(from), from), *b)).collect();
    near.sort_by_key(|(d, _)| *d);
    near.truncate(STAND_BOXES);
    near.into_iter().find_map(|(_, b)| {
        let edge = b.clamp(from);
        let mut best: Option<(u32, Pos)> = None;
        for dx in -STAND_REACH..=STAND_REACH {
            for dz in -STAND_REACH..=STAND_REACH {
                for dy in -2 * STAND_REACH..=2 * STAND_REACH {
                    let p = [edge[0] + dx, edge[1] + dy, edge[2] + dz];
                    let d = manhattan(p, from);
                    if b.contains(p) && best.is_none_or(|(old, _)| d < old) && standable(w, p) && open(p) {
                        best = Some((d, p));
                    }
                }
            }
        }
        best.map(|(_, p)| p)
    })
}

/// Sends an idle colonist outside its area back in; `false` leaves it to its needs and to work inside.
pub(crate) fn come_back(camp: &mut Camp, i: usize, w: &dyn World, pos: Vec3, now: u64) -> bool {
    let c = &camp.colonists[i];
    let here = block_of(pos);
    if c.task.is_some() || matches!(c.order, Some(DirectOrder::MoveTo(_))) || c.asleep {
        return false;
    }
    let Some(area) = of(camp, c).filter(|a| !a.contains(here)) else { return false };
    let id = c.id;
    let status = line!("status.foundry_settlements.back_to_area", "Returning to %s", area.name.clone());
    if camp.rt.area_back.get(&id).is_some_and(|&until| now < until) || c.hunger < STARVING && camp.food_source(i, w, now).is_some() {
        return false;
    }
    let spot = nearest_stand(&area.cells.0, w, here, |p| !camp.burning_cell(p) && !super::infest::forbids(camp, c, p));
    camp.rt.area_back.insert(id, now + BACK_EVERY);
    let c = &mut camp.colonists[i];
    match spot {
        Some(spot) => {
            c.task = Some(Task::new(TaskKind::Loiter, vec![Stage { at: spot, action: Action::Watch, dwell: SETTLE_TICKS, colony_chest: false, optional: false }], vec![], now));
            c.status = status;
        }
        None => c.status = Reason::OutsideArea.line(),
    }
    spot.is_some()
}

/// A press in the areas windows; `Paint` and `Rename` go on in the world and are the adapter's.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AreaClick {
    Add,
    Copy { id: u32 },
    Invert { id: u32 },
    Delete { id: u32 },
    Safe { id: u32 },
    Panic,
    HomeAuto,
    Colonist { id: ColonistId },
    Animal { uuid: u128 },
    Paint { target: Target, erase: bool },
    Rename { id: u32 },
}

impl Camp {
    /// The choice after `now` (before it with `back`): unrestricted, then each painted area.
    fn next_area(&self, now: Option<u32>, back: bool) -> Option<u32> {
        let mut choices = vec![None];
        choices.extend(self.areas.list.iter().filter(|a| !a.cells.0.is_empty()).map(|a| Some(a.id)));
        let at = choices.iter().position(|c| *c == now).unwrap_or(0);
        choices[(at + if back { choices.len() - 1 } else { 1 }) % choices.len()]
    }

    /// Applies a press; the window to show next, if another.
    pub fn click_area(&mut self, click: &AreaClick, right: bool) -> Result<Option<Screen>, Line> {
        match *click {
            AreaClick::Add => return self.area_add(None).map(|id| Some(Screen::Area(id))),
            AreaClick::Copy { id } => return self.area_copy(id).map(|id| Some(Screen::Area(id))),
            AreaClick::Delete { id } => return self.area_delete(id).map(|()| Some(Screen::Areas)),
            AreaClick::Invert { id } => self.area_invert(id)?,
            AreaClick::Safe { id } => self.area_safe((self.areas.safe != Some(id)).then_some(id))?,
            AreaClick::Panic => self.area_panic(!self.areas.panic)?,
            AreaClick::HomeAuto => self.home_auto(!self.areas.home.auto)?,
            AreaClick::Colonist { id } => {
                let now = self.colonists.iter().find(|c| c.id == id).and_then(|c| c.area);
                self.area_assign(id, self.next_area(now, right))?;
            }
            AreaClick::Animal { uuid } => {
                let now = super::animals::herd::row(self, uuid).and_then(|r| r.area);
                self.area_assign_animal(uuid, self.next_area(now, right))?;
            }
            AreaClick::Paint { .. } | AreaClick::Rename { .. } => {}
        }
        Ok(None)
    }

    /// The outline of `target` for the paint tool: its boxes, at most `most`.
    pub fn area_outline(&self, target: Target, most: usize) -> Vec<Cuboid> {
        let mut boxes = match target {
            Target::Area(id) => self.areas.get(id).map(|a| a.cells.0.boxes().to_vec()).unwrap_or_default(),
            Target::Home => {
                let home = &self.areas.home;
                let auto = if home.auto { self.built_boxes() } else { Vec::new() };
                let all = home.added.boxes().iter().copied().chain(auto).fold(Cells::default(), |cells, b| cells.with(b));
                home.erased.boxes().iter().fold(all, |cells, b| cells.without(*b)).0
            }
        };
        boxes.truncate(most);
        boxes
    }
}
