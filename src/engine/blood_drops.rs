//! Client: the blood that falls from open wounds and the spots it leaves on the ground for a moment. Both are whole
//! texels, unlit quads shaded by the light where they are.

use mod_api::*;
use std::sync::Mutex;
use std::time::{Duration, Instant};

const LIFETIME: Duration = Duration::from_secs(4);
/// Only the wet middle of a spot shows for its last part.
const DRYING: Duration = Duration::from_millis(1200);
const SPOT_CAP: usize = 128;
const DROP_CAP: usize = 64;
const TEXEL: f64 = 1.0 / 16.0;
/// How far below a wound blood still finds the ground, in blocks.
const REACH: f64 = 3.0;
const DARK: u32 = 0x6E0B0B;
const WET: u32 = 0x9E1414;
/// Texels of a spot: across, along, whether it is wet. The first is the middle.
const SHAPES: [&[(i32, i32, bool)]; 4] = [
    &[(0, 0, true), (1, 0, false), (0, 1, false)],
    &[
        (0, 0, true),
        (1, 0, true),
        (0, 1, false),
        (1, 1, false),
        (2, 1, false),
    ],
    &[(0, 0, true), (-1, 0, false), (0, -1, false), (1, 1, false)],
    &[
        (0, 0, true),
        (0, 1, true),
        (1, 0, false),
        (-1, 1, false),
        (0, 2, false),
    ],
];

/// Texels on the ground, each by its corner in whole texels of the world.
#[derive(Clone, Debug, PartialEq)]
struct Spot {
    cells: Vec<([i64; 2], bool)>,
    y: f64,
    light: f32,
    until: Instant,
}

struct Falling {
    from: [f64; 3],
    at: Instant,
    /// Where it ends, and the spot it leaves there if it meets ground.
    floor: f64,
    spot: Option<Spot>,
    light: f32,
}

#[derive(Default)]
struct Blood {
    level: Option<LevelRef>,
    drops: Vec<Falling>,
    spots: Vec<Spot>,
    fallen: usize,
}

/// Blocks a drop has fallen after `seconds`.
fn fall(seconds: f64) -> f64 {
    8.0 * seconds * seconds
}

impl Blood {
    fn sync(&mut self, level: Option<LevelRef>, gore: bool, now: Instant) {
        if !gore || level.is_none() || self.level != level {
            self.drops.clear();
            self.spots.clear();
        }
        self.level = if gore { level } else { None };
        self.spots.retain(|spot| spot.until > now);
        let mut landed = Vec::new();
        self.drops.retain_mut(|drop| {
            let falls = drop.from[1] - fall(now.saturating_duration_since(drop.at).as_secs_f64())
                > drop.floor;
            if !falls {
                landed.extend(drop.spot.take());
            }
            falls
        });
        for spot in landed {
            if self.spots.len() >= SPOT_CAP {
                self.spots.remove(0);
            }
            self.spots.push(Spot {
                until: now + LIFETIME,
                ..spot
            });
        }
    }

    fn add(&mut self, drop: Falling) {
        if self.drops.len() < DROP_CAP {
            self.fallen = self.fallen.wrapping_add(1);
            self.drops.push(drop);
        }
    }
}

static BLOOD: Mutex<Option<Blood>> = Mutex::new(None);

/// The texels of the `nth` spot around `at`.
fn cells(nth: usize, at: [f64; 3]) -> Vec<([i64; 2], bool)> {
    let [x, z] = [at[0], at[2]].map(|v| (v / TEXEL).floor() as i64);
    // Turned with every round of shapes, so a trail does not repeat one.
    let turn = nth / SHAPES.len();
    SHAPES[nth % SHAPES.len()]
        .iter()
        .map(|&(a, b, wet)| {
            let (a, b) = match turn % 4 {
                0 => (a, b),
                1 => (-b, a),
                2 => (-a, -b),
                _ => (b, -a),
            };
            ([x + i64::from(a), z + i64::from(b)], wet)
        })
        .collect()
}

/// Keeps the texels that lie on the same ground as the first; `floor` answers a column's height.
fn supported(
    cells: Vec<([i64; 2], bool)>,
    floor: impl Fn([f64; 2]) -> Option<f64>,
) -> Option<(f64, Vec<([i64; 2], bool)>)> {
    let middle = |cell: [i64; 2]| cell.map(|v| (v as f64 + 0.5) * TEXEL);
    let y = floor(middle(cells.first()?.0))?;
    let kept = cells
        .into_iter()
        .filter(|(cell, _)| floor(middle(*cell)).is_some_and(|other| (other - y).abs() < 0.001))
        .collect();
    Some((y, kept))
}

fn brightness(host: &dyn Host, level: LevelRef, at: [f64; 3]) -> f32 {
    let pos = at.map(|v| v.floor() as i32);
    let (Some(block), Some(sky)) = (
        level.brightness(host, LightLayer::Block, pos),
        level.brightness(host, LightLayer::Sky, pos),
    ) else {
        return 1.0;
    };
    let light = block
        .max(sky - level.get_sky_darken(host).unwrap_or(0))
        .clamp(0, 15);
    0.25 + 0.75 * light as f32 / 15.0
}

fn shade(color: u32, light: f32) -> u32 {
    let part =
        |shift: u32| (((color >> shift) & 255) as f32 * light.clamp(0.0, 1.0)).round() as u32;
    0xFF00_0000 | (part(16) << 16) | (part(8) << 8) | part(0)
}

/// `client_tick_post`: lets this tick's drops fall from the wounds at `drips`.
pub(super) fn tick(host: &dyn ClientHost, level: Option<LevelRef>, gore: bool, drips: &[[f64; 3]]) {
    let Ok(mut guard) = BLOOD.lock() else { return };
    let blood = guard.get_or_insert_with(Blood::default);
    let now = Instant::now();
    blood.sync(level, gore, now);
    let Some(level) = level.filter(|_| gore) else {
        return;
    };
    for &from in drips {
        let floor = |[x, z]: [f64; 2]| {
            let hit = level
                .clip(
                    host,
                    [x, from[1], z],
                    [x, from[1] - REACH, z],
                    ClipBlock::Collider,
                    ClipFluid::None,
                    CollisionContext::Empty,
                )
                .ok()?;
            match hit {
                ClipOutcome::Hit(hit) if hit.face == BlockFace::Up && !hit.inside => {
                    Some(hit.location[1])
                }
                _ => None,
            }
        };
        let light = brightness(host, level, from);
        let ground = supported(cells(blood.fallen, from), floor);
        let (floor, spot) = match ground {
            Some((y, cells)) => (
                y,
                Some(Spot {
                    cells,
                    y,
                    light: brightness(host, level, [from[0], y + 0.01, from[2]]),
                    until: now,
                }),
            ),
            None => (from[1] - REACH, None),
        };
        blood.add(Falling {
            from,
            at: now,
            floor,
            spot,
            light,
        });
    }
}

fn spot_quads(spot: &Spot, nth: usize, now: Instant, out: &mut Vec<WorldQuad>) {
    let drying = spot.until.saturating_duration_since(now) < DRYING;
    // Spots that overlap keep apart, so they do not flicker.
    let y = spot.y + 0.002 + (nth % 16) as f64 * 0.0002;
    for &([x, z], wet) in &spot.cells {
        if drying && !wet {
            continue;
        }
        let [x, z] = [x, z].map(|v| v as f64 * TEXEL);
        let color = shade(if wet && !drying { WET } else { DARK }, spot.light);
        out.push(WorldQuad::new(
            [
                [x, y, z],
                [x, y, z + TEXEL],
                [x + TEXEL, y, z + TEXEL],
                [x + TEXEL, y, z],
            ],
            color,
            WorldDepth::Tested,
        ));
    }
}

/// A falling drop: one texel wide and two high, crossed so it shows from every side.
fn drop_quads(drop: &Falling, now: Instant, out: &mut Vec<WorldQuad>) {
    let [x, from, z] = drop.from;
    let y = from - fall(now.saturating_duration_since(drop.at).as_secs_f64());
    if y <= drop.floor {
        return;
    }
    let (r, top) = (TEXEL / 2.0, (y + TEXEL).min(from));
    for (dx, dz) in [(r, 0.0), (0.0, r)] {
        for (low, high, color) in [
            (y.max(drop.floor), y + TEXEL / 2.0, WET),
            (y + TEXEL / 2.0, top, DARK),
        ] {
            if high > low {
                let color = shade(color, drop.light);
                out.push(WorldQuad::new(
                    [
                        [x - dx, high, z - dz],
                        [x - dx, low, z - dz],
                        [x + dx, low, z + dz],
                        [x + dx, high, z + dz],
                    ],
                    color,
                    WorldDepth::Tested,
                ));
            }
        }
    }
}

pub fn draw(host: &dyn ClientHost, draw: &mut dyn WorldDrawContext) {
    let level = host.local_player().and_then(|p| p.level(host));
    let gore = super::gore_client::mode(host).is_on();
    let Ok(mut guard) = BLOOD.lock() else { return };
    let Some(blood) = guard.as_mut() else { return };
    let now = Instant::now();
    blood.sync(level, gore, now);
    let mut quads = Vec::new();
    for (nth, spot) in blood.spots.iter().enumerate() {
        spot_quads(spot, nth, now, &mut quads);
    }
    for drop in &blood.drops {
        drop_quads(drop, now, &mut quads);
    }
    if !quads.is_empty() {
        let _ = draw.quads(&quads);
    }
}

pub fn clear() {
    if let Ok(mut guard) = BLOOD.lock() {
        *guard = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const HERE: DimensionKey = DimensionKey::OVERWORLD;

    fn level(dimension: DimensionKey) -> Option<LevelRef> {
        Some(LevelRef::new(WorldEpoch::new(1), dimension))
    }

    fn drop(now: Instant) -> Falling {
        let spot = Spot {
            cells: cells(0, [0.5, 1.0, 0.5]),
            y: 0.0,
            light: 1.0,
            until: now,
        };
        Falling {
            from: [0.5, 1.0, 0.5],
            at: now,
            floor: 0.0,
            spot: Some(spot),
            light: 1.0,
        }
    }

    #[test]
    fn a_drop_falls_then_leaves_a_spot_that_dries_and_goes() {
        let now = Instant::now();
        let mut blood = Blood::default();
        blood.sync(level(HERE), true, now);
        blood.add(drop(now));
        blood.sync(level(HERE), true, now + Duration::from_millis(200));
        assert_eq!((blood.drops.len(), blood.spots.len()), (1, 0));
        let landed = now + Duration::from_millis(400);
        blood.sync(level(HERE), true, landed);
        assert_eq!((blood.drops.len(), blood.spots.len()), (0, 1));
        let shown = |at: Instant| {
            let mut quads = Vec::new();
            spot_quads(&blood.spots[0], 0, at, &mut quads);
            quads.len()
        };
        assert_eq!(
            (shown(landed), shown(landed + LIFETIME - DRYING / 2)),
            (3, 1)
        );
        blood.sync(level(HERE), true, landed + LIFETIME);
        assert!(blood.spots.is_empty());
    }

    #[test]
    fn spots_and_drops_are_bounded() {
        let now = Instant::now();
        let mut blood = Blood::default();
        blood.sync(level(HERE), true, now);
        for _ in 0..DROP_CAP + 3 {
            blood.add(drop(now));
        }
        assert_eq!(blood.drops.len(), DROP_CAP);
        for round in 1..5 {
            let at = now + Duration::from_millis(500) * round;
            blood.sync(level(HERE), true, at);
            for _ in 0..DROP_CAP {
                blood.add(drop(at));
            }
            assert!(blood.spots.len() <= SPOT_CAP);
        }
    }

    #[test]
    fn blood_goes_when_gore_is_off_or_the_level_changes() {
        for (to, gore) in [
            (level(HERE), false),
            (level(DimensionKey::NETHER), true),
            (None, true),
        ] {
            let now = Instant::now();
            let mut blood = Blood::default();
            blood.sync(level(HERE), true, now);
            blood.add(drop(now));
            blood.spots.push(Spot {
                cells: Vec::new(),
                y: 0.0,
                light: 1.0,
                until: now + LIFETIME,
            });
            blood.sync(to, gore, now);
            assert!(blood.drops.is_empty() && blood.spots.is_empty());
        }
    }

    #[test]
    fn a_spot_keeps_to_the_ground_it_fell_on() {
        // The ground ends at x = 0.
        let edge = |[x, _]: [f64; 2]| (x < 0.0).then_some(64.0);
        for nth in 0..16 {
            let all = cells(nth, [-0.01, 65.0, 0.3]);
            assert_eq!(all[0].0, [-1, 4]);
            let (y, kept) = supported(all, edge).unwrap();
            assert!(
                y == 64.0 && !kept.is_empty() && kept.iter().all(|(cell, _)| cell[0] < 0),
                "{nth}"
            );
        }
        assert!(supported(cells(0, [0.01, 65.0, 0.3]), edge).is_none());
        assert_ne!(
            cells(0, [0.0; 3]),
            cells(4, [0.0; 3]),
            "turned the next time round"
        );
    }

    #[test]
    fn blood_is_darker_in_the_dark_and_never_see_through() {
        assert_eq!(shade(WET, 1.0), 0xFF9E_1414);
        assert_eq!(shade(WET, 0.5), 0xFF4F_0A0A);
    }
}
