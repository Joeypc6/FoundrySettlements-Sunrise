//! The same effects on another mod's mobs: on one of the game's models, on a model the mod bakes, and on what its own
//! renderer draws, box by box as it is drawn.

use super::*;
use crate::engine::animals::lying_client;
use crate::engine::mob_shapes::{self, Affine, Build, MAX_BOXES, Op, Role, Size as Extent, Solid};
use crate::engine::{action_poses, limp};

/// The most kinds, models and mobs that are remembered at once.
const CACHE: usize = 64;
const MODEL_CAP: usize = 256;
const DEEPEST: usize = 24;
const UP: [f32; 3] = [0.0, 1.0, 0.0];

static MODELS: Mutex<Option<HashMap<u32, Model>>> = Mutex::new(None);
static BAKED: Mutex<Option<HashMap<String, Option<Baked>>>> = Mutex::new(None);
static WANTED: Mutex<Option<HashSet<String>>> = Mutex::new(None);
/// The most that is kept of what learning did not show.
const MISSES: usize = 4096;
/// The kinds whose renderer is a mod's.
static DRAWN: Mutex<Option<HashSet<String>>> = Mutex::new(None);
/// The kinds whose effects panicked, which are drawn without them until the next resource load.
static FAILED: Mutex<Option<HashSet<String>>> = Mutex::new(None);
/// By kind, young or old, and the number of its boxes.
static KNOWN: Mutex<Option<HashMap<(String, bool, usize), Known>>> = Mutex::new(None);
/// What learning did not show, though it was drawn; it is not looked for again until the next resource load.
static MISSED: Mutex<Option<HashMap<(String, bool, usize), ()>>> = Mutex::new(None);
static RESTS: Mutex<Option<HashMap<(String, bool), Rest>>> = Mutex::new(None);

fn insert<K: std::hash::Hash + Eq, V>(
    cache: &Mutex<Option<HashMap<K, V>>>,
    cap: usize,
    key: K,
    value: V,
) {
    let Ok(mut guard) = cache.lock() else { return };
    let map = guard.get_or_insert_with(HashMap::new);
    if map.len() >= cap && !map.contains_key(&key) {
        map.clear();
    }
    map.insert(key, value);
}

fn forget<T>(cache: &Mutex<Option<T>>) {
    if let Ok(mut guard) = cache.lock() {
        *guard = None;
    }
}

// ---------------------------------------------------------------------------------------------
// Marks on inferred boxes
// ---------------------------------------------------------------------------------------------

/// The rotations about x, then y, then z that turn a box's sides as they lie in model space.
fn angles(solid: &Solid) -> [f32; 3] {
    let m = solid.axes.map(|[x, y, z]| [x, -y, -z]);
    let y = (-m[0][2]).clamp(-1.0, 1.0).asin();
    if m[0][2].abs() < 0.9999 {
        [m[1][2].atan2(m[2][2]), y, m[0][1].atan2(m[0][0])]
    } else {
        [(-m[2][1]).atan2(m[1][1]), y, 0.0]
    }
}

/// The box as marks see it, in texels of which sixteen are `unit` blocks.
fn cube_of_solid(solid: &Solid, unit: f32) -> Cube {
    let half = solid.half.map(|h| h * 16.0 / unit);
    Cube {
        part: String::new(),
        nth: 0,
        skin: &mob_face::PERSON,
        min: half.map(|h| -h),
        max: half,
        rest: vec![angles(solid)],
        planes: Vec::new(),
    }
}

/// The same for a box of a kind whose marks have `unit`: finer where it is thinner than a texel, which no mark would fit.
fn cube_of_thin(solid: &Solid, unit: f32) -> Cube {
    let mut sides = solid.half.map(|h| h * 32.0 / unit);
    sides.sort_by(f32::total_cmp);
    let fine = if sides[1] < 0.99 {
        (sides[1] / 2.0).max(0.02)
    } else {
        1.0
    };
    cube_of_solid(solid, unit * fine)
}

/// Where the box is this frame, and how much larger than when it was learnt.
fn pose_of(solid: &Solid, cube: &Cube, unit: f32) -> PartPose {
    let [x, y, z] = solid.at.map(|v| v / unit);
    let [x_rot, y_rot, z_rot] = angles(solid);
    let mut pose =
        PartPose::offset_and_rotation(x * 16.0, (1.501 - y) * 16.0, -z * 16.0, x_rot, y_rot, z_rot);
    let grown = |i: usize| {
        if cube.max[i] > 1e-4 {
            solid.half[i] * 16.0 / unit / cube.max[i]
        } else {
            1.0
        }
    };
    (pose.x_scale, pose.y_scale, pose.z_scale) = (grown(0), grown(1), grown(2));
    pose
}

/// Where a mark sits on a box whose skin nobody has read: the eyes and ears where most heads have them.
fn spot_on(code: usize, found: bool, foot: bool, cube: &Cube) -> (Spot, Option<Limb>) {
    let (part, hint) = PARTS[code];
    let spot = match hint {
        Spot::Face(Feature::Eye, left) => Spot::Front(if left { 0.85 } else { 0.15 }, 0.35),
        Spot::Face(Feature::Ear, left) => Spot::Front(if left { 1.0 } else { 0.0 }, 0.0),
        Spot::Foot | Spot::Tip if foot || !found => Spot::Any,
        spot => spot,
    };
    (spot, if found { limb_of(part, cube) } else { None })
}

/// The most texels of a face that are looked at each way, and how far off a box still covers one.
const CELLS: usize = 128;
const SIGHT: f32 = 3.0;
/// The most looks past turned boxes for one part, of up to five rays each; after that all a box may cover counts as covered.
const LOOKS: usize = 200_000;

/// Where a mark sits on a kind, chosen once.
#[derive(Clone, Debug)]
struct Fixed {
    solid: usize,
    cube: Cube,
    spot: Spot,
    limb: Option<Limb>,
    at: Placement,
    /// What a bandage goes round where the part is more than one box.
    round: Option<Cube>,
    /// How the height of a band round a head was chosen.
    band: Option<&'static str>,
}

const UNDER: &str = "under what hides the top in front";

/// Whether a part is a leg the mob shows none of: a mark for it anywhere else would be wrong.
fn is_astray(part: &str, found: bool) -> bool {
    !found && part.starts_with("leg_")
}

/// A face of one box of a part, and which of its texels no other box covers.
#[derive(Clone, Debug)]
struct Side {
    solid: usize,
    normal: [f32; 3],
    grid: Grid,
    cells: [usize; 2],
    /// How many texels are open above and to the left of each corner.
    open: Vec<u32>,
}

impl Side {
    /// The share of a rectangle that is open, as far as it lies on the face.
    fn share(&self, [x, y, w, h]: [f32; 4]) -> f32 {
        #[cfg(test)]
        mob_shapes::work::note();
        let span = |from: f32, long: f32, size: f32| {
            let (from, to) = (from.max(0.0) + 0.01, (from + long).min(size) - 0.01);
            (to > from).then(|| [from as usize, to as usize + 1])
        };
        let [wide, high] = self.grid.size;
        let (Some(columns), Some(rows)) = (span(x, w, wide), span(y, h, high)) else {
            return 0.0;
        };
        let all = (columns[1] - columns[0]) * (rows[1] - rows[0]);
        let [columns, rows] =
            [(columns, 0), (rows, 1)].map(|(span, i)| span.map(|v| v.min(self.cells[i])));
        let sum = |row: usize, column: usize| self.open[row * (self.cells[0] + 1) + column];
        let open = sum(rows[1], columns[1]) + sum(rows[0], columns[0])
            - sum(rows[0], columns[1])
            - sum(rows[1], columns[0]);
        open as f32 / all as f32
    }

    /// Whether all of a mark shows; `whole`, also its blood and what is round it.
    fn holds(&self, at: &Placement, limb: bool, whole: bool) -> bool {
        use wound_layers::Shape::{Halo, Run};
        let more = [Halo, Run]
            .map(|shape| shape.frame(at.size))
            .map(|(from, size)| [at.at[0] + from[0], at.at[1] + from[1], size[0], size[1]]);
        self.share(at.canvas(limb)) > 0.999
            && (!whole || more.into_iter().all(|rect| self.share(rect) > 0.999))
    }
}

/// The boxes of a kind at rest, and each as marks see it; `None` when it cannot be found again.
#[derive(Clone, Debug, Default)]
struct Frames {
    solids: Vec<Solid>,
    cubes: Vec<Option<Cube>>,
    build: Option<Build>,
    /// By box, what it is wanted for, and whether it is marked as a limb; `None` for a part of one box.
    looks: HashMap<(usize, Role, bool), Option<Look>>,
}

/// A part of several boxes and their faces.
#[derive(Clone, Debug)]
struct Look {
    stack: mob_shapes::Stack,
    sides: Vec<Side>,
}

/// How many texels of a box's cube a block along each of its sides is.
fn texels(solid: &Solid, cube: &Cube) -> [f32; 3] {
    let along = |k: usize| (cube.max[k] - cube.min[k]) / (2.0 * solid.half[k]).max(1e-6);
    let thick = (0..3)
        .max_by(|&a, &b| solid.half[a].total_cmp(&solid.half[b]))
        .map_or(16.0, along);
    // A side without length tells nothing.
    std::array::from_fn(|k| {
        if solid.half[k] > 1e-4 && cube.max[k] - cube.min[k] > 1e-3 {
            along(k)
        } else {
            thick
        }
    })
}

fn middle_of(cube: &Cube) -> [f32; 3] {
    std::array::from_fn(|k| (cube.min[k] + cube.max[k]) / 2.0)
}

/// Where a point of a box's cube is on the body.
fn on_body(solid: &Solid, cube: &Cube, p: [f32; 3]) -> [f32; 3] {
    let (mut at, by, middle) = (solid.at, texels(solid, cube), middle_of(cube));
    for k in 0..3 {
        for (i, v) in at.iter_mut().enumerate() {
            *v += solid.axes[k][i] * (p[k] - middle[k]) / by[k];
        }
    }
    at
}

impl Frames {
    fn cube(&self, solid: usize) -> Option<&Cube> {
        self.cubes.get(solid)?.as_ref()
    }

    /// Which texels of a face are open, all over each of them; `looks` is what is left of [`LOOKS`].
    fn side(
        &self,
        solid: usize,
        (normal, grid): ([f32; 3], Grid),
        looks: &std::cell::Cell<usize>,
    ) -> Option<Side> {
        let (own, cube) = (self.solids.get(solid)?, self.cube(solid)?);
        let (by, middle, k) = (texels(own, cube), middle_of(cube), grid.axis);
        let face = if grid.sign < 0.0 {
            cube.min[k]
        } else {
            cube.max[k]
        };
        let [near, far] =
            [OFFSET / 2.0, SIGHT].map(|out| (face + grid.sign * out - middle[k]) / by[k]);
        let cells = grid.size.map(|s| (s.ceil() as usize).clamp(1, CELLS));
        // The texels a box may cover: from the first one on each axis to the last one.
        let span = |[low, high]: [[f32; 3]; 2], (axis, sign): (usize, f32), cells: usize| {
            let [low, high] = [low, high].map(|v| middle[axis] + v[axis] * by[axis]);
            let (from, to) = if sign > 0.0 {
                (low - cube.min[axis], high - cube.min[axis])
            } else {
                (cube.max[axis] - high, cube.max[axis] - low)
            };
            let first = (from - 0.98).ceil().max(0.0) as usize;
            let end = ((to - 0.02).floor() + 1.0).max(0.0) as usize;
            [first.min(cells), end.min(cells)]
        };
        let mut covers: Vec<(&Solid, [[usize; 2]; 2])> = self
            .solids
            .iter()
            .enumerate()
            .take(MAX_BOXES)
            .filter(|(i, _)| *i != solid)
            .filter_map(|(_, s)| {
                let ends = s.extent(own, Some((k, [near.min(far), near.max(far)])))?;
                let spans = [
                    span(ends, grid.right, cells[0]),
                    span(ends, grid.down, cells[1]),
                ];
                spans.iter().all(|s| s[0] < s[1]).then_some((s, spans))
            })
            .collect();
        covers.sort_by_key(|(_, [x, y])| std::cmp::Reverse((x[1] - x[0]) * (y[1] - y[0])));
        // Just off the face and as far as it is looked: the corner, a step to the right and one down.
        let ways: [[[f32; 3]; 3]; 2] = [OFFSET / 2.0, SIGHT].map(|lift| {
            let at = |p: [f32; 2]| on_body(own, cube, grid.point(p, lift));
            let start = at([0.0; 2]);
            let step = |to: [f32; 3]| std::array::from_fn(|i| to[i] - start[i]);
            [start, step(at([1.0, 0.0])), step(at([0.0, 1.0]))]
        });
        let mut open = vec![true; cells[0] * cells[1]];
        let mut left = open.len();
        for (other, [columns, rows]) in covers {
            if left == 0 {
                break;
            }
            let whole = mob_shapes::aligned(own, other);
            for row in rows[0]..rows[1] {
                for column in columns[0]..columns[1] {
                    let cell = &mut open[row * cells[0] + column];
                    if !*cell {
                        continue;
                    }
                    let hits = |by: &[f32; 2]| {
                        let p = [column as f32 + by[0], row as f32 + by[1]];
                        let p: [f32; 2] = std::array::from_fn(|i| p[i].min(grid.size[i] - 0.02));
                        let [from, to] = ways.map(|[start, right, down]| {
                            std::array::from_fn(|i| start[i] + right[i] * p[0] + down[i] * p[1])
                        });
                        other.crosses(from, to)
                    };
                    let covered = whole || looks.get() == 0 || {
                        looks.set(looks.get() - 1);
                        [
                            [0.5, 0.5],
                            [0.02, 0.02],
                            [0.98, 0.02],
                            [0.02, 0.98],
                            [0.98, 0.98],
                        ]
                        .iter()
                        .any(hits)
                    };
                    if covered {
                        *cell = false;
                        left -= 1;
                    }
                }
            }
        }
        let wide = cells[0] + 1;
        let mut sums = vec![0; wide * (cells[1] + 1)];
        for row in 0..cells[1] {
            let mut own = 0;
            for column in 0..cells[0] {
                own += u32::from(open[row * cells[0] + column]);
                sums[(row + 1) * wide + column + 1] = sums[row * wide + column + 1] + own;
            }
        }
        Some(Side {
            solid,
            normal,
            grid,
            cells,
            open: sums,
        })
    }

    /// Where a mark of the part `code` sits; first its own place, then one on each further box that frost lies on.
    fn fix(&mut self, code: usize, host: mob_shapes::Host, plain: bool, seed: u8) -> Vec<Fixed> {
        let settled = |cube: &Cube| {
            let (spot, limb) = spot_on(code, host.found, host.foot, cube);
            if plain {
                (Spot::Any, None)
            } else {
                (spot, limb)
            }
        };
        let part = PARTS[code].0;
        let role = if plain || !host.found || part == "torso" {
            Role::Trunk
        } else if ["head", "eye", "ear"].iter().any(|p| part.ends_with(p)) {
            Role::Head
        } else {
            Role::Other
        };
        let limbed = self
            .cube(host.solid)
            .is_some_and(|c| settled(c).1.is_some());
        let key = (host.solid, role, limbed);
        if !self.looks.contains_key(&key) {
            let look = self.look(host.solid, role, &settled);
            self.looks.insert(key, look);
        }
        if let Some(Some(look)) = self.looks.get(&key) {
            let found = self.outermost(code, host.solid, look, seed, settled);
            if !found.is_empty() {
                return found;
            }
        }
        let Some(cube) = self.cube(host.solid) else {
            return Vec::new();
        };
        let (spot, limb) = settled(cube);
        let Some(at) = place(cube, code, spot, limb, false, seed) else {
            return Vec::new();
        };
        let fixed = Fixed {
            solid: host.solid,
            cube: cube.clone(),
            spot,
            limb,
            at,
            round: None,
            band: None,
        };
        // One box alone needs no measuring unless another stands before it.
        let alone = mob_shapes::Stack {
            boxes: vec![host.solid],
            round: vec![host.solid],
        };
        let wrapped = (role == Role::Head).then(|| self.wrapped(fixed.clone(), &alone, code));
        vec![match wrapped {
            Some(wrapped) if wrapped.band == Some(UNDER) => wrapped,
            Some(Fixed { band, .. }) => Fixed { band, ..fixed },
            None => fixed,
        }]
    }

    fn look(
        &self,
        host: usize,
        role: Role,
        settled: impl Fn(&Cube) -> (Spot, Option<Limb>),
    ) -> Option<Look> {
        let stack = self.build.as_ref()?.stack(&self.solids, host, role)?;
        let left = std::cell::Cell::new(LOOKS);
        let mut sides = Vec::new();
        for &i in &stack.boxes {
            let Some(cube) = self.cube(i) else { continue };
            for face in faces(cube, settled(cube).1) {
                sides.extend(self.side(i, face, &left));
            }
        }
        Some(Look { stack, sides })
    }

    fn outermost(
        &self,
        code: usize,
        host: usize,
        Look { stack, sides }: &Look,
        seed: u8,
        settled: impl Fn(&Cube) -> (Spot, Option<Limb>),
    ) -> Vec<Fixed> {
        let Some((spot, _)) = self.cube(host).map(&settled) else {
            return Vec::new();
        };
        let fixed = |side: &Side, at: Placement| {
            let cube = self.cube(side.solid)?.clone();
            let (spot, limb) = settled(&cube);
            Some(Fixed {
                solid: side.solid,
                cube,
                spot,
                limb,
                at,
                round: None,
                band: None,
            })
        };
        if let Spot::Front(across, down) = spot {
            let found = self.ahead(sides, across, down);
            let first = found.and_then(|(side, at)| fixed(side, at));
            return first
                .map(|f| self.wrapped(f, stack, code))
                .into_iter()
                .collect();
        }
        let largest = match (spot, PARTS[code].0) {
            (Spot::Any, "torso" | "thorax") => Size::Large,
            (Spot::Any, _) => Size::Small,
            _ => Size::Tiny,
        };
        let limb_on = |side: &Side| self.cube(side.solid).and_then(|c| settled(c).1);
        let shown: Vec<&Side> = sides
            .iter()
            .filter(|s| shows(s.normal, &s.grid, limb_on(s)))
            .collect();
        // The rows of a limb that its body or another box hides all round.
        let hidden = |solid: usize| {
            let own = || shown.iter().filter(|s| s.solid == solid);
            let height = own().map(|s| s.grid.size[1] as usize).min().unwrap_or(0);
            let seen =
                |row: &usize| own().any(|s| s.share([0.0, *row as f32, s.grid.size[0], 1.0]) > 0.5);
            (0..height).find(seen).unwrap_or(0) as f32
        };
        let room = |side: &Side, size: Size| {
            let (limb, [wide, high]) = (limb_on(side).is_some(), side.grid.size);
            let under = if limb { hidden(side.solid) } else { 0.0 };
            let [top, bottom] = rows(spot, limb, false, high, under);
            let area = [0.0, top, wide, bottom - top];
            let size = size.fitting([area[2], area[3]]);
            Room::new(0, side.grid, size, area, spot == Spot::Tip, false)
        };
        let sizes = || {
            [Size::Large, Size::Small, Size::Tiny]
                .into_iter()
                .filter(|s| *s as u8 <= largest as u8)
        };
        // A face too narrow for a mark and its blood takes one only where no face is wide enough.
        let mut open: Vec<(&Side, Placement)> = Vec::new();
        for whole in [true, false] {
            if !open.is_empty() {
                break;
            }
            for side in &shown {
                if side.open.last() == Some(&0) {
                    continue;
                }
                let limb = limb_on(side).is_some();
                let places = |size: Size| {
                    let room = room(side, size);
                    let all = (0..room.total).map(|n| room.at(n));
                    all.filter(|at| side.holds(at, limb, whole))
                        .collect::<Vec<_>>()
                };
                let found = sizes().map(places).find(|found| !found.is_empty());
                open.extend(found.into_iter().flatten().map(|at| (*side, at)));
            }
        }
        let chosen = if open.is_empty() {
            let all = shown.iter().flat_map(|side| {
                let (room, limb) = (room(side, Size::Tiny), limb_on(side).is_some());
                (0..room.total).map(move |n| {
                    let at = room.at(n);
                    (side.share(at.canvas(limb)), *side, at)
                })
            });
            all.max_by(|a, b| a.0.total_cmp(&b.0))
                .filter(|best| best.0 > 0.0)
                .map(|(_, side, at)| (side, at))
        } else {
            Some(open[pick(open.len(), seed, code as u8)])
        };
        let Some(first) = chosen.and_then(|(side, at)| fixed(side, at)) else {
            return Vec::new();
        };
        let mut rest: Vec<Fixed> = Vec::new();
        for side in &shown {
            if side.solid != first.solid && !rest.iter().any(|f| f.solid == side.solid) {
                let room = room(side, Size::Tiny);
                rest.extend((room.total > 0).then(|| fixed(side, room.at(0))).flatten());
            }
        }
        let mut all = vec![self.wrapped(first, stack, code)];
        all.extend(rest);
        all
    }

    /// The open place on what looks ahead that is nearest to where the part's own box has an eye, an ear or a mouth.
    fn ahead<'a>(
        &self,
        sides: &'a [Side],
        across: f32,
        down: f32,
    ) -> Option<(&'a Side, Placement)> {
        let mut fronts: Vec<&Side> = Vec::new();
        for side in sides {
            match fronts.iter_mut().find(|f| f.solid == side.solid) {
                Some(front) if side.normal[2] < front.normal[2] => *front = side,
                Some(_) => {}
                None => fronts.push(side),
            }
        }
        let [w, h] = Size::Tiny.canvas();
        let room = |side: &Side| {
            let [wide, high] = side.grid.size;
            [(wide - w).max(0.0), (high - h).max(0.0)]
        };
        let middle = |side: &Side, [x, y]: [f32; 2]| {
            let p = side.grid.point([x + w / 2.0, y + h / 2.0], 0.0);
            Some(on_body(
                self.solids.get(side.solid)?,
                self.cube(side.solid)?,
                p,
            ))
        };
        let own = fronts.first()?;
        let [wide, high] = room(own);
        let aim = [(across * wide + 1e-3).floor(), (down * high + 1e-3).floor()];
        let aim = middle(own, aim)?;
        let mut best: Option<(bool, f32, &Side, [f32; 2])> = None;
        for side in fronts {
            let [columns, rows] = room(side).map(|span| (span as usize).min(CELLS));
            for n in 0..(columns + 1) * (rows + 1) {
                let at = [(n % (columns + 1)) as f32, (n / (columns + 1)) as f32];
                let share = side.share([at[0], at[1], w, h]);
                if share < ENOUGH {
                    continue;
                }
                let Some(p) = middle(side, at) else { continue };
                let (part, far) = (share < 0.999, (p[0] - aim[0]).hypot(p[1] - aim[1]));
                let better = best
                    .as_ref()
                    .is_none_or(|b| (part, far + 1e-4) < (b.0, b.1));
                if better {
                    best = Some((part, far, side, at));
                }
            }
        }
        best.map(|(_, _, side, [x, y])| {
            let [wide, high] = side.grid.size;
            let area = [x, y, w.min(wide - x), h.min(high - y)];
            let at = Placement {
                nth: 0,
                grid: side.grid,
                at: [x, y],
                size: Size::Tiny,
                area,
                mirror: false,
                only: false,
            };
            (side, at)
        })
    }

    /// Lays its bandage round all of the part at that height.
    fn wrapped(&self, mut fixed: Fixed, stack: &mob_shapes::Stack, code: usize) -> Fixed {
        let Some(frame) = self.solids.get(fixed.solid) else {
            return fixed;
        };
        let own = &fixed.cube;
        let (by, middle) = (texels(frame, own), middle_of(own));
        let ends = |i: usize, slab: Option<(usize, [f32; 2])>| {
            let slab = slab.map(|(k, ends)| (k, ends.map(|v| (v - middle[k]) / by[k])));
            let ends = self.solids.get(i)?.extent(frame, slab)?;
            Some(ends.map(|end| std::array::from_fn(|k| middle[k] + end[k] * by[k])))
        };
        let bounds = |slab: Option<(usize, [f32; 2])>| -> Option<[[f32; 3]; 2]> {
            let found = stack.round.iter().filter_map(|&i| ends(i, slab));
            found.reduce(|[a, b], [low, high]| {
                [
                    std::array::from_fn(|k| a[k].min(low[k])),
                    std::array::from_fn(|k| b[k].max(high[k])),
                ]
            })
        };
        let mut cube = own.clone();
        if let Some([min, max]) = bounds(None) {
            (cube.min, cube.max) = (min, max);
        }
        let site = Site {
            cube: &cube,
            code,
            spot: fixed.spot,
            limb: fixed.limb,
            at: fixed.at,
            over: None,
            skin: 0.0,
        };
        let cloths = dressing(&site, 0.0);
        if cloths.len() >= 4 {
            let (long, [_, y, _, h]) = (cloths[0].grid.down.0, cloths[0].rect);
            let mut slab = [y, y + h].map(|v| cube.min[long] + v);
            if on_head(PARTS[code].0) {
                let below = y < 2.0;
                let [least, most] = [cube.min[long], cube.max[long]];
                let band = |top: f32, own: bool, room: f32| -> Option<Band> {
                    let (left, slab) = if below {
                        (most - top, [top + 1.0, top + 3.0])
                    } else {
                        (top - least, [top - 3.0, top - 1.0])
                    };
                    let (gap, area) = snug(&bounds, long, slab)?;
                    (left >= room).then_some((gap, area, own, top, slab))
                };
                let bands = stack.boxes.iter().enumerate().filter_map(|(nth, &i)| {
                    let [low, high] = ends(i, None)?;
                    band(if below { low[long] } else { high[long] }, nth == 0, 6.0)
                });
                let mut bands: Vec<_> = bands.collect();
                // On the head's own box if the cloth lies on the skin there, else on the widest box where it does.
                let better = |a: &Band, b: &Band| {
                    let loose = |gap: f32| if gap < 0.25 { 0.0 } else { gap };
                    loose(a.0)
                        .total_cmp(&loose(b.0))
                        .then(b.2.cmp(&a.2))
                        .then(b.1.total_cmp(&a.1))
                };
                bands.sort_by(better);
                // How much of it is behind what is not of the part, and what that is; one half hidden, as by a beak, stays.
                let behind =
                    |slab: [f32; 2]| self.behind(fixed.solid, stack, long, slab, &ends, &bounds);
                let first = bands.first().map(|b| behind(b.4)).unwrap_or_default();
                fixed.band = Some(if bands.is_empty() {
                    "too low for a band"
                } else if first.0 < 0.6 {
                    "at the top, seen in front"
                } else {
                    let under = first.1.iter().filter_map(|&i| {
                        let [low, high] = ends(i, None)?;
                        let top = if below {
                            high[long] - 1.0
                        } else {
                            low[long] + 1.0
                        };
                        band(top, false, 3.0)
                    });
                    bands.extend(under);
                    // The first of those that show most.
                    let shown = |b: &Band| (behind(b.4).0 * 4.0).round();
                    let before = shown(&bands[0]);
                    let mut all: Vec<(f32, Band)> = bands.iter().map(|b| (shown(b), *b)).collect();
                    all.sort_by(|a, b| a.0.total_cmp(&b.0).then(better(&a.1, &b.1)));
                    let freer = all[0].0 < before;
                    bands = all.into_iter().map(|(_, band)| band).collect();
                    if freer {
                        UNDER
                    } else {
                        "as hidden in front at every other height"
                    }
                });
                if let Some(&(_, _, _, top, band)) = bands.first() {
                    slab = band;
                    // Under another box less may be left of the head than what a band is asked for.
                    if below {
                        (cube.min[long], cube.max[long]) = (top, most.max(top + 6.0));
                    } else {
                        (cube.min[long], cube.max[long]) = (least.min(top - 6.0), top);
                    }
                }
            }
            if let Some([min, max]) = bounds(Some((long, slab))) {
                for k in (0..3).filter(|k| *k != long) {
                    (cube.min[k], cube.max[k]) = (min[k], max[k]);
                }
            }
        }
        fixed.round = Some(cube);
        fixed
    }

    /// How much of the front of a band round the part at `slab` other boxes hide, and which they are.
    fn behind(
        &self,
        solid: usize,
        stack: &mob_shapes::Stack,
        long: usize,
        slab: [f32; 2],
        ends: &impl Fn(usize, Option<(usize, [f32; 2])>) -> Option<[[f32; 3]; 2]>,
        bounds: &impl Fn(Option<(usize, [f32; 2])>) -> Option<[[f32; 3]; 2]>,
    ) -> (f32, Vec<usize>) {
        let (Some(frame), Some([min, max])) = (self.solids.get(solid), bounds(Some((long, slab))))
        else {
            return Default::default();
        };
        let across = [(long + 1) % 3, (long + 2) % 3];
        let ahead = |k: usize| frame.axes[k][2];
        let [front, side] = if ahead(across[0]).abs() >= ahead(across[1]).abs() {
            across
        } else {
            [across[1], across[0]]
        };
        // What only touches the edge of the band hides nothing of it.
        let slab = [slab[0] + 0.1, slab[1] - 0.1];
        let mut spans: Vec<([f32; 2], usize)> = Vec::new();
        for i in (0..self.solids.len().min(MAX_BOXES)).filter(|i| !stack.round.contains(i)) {
            let Some([low, high]) = ends(i, Some((long, slab))) else {
                continue;
            };
            let (near, far) = if ahead(front) > 0.0 {
                (low[front] - max[front], high[front] - max[front])
            } else {
                (min[front] - high[front], min[front] - low[front])
            };
            let span = [low[side].max(min[side]), high[side].min(max[side])];
            if near < SIGHT && far > OFFSET + BANDAGE && span[0] < span[1] {
                spans.push((span, i));
            }
        }
        spans.sort_by(|a, b| a.0[0].total_cmp(&b.0[0]));
        let (mut hidden, mut to) = (0.0, min[side]);
        for ([from, end], _) in &spans {
            hidden += (end - from.max(to)).max(0.0);
            to = to.max(*end);
        }
        let share = hidden / (max[side] - min[side]).max(1e-3);
        (share, spans.into_iter().map(|(_, i)| i).collect())
    }
}

/// A band round a head: how loose it is, how much it goes round, whether it is on the head's own box, its top, its ends.
type Band = (f32, f32, bool, f32, [f32; 2]);

/// How far cloth round a slab hangs off the narrowest height of it, and how much room it goes round.
fn snug(
    bounds: &impl Fn(Option<(usize, [f32; 2])>) -> Option<[[f32; 3]; 2]>,
    long: usize,
    [low, high]: [f32; 2],
) -> Option<(f32, f32)> {
    let across = [(long + 1) % 3, (long + 2) % 3];
    let [min, max] = bounds(Some((long, [low, high])))?;
    let mut gap = 0.0_f32;
    for n in 0..4 {
        let at = |v: f32| low + (high - low) * (n as f32 + v) / 4.0;
        let [a, b] = bounds(Some((long, [at(0.05), at(0.95)])))?;
        for k in across {
            gap = gap.max(a[k] - min[k]).max(max[k] - b[k]);
        }
    }
    Some((gap, across.map(|k| max[k] - min[k]).iter().product()))
}

/// Draws the marks of a mob where `find` says each one is; frost on every box of its part.
fn draw_fixed<'a>(
    draw: &mut dyn BlockEntityDrawContext,
    mob: &Marked<'_>,
    find: impl Fn(Mark) -> Option<&'a [Fixed]>,
    poses: impl Fn(&Fixed) -> Option<Vec<PartPose>>,
) {
    let marks = mob.seen.marks.iter().filter_map(|&raw| Mark::decode(raw));
    let layers = marks
        .filter(|m| m.kind == WireKind::Frostbite)
        .filter_map(|m| Some(find(m)?.len()))
        .fold(1, usize::max);
    for nth in 0..layers {
        draw_seen(draw, mob, |mark| {
            let frost = mark.kind == WireKind::Frostbite;
            let fixed = find(mark)?.get(nth).filter(|_| frost || nth == 0)?;
            Some(Shown {
                site: Site {
                    cube: fixed
                        .round
                        .as_ref()
                        .filter(|_| !frost)
                        .unwrap_or(&fixed.cube),
                    code: mark.part,
                    spot: fixed.spot,
                    limb: fixed.limb,
                    at: fixed.at,
                    over: None,
                    skin: 0.0,
                },
                poses: poses(fixed)?,
                open: true,
            })
        });
    }
    let marks = mob.seen.marks.iter().filter_map(|&raw| Mark::decode(raw));
    let placed = marks
        .filter(bleeds)
        .any(|m| find(m).is_some_and(|f| !f.is_empty()));
    if !placed && !matches!(mob.living.pose, Pose::Sleeping) {
        drip_from_middle(mob.entity, mob.seen);
    }
}

fn bleeds(mark: &Mark) -> bool {
    mark.kind == WireKind::Bleeding && !mark.tended
}

/// The blood of a mob none of whose bleeding wounds has a place on it.
fn drip_from_middle(entity: &EntityRenderState, seen: &MobWound) {
    let mut marks = seen.marks.iter().filter_map(|&raw| Mark::decode(raw));
    if marks.any(|m| bleeds(&m)) && GORE_ON.load(Ordering::Relaxed) {
        let [x, y, z] = entity.position;
        crate::engine::wound_render::note_mob_drip(
            entity.id,
            [x, y + f64::from(entity.size[1]) * 0.4, z],
            seen.bleed,
        );
    }
}

// ---------------------------------------------------------------------------------------------
// Another mod's kind on a model
// ---------------------------------------------------------------------------------------------

/// The model a hurt mob was last posed with.
#[derive(Clone, Debug, PartialEq)]
enum Model {
    /// One of the game's: its place in [`KINDS`], and whether it is the young one.
    Game(usize, bool),
    Layer(String),
}

fn game_model(name: &str) -> Option<(usize, bool)> {
    let name = match name.split_once(':') {
        Some(("minecraft", name)) => name,
        Some(_) => return None,
        None => name,
    };
    let (name, baby) = name
        .strip_suffix("_baby")
        .map_or((name, false), |adult| (adult, true));
    Some((
        KINDS.iter().position(|k| crate::core::short(k.0) == name)?,
        baby,
    ))
}

pub(super) fn note_model(id: u32, layer: &str) {
    let Some(name) = layer.strip_suffix("#main") else {
        return;
    };
    if !SEEN
        .lock()
        .is_ok_and(|g| g.as_ref().is_some_and(|m| m.contains_key(&id)))
    {
        return;
    }
    let model = game_model(name).map_or_else(
        || Model::Layer(layer.to_owned()),
        |(kind, baby)| Model::Game(kind, baby),
    );
    insert(&MODELS, MODEL_CAP, id, model);
}

/// Which boxes of a model a frame shows, one bit for each.
type Showing = [u64; MAX_BOXES / 64];

/// The most sets of shown boxes that are kept of one model.
const VIEWS: usize = 64;

/// A model of a mod's own.
#[derive(Clone, Debug, Default)]
struct Baked {
    nodes: Vec<Node>,
    /// The box each body plan part has on the whole model.
    homes: HashMap<&'static str, Home>,
    /// The one used last is at the end.
    views: Vec<(Showing, View)>,
}

#[derive(Clone, Copy, Debug)]
struct Home {
    node: usize,
    named: bool,
    /// Without it the part is marked on the body, not on the next limb.
    limb: bool,
}

/// What is known of a model while it shows some of its boxes.
#[derive(Clone, Debug, Default)]
struct View {
    frames: Frames,
    parts: HashMap<&'static str, mob_shapes::Host>,
    places: HashMap<(usize, bool, u8), Vec<Fixed>>,
}

/// One box of a baked model: in the body's frame, and in its part's own.
#[derive(Clone, Debug)]
struct Node {
    solid: Solid,
    part: String,
    /// No other part has its name, so a mark can find it.
    sole: bool,
    nth: u8,
    bounds: Bounds,
    rest: Vec<[f32; 3]>,
}

fn stacked(pose: &Affine, part: &ModelPart) -> Affine {
    let turned = |pose: Affine, axis: [f32; 3], by: f32| {
        pose.then(Op::Turn(axis, by.to_degrees(), [0.0; 3]))
    };
    let at = pose.then(Op::Move([part.x / 16.0, part.y / 16.0, part.z / 16.0]));
    let at = turned(
        turned(turned(at, [0.0, 0.0, 1.0], part.z_rot), UP, part.y_rot),
        [1.0, 0.0, 0.0],
        part.x_rot,
    );
    at.then(Op::Scale([part.x_scale, part.y_scale, part.z_scale]))
}

fn blocks((min, max): &Bounds) -> Bounds {
    (min.map(|v| v / 16.0), max.map(|v| v / 16.0))
}

fn nodes(
    part: &ModelPart,
    name: &str,
    pose: &Affine,
    above: &[[f32; 3]],
    deep: usize,
    out: &mut Vec<Node>,
) {
    let here = stacked(pose, part);
    let mut rest = vec![rotation(part)];
    rest.extend_from_slice(above);
    for (nth, bounds) in boxes(part).enumerate() {
        let (min, max) = blocks(&bounds);
        if let Some(solid) = Solid::new(&here, min, max).filter(|_| out.len() < MAX_BOXES) {
            out.push(Node {
                solid,
                part: name.to_owned(),
                sole: false,
                nth: nth as u8,
                bounds,
                rest: rest.clone(),
            });
        }
    }
    if deep < DEEPEST {
        for (child, below) in part.children() {
            nodes(below, child, &here, &rest, deep + 1, out);
        }
    }
}

fn names(part: &ModelPart, deep: usize, out: &mut HashMap<String, usize>) {
    if deep < DEEPEST {
        for (name, child) in part.children() {
            *out.entry(name.to_owned()).or_default() += 1;
            names(child, deep + 1, out);
        }
    }
}

/// Which of the game's ways to name parts a model follows, if any.
fn shape_of(names: &HashMap<String, usize>) -> Shape {
    let has = |name: &str| names.contains_key(name);
    if has("left_middle_front_leg") {
        Shape::Spider
    } else if has("left_front_leg") || has("left_hind_leg") {
        Shape::Beast
    } else if has("beak") {
        Shape::Bird
    } else {
        Shape::Biped
    }
}

impl Baked {
    fn new(root: &ModelPart) -> Baked {
        // As a mob model stands in the world: upside down, its origin at the height of the hips.
        let frame = Affine::NONE
            .then(Op::Scale([1.0, -1.0, -1.0]))
            .then(Op::Move([0.0, -1.501, 0.0]));
        let (mut all, mut count) = (Vec::new(), HashMap::new());
        nodes(root, "", &frame, &[], 0, &mut all);
        names(root, 0, &mut count);
        let sole = |name: &str| count.get(name) == Some(&1);
        for node in &mut all {
            node.sole = sole(&node.part);
        }
        let solids: Vec<Solid> = all.iter().map(|n| n.solid).collect();
        let solids = mob_shapes::grown(&solids);
        let (build, shape) = (Build::new(&solids), shape_of(&count));
        let mut homes = HashMap::new();
        for &(part, _) in PARTS {
            // A place on the skull is known of the game's own skins alone.
            let whole = |name: &&'static str| match name.split_once(':') {
                None => Some(*name),
                Some((of, _)) => (of == "head").then_some(of),
            };
            let named = model_parts(shape, part)
                .iter()
                .filter_map(whole)
                .filter_map(|name| cube_of(root, name, &mob_face::PERSON))
                .find(|cube| sole(&cube.part))
                .and_then(|cube| {
                    let own = |n: &Node| n.part == cube.part && n.nth == cube.nth;
                    all.iter().position(own)
                });
            let read = build.as_ref().map(|b| b.host(&solids, part).solid);
            let is_limb = |node: usize| {
                build.as_ref().is_some_and(|b| {
                    b.arms.contains(&Some(node)) || b.legs.iter().any(|l| l.boxes.contains(&node))
                })
            };
            homes.extend(named.or(read).map(|node| {
                let home = Home {
                    node,
                    named: named.is_some(),
                    limb: is_limb(node),
                };
                (part, home)
            }));
        }
        Baked {
            nodes: all,
            homes,
            views: Vec::new(),
        }
    }

    /// The boxes a frame shows; a hidden parent hides those below it.
    fn showing(&self, model: &dyn FrameModel) -> Showing {
        let mut shown = Showing::default();
        let mut last: Option<(&str, bool)> = None;
        for (i, node) in self.nodes.iter().enumerate() {
            let seen = match last {
                Some((name, seen)) if name == node.part => seen,
                // The root has no name.
                _ if node.part.is_empty() => model.root().visible,
                _ => model.part(&node.part).is_some_and(|p| p.visible),
            };
            last = Some((&node.part, seen));
            shown[i / 64] |= u64::from(seen) << (i % 64);
        }
        shown
    }

    /// What is known of the model while it shows these boxes, learnt when that is new; the same set gives the same view.
    fn view(&mut self, shown: Showing) -> &mut View {
        let Baked {
            nodes,
            homes,
            views,
        } = self;
        if let Some(at) = views.iter().rposition(|(set, _)| *set == shown) {
            views[at..].rotate_left(1);
        } else {
            if views.len() >= VIEWS {
                views.remove(0);
            }
            views.push((shown, View::new(nodes, homes, shown)));
        }
        let last = views.len() - 1;
        &mut views[last].1
    }

    fn draw(
        &mut self,
        mob: &Marked<'_>,
        model: &dyn FrameModel,
        draw: &mut dyn BlockEntityDrawContext,
    ) {
        let shown = self.showing(model);
        let View {
            frames,
            parts,
            places,
        } = self.view(shown);
        // What the frame hides or the model lacks is marked on the body, but for a leg of many.
        let shown = |fixed: &[Fixed]| {
            fixed
                .first()
                .is_some_and(|f| chain(model, &f.cube.part).is_some())
        };
        for mark in mob.seen.marks.iter().filter_map(|&raw| Mark::decode(raw)) {
            let part = PARTS[mark.part].0;
            let turns = if part.starts_with("leg_") { 1 } else { 2 };
            for (part, own) in [(part, true), ("torso", false)].into_iter().take(turns) {
                let Some(&host) = parts.get(part) else {
                    continue;
                };
                if is_astray(part, host.found) {
                    break;
                }
                let fixed = places
                    .entry((mark.part, own, mark.seed))
                    .or_insert_with(|| frames.fix(mark.part, host, !own, mark.seed));
                if shown(fixed) {
                    break;
                }
            }
        }
        let places = &*places;
        let find = |mark: Mark| {
            [true, false]
                .into_iter()
                .filter_map(|own| places.get(&(mark.part, own, mark.seed)))
                .map(Vec::as_slice)
                .find(|fixed| shown(fixed))
        };
        draw_fixed(draw, mob, find, |fixed| chain(model, &fixed.cube.part));
    }
}

impl View {
    fn new(nodes: &[Node], homes: &HashMap<&'static str, Home>, shown: Showing) -> View {
        let numbers: Vec<usize> = (0..nodes.len())
            .filter(|i| (shown[i / 64] >> (i % 64)) & 1 == 1)
            .collect();
        let solids: Vec<Solid> = numbers.iter().map(|&i| nodes[i].solid).collect();
        let solids = mob_shapes::grown(&solids);
        let cubes: Vec<Option<Cube>> = numbers
            .iter()
            .map(|&i| {
                let node = &nodes[i];
                node.sole.then(|| Cube {
                    part: node.part.clone(),
                    nth: node.nth,
                    skin: &mob_face::PERSON,
                    min: node.bounds.0,
                    max: node.bounds.1,
                    rest: node.rest.clone(),
                    planes: Vec::new(),
                })
            })
            .collect();
        let build = Build::new(&solids);
        let mut parts = HashMap::new();
        for (&part, home) in homes {
            let at = numbers.iter().position(|&i| i == home.node);
            let read = || Some(build.as_ref()?.host(&solids, part));
            let host = match at {
                Some(solid) if home.named => Some(mob_shapes::Host {
                    solid,
                    found: true,
                    foot: false,
                }),
                None if part != "torso" && (home.named || home.limb) => None,
                _ => read(),
            };
            let host = host.filter(|h| cubes.get(h.solid).is_some_and(Option::is_some));
            parts.extend(host.map(|host| (part, host)));
        }
        View {
            frames: Frames {
                solids,
                cubes,
                build,
                looks: HashMap::new(),
            },
            parts,
            places: HashMap::new(),
        }
    }
}

/// The marks on a kind of another mod that is drawn with a model.
struct ModLayer {
    kind: String,
}

impl EntityRenderLayer for ModLayer {
    fn submit(
        &self,
        entity: &EntityRenderState,
        model: Option<&dyn FrameModel>,
        draw: &mut dyn BlockEntityDrawContext,
        _stock: &mut dyn StockLayerDraw,
    ) -> Result<(), String> {
        let (Some(living), Some(model)) = (entity.living.as_ref(), model) else {
            return Ok(());
        };
        if living.death_time > 0.0 {
            return Ok(());
        }
        let Some(seen) = wounds_of(entity.id) else {
            return Ok(());
        };
        let mob = Marked {
            entity,
            living,
            seen: &seen,
            scale: living.scale,
        };
        let noted = MODELS
            .lock()
            .ok()
            .and_then(|g| g.as_ref().and_then(|m| m.get(&entity.id).cloned()));
        if let Some(Model::Game(at, baby)) = noted {
            if let Some(&(kind, shape)) = KINDS.get(at) {
                draw_on_model(kind, shape, baby, &mob, model, draw);
            }
            return Ok(());
        }
        let own = format!(
            "{}{}#main",
            self.kind,
            if living.is_baby { "_baby" } else { "" }
        );
        let layers = noted
            .into_iter()
            .filter_map(|m| {
                if let Model::Layer(layer) = m {
                    Some(layer)
                } else {
                    None
                }
            })
            .chain([own]);
        for layer in layers {
            let Ok(mut baked) = BAKED.lock() else {
                return Ok(());
            };
            match baked.get_or_insert_with(HashMap::new).get_mut(&layer) {
                Some(Some(found)) => {
                    found.draw(&mob, model, draw);
                    return Ok(());
                }
                Some(None) => {}
                None => {
                    if let Ok(mut wanted) = WANTED.lock() {
                        let wanted = wanted.get_or_insert_with(HashSet::new);
                        if wanted.len() < CACHE {
                            wanted.insert(layer);
                        }
                    }
                }
            }
        }
        Ok(())
    }
}

pub(super) fn register_layers(layers: &mut dyn EntityLayers) {
    forget(&BAKED);
    forget(&WANTED);
    forget(&KNOWN);
    forget(&MISSED);
    forget(&RESTS);
    forget(&FAILED);
    // What a mod's renderer draws is marked as it is drawn: a layer is given no model there.
    let kinds: Vec<String> = layers
        .entity_types()
        .iter()
        .filter(|k| modded(k) && layers.is_living(k) && !layers.has_mod_renderer(k))
        .cloned()
        .collect();
    for kind in kinds {
        if let Err(e) = layers.add(
            LayerTarget::Entity(kind.clone()),
            Arc::new(ModLayer { kind: kind.clone() }),
        ) {
            log::warn!("foundry: the {kind} wound layer was refused: {e}");
        }
    }
}

/// Bakes the models asked for since the last tick.
pub(super) fn client_tick(host: &mut dyn ClientHost) {
    let Some(wanted) = WANTED.lock().ok().and_then(|mut g| g.take()) else {
        return;
    };
    for layer in wanted {
        let found = host.bake_layer(&layer).map(|root| Baked::new(&root));
        insert(&BAKED, CACHE, layer, found);
    }
}

pub(super) fn clear() {
    forget(&MODELS);
}

// ---------------------------------------------------------------------------------------------
// Watching a renderer
// ---------------------------------------------------------------------------------------------

/// A box a renderer drew, in the body's frame.
#[derive(Clone, Debug, PartialEq)]
struct Drawn {
    solid: Solid,
    /// The first and the last draw call it took.
    calls: [usize; 2],
    /// The way down to its part in the model drawn, by the numbers of the children.
    path: Vec<usize>,
    /// Whether a turn about the model's x axis, and a step along its y axis, go against the body's.
    against: [bool; 2],
}

/// One leg of a model part tree, turned (radians) and lifted (texels).
#[derive(Clone, Debug, PartialEq)]
struct Edit {
    path: Vec<usize>,
    turn: f32,
    lift: f32,
}

/// What a limp does to each draw call.
#[derive(Clone, Debug, Default, PartialEq)]
struct Steps {
    calls: HashMap<usize, Vec<Op>>,
    /// To every other call.
    rest: Vec<Op>,
    edits: HashMap<usize, Vec<Edit>>,
}

enum Mode<'a> {
    /// Draws nothing.
    Look,
    Draw,
    Limp(&'a Steps),
}

/// Passes on what a renderer draws and notes its boxes.
struct Recorder<'a> {
    out: &'a mut dyn BlockEntityDrawContext,
    mode: Mode<'a>,
    /// From the renderer's frame to the body's.
    base: Affine,
    pose: Affine,
    stack: Vec<(Affine, usize)>,
    /// The pose as steps, kept for a limp alone.
    ops: Vec<Op>,
    calls: usize,
    quads: Vec<(usize, [[f32; 3]; 4])>,
    found: Vec<Drawn>,
}

fn apply(draw: &mut dyn BlockEntityDrawContext, op: Op) {
    match op {
        Op::Move(by) => draw.translate(by),
        Op::Turn(axis, degrees, pivot) => draw.rotate_about(axis, degrees, pivot),
        Op::Scale(by) => draw.scale(by),
    }
}

fn edit(part: &mut ModelPart, path: &[usize], by: &Edit) {
    let Some((&n, below)) = path.split_first() else {
        part.x_rot += by.turn;
        part.y += by.lift;
        return;
    };
    if let Some((_, child)) = part.children_mut().nth(n) {
        edit(child, below, by);
    }
}

impl<'a> Recorder<'a> {
    fn new(out: &'a mut dyn BlockEntityDrawContext, mode: Mode<'a>, base: Affine) -> Recorder<'a> {
        Recorder {
            out,
            mode,
            base,
            pose: Affine::NONE,
            stack: Vec::new(),
            ops: Vec::new(),
            calls: 0,
            quads: Vec::new(),
            found: Vec::new(),
        }
    }

    fn step(&mut self, op: Op) {
        self.pose = self.pose.then(op);
        match self.mode {
            Mode::Look => {}
            Mode::Draw => apply(&mut *self.out, op),
            Mode::Limp(_) => self.ops.push(op),
        }
    }

    /// Where the next call draws, in the body's frame.
    fn here(&self) -> Affine {
        let base = match self.mode {
            Mode::Limp(steps) => steps
                .of(self.calls)
                .iter()
                .fold(self.base, |at, op| at.then(*op)),
            _ => self.base,
        };
        base.of(&self.pose)
    }

    fn note(
        &mut self,
        solid: Option<Solid>,
        calls: [usize; 2],
        path: &[usize],
        against: [bool; 2],
    ) {
        if let Some(solid) = solid.filter(|_| self.found.len() < MAX_BOXES) {
            self.found.push(Drawn {
                solid,
                calls,
                path: path.to_vec(),
                against,
            });
        }
    }

    /// Quads that make no box are flat ones.
    fn flush(&mut self) {
        for (call, corners) in std::mem::take(&mut self.quads) {
            self.note(Solid::of_quad(corners), [call; 2], &[], [false; 2]);
        }
    }

    fn note_quad(&mut self, corners: [[f32; 3]; 4]) {
        let here = self.here();
        self.quads
            .push((self.calls, corners.map(|c| here.point(c))));
        if self.quads.len() < 6 {
            return;
        }
        let corners: Vec<[[f32; 3]; 4]> = self.quads.iter().map(|q| q.1).collect();
        if let Some(solid) = Solid::of_quads(&corners) {
            let calls = [self.quads[0].0, self.calls];
            self.quads.clear();
            self.note(Some(solid), calls, &[], [false; 2]);
        } else {
            let (call, corners) = self.quads.remove(0);
            self.note(Solid::of_quad(corners), [call; 2], &[], [false; 2]);
        }
    }

    fn tree(&mut self, part: &ModelPart, pose: &Affine, path: &mut Vec<usize>, against: [bool; 2]) {
        if !part.visible || path.len() > DEEPEST {
            return;
        }
        let here = stacked(pose, part);
        if !part.skip_draw {
            for bounds in boxes(part) {
                let (min, max) = blocks(&bounds);
                self.note(Solid::new(&here, min, max), [self.calls; 2], path, against);
            }
        }
        for (n, (_, child)) in part.children().enumerate() {
            path.push(n);
            self.tree(child, &here, path, against);
            path.pop();
        }
    }

    /// Makes one draw call, or gives the answer `nothing`.
    fn draw<R>(
        &mut self,
        nothing: R,
        call: impl FnOnce(&mut dyn BlockEntityDrawContext) -> R,
    ) -> R {
        let nth = self.calls;
        self.calls += 1;
        match self.mode {
            Mode::Look => nothing,
            Mode::Draw => call(&mut *self.out),
            Mode::Limp(steps) => {
                self.out.push();
                for &op in steps.of(nth).iter().chain(&self.ops) {
                    apply(&mut *self.out, op);
                }
                let answer = call(&mut *self.out);
                self.out.pop();
                answer
            }
        }
    }

    /// A state the renderer sets for what it draws next.
    fn set(&mut self, call: impl FnOnce(&mut dyn BlockEntityDrawContext)) {
        if !matches!(self.mode, Mode::Look) {
            call(&mut *self.out);
        }
    }

    /// The boxes, with every pose the renderer left behind taken back.
    fn finish(mut self) -> Vec<Drawn> {
        while !self.stack.is_empty() {
            self.pop();
        }
        self.flush();
        self.found
    }
}

impl BlockEntityDrawContext for Recorder<'_> {
    fn push(&mut self) {
        self.stack.push((self.pose, self.ops.len()));
        if matches!(self.mode, Mode::Draw) {
            self.out.push();
        }
    }

    fn pop(&mut self) {
        // The pose it was given is not the renderer's to take back.
        let Some((pose, ops)) = self.stack.pop() else {
            return;
        };
        self.pose = pose;
        self.ops.truncate(ops);
        if matches!(self.mode, Mode::Draw) {
            self.out.pop();
        }
    }

    fn translate(&mut self, by: [f32; 3]) {
        self.step(Op::Move(by));
    }

    fn rotate_about(&mut self, axis: [f32; 3], degrees: f32, pivot: [f32; 3]) {
        self.step(Op::Turn(axis, degrees, pivot));
    }

    fn scale(&mut self, by: [f32; 3]) {
        self.step(Op::Scale(by));
    }

    fn keep(&mut self) {
        self.set(|out| out.keep());
    }

    fn view(&self) -> &WorldRenderView<'_> {
        self.out.view()
    }

    fn partial(&self) -> f32 {
        self.out.partial()
    }

    fn game_time(&self) -> i64 {
        self.out.game_time()
    }

    fn animation_time(&self) -> f64 {
        self.out.animation_time()
    }

    fn light(&self) -> u32 {
        self.out.light()
    }

    fn set_light(&mut self, light: u32) {
        self.set(|out| out.set_light(light));
    }

    fn level_light(&mut self) {
        self.set(|out| out.level_light());
    }

    fn unlit(&mut self, on: bool) {
        self.set(|out| out.unlit(on));
    }

    fn crumbling_stage(&self) -> Option<u8> {
        self.out.crumbling_stage()
    }

    fn crumbling(&mut self, on: bool) {
        self.set(|out| out.crumbling(on));
    }

    fn quad(&mut self, sprite: &str, corners: [[f32; 3]; 4], uv: [f32; 4], tint: u32) -> bool {
        self.note_quad(corners);
        self.draw(true, |out| out.quad(sprite, corners, uv, tint))
    }

    fn textured_quad(
        &mut self,
        render_type: RenderTypeRef,
        corners: [[f32; 3]; 4],
        uv: [[f32; 2]; 4],
        tint: u32,
    ) -> bool {
        self.note_quad(corners);
        self.draw(true, |out| {
            out.textured_quad(render_type, corners, uv, tint)
        })
    }

    fn cube(
        &mut self,
        from: [f32; 3],
        to: [f32; 3],
        faces: [Option<CubeFace<'_>>; 6],
        tint: u32,
    ) -> bool {
        self.flush();
        if faces.iter().any(|f| f.is_some()) {
            let (min, max) = blocks(&(from, to));
            self.note(
                Solid::new(&self.here(), min, max),
                [self.calls; 2],
                &[],
                [false; 2],
            );
        }
        self.draw(true, |out| out.cube(from, to, faces, tint))
    }

    fn block(&mut self, state: BlockState) -> bool {
        self.flush();
        self.draw(true, |out| out.block(state))
    }

    fn item(
        &mut self,
        stack: &ItemStack,
        display: ItemDisplayContext,
        owner_yaw: Option<f32>,
        seed: i32,
    ) -> bool {
        self.flush();
        self.draw(true, |out| out.item(stack, display, owner_yaw, seed))
    }

    fn item_tinted(
        &mut self,
        stack: &ItemStack,
        display: ItemDisplayContext,
        owner_yaw: Option<f32>,
        seed: i32,
        argb: u32,
    ) -> bool {
        self.flush();
        self.draw(true, |out| {
            out.item_tinted(stack, display, owner_yaw, seed, argb)
        })
    }

    fn spin(&mut self, axis: [f32; 3], pivot: [f32; 3], degrees_per_tick: f32, phase: f32) {
        self.set(|out| out.spin(axis, pivot, degrees_per_tick, phase));
    }

    fn still(&mut self) {
        self.set(|out| out.still());
    }

    fn model(&mut self, model: ModelRef, tint: u32) -> Result<(), ModelError> {
        self.flush();
        self.draw(Ok(()), |out| out.model(model, tint))
    }

    fn terrain_model(
        &mut self,
        model: ModelRef,
        options: TerrainModelOptions<'_>,
    ) -> Result<(), ModelError> {
        self.flush();
        self.draw(Ok(()), |out| out.terrain_model(model, options))
    }

    fn text(
        &mut self,
        text: &Text,
        at: [f32; 2],
        color: u32,
        glowing: bool,
        outline: Option<u32>,
    ) -> Result<f32, TextFormError> {
        self.flush();
        let wide = self.out.text_width(text);
        self.draw(Ok(wide), |out| out.text(text, at, color, glowing, outline))
    }

    fn text_width(&self, text: &Text) -> f32 {
        self.out.text_width(text)
    }

    fn model_part(&mut self, part: &ModelPart, sprite: &str, tint: u32) -> bool {
        self.flush();
        let edits = match self.mode {
            Mode::Limp(steps) => steps.edits.get(&self.calls),
            _ => None,
        };
        let limping = edits.map(|edits| {
            let mut copy = part.clone();
            for by in edits {
                edit(&mut copy, &by.path, by);
            }
            copy
        });
        let part = limping.as_ref().unwrap_or(part);
        let here = self.here();
        let [x, y, z] = Affine::NONE_AXES.map(|v| here.vector(v));
        let mirrored = (0..3)
            .map(|i| x[i] * (y[(i + 1) % 3] * z[(i + 2) % 3] - y[(i + 2) % 3] * z[(i + 1) % 3]))
            .sum::<f32>()
            < 0.0;
        self.tree(
            part,
            &here,
            &mut Vec::new(),
            [(x[0] < 0.0) != mirrored, y[1] < 0.0],
        );
        self.draw(true, |out| out.model_part(part, sprite, tint))
    }

    fn instance_group(&mut self, group: InstanceGroupRef) -> Result<(), GroupError> {
        self.flush();
        self.draw(Ok(()), |out| out.instance_group(group))
    }

    fn prepared_item(&mut self, item: PreparedItemRef) -> Result<(), ModelError> {
        self.flush();
        self.draw(Ok(()), |out| out.prepared_item(item))
    }

    fn fluid_box(&mut self, stack: &FluidStack, bounds: [f32; 6], options: FluidBoxOptions) {
        self.flush();
        self.draw((), |out| out.fluid_box(stack, bounds, options));
    }

    fn block_entity(&mut self, entity: &SceneBlockEntity) -> Result<(), BlockEntityDrawRefusal> {
        self.flush();
        self.draw(Ok(()), |out| out.block_entity(entity))
    }
}

// ---------------------------------------------------------------------------------------------
// What is known of a kind
// ---------------------------------------------------------------------------------------------

/// The build of a kind with some number of boxes, learnt once.
#[derive(Clone, Debug)]
struct Known {
    /// For the log.
    kind: String,
    build: Build,
    /// How far forward each leg stands at rest.
    swings: Vec<f32>,
    frames: Frames,
    /// How many blocks sixteen texels of its marks are.
    unit: f32,
    places: HashMap<(usize, u8), Vec<Fixed>>,
}

/// How a kind stands at rest.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Rest {
    /// `None` when it draws no box.
    size: Option<Extent>,
    biped: bool,
    scale: f32,
}

impl Known {
    #[cfg(test)]
    fn new(solids: &[Solid], scale: f32) -> Option<Known> {
        Known::of(Build::new(solids)?, solids, scale)
    }

    fn of(build: Build, solids: &[Solid], scale: f32) -> Option<Known> {
        let mut sides = solids.get(build.body)?.half.map(|h| h * 32.0 / scale);
        sides.sort_by(f32::total_cmp);
        // On a body thinner than a wound the texels shrink with it.
        let unit = scale * (sides[1] / 4.0).clamp(0.2, 1.0);
        let cubes = solids
            .iter()
            .map(|solid| Some(cube_of_thin(solid, unit)))
            .collect();
        let swings = (0..build.legs.len())
            .map(|leg| build.swing(solids, leg).map_or(0.0, |s| s.1))
            .collect();
        Some(Known {
            kind: String::new(),
            swings,
            frames: Frames {
                solids: mob_shapes::grown(solids),
                cubes,
                build: Some(build.clone()),
                looks: HashMap::new(),
            },
            build,
            unit,
            places: HashMap::new(),
        })
    }

    /// Whether it walks on two pairs of legs.
    fn four_legged(&self) -> bool {
        [false, true]
            .iter()
            .all(|&left| self.build.leg(left, 0, 2) != self.build.leg(left, 1, 2))
    }

    fn draw(&mut self, mob: &Marked<'_>, solids: &[Solid], draw: &mut dyn BlockEntityDrawContext) {
        let Known {
            kind,
            build,
            frames,
            unit,
            places,
            ..
        } = self;
        for mark in mob.seen.marks.iter().filter_map(|&raw| Mark::decode(raw)) {
            places.entry((mark.part, mark.seed)).or_insert_with(|| {
                let part = PARTS[mark.part].0;
                let own = build.host(&frames.solids, part);
                if is_astray(part, own.found) {
                    log::debug!("foundry: {kind}: no {part}, its marks are not drawn");
                    return Vec::new();
                }
                let body = mob_shapes::Host {
                    solid: build.body,
                    found: false,
                    foot: false,
                };
                // A leg has its marks on itself alone.
                let hosts = if part.starts_with("leg_") {
                    vec![own]
                } else {
                    vec![own, body]
                };
                let found = hosts
                    .into_iter()
                    .map(|host| frames.fix(mark.part, host, false, mark.seed))
                    .find(|fixed| !fixed.is_empty())
                    .unwrap_or_default();
                if let Some(band) = found.first().and_then(|f| f.band) {
                    log::debug!("foundry: {kind}: a band for {part} is {band}");
                }
                found
            });
        }
        let (places, unit) = (&*places, *unit);
        draw_fixed(
            draw,
            mob,
            |mark| places.get(&(mark.part, mark.seed)).map(Vec::as_slice),
            |fixed| Some(vec![pose_of(solids.get(fixed.solid)?, &fixed.cube, unit)]),
        );
    }
}

impl Steps {
    fn of(&self, call: usize) -> &[Op] {
        self.calls.get(&call).unwrap_or(&self.rest)
    }

    /// The limp `code` of a four-legged mob: as [`limp::posed`] poses one, on the boxes it drew.
    fn new(
        found: &[Drawn],
        known: &Known,
        code: u8,
        living: &LivingRenderState,
        scale: f32,
    ) -> Option<Steps> {
        let build = &known.build;
        if code == 0 || !known.four_legged() {
            return None;
        }
        let solids: Vec<Solid> = found.iter().map(|d| d.solid).collect();
        let (pos, speed) = (living.walk_animation_pos, living.walk_animation_speed);
        let dip = limp::quad_dip(code, pos, speed);
        let mut moves = vec![(0.0_f32, 0.0_f32, [0.0_f32; 3]); build.legs.len()];
        for nth in 0..4 {
            let Some(leg) = build.leg(nth % 2 == 0, nth / 2, 2) else {
                continue;
            };
            let Some((hip, angle)) = build.swing(&solids, leg) else {
                continue;
            };
            let swung = angle - known.swings.get(leg).copied().unwrap_or(0.0);
            let (left, up) = limp::quad_leg(swung, 0.0, limp::amount(code, nth), speed, 0.0);
            if let Some(to) = moves.get_mut(leg) {
                *to = (swung - left, -up, hip);
            }
        }
        let owner = |solid: usize| build.legs.iter().position(|l| l.boxes.contains(&solid));
        let mut groups: std::collections::BTreeMap<[usize; 2], Vec<usize>> =
            std::collections::BTreeMap::new();
        for (i, drawn) in found.iter().enumerate() {
            groups.entry(drawn.calls).or_default().push(i);
        }
        let (texel, turn) = (scale / 16.0, living.body_rot);
        let mut steps = Steps {
            rest: vec![Op::Move([0.0, -dip * texel, 0.0])],
            ..Steps::default()
        };
        for (calls, solids) in groups {
            let owners: Vec<Option<usize>> = solids.iter().map(|&i| owner(i)).collect();
            if let Some(leg) = owners[0].filter(|_| owners.iter().all(|o| *o == owners[0])) {
                let (by, lift, hip) = moves[leg];
                let ops = [
                    Op::Turn(UP, -turn, [0.0; 3]),
                    Op::Move([0.0, lift * texel, 0.0]),
                    Op::Turn([1.0, 0.0, 0.0], by.to_degrees(), hip),
                    Op::Turn(UP, turn, [0.0; 3]),
                ];
                steps
                    .calls
                    .extend((calls[0]..=calls[1]).map(|call| (call, ops.to_vec())));
                continue;
            }
            for (leg, &(by, lift, _)) in moves.iter().enumerate() {
                let own: Vec<&Drawn> = solids
                    .iter()
                    .filter(|&&i| owner(i) == Some(leg))
                    .map(|&i| &found[i])
                    .collect();
                let Some(first) = own.first() else { continue };
                let shared = (0..=first.path.len())
                    .rev()
                    .find(|&n| own.iter().all(|d| d.path.starts_with(&first.path[..n])))
                    .unwrap_or(0);
                let path = &first.path[..shared];
                // The part must hold this leg alone.
                if solids
                    .iter()
                    .any(|&i| owner(i) != Some(leg) && found[i].path.starts_with(path))
                {
                    continue;
                }
                let [turned, down] = first.against;
                let up = lift + dip;
                let by = Edit {
                    path: path.to_vec(),
                    turn: if turned { -by } else { by },
                    lift: if down { -up } else { up },
                };
                steps.edits.entry(calls[0]).or_default().push(by);
            }
        }
        Some(steps)
    }
}

/// The ages a kind is looked at: what flaps or swings by itself is in another place at most of them.
const AGES: [f32; 5] = [40.0, 47.0, 57.0, 71.0, 92.0];

/// The state of a mob that stands still and looks ahead.
fn at_rest(entity: &EntityRenderState) -> EntityRenderState {
    let mut state = entity.clone();
    if let Some(living) = &mut state.living {
        // Some renderers turn by the yaw, which runs ahead of the body.
        (state.yaw, state.pitch) = (living.body_rot, 0.0);
        (living.y_rot, living.x_rot, living.death_time) = (0.0, 0.0, 0.0);
        (living.walk_animation_pos, living.walk_animation_speed) = (0.0, 0.0);
        (living.has_red_overlay, living.is_upside_down) = (false, false);
        (living.pose, living.bed_orientation) = (Pose::Standing, None);
    }
    state
}

fn aged(state: &EntityRenderState, age: f32) -> EntityRenderState {
    let mut state = state.clone();
    (state.age, state.partial) = (age, 0.0);
    state
}

/// Everything a mob of another mod's renderer is, for one draw.
struct Subject<'a> {
    kind: &'a str,
    inner: &'a dyn EntityRenderer,
    entity: &'a EntityRenderState,
    living: &'a LivingRenderState,
    scale: f32,
}

impl Subject<'_> {
    /// The boxes its renderer would draw for `state`, without drawing them.
    fn look(&self, state: &EntityRenderState, draw: &mut dyn BlockEntityDrawContext) -> Vec<Drawn> {
        let base = Affine::NONE.then(Op::Turn(UP, self.living.body_rot, [0.0; 3]));
        let mut look = Recorder::new(draw, Mode::Look, base);
        match self.inner.submit(state, &mut look) {
            Ok(()) => look.finish(),
            Err(_) => Vec::new(),
        }
    }

    /// Reads the kind off some poses of a mob.
    fn learn(
        &self,
        states: impl Iterator<Item = EntityRenderState>,
        draw: &mut dyn BlockEntityDrawContext,
    ) -> Rest {
        let mut poses: Vec<Vec<Solid>> = states
            .map(|state| self.look(&state, draw).iter().map(|d| d.solid).collect())
            .collect();
        let found = Build::agreed(&poses);
        let (solids, build) = match found {
            Some((nth, build)) => (poses.swap_remove(nth), Some(build)),
            None => (Vec::new(), None),
        };
        if let Some(build) = build
            .as_ref()
            .filter(|_| log::log_enabled!(log::Level::Debug))
        {
            // For a picture that shows a mark in the wrong place: what was decided, never the shape itself.
            log::debug!("foundry: {}: {}", self.kind, build.told(solids.len()));
        }
        let known = build.and_then(|b| Known::of(b, &solids, self.scale));
        let rest = Rest {
            size: known.as_ref().map(|k| k.build.size(&solids)),
            biped: known.as_ref().is_some_and(|k| k.build.is_biped()),
            scale: self.scale,
        };
        if let Some(mut known) = known {
            known.kind = self.kind.to_owned();
            insert(
                &KNOWN,
                CACHE,
                (self.kind.to_owned(), self.living.is_baby, solids.len()),
                known,
            );
        }
        rest
    }

    fn rest(&self, draw: &mut dyn BlockEntityDrawContext) -> Rest {
        let key = (self.kind.to_owned(), self.living.is_baby);
        if let Some(rest) = RESTS
            .lock()
            .ok()
            .and_then(|g| g.as_ref().and_then(|m| m.get(&key).copied()))
        {
            return rest;
        }
        self.learn_rest(draw)
    }

    fn learn_rest(&self, draw: &mut dyn BlockEntityDrawContext) -> Rest {
        let rest = at_rest(self.entity);
        let rest = self.learn(AGES.iter().map(|&age| aged(&rest, age)), draw);
        // A renderer may draw nothing until its model is there.
        if rest.size.is_some() {
            let key = (self.kind.to_owned(), self.living.is_baby);
            insert(&RESTS, CACHE, key, rest);
        }
        rest
    }

    /// Runs `f` on what is known of the kind with `count` boxes, learning it when that is new.
    fn known<R>(
        &self,
        count: usize,
        state: &EntityRenderState,
        draw: &mut dyn BlockEntityDrawContext,
        f: impl FnOnce(&mut Known, &mut dyn BlockEntityDrawContext) -> R,
    ) -> Option<R> {
        let key = (self.kind.to_owned(), self.living.is_baby, count);
        let new = |key: &(String, bool, usize)| {
            KNOWN
                .lock()
                .is_ok_and(|g| !g.as_ref().is_some_and(|m| m.contains_key(key)))
        };
        if count == 0 {
            return None;
        }
        if new(&key) {
            let missed = MISSED.lock();
            if missed.is_ok_and(|g| g.as_ref().is_some_and(|m| m.contains_key(&key))) {
                return None;
            }
            self.learn_rest(draw);
        }
        // It draws another number of boxes than at rest.
        if new(&key) {
            let ages = AGES.iter().map(|&age| aged(state, age));
            self.learn(std::iter::once(state.clone()).chain(ages), draw);
            if new(&key) {
                insert(&MISSED, MISSES, key, ());
                return None;
            }
        }
        let mut guard = KNOWN.lock().ok()?;
        Some(f(guard.as_mut()?.get_mut(&key)?, draw))
    }
}

/// What shows on a mob this frame beyond its own mod's drawing.
#[derive(Clone, Debug, Default, PartialEq)]
struct Effects {
    wounds: Option<MobWound>,
    limp: u8,
    lying: bool,
    bones: bool,
    /// Blocks ahead.
    lunge: f32,
}

impl Effects {
    fn of(entity: &EntityRenderState, living: &LivingRenderState) -> Effects {
        let id = entity.id;
        let (pos, speed) = (living.walk_animation_pos, living.walk_animation_speed);
        let walks = pos.is_finite() && speed.is_finite() && speed > 0.0;
        Effects {
            wounds: if living.death_time > 0.0 {
                None
            } else {
                wounds_of(id).filter(|w| !w.marks.is_empty())
            },
            limp: if walks { limp::code_of(id) } else { 0 },
            lying: matches!(living.pose, Pose::Sleeping)
                && living.bed_orientation.is_none()
                && lying_client::is_down(id),
            bones: lying_client::corpse_stage(id) == Some(2),
            lunge: action_poses::lunging(id, entity.age).unwrap_or(0.0),
        }
    }
}

/// Draws a mob through its mod's renderer with the effects on it.
fn submit_with(
    mob: &Subject<'_>,
    effects: &Effects,
    draw: &mut dyn BlockEntityDrawContext,
) -> Result<(), String> {
    let Subject {
        inner,
        entity,
        living,
        scale,
        ..
    } = *mob;
    let still = [0.0; 3];
    let (to, from) = (
        Op::Turn(UP, -living.body_rot, still),
        Op::Turn(UP, living.body_rot, still),
    );
    let mut lead = Vec::new();
    if effects.lying || effects.bones {
        let rest = mob.rest(draw);
        let [width, height] = entity.size;
        let size = rest.size.map_or(
            Extent {
                width,
                height,
                length: width,
                middle: height / 2.0,
                flank: width / 2.0,
            },
            |s| {
                let grown = scale / rest.scale;
                Extent {
                    width: s.width * grown,
                    height: s.height * grown,
                    length: s.length * grown,
                    middle: s.middle * grown,
                    flank: s.flank * grown,
                }
            },
        );
        lying_client::note(entity.id, Some((size.width, size.height)));
        if effects.bones {
            draw.push();
            apply(draw, to);
            let length = rest.size.map(|_| size.length);
            lying_client::draw_animal_skeleton(draw, size.width, size.height, length, rest.biped);
            draw.pop();
            return Ok(());
        }
        lead.extend([
            to,
            Op::Move([-size.middle, size.flank, 0.0]),
            Op::Turn([0.0, 0.0, 1.0], -90.0, still),
            from,
        ]);
    } else if effects.lunge != 0.0 {
        lead.extend([to, Op::Move([0.0, 0.0, effects.lunge * scale]), from]);
    }
    let mut awake = None;
    let state = if effects.lying {
        // A renderer that lays its sleepers down itself would turn it twice.
        let mut state = entity.clone();
        if let Some(living) = &mut state.living {
            (living.pose, living.bed_orientation) = (Pose::Standing, None);
        }
        &*awake.insert(state)
    } else {
        entity
    };
    let steps = if effects.limp != 0 && !effects.lying {
        let found = mob.look(state, draw);
        mob.known(found.len(), state, draw, |known, _| {
            Steps::new(&found, known, effects.limp, living, scale)
        })
        .flatten()
    } else {
        None
    };
    let light = effects.wounds.is_some().then(|| draw.light());
    let base = lead
        .iter()
        .fold(Affine::NONE.then(from), |at, op| at.then(*op));
    draw.push();
    for &op in &lead {
        apply(draw, op);
    }
    let mut watch = Recorder::new(
        &mut *draw,
        steps.as_ref().map_or(Mode::Draw, Mode::Limp),
        base,
    );
    let answer = inner.submit(state, &mut watch);
    let found = watch.finish();
    draw.pop();
    answer?;
    let (Some(seen), Some(light)) = (&effects.wounds, light) else {
        return Ok(());
    };
    draw.set_light(light);
    draw.unlit(false);
    draw.crumbling(false);
    draw.still();
    let solids: Vec<Solid> = found.iter().map(|d| d.solid).collect();
    draw.push();
    apply(draw, to);
    let marked = mob.known(solids.len(), state, draw, |known, draw| {
        let marked = Marked {
            entity,
            living,
            seen,
            scale: known.unit,
        };
        known.draw(&marked, &solids, draw);
    });
    draw.pop();
    if marked.is_none() && !effects.lying {
        drip_from_middle(entity, seen);
    }
    Ok(())
}

/// Another mod's renderer, with the effects of our wounds on what it draws.
struct Watched {
    kind: String,
    inner: Arc<dyn EntityRenderer>,
}

impl EntityRenderer for Watched {
    fn submit(
        &self,
        entity: &EntityRenderState,
        draw: &mut dyn BlockEntityDrawContext,
    ) -> Result<(), String> {
        let Some(living) = entity.living.as_ref().filter(|l| l.body_rot.is_finite()) else {
            return self.inner.submit(entity, draw);
        };
        let effects = Effects::of(entity, living);
        if effects == Effects::default() || has_failed(&self.kind) {
            return self.inner.submit(entity, draw);
        }
        let scale = if living.scale.is_finite() {
            living.scale.clamp(0.01, 64.0)
        } else {
            1.0
        };
        let mob = Subject {
            kind: &self.kind,
            inner: &*self.inner,
            entity,
            living,
            scale,
        };
        guarded(&self.kind, || submit_with(&mob, &effects, draw))
    }
}

fn has_failed(kind: &str) -> bool {
    FAILED
        .lock()
        .is_ok_and(|g| g.as_ref().is_some_and(|k| k.contains(kind)))
}

/// Runs our drawing; a panic in it ends the effects on the kind and not the renderer, whose mod would be blamed.
fn guarded(kind: &str, draw: impl FnOnce() -> Result<(), String>) -> Result<(), String> {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(draw)).unwrap_or_else(|_| {
        // What it was changing may be half done.
        KNOWN.clear_poison();
        forget(&KNOWN);
        if let Ok(mut failed) = FAILED.lock() {
            failed
                .get_or_insert_with(HashSet::new)
                .insert(kind.to_owned());
        }
        log::error!("foundry: drawing the effects on {kind} panicked; it is drawn without them");
        Err("Foundry's effects on it panicked".to_owned())
    })
}

/// Wraps the renderers one mod registers, and keeps their kinds.
struct Watcher<'a> {
    edits: &'a mut dyn EntityRenderers,
    kinds: Vec<String>,
}

impl EntityRenderers for Watcher<'_> {
    fn register(&mut self, entity_type: String, renderer: Arc<dyn EntityRenderer>) {
        if !draws(&entity_type) {
            return self.edits.register(entity_type, renderer);
        }
        self.kinds.push(entity_type.clone());
        self.edits.register(
            entity_type.clone(),
            Arc::new(Watched {
                kind: entity_type,
                inner: renderer,
            }),
        );
    }
}

/// Runs one mod's `register_entity_renderers` and watches what its renderers draw (`src/mixins/mob_renderers.rs`).
pub fn watch_renderers(
    edits: &mut dyn EntityRenderers,
    listen: &mut dyn FnMut(&mut dyn EntityRenderers) -> bool,
) -> bool {
    let mut watcher = Watcher {
        edits,
        kinds: Vec::new(),
    };
    let kept = listen(&mut watcher);
    // The game drops all a mod registered when its listener fails.
    if kept {
        if let Ok(mut guard) = DRAWN.lock() {
            guard.get_or_insert_with(HashSet::new).extend(watcher.kinds);
        }
    }
    kept
}

/// Whether a mod's renderer draws the kind and we watch it.
pub(in crate::engine) fn draws_itself(kind: &str) -> bool {
    DRAWN
        .lock()
        .is_ok_and(|g| g.as_ref().is_some_and(|k| k.contains(kind)))
}

#[cfg(test)]
mod tests;
