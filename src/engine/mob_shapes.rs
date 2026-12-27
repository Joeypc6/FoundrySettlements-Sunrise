//! The build of a mob no table knows, read off the boxes it is drawn with: which one is the body, the head, a leg.
//!
//! Everything here is in the body's own frame, in blocks: x to the animal's left, y up, z the way it faces.

/// The most boxes of one mob that are looked at.
pub(super) const MAX_BOXES: usize = 256;
/// A box larger or farther off than this many blocks is no part of a mob.
const LARGEST: f32 = 64.0;
/// A side shorter than this is none.
const TINY: f32 = 1e-4;
/// A flat box counts as a hundredth of a texel thick.
const THIN: f32 = 0.005 / 16.0;

type V3 = [f32; 3];

fn add(a: V3, b: V3) -> V3 {
    std::array::from_fn(|i| a[i] + b[i])
}

fn sub(a: V3, b: V3) -> V3 {
    std::array::from_fn(|i| a[i] - b[i])
}

fn times(a: V3, by: f32) -> V3 {
    a.map(|v| v * by)
}

fn dot(a: V3, b: V3) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn cross(a: V3, b: V3) -> V3 {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn length(a: V3) -> f32 {
    dot(a, a).sqrt()
}

/// How often boxes were held against each other or a face was looked at: what learning a mob costs.
#[cfg(test)]
pub(super) mod work {
    thread_local!(static DONE: std::cell::Cell<u64> = const { std::cell::Cell::new(0) });

    pub fn note() {
        DONE.set(DONE.get() + 1);
    }

    pub fn of<R>(f: impl FnOnce() -> R) -> (R, u64) {
        let from = DONE.get();
        let answer = f();
        (answer, DONE.get() - from)
    }
}

/// One step of a pose stack.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Op {
    Move(V3),
    /// About an axis, by degrees, through a point.
    Turn(V3, f32, V3),
    Scale(V3),
}

/// What a pose stack does to a point.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Affine {
    /// Where the three axes go.
    axes: [V3; 3],
    at: V3,
}

impl Affine {
    pub const NONE_AXES: [V3; 3] = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
    pub const NONE: Affine = Affine {
        axes: Affine::NONE_AXES,
        at: [0.0; 3],
    };

    pub fn vector(&self, v: V3) -> V3 {
        std::array::from_fn(|i| (0..3).map(|k| self.axes[k][i] * v[k]).sum())
    }

    pub fn point(&self, p: V3) -> V3 {
        add(self.vector(p), self.at)
    }

    /// `inner` first, then this one.
    pub fn of(&self, inner: &Affine) -> Affine {
        Affine {
            axes: inner.axes.map(|a| self.vector(a)),
            at: self.point(inner.at),
        }
    }

    pub fn then(&self, op: Op) -> Affine {
        match op {
            Op::Move(by) => Affine {
                at: self.point(by),
                ..*self
            },
            Op::Scale(by) => Affine {
                axes: std::array::from_fn(|k| times(self.axes[k], by[k])),
                at: self.at,
            },
            Op::Turn(axis, degrees, pivot) => {
                let long = length(axis);
                if long < TINY {
                    return *self;
                }
                let (n, (s, c)) = (times(axis, 1.0 / long), degrees.to_radians().sin_cos());
                let turned = |v: V3| {
                    add(
                        add(times(v, c), times(cross(n, v), s)),
                        times(n, dot(n, v) * (1.0 - c)),
                    )
                };
                let turn = Affine {
                    axes: Affine::NONE.axes.map(turned),
                    at: sub(pivot, turned(pivot)),
                };
                self.of(&turn)
            }
        }
    }
}

/// One drawn box: its middle, the ways its sides run (right-handed) and half their lengths.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Solid {
    pub at: V3,
    pub axes: [V3; 3],
    pub half: V3,
}

impl Solid {
    /// The box `min` to `max` under a pose; `None` for a point, a line or numbers that are none.
    pub fn new(pose: &Affine, min: V3, max: V3) -> Option<Solid> {
        let half: V3 = std::array::from_fn(|i| (max[i] - min[i]).abs() / 2.0);
        let sides = std::array::from_fn(|i| {
            let mut side = [0.0; 3];
            side[i] = half[i];
            pose.vector(side)
        });
        Solid::of(pose.point(times(add(min, max), 0.5)), sides)
    }

    /// The box round `at` whose sides reach out by `sides`.
    pub fn of(at: V3, sides: [V3; 3]) -> Option<Solid> {
        let half = sides.map(length);
        if !half
            .iter()
            .chain(&at)
            .all(|v| v.is_finite() && v.abs() < LARGEST)
        {
            return None;
        }
        let d = (0..3)
            .min_by(|&a, &b| half[a].total_cmp(&half[b]))
            .unwrap_or(0);
        let (e, f) = ((d + 1) % 3, (d + 2) % 3);
        if half[e] < TINY || half[f] < TINY {
            return None;
        }
        let one = times(sides[e], 1.0 / half[e]);
        let two = sub(sides[f], times(one, dot(sides[f], one)));
        let long = length(two);
        if long < TINY {
            return None;
        }
        let two = times(two, 1.0 / long);
        let mut axes = [[0.0; 3]; 3];
        (axes[e], axes[f], axes[d]) = (one, two, cross(one, two));
        Some(Solid { at, axes, half })
    }

    /// The box six quads make, each quad's corners in order round it.
    pub fn of_quads(quads: &[[V3; 4]]) -> Option<Solid> {
        let &[a, b, _, d] = quads.first()?;
        if quads.len() != 6 {
            return None;
        }
        let (u, w) = (times(sub(b, a), 0.5), times(sub(d, a), 0.5));
        let normal = cross(u, w);
        let long = length(normal);
        if !long.is_finite() || long < TINY * TINY {
            return None;
        }
        let normal = times(normal, 1.0 / long);
        let deep = quads
            .iter()
            .flatten()
            .map(|p| dot(sub(*p, a), normal))
            .max_by(|a, b| a.abs().total_cmp(&b.abs()))?;
        let side = times(normal, deep / 2.0);
        let middle = add(add(a, side), add(u, w));
        let near = 1e-3 + 0.02 * length(u).min(length(w));
        let corner = |p: &V3| {
            [-1.0, 1.0].iter().any(|i| {
                [-1.0, 1.0].iter().any(|j| {
                    [-1.0, 1.0].iter().any(|k| {
                        let at = add(
                            add(middle, times(u, *i)),
                            add(times(w, *j), times(side, *k)),
                        );
                        length(sub(at, *p)) < near
                    })
                })
            })
        };
        if deep.abs() < TINY || !quads.iter().flatten().all(corner) {
            return None;
        }
        Solid::of(middle, [u, w, side])
    }

    /// A quad on its own, as a box without thickness.
    pub fn of_quad([a, b, c, d]: [V3; 4]) -> Option<Solid> {
        Solid::of(
            times(add(a, c), 0.5),
            [times(sub(b, a), 0.5), times(sub(d, a), 0.5), [0.0; 3]],
        )
    }

    /// How far it reaches from its middle along an axis of the body.
    pub fn reach(&self, axis: usize) -> f32 {
        (0..3)
            .map(|i| self.axes[i][axis].abs() * self.half[i])
            .sum()
    }

    pub fn low(&self, axis: usize) -> f32 {
        self.at[axis] - self.reach(axis)
    }

    pub fn high(&self, axis: usize) -> f32 {
        self.at[axis] + self.reach(axis)
    }

    pub fn volume(&self) -> f32 {
        self.half.iter().map(|h| 2.0 * h.max(THIN)).product()
    }

    /// The middles of its two ends, the upper one first.
    fn ends(&self) -> [V3; 2] {
        let long = (0..3)
            .max_by(|&a, &b| self.half[a].total_cmp(&self.half[b]))
            .unwrap_or(1);
        let out = times(self.axes[long], self.half[long]);
        let out = if out[1] < 0.0 { times(out, -1.0) } else { out };
        [add(self.at, out), sub(self.at, out)]
    }

    fn sides(&self) -> [f32; 3] {
        let mut half = self.half;
        half.sort_by(f32::total_cmp);
        half
    }

    /// Whether it is about as thick one way as the other.
    fn is_rod(&self) -> bool {
        let [thin, wide, _] = self.sides();
        wide <= 2.5 * thin.max(THIN)
    }

    /// Whether it is a long and narrow plate.
    fn is_strip(&self) -> bool {
        let [_, wide, long] = self.sides();
        !self.is_rod() && wide <= 0.4 * long
    }

    fn thickness(&self) -> f32 {
        self.half[0].min(self.half[1]).min(self.half[2]).max(THIN)
    }

    /// Whether it reaches more than `by` into another box; a negative `by` allows a gap.
    pub fn sunk(&self, other: &Solid, by: f32) -> bool {
        #[cfg(test)]
        work::note();
        let off = sub(other.at, self.at);
        let along = |s: &Solid, way: V3| {
            (0..3)
                .map(|i| dot(s.axes[i], way).abs() * s.half[i])
                .sum::<f32>()
        };
        let meets = |way: V3| dot(off, way).abs() + by < along(self, way) + along(other, way);
        self.axes.iter().chain(&other.axes).all(|a| meets(*a))
            && self.axes.iter().all(|a| {
                other.axes.iter().all(|b| {
                    let way = cross(*a, *b);
                    let long = length(way);
                    long < 0.01 || meets(times(way, 1.0 / long))
                })
            })
    }

    /// Whether the way from one point to another meets it.
    pub fn crosses(&self, from: V3, to: V3) -> bool {
        #[cfg(test)]
        work::note();
        let (off, way) = (sub(from, self.at), sub(to, from));
        let mut span = [0.0_f32, 1.0_f32];
        for (axis, half) in self.axes.iter().zip(self.half) {
            let (at, by) = (dot(off, *axis), dot(way, *axis));
            if by.abs() < 1e-7 {
                if at.abs() > half {
                    return false;
                }
                continue;
            }
            let [a, b] = [(-half - at) / by, (half - at) / by];
            span = [span[0].max(a.min(b)), span[1].min(a.max(b))];
        }
        span[0] <= span[1]
    }

    /// How much of the smaller of two boxes lies in the other one.
    fn shared(&self, other: &Solid) -> f32 {
        if !self.sunk(other, 0.0) {
            return 0.0;
        }
        const STEPS: [f32; 5] = [-0.8, -0.4, 0.0, 0.4, 0.8];
        let (small, large) = if self.volume() < other.volume() {
            (self, other)
        } else {
            (other, self)
        };
        let mut inside = 0;
        for i in STEPS {
            for j in STEPS {
                for k in STEPS {
                    let p = small.corner([i, j, k]);
                    inside += usize::from(large.crosses(p, p));
                }
            }
        }
        inside as f32 / 125.0
    }

    /// The point `at` halves of its sides from its middle.
    fn corner(&self, at: V3) -> V3 {
        (0..3).fold(self.at, |p, k| {
            add(p, times(self.axes[k], at[k] * self.half[k]))
        })
    }

    /// How far it reaches along the axes of `frame` from the middle of that, of what lies between two heights on one of them.
    pub fn extent(&self, frame: &Solid, slab: Option<(usize, [f32; 2])>) -> Option<[V3; 2]> {
        #[cfg(test)]
        work::note();
        let sides = [-1.0_f32, 1.0];
        let seen = |p: V3| frame.axes.map(|a| dot(sub(p, frame.at), a));
        let mut points = Vec::new();
        for k in 0..3 {
            for i in sides {
                for j in sides {
                    let end = |s: f32| {
                        let mut at = [s; 3];
                        (at[(k + 1) % 3], at[(k + 2) % 3]) = (i, j);
                        seen(self.corner(at))
                    };
                    let [a, b] = [end(-1.0), end(1.0)];
                    let Some((long, [low, high])) = slab else {
                        points.extend([a, b]);
                        continue;
                    };
                    let within = |p: &V3| p[long] > low - 1e-5 && p[long] < high + 1e-5;
                    points.extend([a, b].into_iter().filter(within));
                    let by = b[long] - a[long];
                    for at in [low, high] {
                        let t = (at - a[long]) / by;
                        if by.abs() > 1e-6 && (0.0..=1.0).contains(&t) {
                            points.push(add(a, times(sub(b, a), t)));
                        }
                    }
                }
            }
        }
        let first = *points.first()?;
        Some(points.iter().fold([first; 2], |[low, high], p| {
            [
                std::array::from_fn(|i| low[i].min(p[i])),
                std::array::from_fn(|i| high[i].max(p[i])),
            ]
        }))
    }

    /// How far a point is from it.
    fn gap(&self, p: V3) -> f32 {
        let off = sub(p, self.at);
        length(std::array::from_fn(|k| {
            (dot(off, self.axes[k]).abs() - self.half[k]).max(0.0)
        }))
    }

    /// The end of it that is nearer to another box, and how near.
    fn hung(&self, on: &Solid) -> (V3, f32) {
        let [a, b] = self.ends().map(|p| (p, on.gap(p)));
        if b.1 < a.1 { b } else { a }
    }

    /// The half of it that is further out from the middle line of the body.
    fn outer(&self) -> Solid {
        let out = |k: usize| self.axes[k][0] * self.half[k];
        let long = (0..3)
            .max_by(|&a, &b| out(a).abs().total_cmp(&out(b).abs()))
            .unwrap_or(0);
        let mut half = *self;
        half.half[long] /= 2.0;
        let by = if (out(long) < 0.0) == (self.at[0] < 0.0) {
            half.half[long]
        } else {
            -half.half[long]
        };
        half.at = add(self.at, times(self.axes[long], by));
        half
    }

    /// How far the middle lines of two boxes are apart where an end of one is nearest to the other.
    fn apart(&self, other: &Solid) -> f32 {
        if self.crosses(other.at, other.at) || other.crosses(self.at, self.at) {
            return 0.0;
        }
        let near = |a: &Solid, b: &Solid| {
            let [low, high] = b.ends();
            let along = sub(high, low);
            let square = dot(along, along).max(TINY * TINY);
            a.ends()
                .map(|p| {
                    let t = (dot(sub(p, low), along) / square).clamp(0.0, 1.0);
                    length(sub(p, add(low, times(along, t))))
                })
                .into_iter()
                .fold(f32::MAX, f32::min)
        };
        near(self, other).min(near(other, self))
    }

    /// Whether it is a slab that lies flat on a side of another box, at most `thick` times as thick as it is wide.
    fn lies_on(&self, other: &Solid, thick: f32) -> bool {
        const STEPS: [f32; 5] = [-0.8, -0.4, 0.0, 0.4, 0.8];
        let thin = (0..3)
            .min_by(|&a, &b| self.half[a].total_cmp(&self.half[b]))
            .unwrap_or(1);
        let (e, f) = ((thin + 1) % 3, (thin + 2) % 3);
        if self.half[thin] > thick * self.half[e].min(self.half[f]) {
            return false;
        }
        let way = times(self.axes[thin], self.half[thin] + 2.0 * SLIGHT);
        [way, times(way, -1.0)].iter().any(|way| {
            let on = STEPS
                .iter()
                .flat_map(|&i| STEPS.map(|j| (i, j)))
                .filter(|&(i, j)| {
                    let mut at = [0.0; 3];
                    (at[e], at[f]) = (i, j);
                    let p = add(self.corner(at), *way);
                    other.crosses(p, p)
                })
                .count();
            on >= 15
        })
    }

    /// Whether it is a raised part of the back of `trunk`: a slab or a low hump on top of `other`, as wide as counts.
    fn raises(&self, other: &Solid, trunk: &Solid) -> bool {
        let thin = (0..3)
            .min_by(|&a, &b| self.half[a].total_cmp(&self.half[b]))
            .unwrap_or(1);
        let level = self.axes[thin][1].abs() > 0.7 && self.at[1] > other.at[1];
        let wide = self.reach(0) * self.reach(2);
        level && wide > 0.03 * trunk.reach(0) * trunk.reach(2) && self.lies_on(other, 0.6)
    }

    /// Whether two pieces of a limb hang together: the middle line of one meets the other.
    fn joins(&self, other: &Solid) -> bool {
        #[cfg(test)]
        work::note();
        let reach = self.thickness().max(other.thickness()) * 1.1 + 0.003;
        let near = |a: &Solid, b: &Solid| {
            let ([from, to], [low, high]) = (a.ends(), b.ends());
            let along = sub(high, low);
            let square = dot(along, along).max(TINY * TINY);
            (0..=4).any(|n| {
                let p = add(from, times(sub(to, from), n as f32 / 4.0));
                let t = (dot(sub(p, low), along) / square).clamp(0.0, 1.0);
                length(sub(p, add(low, times(along, t)))) < reach
            })
        };
        near(self, other) || near(other, self)
    }
}

/// A leg and the boxes it is made of, from the hip down.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Leg {
    pub left: bool,
    pub boxes: Vec<usize>,
    z: f32,
}

/// The parts of a mob by the numbers of their boxes.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Build {
    pub body: usize,
    pub thorax: Option<usize>,
    pub neck: Option<usize>,
    pub head: Option<usize>,
    pub snout: Option<usize>,
    pub tail: Option<usize>,
    /// The right arm, wing or fin, then the left one.
    pub arms: [Option<usize>; 2],
    /// Those of each side from front to back.
    pub legs: Vec<Leg>,
    /// What stands out to a side and is no leg: how many, and the first rule each misses.
    pub refused: std::collections::BTreeMap<&'static str, usize>,
}

/// A box a body plan part is drawn on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Host {
    pub solid: usize,
    /// The part has a box: `false` when it is marked on the body for want of one.
    pub found: bool,
    /// The box is a foot alone, not the end of a leg.
    pub foot: bool,
}

/// The boxes of one part that lie in each other.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Stack {
    /// Those a mark may lie on, the part's own one first.
    pub boxes: Vec<usize>,
    /// Those a bandage goes round.
    pub round: Vec<usize>,
}

/// What a box is wanted for, whatever the build takes it for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) enum Role {
    Trunk,
    Head,
    Other,
}

/// How deep a box must lie in another one to count, in blocks.
const SUNK: f32 = 0.2 / 16.0;
/// Of thinner boxes, such as a crest, no part is made.
const SLIGHT: f32 = 0.25 / 16.0;
/// Half the middle side of the largest box of a mob that is large enough to be read as it is.
const SMALL: f32 = 2.0 / 16.0;
const MOST_NESTED: usize = 12;
/// The most slabs on the back that count beyond those.
const MOST_RAISED: usize = 8;
/// A slab is at most so many times as thick as it is wide.
const FLAT: f32 = 0.35;

/// Whether two boxes stand the same way, whichever of their sides are which.
pub(super) fn aligned(a: &Solid, b: &Solid) -> bool {
    a.axes.iter().all(|x| {
        b.axes.iter().all(|y| {
            let by = dot(*x, *y).abs();
            by < 1e-3 || by > 1.0 - 1e-3
        })
    })
}

/// Whether a box lies on the middle line of a body `wide` blocks to either side.
fn centred(s: &Solid, wide: f32) -> bool {
    s.at[0].abs() <= 0.25 * s.reach(0) + 0.1 * wide + 0.01
}

fn largest(solids: &[Solid], among: impl Iterator<Item = usize>) -> Option<usize> {
    among.max_by(|&a, &b| solids[a].volume().total_cmp(&solids[b].volume()))
}

impl Build {
    /// Reads a build off a mob's boxes at rest; `None` without any.
    pub fn new(solids: &[Solid]) -> Option<Build> {
        let solids = &grown(solids);
        let build = Build::read(solids, None)?;
        let legs: Vec<usize> = build.legs.iter().flat_map(|l| l.boxes.clone()).collect();
        if legs.is_empty() {
            return Some(build);
        }
        // What had looked like a foot may have been a wing or a nose, so the trunk is looked for again.
        Build::read(solids, Some(&legs))
    }

    /// The build most of a mob's poses agree on, and the first pose that shows it.
    pub fn agreed(poses: &[Vec<Solid>]) -> Option<(usize, Build)> {
        let count = poses.first()?.len();
        let read = poses.iter().enumerate().filter(|(_, p)| p.len() == count);
        let all: Vec<(usize, Build)> = read
            .filter_map(|(n, p)| Some((n, Build::new(p)?)))
            .collect();
        let legs = |build: &Build| {
            let sorted = |l: &Leg| {
                let mut boxes = l.boxes.clone();
                boxes.sort_unstable();
                (l.left, boxes)
            };
            let mut legs: Vec<_> = build.legs.iter().map(sorted).collect();
            legs.sort();
            (legs, build.head)
        };
        let signs: Vec<_> = all.iter().map(|(_, b)| legs(b)).collect();
        let votes = |n: usize| signs.iter().filter(|s| **s == signs[n]).count();
        let best = (0..all.len()).max_by_key(|&n| (votes(n), std::cmp::Reverse(n)))?;
        all.into_iter().nth(best)
    }

    fn read(solids: &[Solid], known: Option<&[usize]>) -> Option<Build> {
        let all = || 0..solids.len().min(MAX_BOXES);
        let biggest = largest(solids, all())?;
        let most = solids[biggest].volume();
        let middle = largest(solids, all().filter(|&i| centred(&solids[i], 0.0)))
            .filter(|&i| solids[i].volume() > 0.25 * most)
            .unwrap_or(biggest);
        let legs_of = |i: usize| known.is_none_or(|k| k.contains(&i));
        let ground = all()
            .filter(|&i| legs_of(i))
            .map(|i| solids[i].low(1))
            .fold(f32::MAX, f32::min);
        let top = all().map(|i| solids[i].high(1)).fold(f32::MIN, f32::max);
        let near = |i: usize, ground: f32| solids[i].low(1) <= ground + 0.15 * (top - ground);

        let body = body(solids, middle, &|i| legs_of(i) && near(i, ground));
        let trunk = solids[body];
        let wide = trunk.reach(0);
        let aside = |i: usize| i != body && !centred(&solids[i], wide);
        let size = trunk.volume();
        let limb = |i: usize| {
            aside(i)
                && solids[i].volume() <= 0.6 * size
                && solids[i].at[1] <= trunk.at[1] + trunk.reach(1)
        };
        // The slabs that lie on it, and those on these: nothing of the kind is a head or a neck.
        let mut slabs = vec![body];
        let mut next = 0;
        while next < slabs.len() {
            let under = &solids[slabs[next]];
            for i in all() {
                let on = || {
                    solids[i].lies_on(under, FLAT) && (next == 0 || solids[i].raises(under, &trunk))
                };
                if slabs.len() <= 2 * MOST_RAISED && !slabs.contains(&i) && on() {
                    slabs.push(i);
                }
            }
            next += 1;
        }
        let on_trunk = |i: usize| i != body && slabs.contains(&i);
        let mut taken = vec![false; solids.len()];
        taken[body] = true;
        let line =
            |i: usize, taken: &[bool]| !taken[i] && centred(&solids[i], wide) && !on_trunk(i);
        let ahead = |i: usize| {
            let s = &solids[i];
            s.at[2] > trunk.at[2] + 0.3 * trunk.reach(2)
                || (s.at[1] > trunk.at[1] + 0.5 * trunk.reach(1)
                    && s.high(2) > trunk.at[2] - 0.5 * trunk.reach(2))
        };
        let (head, snout) = head(
            solids,
            all().filter(|&i| line(i, &taken) && ahead(i)).collect(),
            &trunk,
        );
        let cores: Vec<usize> = all()
            .filter(|&i| {
                let own = || trunk.shared(&solids[i]) > 0.3 || solids[i].volume() > 0.2 * size;
                i == body
                    || Some(i) != head
                        && Some(i) != snout
                        && centred(&solids[i], wide)
                        && !head.is_some_and(|h| solids[h].shared(&solids[i]) > 0.3)
                        && own()
            })
            .collect();
        // A nose or a horn hangs from the head, however low it reaches.
        let skull: Vec<usize> = all()
            .filter(|i| !cores.contains(i))
            .filter(|&i| {
                Some(i) == snout
                    || head.is_some_and(|h| {
                        i == h || centred(&solids[i], wide) && solids[h].shared(&solids[i]) > 0.3
                    })
            })
            .collect();
        let of_head = hanging(solids, body, &cores, &skull);
        // A leg that sprawls is a rod and reaches further out than ahead: a wing is a plate, and a claw is held before the mob.
        let splays = |h: &Hanging, on: &[usize]| {
            let rod = largest(solids, h.boxes.iter().copied()).is_some_and(|i| solids[i].is_rod());
            rod && outward(solids, &h.boxes, on)
        };
        // Unless it is one of a pair that reaches well past the head: a leg of a body the head is one with.
        let beside: Vec<usize> = all().filter(|&i| of_head[i] && aside(i)).collect();
        let cheek = skull
            .iter()
            .map(|&i| solids[i].reach(0))
            .fold(0.0, f32::max);
        let past = |i: usize| solids[i].at[0].abs() + solids[i].reach(0);
        let spread: Vec<usize> = hanging_limbs(solids, &beside, &skull)
            .into_iter()
            .filter(|h| {
                let tip = h.boxes.iter().copied();
                tip.max_by(|&a, &b| past(a).total_cmp(&past(b)))
                    .is_some_and(|i| past(i) > 1.5 * cheek && mirrored(solids, i, &beside))
                    && splays(h, &skull)
            })
            .flat_map(|h| h.boxes)
            .collect();
        let legs = {
            let limbs: Vec<usize> = all()
                .filter(|&i| limb(i) && (!of_head[i] || spread.contains(&i)))
                .collect();
            let foot = |ground: f32| {
                move |i: usize| {
                    near(i, ground) && solids[i].at[1] < trunk.at[1] - 0.2 * trunk.reach(1)
                }
            };
            let lowest = all()
                .filter(|&i| !of_head[i] || spread.contains(&i))
                .map(|i| solids[i].low(1))
                .fold(f32::MAX, f32::min);
            let half = cores
                .iter()
                .map(|&i| solids[i].reach(0))
                .fold(wide, f32::max);
            let under = trunk.low(1) - 0.3 * trunk.reach(1);
            let hang = hanging_limbs(solids, &limbs, &cores);
            let side = |h: &Hanging| h.boxes.first().is_some_and(|&i| solids[i].at[0] > 0.0);
            let trunks: Vec<usize> = cores.iter().chain(&skull).copied().collect();
            let far = |h: &Hanging| h.out > 1.1 * half;
            // Two or more that reach out and down on one side are legs that sprawl.
            let sprawls = [false, true].map(|left| {
                let own = hang.iter().filter(|h| {
                    side(h) == left
                        && far(h)
                        && h.low < under
                        && splays(h, &trunks)
                        && touches(solids, h.root, &trunks)
                });
                own.count() > 1
            });
            let leg = |h: &Hanging| !far(h) || sprawls[usize::from(side(h))] && splays(h, &trunks);
            let ground = hang
                .iter()
                .filter(|h| h.low < under && leg(h))
                .map(|h| h.low)
                .fold(f32::MAX, f32::min);
            // Beside legs that sprawl what hangs low without standing is a fang or a flap.
            let stands = |h: &Hanging| h.low >= under || h.low <= ground + 0.05 * (top - ground);
            let keeps =
                |h: &Hanging| leg(h) && (far(h) || !sprawls[usize::from(side(h))] || stands(h));
            // Where something hangs down close to the body the mob stands on that, not on the tips of its wings.
            let close = hang.iter().any(|h| h.out <= half && h.low < under);
            let small: Vec<usize> = all()
                .filter(|&i| aside(i) && solids[i].volume() <= 0.6 * size)
                .collect();
            let line: Vec<usize> = all().filter(|&i| centred(&solids[i], wide)).collect();
            let stood_on = hang
                .iter()
                .filter(|h| h.out <= half && h.low < trunk.low(1))
                .map(|h| h.low)
                .fold(f32::MAX, f32::min);
            let row = [Solid::is_rod as fn(&Solid) -> bool, Solid::is_strip]
                .into_iter()
                .find_map(|like| {
                    let like = small.iter().copied().filter(|&i| like(&solids[i]));
                    row(
                        solids,
                        &like.collect::<Vec<_>>(),
                        &line,
                        &trunks,
                        body,
                        half,
                    )
                    .filter(|(low, _)| stood_on >= low - 2.0 * SLIGHT)
                });
            if let Some((_, row)) = row {
                ordered(solids, row)
            } else if close || sprawls == [true; 2] {
                let kept = || hang.iter().filter(|h| keeps(h));
                let limbs = limbs.iter().copied();
                let limbs = limbs.filter(|i| kept().any(|h| h.boxes.contains(i)));
                legs(solids, limbs.collect(), foot(ground))
            } else {
                legs(solids, limbs, foot(lowest))
            }
        };
        let refused = {
            let rest: Vec<usize> = all()
                .filter(|&i| aside(i) && !legs.iter().any(|l| l.boxes.contains(&i)))
                .collect();
            let line: Vec<usize> = all().filter(|&i| centred(&solids[i], wide)).collect();
            let mut refused = std::collections::BTreeMap::new();
            for h in hanging_limbs(solids, &rest, &line) {
                let root = &solids[h.root];
                let why = if root.volume() > 0.6 * size {
                    "too large beside the trunk"
                } else if of_head[h.root] && !spread.contains(&h.root) {
                    "of the head"
                } else if !touches(solids, h.root, &line) {
                    "not on the body"
                } else if !root.is_rod() && !root.is_strip() {
                    "a plate"
                } else if !mirrored(solids, h.root, &rest) {
                    "no partner on the other side"
                } else if !outward(solids, &h.boxes, &line) {
                    "held ahead"
                } else {
                    "off the ground, and fewer than three a side"
                };
                *refused.entry(why).or_default() += 1;
            }
            refused
        };
        for &i in legs.iter().flat_map(|l| &l.boxes) {
            taken[i] = true;
        }
        for i in [head, snout].into_iter().flatten() {
            taken[i] = true;
        }
        let neck = head.and_then(|h| {
            let far = |i: usize| solids[i].at[1] + solids[i].at[2];
            largest(
                solids,
                all().filter(|&i| {
                    let hump = || {
                        solids[i].at[2] < trunk.at[2] + 0.5 * trunk.reach(2)
                            && solids[i].raises(&trunk, &trunk)
                    };
                    line(i, &taken)
                        && ahead(i)
                        && far(i) < far(h)
                        && !hump()
                        && solids[i].volume() > 0.03 * size
                }),
            )
        });
        let tail = largest(
            solids,
            all().filter(|&i| {
                line(i, &taken) && solids[i].at[2] < trunk.at[2] - 0.6 * trunk.reach(2)
            }),
        );
        let thorax = largest(
            solids,
            all()
                .filter(|&i| line(i, &taken) && Some(i) != tail && solids[i].volume() > 0.2 * size),
        );
        // What stands beside the head is an ear or a horn.
        let beside_head = |i: usize| {
            head.is_some_and(|h| {
                let (s, h) = (&solids[i], &solids[h]);
                s.at[1] > h.low(1) && (s.at[2] - h.at[2]).abs() < 1.5 * h.reach(2)
            })
        };
        let arms = [false, true].map(|left| {
            largest(
                solids,
                all().filter(|&i| {
                    !taken[i]
                        && aside(i)
                        && (solids[i].at[0] > 0.0) == left
                        && !of_head[i]
                        && !beside_head(i)
                }),
            )
        });
        Some(Build {
            body,
            thorax,
            neck,
            head,
            snout,
            tail,
            arms,
            legs,
            refused,
        })
    }

    /// What was made of a mob of so many boxes, in words and counts alone.
    pub fn told(&self, count: usize) -> String {
        let side = |left| self.legs.iter().filter(|l| l.left == left).count();
        let has = |part: Option<usize>| if part.is_some() { "yes" } else { "no" };
        let [right, left] = [side(false), side(true)];
        let plan = match right.max(left) {
            0 => "no legs",
            1 => "two legs",
            2 => "four legs",
            _ => "many legs",
        };
        let refused: Vec<String> = self
            .refused
            .iter()
            .map(|(why, n)| format!("{n} {why}"))
            .collect();
        format!(
            "{count} parts, {plan} ({right} right, {left} left), head {}, tail {}; no legs: {}",
            has(self.head),
            has(self.tail),
            if refused.is_empty() {
                "none".to_owned()
            } else {
                refused.join(", ")
            }
        )
    }

    /// How many legs the side with the most has.
    pub fn rows(&self) -> usize {
        let of = |left| self.legs.iter().filter(|l| l.left == left).count();
        of(false).max(of(true))
    }

    /// Whether it walks on two legs.
    pub fn is_biped(&self) -> bool {
        self.rows() == 1
    }

    /// The leg `row` of `of` on a side, counted from the front; a mob with other numbers of legs has the nearest one.
    pub fn leg(&self, left: bool, row: usize, of: usize) -> Option<usize> {
        let side: Vec<usize> = (0..self.legs.len())
            .filter(|&i| self.legs[i].left == left)
            .collect();
        let last = side.len().checked_sub(1)?;
        let at = if of < 2 {
            last
        } else {
            (row * last + (of - 1) / 2) / (of - 1)
        };
        side.get(at.min(last)).copied()
    }

    /// The box of a body plan part.
    pub fn host(&self, solids: &[Solid], part: &str) -> Host {
        let on = |solid: Option<usize>| Host {
            solid: solid.unwrap_or(self.body),
            found: solid.is_some(),
            foot: false,
        };
        let left = part.contains("left");
        let leg = match part {
            "front_left_leg" | "front_left_foot" | "front_right_leg" | "front_right_foot" => {
                self.leg(left, 0, 2)
            }
            "rear_left_leg" | "rear_left_foot" | "rear_right_leg" | "rear_right_foot" => {
                self.leg(left, 1, 2)
            }
            "left_leg" | "left_foot" | "left_toe" | "right_leg" | "right_foot" | "right_toe" => {
                self.leg(left, 0, 1)
            }
            _ => part
                .strip_prefix("leg_")
                .and_then(|n| n.parse::<usize>().ok())
                .filter(|n| (1..=6).contains(n))
                .and_then(|n| self.leg(n % 2 == 1, (n - 1) / 2, 3)),
        };
        if let Some(leg) = leg.and_then(|i| self.legs.get(i)) {
            let Some((&end, upper)) = leg.boxes.split_last() else {
                return on(None);
            };
            if part.ends_with("foot") || part.ends_with("toe") {
                return Host {
                    solid: end,
                    found: true,
                    foot: !upper.is_empty(),
                };
            }
            // Toes beside that one are no leg.
            let above = |i: &usize| solids[*i].high(1) > solids[end].high(1) + SLIGHT;
            return on(largest(solids, upper.iter().copied().filter(above))
                .or_else(|| largest(solids, upper.iter().copied()))
                .or(Some(end)));
        }
        match part {
            "thorax" => on(self.thorax),
            "neck" => on(self.neck.or(self.head)),
            "nose" | "jaw" | "beak" => on(self.snout.or(self.head)),
            "tail" => on(self.tail),
            "torso" => on(Some(self.body)),
            _ if ["arm", "hand", "finger", "fin"]
                .iter()
                .any(|p| part.ends_with(p)) =>
            {
                on(self.arms[usize::from(left)])
            }
            _ if ["head", "eye", "ear", "antenna", "sensor"]
                .iter()
                .any(|p| part.ends_with(p)) =>
            {
                on(self.head)
            }
            _ => on(None),
        }
    }

    /// What the part on the box `host` is made of; `None` when no other box reaches into that one.
    pub fn stack(&self, solids: &[Solid], host: usize, role: Role) -> Option<Stack> {
        let own = solids.get(host)?;
        let all = || (0..solids.len().min(MAX_BOXES)).filter(|&i| i != host);
        let is = |i: usize, part: Option<usize>| part == Some(i);
        let to = |i: usize, part: Option<usize>| {
            part.and_then(|p| solids.get(p))
                .map_or(0.0, |p| p.shared(&solids[i]))
        };
        // One of a stack may have been taken for these.
        let between = |i: usize| is(i, self.neck) || is(i, self.tail) || is(i, self.thorax);
        let least = |i: usize| if between(i) { 0.5 } else { 0.3 };
        let (body, skull) = (Some(self.body), self.head);
        let [in_body, in_head] = [body, skull].map(|part| to(host, part));
        let role = match role {
            Role::Other if host == self.body => Role::Trunk,
            Role::Other if skull == Some(host) => Role::Head,
            Role::Other if between(host) && in_body.max(in_head) >= least(host) => {
                if in_head > in_body {
                    Role::Head
                } else {
                    Role::Trunk
                }
            }
            role => role,
        };
        // A named part may be another box of its stack than the one the build found.
        let trunk = role == Role::Trunk;
        let body = if trunk && skull != Some(host) {
            host
        } else {
            self.body
        };
        let head = if role == Role::Head {
            Some(host)
        } else {
            skull
        };
        let of_head = |i: usize| to(i, head) > to(i, Some(body));
        let leg_of = |i: usize| self.legs.iter().position(|l| l.boxes.contains(&i));
        let leg = leg_of(host);
        let middle = centred(own, 0.0);
        let level = |a: &Solid, b: &Solid, axis: usize| {
            (a.at[axis] - b.at[axis]).abs() < a.reach(axis).min(b.reach(axis))
        };
        let slight = |i: usize| {
            solids[i].half.iter().any(|h| *h < SLIGHT) || solids[i].volume() < 0.02 * own.volume()
        };
        let beside = |i: usize| {
            let same = if middle {
                centred(&solids[i], own.reach(0))
            } else {
                !centred(&solids[i], 0.0) && (solids[i].at[0] > 0.0) == (own.at[0] > 0.0)
            };
            same && leg_of(i).is_none() && !self.arms.contains(&Some(i)) && !slight(i)
        };
        // However little of a large trunk it is.
        let raised = |i: usize, at: usize| {
            let named = is(i, head) || is(i, self.snout) || leg_of(i).is_some();
            let arm = self.arms.contains(&Some(i));
            trunk
                && !named
                && !arm
                && centred(&solids[i], own.reach(0))
                && solids[i].raises(&solids[at], own)
        };
        let joined = |i: usize, at: usize| {
            let shared = || solids[i].shared(&solids[at]);
            if leg.is_some() {
                return leg_of(i) == leg && level(&solids[i], &solids[at], 1) && shared() >= 0.3;
            }
            if !beside(i) || is(i, self.snout) {
                return false;
            }
            if role != Role::Other && i != self.body && solids[i].lies_on(&solids[at], FLAT) {
                return !is(i, head);
            }
            if shared() < least(i) {
                return false;
            }
            if trunk {
                !is(i, head) && !of_head(i)
            } else if role == Role::Head {
                i != body && of_head(i)
            } else {
                i != self.body
                    && !is(i, self.head)
                    && !between(i)
                    && (0..3).all(|axis| level(&solids[i], &solids[at], axis))
            }
        };
        let mut boxes = vec![host];
        let mut next = 0;
        while next < boxes.len() {
            let at = boxes[next];
            for i in all() {
                if boxes.contains(&i) {
                    continue;
                }
                let nested = boxes.len() < MOST_NESTED && joined(i, at);
                if nested || boxes.len() < MOST_NESTED + MOST_RAISED && raised(i, at) {
                    boxes.push(i);
                }
            }
            next += 1;
        }
        if boxes.len() == 1 && !all().any(|i| solids[i].sunk(own, SUNK)) {
            return None;
        }
        let mut round = boxes.clone();
        round.extend(all().filter(|i| {
            let i = *i;
            if boxes.contains(&i) {
                return false;
            }
            if leg.is_some() {
                return leg_of(i) == leg;
            }
            let named = is(i, head) || is(i, self.snout) || i == body || between(i);
            let near = || boxes.iter().any(|&b| solids[i].sunk(&solids[b], SUNK));
            let thorax = trunk && is(i, self.thorax);
            (!named || thorax) && role != Role::Other && beside(i) && near() && of_head(i) != trunk
        }));
        Some(Stack { boxes, round })
    }

    /// Where a leg hangs from, and how far forward it swings, in radians.
    pub fn swing(&self, solids: &[Solid], leg: usize) -> Option<(V3, f32)> {
        let boxes = &self.legs.get(leg)?.boxes;
        let (first, last) = (solids.get(*boxes.first()?)?, solids.get(*boxes.last()?)?);
        let hip = first.ends()[0];
        let end = if boxes.len() > 1 {
            last.at
        } else {
            last.ends()[1]
        };
        let down = sub(end, hip);
        let angle = down[2].atan2(-down[1]);
        angle.is_finite().then_some((hip, angle))
    }

    /// How wide, high and long it is, the height of its middle, and how far its left flank is from its middle line.
    pub fn size(&self, solids: &[Solid]) -> Size {
        let own = |f: fn(&Solid) -> f32| {
            let parts = [Some(self.body), self.head, self.neck];
            let legs = self.legs.iter().flat_map(|l| l.boxes.iter().copied());
            parts
                .into_iter()
                .flatten()
                .chain(legs)
                .filter_map(move |i| solids.get(i).map(f))
        };
        let low = own(|s| s.low(1)).fold(f32::MAX, f32::min);
        let high = own(|s| s.high(1)).fold(f32::MIN, f32::max);
        let half = solids.get(self.body).map_or(0.0, |s| s.reach(0));
        let left = own(|s| s.high(0)).fold(f32::MIN, f32::max);
        Size {
            width: 2.4 * half,
            height: high - low,
            length: own(|s| s.high(2)).fold(f32::MIN, f32::max)
                - own(|s| s.low(2)).fold(f32::MAX, f32::min),
            middle: (high + low) / 2.0,
            // Legs that sprawl lie under the body, not hold it up.
            flank: left.clamp(half.min(left), 2.2 * half.max(TINY)),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Size {
    pub width: f32,
    pub height: f32,
    pub length: f32,
    pub middle: f32,
    pub flank: f32,
}

/// The trunk: of the large boxes on the middle line the one nearest to the hips, since many a head is larger.
fn body(solids: &[Solid], middle: usize, grounded: &dyn Fn(usize) -> bool) -> usize {
    let most = solids[middle].volume();
    let count = solids.len().min(MAX_BOXES);
    let feet: Vec<&Solid> = (0..count)
        .filter(|&i| {
            let s = &solids[i];
            grounded(i)
                && !centred(s, 0.0)
                && s.volume() < 0.6 * most
                && s.at[1] < solids[middle].at[1]
        })
        .map(|i| &solids[i])
        .collect();
    if feet.is_empty() {
        return middle;
    }
    let mean = |f: fn(&Solid) -> f32| feet.iter().map(|s| f(s)).sum::<f32>() / feet.len() as f32;
    let hip = [mean(|s| s.high(1)), mean(|s| s.at[2])];
    let far = |i: usize| (solids[i].at[1] - hip[0]).hypot(solids[i].at[2] - hip[1]);
    (0..count)
        .filter(|&i| centred(&solids[i], 0.0) && solids[i].volume() > 0.4 * most)
        .min_by(|&a, &b| far(a).total_cmp(&far(b)))
        .unwrap_or(middle)
}

/// The shortest ways to the boxes `among` from some of them: how long each is, and where it starts.
fn ways(
    solids: &[Solid],
    among: &[usize],
    from: &[(usize, f32)],
    step: impl Fn(&Solid, &Solid) -> Option<f32>,
) -> (Vec<f32>, Vec<usize>) {
    let mut far = vec![f32::MAX; solids.len()];
    let mut root: Vec<usize> = (0..solids.len()).collect();
    for &(i, d) in from {
        far[i] = d;
    }
    let mut open = among.to_vec();
    while let Some(n) = (0..open.len()).min_by(|&a, &b| far[open[a]].total_cmp(&far[open[b]])) {
        let at = open.swap_remove(n);
        if far[at] == f32::MAX {
            break;
        }
        for &i in &open {
            if far[i] <= far[at] {
                continue;
            }
            if let Some(by) = step(&solids[at], &solids[i])
                && far[at] + by < far[i]
            {
                (far[i], root[i]) = (far[at] + by, root[at]);
            }
        }
    }
    (far, root)
}

/// How far a box hangs from the nearest of others, and by which end.
fn nearest(solids: &[Solid], i: usize, cores: &[usize]) -> (V3, f32) {
    let ends = cores.iter().map(|&c| solids[i].hung(&solids[c]));
    ends.min_by(|a, b| a.1.total_cmp(&b.1))
        .unwrap_or((solids[i].at, f32::MAX))
}

/// Whether a box touches one of others, or all but does.
fn touches(solids: &[Solid], i: usize, cores: &[usize]) -> bool {
    cores
        .iter()
        .any(|&c| solids[i].sunk(&solids[c], -2.0 * SLIGHT))
}

/// Which boxes hang from the head: they touch it or each other, and are nearer to it than to the trunk that way.
fn hanging(solids: &[Solid], body: usize, trunk: &[usize], head: &[usize]) -> Vec<bool> {
    let mut hang = vec![false; solids.len()];
    if head.is_empty() {
        return hang;
    }
    let free: Vec<usize> = (0..solids.len().min(MAX_BOXES))
        .filter(|i| !head.contains(i) && !trunk.contains(i))
        .collect();
    let direct: Vec<(usize, f32)> = free
        .iter()
        .map(|&i| (i, nearest(solids, i, trunk).1))
        .collect();
    let step = |a: &Solid, b: &Solid| Some(a.apart(b));
    // What reaches the trunk as well as the head, such as an arm under a wide one, is no part of the head.
    let least = solids[body].thickness();
    let roots: Vec<(usize, f32)> = direct
        .iter()
        .filter(|&&(i, d)| touches(solids, i, head) && nearest(solids, i, head).1 + least < d)
        .map(|&(i, _)| (i, 0.0))
        .collect();
    if roots.is_empty() {
        return hang;
    }
    let (to_trunk, _) = ways(solids, &free, &direct, step);
    let (to_head, _) = ways(solids, &free, &roots, step);
    for i in free {
        hang[i] = to_head[i] < to_trunk[i];
    }
    hang
}

/// Whether boxes reach further out to the side of `on` than ahead of it.
fn outward(solids: &[Solid], boxes: &[usize], on: &[usize]) -> bool {
    let past = |k: usize, among: &[usize]| {
        let reach = among.iter().map(|&i| match k {
            0 => solids[i].at[0].abs() + solids[i].reach(0),
            _ => solids[i].high(k),
        });
        reach.fold(f32::MIN, f32::max)
    };
    let long = |k: usize| past(k, boxes) - past(k, on);
    long(0) > long(2)
}

/// The boxes of each leg where three or more a side reach out from the middle line `line` in mirrored pairs, and how low they
/// come: legs of a flat mob, whose belly may lie as low as their tips.
fn row(
    solids: &[Solid],
    among: &[usize],
    line: &[usize],
    trunks: &[usize],
    body: usize,
    half: f32,
) -> Option<(f32, Vec<Vec<usize>>)> {
    let hips: Vec<(usize, f32)> = among
        .iter()
        .filter(|&&i| touches(solids, i, line))
        .map(|&i| (i, nearest(solids, i, line).1))
        .collect();
    let (_, root) = ways(solids, among, &hips, |a, b| {
        let same = (a.at[0] > 0.0) == (b.at[0] > 0.0);
        (same && (a.sunk(b, -2.0 * SLIGHT) || a.joins(b))).then(|| a.apart(b))
    });
    let left = |i: usize| solids[i].at[0] > 0.0;
    let mut all: Vec<Hanging> = Vec::new();
    for &(i, _) in &hips {
        // Rows that lie against each other are of one wing.
        let beside = |h: &Hanging| {
            left(h.root) == left(i) && solids[h.root].outer().sunk(&solids[i].outer(), 0.0)
        };
        if root[i] != i || !mirrored(solids, i, among) || all.iter().any(beside) {
            continue;
        }
        let boxes: Vec<usize> = among.iter().copied().filter(|&b| root[b] == i).collect();
        let hip = nearest(solids, i, line).0[0].abs();
        let tips = boxes.iter().flat_map(|&b| solids[b].ends());
        let out = tips.map(|p| p[0].abs()).fold(0.0, f32::max) - hip;
        let low = boxes.iter().map(|&b| solids[b].low(1));
        let low = low.fold(f32::MAX, f32::min);
        all.push(Hanging {
            boxes,
            root: i,
            low,
            out,
        });
    }
    let trunk = &solids[body];
    let reaches = |h: &Hanging| {
        h.out >= 0.5 * half && h.low < trunk.at[1] && outward(solids, &h.boxes, trunks)
    };
    let low = all.iter().filter(|h| reaches(h)).map(|h| h.low);
    let low = low.fold(f32::MAX, f32::min);
    let (row, rest): (Vec<_>, Vec<_>) = all
        .into_iter()
        .partition(|h| reaches(h) && h.low <= low + 0.25 * (trunk.high(1) - low));
    let [right, others] = [false, true].map(|l| row.iter().filter(|h| left(h.root) == l).count());
    if right.min(others) < 3 {
        return None;
    }
    // A fourth pair that points far ahead stands where the others do; a claw beside four is none.
    let ahead = |h: &Hanging| h.low <= low + 2.0 * SLIGHT && h.out < 1.1 * half;
    let more = if right.max(others) == 3 { 2 } else { 0 };
    let ahead = rest.into_iter().filter(ahead).take(more);
    let legs = row.into_iter().chain(ahead).map(|h| h.boxes).collect();
    Some((low, legs))
}

/// The boxes of a small mob as large as a common one's, since what counts as slight or as touching is a length.
pub(super) fn grown(solids: &[Solid]) -> Vec<Solid> {
    let by = largest(solids, 0..solids.len().min(MAX_BOXES))
        .map_or(1.0, |i| (SMALL / solids[i].sides()[1].max(TINY)).max(1.0));
    let larger = |s: &Solid| Solid {
        at: times(s.at, by),
        axes: s.axes,
        half: times(s.half, by),
    };
    solids.iter().map(larger).collect()
}

/// Whether the box has its like at the same place on the other side.
fn mirrored(solids: &[Solid], i: usize, among: &[usize]) -> bool {
    let own = &solids[i];
    let at = [-own.at[0], own.at[1], own.at[2]];
    let near = 0.5 * own.half.iter().copied().fold(0.0, f32::max);
    among.iter().any(|&j| {
        let like = solids[j].volume() / own.volume();
        j != i && length(sub(solids[j].at, at)) < near && (0.5..2.0).contains(&like)
    })
}

/// Boxes on one side that hang together.
struct Hanging {
    boxes: Vec<usize>,
    /// The one it hangs by.
    root: usize,
    low: f32,
    /// How much further out it reaches than where it hangs from the trunk.
    out: f32,
}

fn hanging_limbs(solids: &[Solid], limbs: &[usize], trunk: &[usize]) -> Vec<Hanging> {
    let hips: Vec<(usize, f32)> = limbs
        .iter()
        .filter(|&&i| touches(solids, i, trunk))
        .map(|&i| (i, nearest(solids, i, trunk).1))
        .collect();
    let (_, root) = ways(solids, limbs, &hips, |a, b| {
        let same = (a.at[0] > 0.0) == (b.at[0] > 0.0);
        (same && (a.sunk(b, -2.0 * SLIGHT) || a.joins(b))).then(|| a.apart(b))
    });
    let mut all: Vec<Hanging> = Vec::new();
    for &i in limbs {
        let hip = nearest(solids, root[i], trunk).0[0].abs();
        let tip = solids[i].ends().map(|p| p[0].abs());
        let (out, low) = (tip[0].max(tip[1]) - hip, solids[i].low(1));
        // The rows of a wing lie side by side all the way out; legs part.
        let one = |h: &Hanging| {
            let [a, b] = [h.root, root[i]].map(|r| &solids[r]);
            h.root == root[i]
                || (a.at[0] > 0.0) == (b.at[0] > 0.0) && a.outer().sunk(&b.outer(), -2.0 * SLIGHT)
        };
        if let Some(h) = all.iter_mut().find(|h| one(h)) {
            h.boxes.push(i);
            (h.out, h.low) = (h.out.max(out), h.low.min(low));
        } else {
            all.push(Hanging {
                boxes: vec![i],
                root: root[i],
                low,
                out,
            });
        }
    }
    all
}

/// Puts flat boxes at the lower end of a leg, such as toes, with the leg.
fn with_toes(solids: &[Solid], groups: &mut Vec<Vec<usize>>) {
    let flat = |&i: &usize| {
        let s = &solids[i];
        s.reach(1) <= 1.001 * s.reach(0).max(s.reach(2))
    };
    let span = |g: &Vec<usize>| {
        g.iter().fold([f32::MAX, f32::MIN], |[low, high], &i| {
            [low.min(solids[i].low(1)), high.max(solids[i].high(1))]
        })
    };
    let left = |g: &Vec<usize>| g.first().is_some_and(|&i| solids[i].at[0] > 0.0);
    // A claw may touch the toe alone, which goes first.
    for _ in 0..3 {
        let spans: Vec<[f32; 2]> = groups.iter().map(span).collect();
        let mut to: Vec<Option<usize>> = vec![None; groups.len()];
        for (at, own) in groups.iter().enumerate() {
            if !own.iter().all(flat) {
                continue;
            }
            let near = |n: usize| {
                let [low, high] = spans[n];
                let [bottom, top] = spans[at];
                let most = 0.35 * (high - low);
                let lower = top < high && top <= low + most && top - bottom <= most;
                if !lower || left(&groups[n]) != left(own) {
                    return None;
                }
                let pairs = own
                    .iter()
                    .flat_map(|a| groups[n].iter().map(move |b| (a, b)));
                pairs
                    .filter(|&(&a, &b)| solids[a].sunk(&solids[b], -4.0 * SLIGHT))
                    .map(|(&a, &b)| solids[a].apart(&solids[b]))
                    .min_by(f32::total_cmp)
            };
            let found = (0..groups.len()).filter(|n| *n != at);
            let found = found.filter_map(|n| Some((n, near(n)?)));
            to[at] = found.min_by(|a, b| a.1.total_cmp(&b.1)).map(|(n, _)| n);
        }
        // The one it goes to is higher, so this comes to an end.
        let last = |mut n: usize| {
            while let Some(next) = to[n] {
                n = next;
            }
            n
        };
        let ends: Vec<usize> = (0..groups.len()).map(last).collect();
        for (at, end) in ends.into_iter().enumerate() {
            if end != at {
                let own = std::mem::take(&mut groups[at]);
                groups[end].extend(own);
            }
        }
        let before = groups.len();
        groups.retain(|g| !g.is_empty());
        if groups.len() == before {
            break;
        }
    }
}

/// The legs among the boxes `limbs`: those that hang together and stand on the ground.
fn legs(solids: &[Solid], mut limbs: Vec<usize>, foot: impl Fn(usize) -> bool) -> Vec<Leg> {
    let mut groups = Vec::new();
    // Two that both run down to the ground are legs of their own, however close, unless one is in the other.
    let whole = |i: usize| foot(i) && solids[i].reach(1) > 1.5 * solids[i].thickness();
    while let Some(first) = limbs.pop() {
        let left = solids[first].at[0] > 0.0;
        let mut boxes = vec![first];
        let mut next = 0;
        while next < boxes.len() {
            let at = boxes[next];
            limbs.retain(|&i| {
                let same = (solids[i].at[0] > 0.0) == left
                    && solids[i].joins(&solids[at])
                    && (!(whole(i) && whole(at)) || solids[i].shared(&solids[at]) > 0.3);
                if same {
                    boxes.push(i);
                }
                !same
            });
            next += 1;
        }
        groups.push(boxes);
    }
    with_toes(solids, &mut groups);
    groups.retain(|boxes| boxes.iter().any(|&i| foot(i)));
    ordered(solids, groups)
}

/// Legs from the boxes of each: from the hip down, and the legs from front to back.
fn ordered(solids: &[Solid], groups: Vec<Vec<usize>>) -> Vec<Leg> {
    let mut legs = Vec::new();
    for mut boxes in groups {
        boxes.sort_by(|&a, &b| solids[b].at[1].total_cmp(&solids[a].at[1]).then(a.cmp(&b)));
        // Of several toes the largest stands for the foot.
        if let Some(&end) = boxes.last() {
            let level = |i: &usize| solids[*i].high(1) <= solids[end].high(1) + SLIGHT;
            let toe = largest(solids, boxes.iter().copied().filter(level));
            if let Some(at) = toe.and_then(|toe| boxes.iter().position(|&i| i == toe)) {
                boxes[at..].rotate_left(1);
            }
        }
        let left = solids[boxes[0]].at[0] > 0.0;
        let z = boxes.iter().map(|&i| solids[i].at[2]).sum::<f32>() / boxes.len() as f32;
        legs.push(Leg { left, boxes, z });
    }
    legs.sort_by(|a, b| {
        b.z.total_cmp(&a.z)
            .then(a.left.cmp(&b.left))
            .then(a.boxes.cmp(&b.boxes))
    });
    legs
}

/// The head and what stands out in front of it, among the boxes `ahead` of the trunk.
fn head(solids: &[Solid], ahead: Vec<usize>, trunk: &Solid) -> (Option<usize>, Option<usize>) {
    let Some(most) = largest(solids, ahead.iter().copied()).map(|i| solids[i].volume()) else {
        return (None, None);
    };
    let far = |i: usize| solids[i].at[1] - trunk.at[1] + solids[i].at[2] - trunk.at[2];
    let large = ahead
        .iter()
        .copied()
        .filter(|&i| solids[i].volume() > 0.15 * most && solids[i].half.iter().all(|h| *h > THIN));
    let Some(mut head) = large.max_by(|&a, &b| far(a).total_cmp(&far(b))) else {
        return (None, None);
    };
    // A snout is a smaller box on the face of a skull about as long as it is high.
    let face = |back: usize, front: usize| {
        let (b, f) = (&solids[back], &solids[front]);
        let (short, long) = b
            .half
            .iter()
            .fold((f32::MAX, 0.0_f32), |(a, z), h| (a.min(*h), z.max(*h)));
        back != front
            && f.volume() < 0.75 * b.volume()
            && long < 2.2 * short
            && f.at[2] > b.at[2]
            && f.low(2) <= b.high(2) + 0.02
            && f.at[1] > b.low(1)
            && f.at[1] < b.high(1)
            && f.reach(0) <= b.reach(0) + 0.01
    };
    if let Some(skull) = largest(solids, ahead.iter().copied().filter(|&i| face(i, head))) {
        head = skull;
    }
    let snout = largest(solids, ahead.iter().copied().filter(|&i| face(head, i)));
    (Some(head), snout)
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;

    /// A box from its lower corner and its size, in texels.
    pub fn solid(min: V3, size: V3) -> Solid {
        let at = |v: V3| times(v, 1.0 / 16.0);
        Solid::new(&Affine::NONE, at(min), at(add(min, size))).unwrap()
    }

    fn pair(min: V3, size: V3) -> [Solid; 2] {
        [
            solid([-min[0] - size[0], min[1], min[2]], size),
            solid(min, size),
        ]
    }

    /// Body, head, snout, tail, then the legs in pairs, right before left.
    pub fn beast() -> Vec<Solid> {
        let mut all = vec![
            solid([-6.0, 12.0, -9.0], [12.0, 10.0, 18.0]),
            solid([-4.0, 16.0, 9.0], [8.0, 8.0, 6.0]),
            solid([-2.0, 16.0, 15.0], [4.0, 3.0, 2.0]),
            solid([-1.0, 10.0, -12.0], [2.0, 10.0, 2.0]),
        ];
        all.extend(pair([2.0, 0.0, 5.0], [4.0, 12.0, 4.0]));
        all.extend(pair([2.0, 0.0, -9.0], [4.0, 12.0, 4.0]));
        all
    }

    /// Body, head, arms, legs; the head is larger than the body, as a zombie's is.
    pub fn biped() -> Vec<Solid> {
        let mut all = vec![
            solid([-4.0, 12.0, -2.0], [8.0, 12.0, 4.0]),
            solid([-4.0, 24.0, -4.0], [8.0, 8.0, 8.0]),
        ];
        all.extend(pair([4.0, 12.0, -2.0], [4.0, 12.0, 4.0]));
        all.extend(pair([0.0, 0.0, -2.0], [4.0, 12.0, 4.0]));
        all
    }

    /// Body, head, beak, wings, thin legs with feet of their own.
    pub fn bird() -> Vec<Solid> {
        let mut all = vec![
            solid([-3.0, 5.0, -4.0], [6.0, 6.0, 8.0]),
            solid([-2.0, 9.0, 4.0], [4.0, 6.0, 3.0]),
            solid([-1.0, 11.0, 7.0], [2.0, 2.0, 2.0]),
        ];
        all.extend(pair([3.0, 7.0, -3.0], [1.0, 4.0, 6.0]));
        all.extend(pair([1.0, 1.0, 0.0], [1.0, 4.0, 1.0]));
        all.extend(pair([0.5, 0.0, 0.0], [2.0, 1.0, 3.0]));
        all
    }

    /// Hind body, thorax, head, then four pairs of legs from front to back.
    pub fn crawler() -> Vec<Solid> {
        let mut all = vec![
            solid([-5.0, 4.0, -13.0], [10.0, 8.0, 12.0]),
            solid([-3.0, 5.0, -1.0], [6.0, 6.0, 6.0]),
            solid([-4.0, 4.0, 5.0], [8.0, 8.0, 8.0]),
        ];
        for z in [4.0, 1.0, -2.0, -5.0] {
            all.extend(pair([5.0, 0.0, z], [2.0, 6.0, 2.0]));
        }
        all
    }

    #[test]
    fn a_wing_lower_than_the_feet_is_no_leg() {
        for down in [-70.0, -30.0, 0.0, 25.0, 40.0, 55.0, 60.0] {
            let all = flapper(down);
            let build = Build::new(&all).unwrap();
            let on = |part: &str| build.host(&all, part).solid;
            assert_eq!((on("torso"), on("head")), (0, 1), "{down}");
            assert_eq!((on("right_leg"), on("left_leg")), (9, 10), "{down}");
            assert_eq!((on("right_foot"), on("left_foot")), (11, 12), "{down}");
            assert_eq!(build.legs.len(), 2, "{down}");
            assert!((3..6).contains(&on("right_arm")) && (6..9).contains(&on("left_arm")));
        }
    }

    #[test]
    fn a_nose_down_to_the_ground_is_no_leg() {
        for aside in [-30.0, -20.0, -8.0, 0.0, 5.0, 12.0, 20.0, 30.0] {
            for back in [-15.0, 0.0, 15.0, 35.0] {
                let all = heavy(aside, back);
                let build = Build::new(&all).unwrap();
                let legs: Vec<Vec<usize>> = build
                    .legs
                    .iter()
                    .map(|l| {
                        let mut boxes = l.boxes.clone();
                        boxes.sort_unstable();
                        boxes
                    })
                    .collect();
                let of = |n: usize| vec![n, n + 2, n + 4];
                assert_eq!(legs, [of(11), of(12), of(17), of(18)], "{aside} {back}");
                assert!(
                    (3..6).contains(&build.host(&all, "head").solid),
                    "{aside} {back}"
                );
                assert!((0..3).contains(&build.body), "{aside} {back}");
            }
        }
    }

    /// A limb along the points of a line, as thick as `wide`, on the left side and then mirrored.
    fn limb(line: &[[f32; 3]], wide: f32) -> [Vec<Solid>; 2] {
        [1.0, -1.0].map(|side| {
            line.windows(2)
                .map(|p| {
                    let [a, b] = [p[0], p[1]].map(|[x, y, z]| times([side * x, y, z], 1.0 / 16.0));
                    let along = times(sub(b, a), 0.5);
                    let across = cross(along, [0.0, 0.0, 1.0]);
                    let across = times(across, wide / 32.0 / length(across));
                    let third = cross(along, across);
                    let third = times(third, wide / 32.0 / length(third));
                    Solid::of(times(add(a, b), 0.5), [along, across, third]).unwrap()
                })
                .collect()
        })
    }

    /// A low hind body and a wide front one, and four pairs of legs that sprawl, the first two on the front one: each leg in
    /// one piece, or in two with a knee. The two bodies are first, then the legs from front to back, left before right.
    pub fn sprawler(knees: bool) -> Vec<Solid> {
        let mut all = vec![
            solid([-6.0, 5.0, -15.0], [12.0, 9.0, 14.0]),
            solid([-5.0, 5.0, -1.0], [10.0, 6.0, 9.0]),
        ];
        for (hip, out) in [(6.0, 14.0), (2.5, 5.0), (-2.5, -4.0), (-6.0, -13.0)] {
            let (foot, knee) = ([17.0, 0.0, out], [11.0, 12.0, (hip + out) / 2.0]);
            let half = if hip > 0.0 { 4.5 } else { 5.5 };
            let hip = [half, 8.0, hip];
            let line = [hip, knee, foot];
            let line = if knees { &line[..] } else { &[hip, foot][..] };
            all.extend(limb(line, 1.6).into_iter().flatten());
        }
        all
    }

    /// How a [`scorpion`] is made, in texels.
    #[derive(Clone, Copy, Debug)]
    pub struct Flat {
        /// How high its belly and the tips of its legs are.
        pub belly: f32,
        pub foot: f32,
        pub joints: usize,
        pub thick: f32,
        /// How far its legs reach out from its side.
        pub out: f32,
    }

    /// A long flat mob: three plates and a head, a raised tail of five boxes, then four pairs of thin legs from front to back,
    /// left before right, then the claws.
    pub fn scorpion(of: Flat) -> Vec<Solid> {
        let mut all = vec![
            solid([-4.0, of.belly, -3.0], [8.0, of.thick, 7.0]),
            solid([-3.6, of.belly, -7.0], [7.2, of.thick, 4.0]),
            solid([-3.2, of.belly, -11.0], [6.4, of.thick, 4.0]),
            solid([-3.2, of.belly, 4.0], [6.4, of.thick, 4.0]),
        ];
        let (mut y, mut z) = (of.belly + 1.0, -11.0);
        for (up, back) in [(1.0, 3.0), (3.0, 3.0), (4.0, 1.0), (4.0, -2.0), (1.0, -4.0)] {
            all.push(solid([-1.0, y, z - 3.0], [2.0, 2.5, 3.0]));
            (y, z) = (y + up, z - back);
        }
        let hip = of.belly + of.thick / 2.0;
        for row in 0..4 {
            let z = 3.2 - 2.0 * row as f32;
            let knee = [4.0 + of.out * 0.5, hip + 2.0, z + 0.3];
            let line = [
                [3.7, hip, z],
                knee,
                [4.0 + of.out * 0.8, (knee[1] + of.foot) / 2.0, z + 0.5],
                [4.0 + of.out, of.foot, z + 0.6],
            ];
            let line = match of.joints {
                1 => vec![line[0], line[3]],
                2 => vec![line[0], line[1], line[3]],
                _ => line.to_vec(),
            };
            all.extend(limb(&line, 0.8).into_iter().flatten());
        }
        let arm = of.belly + 1.5;
        let line = [[2.5, arm, 7.0], [5.5, arm, 11.0], [4.0, arm, 17.0]];
        all.extend(limb(&line, 2.0).into_iter().flatten());
        all
    }

    /// Scorpions of many shapes, and the boxes of the legs of each.
    pub fn scorpions() -> Vec<(Flat, Vec<Vec<usize>>)> {
        let mut all = Vec::new();
        for belly in [0.2, 1.0, 2.0] {
            for foot in [0.0, 1.0] {
                for joints in [1, 2, 3] {
                    for thick in [2.0, 4.0] {
                        for out in [3.0, 5.0, 8.0] {
                            let of = Flat {
                                belly,
                                foot,
                                joints,
                                thick,
                                out,
                            };
                            let leg = |n: usize| (9 + n * joints..9 + (n + 1) * joints).collect();
                            // Tips as high as the hips are no legs of this kind.
                            if foot < belly + thick / 2.0 {
                                all.push((of, (0..8).map(leg).collect()));
                            }
                        }
                    }
                }
            }
        }
        all
    }

    pub fn scaled(all: &[Solid], by: f32) -> Vec<Solid> {
        let one = |s: &Solid| Solid {
            at: times(s.at, by),
            axes: s.axes,
            half: times(s.half, by),
        };
        all.iter().map(one).collect()
    }

    #[test]
    fn thin_legs_beside_a_flat_body_are_legs_and_claws_and_tail_are_not() {
        let mut wrong = Vec::new();
        for (of, legs) in scorpions() {
            for scale in [1.0, 0.5, 0.2, 0.1] {
                let all = scaled(&scorpion(of), scale);
                if boxes(&all) != legs {
                    wrong.push((of, scale, boxes(&all)));
                }
            }
        }
        assert!(wrong.is_empty(), "{} {:?}", wrong.len(), wrong.first());
    }

    #[test]
    fn spikes_on_the_sides_of_a_mob_on_short_legs_are_no_legs() {
        for high in [0.5, 1.0, 2.0, 3.0] {
            let mut all = vec![
                solid([-4.0, high, -8.0], [8.0, 8.0, 16.0]),
                solid([-3.0, high + 3.0, 8.0], [6.0, 6.0, 6.0]),
            ];
            all.extend(pair([1.5, 0.0, 4.0], [2.0, high, 2.0]));
            all.extend(pair([1.5, 0.0, -7.0], [2.0, high, 2.0]));
            for z in [3.0, -1.0, -5.0] {
                all.extend(pair([4.0, high + 1.0, z], [4.0, 1.0, 1.0]));
            }
            assert_eq!(boxes(&all), [[2], [3], [4], [5]], "{high}");
        }
    }

    #[test]
    fn a_mob_is_read_the_same_however_small_it_is() {
        for (name, all) in [
            ("beast", beast()),
            ("biped", biped()),
            ("bird", bird()),
            ("crawler", crawler()),
            ("sprawler", sprawler(true)),
            ("heavy", heavy(0.0, 0.0)),
            ("clawed", clawed()),
        ] {
            let full = Build::new(&all).unwrap();
            for scale in [0.4, 0.2, 0.1, 0.05] {
                let small = Build::new(&scaled(&all, scale)).unwrap();
                assert_eq!(sets(&small), sets(&full), "{name} {scale}");
                assert_eq!(small.body, full.body, "{name} {scale}");
            }
            assert!(
                grown(&all) == all,
                "{name}: large enough to be read as it is"
            );
        }
    }

    #[test]
    fn the_log_tells_what_was_decided_and_no_shape() {
        let of = Flat {
            belly: 1.0,
            foot: 0.0,
            joints: 2,
            thick: 2.0,
            out: 5.0,
        };
        let all = scorpion(of);
        assert_eq!(
            Build::new(&all).unwrap().told(all.len()),
            "29 parts, many legs (4 right, 4 left), head yes, tail yes; no legs: 2 of the head"
        );
        let blob = [solid([-4.0, 0.0, -4.0], [8.0, 8.0, 8.0])];
        assert_eq!(
            Build::new(&blob).unwrap().told(1),
            "1 parts, no legs (0 right, 0 left), head no, tail no; no legs: none"
        );
    }

    fn sets(build: &Build) -> Vec<(bool, Vec<usize>)> {
        let sorted = |l: &Leg| {
            let mut boxes = l.boxes.clone();
            boxes.sort_unstable();
            (l.left, boxes)
        };
        build.legs.iter().map(sorted).collect()
    }

    /// The legs of [`sprawler`] in the order of a build.
    fn sprawling(knees: bool) -> Vec<(bool, Vec<usize>)> {
        let of = |n: usize| {
            if knees {
                vec![2 + 2 * n, 3 + 2 * n]
            } else {
                vec![2 + n]
            }
        };
        (0..4)
            .flat_map(|row| [(false, of(2 * row + 1)), (true, of(2 * row))])
            .collect()
    }

    #[test]
    fn legs_on_a_front_body_that_looks_like_a_head_are_legs() {
        for knees in [false, true] {
            let all = sprawler(knees);
            let build = Build::new(&all).unwrap();
            assert_eq!(sets(&build), sprawling(knees), "{knees}");
            assert_eq!(build.rows(), 4);
        }
    }

    #[test]
    fn small_things_low_beside_the_trunk_take_no_leg_away() {
        for knees in [false, true] {
            // Under the front body, before it, held low in front, and flaps under its throat.
            for (min, size) in [
                ([1.0, 2.0, 6.0], [2.0, 4.0, 2.0]),
                ([1.0, 1.5, 8.0], [2.0, 5.0, 2.0]),
                ([3.0, 1.5, 8.0], [3.0, 4.0, 7.0]),
                ([2.0, 2.0, 2.0], [1.0, 4.0, 6.0]),
                ([2.0, 2.0, -8.0], [2.0, 4.0, 2.0]),
            ] {
                let mut all = sprawler(knees);
                all.extend(pair(min, size));
                let build = Build::new(&all).unwrap();
                assert_eq!(sets(&build), sprawling(knees), "{knees} {min:?}");
            }
        }
        // A low trunk with a head of its own, two pairs of legs out to the sides and two flaps at the throat.
        let mut all = vec![
            solid([-4.0, 3.0, -9.0], [8.0, 5.0, 18.0]),
            solid([-3.0, 4.0, 9.0], [6.0, 4.0, 7.0]),
        ];
        for z in [6.0, -6.0] {
            let line = [[3.5, 5.0, z], [10.0, 5.0, z], [12.0, 0.0, z + 1.0]];
            all.extend(limb(&line, 2.0).into_iter().flatten());
        }
        let bare = Build::new(&all).unwrap();
        let legs = [[4, 5], [2, 3], [8, 9], [6, 7]].map(Vec::from);
        assert_eq!(
            sets(&bare).into_iter().map(|l| l.1).collect::<Vec<_>>(),
            legs
        );
        all.extend(pair([1.5, 0.5, 7.0], [1.0, 3.0, 3.0]));
        assert_eq!(sets(&Build::new(&all).unwrap()), sets(&bare));
    }

    #[test]
    fn a_wing_of_several_rows_is_no_pair_of_legs() {
        for down in [-20.0, 10.0, 30.0, 40.0, 50.0, 60.0] {
            let mut all = flapper(down);
            let legs = Build::new(&flapper(0.0)).unwrap().legs;
            for i in 3..9 {
                let mut row = all[i];
                (row.half[2], row.at[2]) = (2.5 / 16.0, -5.5 / 16.0);
                all.push(row);
            }
            assert_eq!(Build::new(&all).unwrap().legs, legs, "{down}");
        }
    }

    /// `all` with a fore and a hind wing a side, hinged apart from each other at `hip` and hanging `down` by so many degrees.
    fn four_winged(mut all: Vec<Solid>, hip: [f32; 2], down: f32, thick: f32) -> Vec<Solid> {
        for z in [1.0, -4.0] {
            for side in [-1.0, 1.0] {
                let hip = [side * hip[0], hip[1], z].map(|v| v / 16.0);
                let turn = Op::Turn([0.0, 0.0, 1.0], -side * down, [0.0; 3]);
                let pose = Affine::NONE.then(Op::Move(hip)).then(turn);
                let [a, b] = [[0.0; 3], [side * 18.0, thick, 3.0]].map(|p| times(p, 1.0 / 16.0));
                all.push(Solid::new(&pose, a, b).unwrap());
            }
        }
        all
    }

    /// Pairs of legs with a knee at each `z` of a low trunk.
    fn kneed(all: &mut Vec<Solid>, rows: &[f32]) {
        for &z in rows {
            let line = [[3.5, 6.0, z], [9.0, 8.0, z], [12.0, 0.0, z]];
            all.extend(limb(&line, 1.6).into_iter().flatten());
        }
    }

    fn boxes(all: &[Solid]) -> Vec<Vec<usize>> {
        let mut boxes: Vec<_> = sets(&Build::new(all).unwrap())
            .into_iter()
            .map(|l| l.1)
            .collect();
        boxes.sort();
        boxes
    }

    /// So many legs of two boxes that follow each other.
    fn twos(first: usize, count: usize) -> Vec<Vec<usize>> {
        (0..count)
            .map(|n| vec![first + 2 * n, first + 2 * n + 1])
            .collect()
    }

    #[test]
    fn wings_apart_from_each_other_are_no_legs() {
        let mut wrong = Vec::new();
        for thick in [0.0, 1.0] {
            for down in [0.0, 20.0, 30.0, 35.0, 40.0, 50.0, 60.0, 70.0] {
                let mut two = bird();
                two.drain(3..5);
                let two = four_winged(two, [3.0, 10.0], down, thick);
                if boxes(&two) != [[3, 5], [4, 6]] {
                    wrong.push(("two legs", thick, down, boxes(&two)));
                }
                let mut six = vec![
                    solid([-4.0, 4.0, -8.0], [8.0, 5.0, 14.0]),
                    solid([-3.0, 4.0, 6.0], [6.0, 4.0, 4.0]),
                ];
                kneed(&mut six, &[4.0, 0.0, -5.0]);
                let six = four_winged(six, [2.0, 9.0], down, thick);
                if boxes(&six) != twos(2, 6) {
                    wrong.push(("six legs", thick, down, boxes(&six)));
                }
            }
        }
        assert!(wrong.is_empty(), "{wrong:?}");
    }

    #[test]
    fn claws_held_low_before_the_head_are_no_legs() {
        let mut wrong = Vec::new();
        // How far the elbow and the tip are out, and how far ahead of the hip; held before the head, before a body without
        // one, and bowed out round the head.
        let ahead = [7.0, 6.0, 3.0, 9.0];
        for (skull, [elbow, tip, near, far]) in
            [(true, ahead), (false, ahead), (true, [10.0, 8.0, 2.0, 8.0])]
        {
            for low in [1.0, 2.0, 3.0, 5.0] {
                let long = if skull { 14.0 } else { 18.0 };
                let mut all = vec![
                    solid([-4.0, 4.0, -8.0], [8.0, 5.0, long]),
                    solid([-1.0, 9.0, -12.0], [2.0, 10.0, 2.0]),
                ];
                if skull {
                    all.push(solid([-3.0, 4.0, 6.0], [6.0, 4.0, 4.0]));
                }
                let first = all.len();
                kneed(&mut all, &[4.0, 1.0, -2.0, -5.0]);
                let line = [
                    [2.5, 6.0, 9.0],
                    [elbow, low + 2.0, 9.0 + near],
                    [tip, low, 9.0 + far],
                ];
                all.extend(limb(&line, 2.0).into_iter().flatten());
                if boxes(&all) != twos(first, 8) {
                    wrong.push((skull, elbow, low, boxes(&all)));
                }
            }
        }
        assert!(wrong.is_empty(), "{wrong:?}");
    }

    #[test]
    fn legs_that_sprawl_far_ahead_are_legs() {
        for skull in [true, false] {
            for ahead in [30.0_f32, 45.0, 60.0, 75.0] {
                let long = if skull { 14.0 } else { 18.0 };
                let mut all = vec![solid([-4.0, 4.0, -8.0], [8.0, 5.0, long])];
                if skull {
                    all.push(solid([-3.0, 4.0, 6.0], [6.0, 4.0, 4.0]));
                }
                let first = all.len();
                for (z, by) in [(4.0, 1.0), (1.5, 0.33), (-1.5, -0.33), (-5.0, -1.0)] {
                    let (sin, cos) = (ahead * by).to_radians().sin_cos();
                    let at = |out: f32, y: f32| [3.5 + out * cos, y, z + out * sin];
                    let line = [at(0.0, 6.0), at(6.0, 10.0), at(11.0, 0.0)];
                    all.extend(limb(&line, 1.6).into_iter().flatten());
                }
                assert_eq!(boxes(&all), twos(first, 8), "{skull} {ahead}");
            }
        }
    }

    /// A bird whose feet are three toes ahead and one behind, each a box of its own; the toes of a foot follow each other.
    pub fn clawed() -> Vec<Solid> {
        let mut all = bird();
        all.truncate(7);
        for side in [-1.0, 1.0] {
            for (out, long) in [(-30.0, 3.0), (0.0, 4.0), (30.0, 3.0), (180.0, 2.0)] {
                let pose = Affine::NONE
                    .then(Op::Move([side * 1.8 / 16.0, 0.0, 0.5 / 16.0]))
                    .then(Op::Turn([0.0, 1.0, 0.0], out, [0.0; 3]));
                let ends = [[-0.4, 0.0, 0.3], [0.4, 0.8, long]];
                let [a, b] = ends.map(|p| times(p, 1.0 / 16.0));
                all.push(Solid::new(&pose, a, b).unwrap());
            }
        }
        all
    }

    #[test]
    fn toes_are_of_the_leg_they_are_on() {
        let all = clawed();
        let build = Build::new(&all).unwrap();
        assert!(build.is_biped());
        let legs = [
            (false, vec![5, 7, 8, 9, 10]),
            (true, vec![6, 11, 12, 13, 14]),
        ];
        assert_eq!(sets(&build), legs);
        let on = |part: &str| build.host(&all, part).solid;
        assert_eq!((on("right_leg"), on("left_leg")), (5, 6));
        assert_eq!((on("right_foot"), on("left_foot")), (8, 12));
        // Toes that are cubes.
        let mut all = bird();
        all.truncate(7);
        for side in [-1.8, 1.8] {
            for (x, z) in [(-1.2, 1.0), (0.0, 1.4), (1.2, 1.0)] {
                all.push(solid([side - 0.5 + x, 0.0, z], [1.0; 3]));
            }
        }
        assert_eq!(boxes(&all), [[5, 7, 8, 9], [6, 10, 11, 12]]);
        // Legs as short as they are thick under a pack on each side.
        let mut all = vec![
            solid([-5.0, 4.0, -9.0], [10.0, 8.0, 18.0]),
            solid([-3.0, 7.0, 9.0], [6.0, 6.0, 6.0]),
        ];
        all.extend(pair([2.0, 0.0, 5.0], [4.0; 3]));
        all.extend(pair([2.0, 0.0, -9.0], [4.0; 3]));
        all.extend(pair([5.0, 3.0, -9.0], [3.0, 8.0, 18.0]));
        assert_eq!(boxes(&all), [[2], [3], [4], [5]]);
        // Sheets without thickness on top of each other are nobody's toes, and end the search.
        let mut all = bird();
        for _ in 0..3 {
            all.extend(pair([4.0, 0.0, 6.0], [3.0, 0.0, 3.0]));
        }
        assert!(Build::new(&all).is_some());
        // A thick shank with plump toes.
        let mut all = beast();
        for (x, z) in [(2.0, 5.0), (2.0, -9.0)] {
            for n in 0..3 {
                all.extend(pair([x + 1.4 * n as f32, 0.0, z + 4.0], [1.2, 1.0, 2.0]));
            }
        }
        let build = Build::new(&all).unwrap();
        assert_eq!(build.legs.len(), 4);
        assert!(build.legs.iter().all(|l| l.boxes.len() == 4));
        assert_eq!(build.host(&all, "front_left_leg").solid, 5);
    }

    #[test]
    fn a_slab_on_the_back_is_of_the_trunk() {
        let all = heavy(0.0, 0.0);
        let build = Build::new(&all).unwrap();
        for role in [Role::Trunk, Role::Other] {
            let stack = build.stack(&all, build.body, role).unwrap();
            for i in [0, 1, 2, 10] {
                assert!(stack.boxes.contains(&i) && stack.round.contains(&i), "{i}");
            }
            assert_eq!(stack.boxes.len(), 4);
        }
        assert_ne!(build.neck, Some(10));
    }

    #[test]
    fn what_is_raised_on_the_back_is_of_the_trunk_however_small_beside_it() {
        // A huge trunk, a head before it; on the back a thin sheet, a slab a little above it, steps, a low hump.
        let bare = || {
            let mut all = vec![
                solid([-16.0, 20.0, -24.0], [32.0, 32.0, 48.0]),
                solid([-8.0, 34.0, 24.0], [16.0, 16.0, 12.0]),
            ];
            all.extend(pair([8.0, 0.0, 14.0], [8.0, 20.0, 8.0]));
            all.extend(pair([8.0, 0.0, -22.0], [8.0, 20.0, 8.0]));
            all
        };
        let one = |min: V3, size: V3| vec![solid(min, size)];
        let steps = |count: usize| {
            let step = |n: usize| {
                let n = n as f32;
                let size = [30.0 - 1.5 * n, 1.0, 44.0 - 2.0 * n];
                solid([-size[0] / 2.0, 52.0 + n, -size[2] / 2.0], size)
            };
            (0..count).map(step).collect::<Vec<_>>()
        };
        for (what, more) in [
            ("sheet", one([-7.0, 52.1, -12.0], [14.0, 0.0, 20.0])),
            ("slab", one([-7.0, 52.0, -12.0], [14.0, 1.0, 20.0])),
            ("above", one([-7.0, 52.4, -12.0], [14.0, 1.0, 20.0])),
            ("hump", one([-5.0, 51.5, -8.0], [10.0, 5.5, 14.0])),
            ("steps", steps(6)),
            ("many steps", steps(16)),
        ] {
            let mut all = bare();
            all.extend(more);
            let build = Build::new(&all).unwrap();
            assert_eq!((build.body, build.head), (0, Some(1)), "{what}");
            assert_eq!((build.neck, build.tail), (None, None), "{what}");
            assert_eq!(build.legs.len(), 4, "{what}");
            let stack = build.stack(&all, 0, Role::Trunk).unwrap();
            for i in 6..all.len() {
                assert!(
                    stack.boxes.contains(&i) && stack.round.contains(&i),
                    "{what} {i}"
                );
            }
        }
        // A pimple, a fin and a pack beside the back are not.
        for (what, min, size) in [
            ("pimple", [-1.0, 52.0, 0.0], [2.0, 1.0, 2.0]),
            ("fin", [-0.5, 52.0, -12.0], [1.0, 9.0, 24.0]),
            ("tower", [-4.0, 52.0, -4.0], [8.0, 12.0, 8.0]),
        ] {
            let mut all = bare();
            all.push(solid(min, size));
            let build = Build::new(&all).unwrap();
            let stack = build.stack(&all, 0, Role::Trunk);
            assert!(stack.is_none_or(|s| !s.boxes.contains(&6)), "{what}");
        }
    }

    #[test]
    fn the_build_most_poses_show_is_taken() {
        let odd = flapper(80.0);
        let poses = [
            odd.clone(),
            flapper(20.0),
            odd,
            flapper(-10.0),
            flapper(45.0),
        ];
        let (nth, build) = Build::agreed(&poses).unwrap();
        assert_eq!(build.legs, Build::new(&flapper(0.0)).unwrap().legs);
        assert!(nth <= 1);
        // A pose with other boxes says nothing about these.
        let poses = [beast(), biped(), biped(), biped()];
        assert_eq!(
            Build::agreed(&poses),
            Some((0, Build::new(&beast()).unwrap()))
        );
        assert_eq!(Build::agreed(&[]), None);
        assert_eq!(Build::agreed(&[Vec::new(), beast()]), None);
    }

    #[test]
    fn boxes_that_lie_in_each_other_are_one_part() {
        for all in [beast(), biped(), bird(), crawler()] {
            let build = Build::new(&all).unwrap();
            for host in 0..all.len() {
                assert_eq!(build.stack(&all, host, Role::Other), None, "{host}");
            }
        }
        let mut all = beast();
        // Inside out: two more of the trunk, two more of the head, a wing and an ear that reach in, a crest.
        all.extend([
            solid([-7.0, 13.0, -8.0], [14.0, 7.0, 16.0]),
            solid([-5.0, 11.0, -9.5], [10.0, 12.0, 19.0]),
            solid([-5.0, 17.0, 9.5], [10.0, 6.0, 5.0]),
            solid([-3.0, 15.0, 8.5], [6.0, 10.0, 7.0]),
            solid([5.5, 14.0, -6.0], [2.0, 6.0, 10.0]),
            solid([3.5, 19.0, 11.0], [2.0, 6.0, 2.0]),
            solid([-0.1, 20.0, -9.0], [0.2, 6.0, 18.0]),
        ]);
        let build = Build::new(&all).unwrap();
        let of = |part: &str, role: Role| {
            let mut found = build
                .stack(&all, build.host(&all, part).solid, role)
                .unwrap()
                .boxes;
            found.sort_unstable();
            found
        };
        assert_eq!(of("torso", Role::Trunk), [0, 8, 9]);
        assert_eq!(of("head", Role::Other), [1, 10, 11]);
    }

    #[test]
    fn what_is_in_a_slab_of_a_turned_box_is_measured() {
        let turned = Affine::NONE.then(Op::Turn([0.0, 0.0, 1.0], 45.0, [0.0; 3]));
        let tall = Solid::new(&turned, [-1.0, -1.0, -1.0], [1.0, 1.0, 1.0]).unwrap();
        let frame = Solid::new(&Affine::NONE, [-1.0; 3], [1.0; 3]).unwrap();
        let near = |a: f32, b: f32| assert!((a - b).abs() < 1e-4, "{a} {b}");
        let [low, high] = tall.extent(&frame, None).unwrap();
        near(low[1], -(2.0_f32.sqrt()));
        near(high[2], 1.0);
        let [_, high] = tall.extent(&frame, Some((1, [1.0, 1.2]))).unwrap();
        near(high[0], 2.0_f32.sqrt() - 1.0);
        assert_eq!(tall.extent(&frame, Some((1, [2.0, 3.0]))), None);
        assert!(tall.sunk(&frame, 0.1) && tall.crosses([0.0; 3], [0.0; 3]));
        assert!(tall.crosses([0.0, 3.0, 0.0], [0.0, 1.0, 0.0]));
        assert!(!tall.crosses([1.2, 3.0, 0.0], [1.2, 1.0, 0.0]));
    }

    /// A bird whose wings of three pieces hang `down` by so many degrees; at 40 the tips are lower than the feet.
    pub fn flapper(down: f32) -> Vec<Solid> {
        let mut all = bird();
        let still = all.split_off(5);
        all.truncate(3);
        for side in [-1.0, 1.0] {
            for n in 0..3 {
                let hip = [side * 3.0 / 16.0, 10.0 / 16.0, 0.0];
                let pose = Affine::NONE.then(Op::Move(hip)).then(Op::Turn(
                    [0.0, 0.0, 1.0],
                    -side * down,
                    [0.0; 3],
                ));
                let from = n as f32 * 6.0;
                let ends = [[side * from, 0.0, -3.0], [side * (from + 6.0), 1.0, 3.0]];
                let [a, b] = ends.map(|p| times(p, 1.0 / 16.0));
                all.push(Solid::new(&pose, a, b).unwrap());
            }
        }
        // The legs and the feet are the last four.
        all.extend(still);
        all
    }

    /// A heavy mob: a trunk and a head of three boxes, a nose down to the ground that is swung to its left and back, a slab
    /// on its back, then legs of three boxes, the front ones first, right before left.
    pub fn heavy(aside: f32, back: f32) -> Vec<Solid> {
        let mut all = vec![
            solid([-7.0, 14.0, -13.0], [14.0, 18.0, 26.0]),
            solid([-9.0, 15.0, -14.0], [18.0, 15.0, 28.0]),
            solid([-11.0, 16.0, -12.0], [22.0, 11.0, 24.0]),
            solid([-5.0, 22.0, 14.0], [10.0, 14.0, 14.0]),
            solid([-6.0, 23.0, 14.5], [12.0, 11.0, 13.0]),
            solid([-7.0, 24.0, 15.0], [14.0, 8.0, 12.0]),
        ];
        let root = [0.0, 26.0 / 16.0, 28.0 / 16.0];
        let pose = Affine::NONE
            .then(Op::Move(root))
            .then(Op::Turn([1.0, 0.0, 0.0], back, [0.0; 3]))
            .then(Op::Turn([0.0, 0.0, 1.0], aside, [0.0; 3]));
        for n in 0..4 {
            let top = -6.4 * n as f32;
            let ends = [[-2.0, top - 7.0, -1.0], [2.0, top, 3.0]];
            let [a, b] = ends.map(|p| times(p, 1.0 / 16.0));
            all.push(Solid::new(&pose, a, b).unwrap());
        }
        all.push(solid([-6.0, 32.0, -12.0], [12.0, 1.0, 20.0]));
        for z in [5.0, -11.0] {
            all.extend(pair([3.0, 0.0, z], [6.0, 16.0, 6.0]));
            all.extend(pair([2.5, 1.0, z - 0.5], [7.0, 10.0, 7.0]));
            all.extend(pair([2.0, 2.0, z - 1.0], [8.0, 7.0, 8.0]));
        }
        all
    }

    fn at(all: &[Solid], part: &str) -> usize {
        let build = Build::new(all).unwrap();
        let host = build.host(all, part);
        assert!(host.found, "{part}");
        host.solid
    }

    #[test]
    fn a_four_legged_mob_is_read_off_its_boxes() {
        let all = beast();
        for (part, i) in [
            ("torso", 0),
            ("head", 1),
            ("left_eye", 1),
            ("nose", 2),
            ("jaw", 2),
            ("tail", 3),
            ("front_right_leg", 4),
            ("front_left_leg", 5),
            ("front_left_foot", 5),
            ("rear_right_leg", 6),
            ("rear_left_foot", 7),
        ] {
            assert_eq!(at(&all, part), i, "{part}");
        }
        assert!(!Build::new(&all).unwrap().is_biped());
    }

    #[test]
    fn a_two_legged_mob_and_a_bird_are_told_from_a_beast() {
        let all = biped();
        for (part, i) in [
            ("torso", 0),
            ("head", 1),
            ("right_arm", 2),
            ("left_hand", 3),
            ("right_leg", 4),
            ("left_foot", 5),
        ] {
            assert_eq!(at(&all, part), i, "{part}");
        }
        assert!(Build::new(&all).unwrap().is_biped());

        let all = bird();
        for (part, i) in [
            ("torso", 0),
            ("head", 1),
            ("beak", 2),
            ("right_leg", 5),
            ("left_leg", 6),
            ("right_foot", 7),
            ("left_foot", 8),
        ] {
            assert_eq!(at(&all, part), i, "{part}");
        }
        let build = Build::new(&all).unwrap();
        assert!(build.is_biped());
        assert!(build.host(&all, "left_foot").foot && !build.host(&all, "left_leg").foot);
    }

    #[test]
    fn many_legs_share_the_six_of_the_plan() {
        let all = crawler();
        let build = Build::new(&all).unwrap();
        assert_eq!((build.rows(), build.legs.len()), (4, 8));
        assert_eq!((at(&all, "torso"), at(&all, "head")), (0, 2));
        assert_eq!(at(&all, "thorax"), build.thorax.unwrap());
        // Odd ones on the left, the first pair in front and the last pair behind.
        assert_eq!((at(&all, "leg_1"), at(&all, "leg_2")), (4, 3));
        assert_eq!((at(&all, "leg_5"), at(&all, "leg_6")), (10, 9));
        assert!([5, 6, 7, 8].contains(&at(&all, "leg_3")));
    }

    #[test]
    fn a_part_without_a_box_goes_on_the_body() {
        let slime = [solid([-4.0, 0.0, -4.0], [8.0, 8.0, 8.0])];
        let build = Build::new(&slime).unwrap();
        for part in ["head", "left_fin", "rear_left_leg", "leg_3", "left_gill"] {
            let host = build.host(&slime, part);
            assert!(host.solid == 0 && !host.found, "{part}");
        }
        assert_eq!(build.rows(), 0);
        assert!(!build.is_biped());
    }

    #[test]
    fn strange_boxes_are_left_out_and_never_panic() {
        assert_eq!(Build::new(&[]), None);
        let none = &Affine::NONE;
        assert_eq!(Solid::new(none, [0.0; 3], [0.0; 3]), None);
        assert_eq!(Solid::new(none, [0.0; 3], [1.0, 0.0, 0.0]), None);
        assert_eq!(Solid::new(none, [f32::NAN; 3], [1.0; 3]), None);
        assert_eq!(Solid::new(none, [0.0; 3], [f32::INFINITY, 1.0, 1.0]), None);
        assert_eq!(Solid::new(none, [0.0; 3], [1e6; 3]), None);
        let broken = none.then(Op::Scale([f32::NAN, 1.0, 1.0]));
        assert_eq!(Solid::new(&broken, [0.0; 3], [1.0; 3]), None);
        assert_eq!(none.then(Op::Turn([0.0; 3], 30.0, [0.0; 3])), *none);
        let flat = Solid::new(none, [0.0; 3], [1.0, 0.0, 1.0]).unwrap();
        assert!(flat.half[1] == 0.0 && (flat.axes[1][1].abs() - 1.0).abs() < 1e-6);
        // The same box a hundred times over.
        let same = vec![flat; MAX_BOXES + 50];
        let build = Build::new(&same).unwrap();
        assert!(build.body < MAX_BOXES);
        for part in ["torso", "head", "leg_9", "leg_x", "", "left_leg"] {
            assert!(build.host(&same, part).solid < same.len());
        }
    }

    #[test]
    fn six_quads_with_eight_corners_are_a_box() {
        let turned = Affine::NONE.then(Op::Move([1.0, 2.0, 3.0])).then(Op::Turn(
            [0.0, 1.0, 0.0],
            30.0,
            [0.0; 3],
        ));
        let c = |x: f32, y: f32, z: f32| turned.point([x * 0.5, y * 0.25, z]);
        let quads = [
            [c(0., 1., 0.), c(0., 0., 0.), c(1., 0., 0.), c(1., 1., 0.)],
            [c(0., 1., 1.), c(0., 0., 1.), c(1., 0., 1.), c(1., 1., 1.)],
            [c(0., 1., 0.), c(0., 0., 0.), c(0., 0., 1.), c(0., 1., 1.)],
            [c(1., 1., 0.), c(1., 0., 0.), c(1., 0., 1.), c(1., 1., 1.)],
            [c(0., 0., 0.), c(0., 0., 1.), c(1., 0., 1.), c(1., 0., 0.)],
            [c(0., 1., 0.), c(0., 1., 1.), c(1., 1., 1.), c(1., 1., 0.)],
        ];
        let found = Solid::of_quads(&quads).unwrap();
        let direct = Solid::new(&turned, [0.0; 3], [0.5, 0.25, 1.0]).unwrap();
        assert!(length(sub(found.at, direct.at)) < 1e-4);
        assert!((found.volume() - direct.volume()).abs() < 1e-4);
        assert!((found.reach(0) - direct.reach(0)).abs() < 1e-4);
        let mut open = quads;
        open[5] = open[5].map(|p| add(p, [0.0, 0.4, 0.0]));
        assert_eq!(Solid::of_quads(&open), None);
        assert_eq!(Solid::of_quads(&quads[..5]), None);
        assert!(Solid::of_quad(quads[0]).is_some_and(|s| s.half[2] == 0.0));
    }

    #[test]
    fn poses_follow_the_steps_of_the_stack() {
        let pose = Affine::NONE
            .then(Op::Move([1.0, 0.0, 0.0]))
            .then(Op::Turn([0.0, 0.0, 2.0], 90.0, [0.0; 3]))
            .then(Op::Scale([2.0, 1.0, 1.0]));
        let p = pose.point([1.0, 0.0, 0.0]);
        assert!(length(sub(p, [1.0, 2.0, 0.0])) < 1e-5, "{p:?}");
        let about = Affine::NONE.then(Op::Turn([0.0, 1.0, 0.0], 77.0, [3.0, 0.0, -2.0]));
        let still = about.point([3.0, 5.0, -2.0]);
        assert!(length(sub(still, [3.0, 5.0, -2.0])) < 1e-4, "{still:?}");
    }

    #[test]
    fn a_leg_swings_forward_from_its_hip() {
        let mut all = beast();
        let hip = [3.0 / 16.0, 12.0 / 16.0, 7.0 / 16.0];
        let swung = Affine::NONE.then(Op::Turn([1.0, 0.0, 0.0], -30.0, hip));
        all[5] = Solid::new(
            &swung,
            [2.0 / 16.0, 0.0, 5.0 / 16.0],
            [6.0 / 16.0, 12.0 / 16.0, 9.0 / 16.0],
        )
        .unwrap();
        let build = Build::new(&all).unwrap();
        let (_, angle) = build.swing(&all, build.leg(true, 0, 2).unwrap()).unwrap();
        assert!((angle.to_degrees() - 30.0).abs() < 0.1, "{angle}");
        let (_, rest) = build.swing(&all, build.leg(false, 0, 2).unwrap()).unwrap();
        assert!(rest.abs() < 1e-4);
    }

    #[test]
    fn the_size_is_that_of_the_trunk_the_head_and_the_legs() {
        let all = beast();
        let size = Build::new(&all).unwrap().size(&all);
        assert!((size.height - 1.5).abs() < 1e-4 && (size.width - 0.9).abs() < 1e-4);
        assert!((size.middle - 0.75).abs() < 1e-4 && (size.flank - 0.375).abs() < 1e-4);
        assert!((size.length - 1.5).abs() < 1e-4);
    }
}
