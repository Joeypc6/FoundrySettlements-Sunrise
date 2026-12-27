//! FACTIONS-EVO S4: builds founded and resettled faction colonies and raider camps in the world.
//!
//! Runs once at the server tick end with `STATE` free: the game refuses to place a template from a
//! level tick. Places at most one jigsaw-free structure template per tick across the whole server,
//! nearest eligible site first, when footprint chunks are loaded, no player is within 48 blocks and
//! the piece would cover only wild, unclaimed land.

use super::DIMENSION;
use super::discovery::{self, RegionCoord};
use super::state::try_with_state;
use super::world;
use crate::core::Pos;
use crate::core::claims::Claim;
use crate::core::quest_sites::{self, Places};
use crate::core::colony_build::{
    BuildJob, Footprint, TerrainVerdict, apply_placed, centring, evaluate_terrain, footprint, plan_queue, sample_columns,
    skip_growth_slot,
};
use crate::core::sites::SiteKey;
use mod_api::*;
use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap};
use std::ops::ControlFlow;
use std::sync::Mutex;

const MAX_REPICK_ROUNDS: u32 = 8;
/// How long a first piece with nowhere to go waits before it is looked at again.
const HOLD_TICKS: u64 = 1_200;
/// A piece whose cells are not all loaded is looked at again after this long.
const UNLOADED_HOLD_TICKS: u64 = 100;

#[derive(Default)]
struct BuildTracker {
    repicks: BTreeMap<(RegionCoord, SiteKey), u32>,
    held: BTreeMap<(RegionCoord, SiteKey), u64>,
}

static TRACKER: Mutex<Option<BuildTracker>> = Mutex::new(None);

fn with_tracker<T>(f: impl FnOnce(&mut BuildTracker) -> T) -> T {
    let mut guard = TRACKER.lock().unwrap_or_else(|e| e.into_inner());
    f(guard.get_or_insert_with(BuildTracker::default))
}

/// Clears transient repick state on world unload.
pub fn reset() {
    *TRACKER.lock().unwrap_or_else(|e| e.into_inner()) = None;
}

fn to_rotation(rot: u8) -> StructureRotation {
    match rot & 3 {
        1 => StructureRotation::Clockwise90,
        2 => StructureRotation::Clockwise180,
        3 => StructureRotation::Counterclockwise90,
        _ => StructureRotation::None,
    }
}

fn sample_terrain(host: &dyn ServerHost, level: LevelRef, job: &BuildJob) -> TerrainVerdict {
    let columns = sample_columns(job.piece_pos, job.sample_radius);
    let mut surface = Vec::with_capacity(columns.len());
    let mut ocean = Vec::with_capacity(columns.len());

    let res_s = level.visit_surface_heights(host, &columns, Heightmap::MotionBlockingNoLeaves, &mut |_, h| {
        surface.push(h);
        if h.is_none() {
            ControlFlow::Break(())
        } else {
            ControlFlow::Continue(())
        }
    });
    if res_s.is_err() || surface.len() != columns.len() {
        return TerrainVerdict::Unloaded;
    }

    let res_o = level.visit_surface_heights(host, &columns, Heightmap::OceanFloor, &mut |_, h| {
        ocean.push(h);
        if h.is_none() {
            ControlFlow::Break(())
        } else {
            ControlFlow::Continue(())
        }
    });
    if res_o.is_err() || ocean.len() != columns.len() {
        return TerrainVerdict::Unloaded;
    }

    evaluate_terrain(&surface, &ocean, job.is_ship)
}

/// Refused ground: a first piece moves its site, and waits once it has moved often enough; a growth slot is passed over.
fn refuse(job: &BuildJob, seed: i64, claims: &[Claim], time: u64) {
    if !job.is_initial {
        discovery::with_site_mut(job.region, job.key, |site| skip_growth_slot(site, job.piece_index));
        return;
    }
    let attempt = with_tracker(|t| {
        let e = t.repicks.entry((job.region, job.key)).or_insert(0);
        let cur = *e;
        if cur < MAX_REPICK_ROUNDS {
            *e = cur + 1;
        } else {
            t.held.insert((job.region, job.key), time + HOLD_TICKS);
        }
        cur
    });
    if attempt < MAX_REPICK_ROUNDS {
        let _ = discovery::repick_planned_site(job.region, job.key, seed as u64, attempt, claims, [0, 0]);
    }
}

/// The cells the job's turned template writes when anchored at `[0, base_y, 0]`.
fn template_cells(
    host: &mut dyn ServerHost,
    level: LevelRef,
    job: &BuildJob,
    base_y: i32,
) -> Result<Vec<Pos>, StructureTemplateError> {
    let mut cells = Vec::new();
    level.visit_structure_template(
        host,
        &job.template_id,
        [0, base_y, 0],
        to_rotation(job.rot),
        StructureMirror::None,
        &mut |block| {
            cells.push(block.pos);
            ControlFlow::Continue(())
        },
    )?;
    Ok(cells)
}

/// What the cells hold in the world, shifted by `by`.
fn covered(host: &mut dyn ServerHost, level: LevelRef, claims: &[Claim], cells: &[Pos], by: [i32; 2]) -> Footprint {
    let cells: Vec<Pos> = cells.iter().map(|c| [c[0] + by[0], c[1], c[2] + by[1]]).collect();
    let time = level.game_time(&*host).unwrap_or(0).max(0) as u64;
    try_with_state(|state| {
        let w = world::SunriseWorld {
            traversal: Default::default(),
            host: RefCell::new(&mut *host),
            level,
            entities: HashMap::new(),
            cargo: &mut state.cargo,
            known: RefCell::new(&mut state.creatures),
            uuids: HashMap::new(),
            hands: None,
            time,
            night: false,
            power: None,
        };
        footprint(&w, claims, &cells)
    })
    .unwrap_or(Footprint::Unloaded)
}

/// Server-wide 1-template-per-tick builder for `Planned`, resettled, and growing faction sites.
/// Never called while `STATE` is locked; uses `try_with_state` so any re-entrant call is a no-op.
pub fn tick(host: &mut dyn ServerHost, level: LevelRef) {
    if host.level(DIMENSION) != Some(level) {
        return;
    }
    let Some((enabled, faction_clock, evo, roster, claims, wild_places)) = try_with_state(|s| {
        let claims: Vec<Claim> = s.camps.iter().map(Claim::of).collect();
        // What quests and captives' camps hold in the wild: faction pieces keep off it.
        let wild_places: Vec<Pos> = s.camps.iter().map(Places::of).flat_map(|p| p.quests.into_iter().chain(p.camps)).collect();
        (s.rules.factions_enabled, s.faction_clock, s.evolution.evolution.factor(), s.roster.clone(), claims, wild_places)
    }) else {
        return;
    };
    if !enabled {
        return;
    }
    let Some(seed) = level.seed(&*host) else { return };
    let time = level.game_time(&*host).unwrap_or(0).max(0) as u64;

    let mut players: Vec<Pos> = Vec::new();
    for p in host.players().server_players() {
        if p.level(&*host) != Some(level) {
            continue;
        }
        if let Some(at) = p.body(&*host).and_then(|body| body.entity().position(&*host)) {
            players.push(at.map(|v| v.floor() as i32));
        }
    }
    if players.is_empty() {
        return;
    }

    let candidates = discovery::build_candidates(faction_clock, evo, roster.as_ref());
    if candidates.is_empty() {
        return;
    }
    let queue = plan_queue(&candidates, &players);
    for job in queue {
        if with_tracker(|t| t.held.get(&(job.region, job.key)).is_some_and(|&until| time < until)) {
            continue;
        }
        if quest_sites::crowds(&wild_places, job.piece_pos, job.sample_radius) {
            // A first piece moves elsewhere; a growth slot waits, as a quest's place goes again.
            if job.is_initial {
                refuse(&job, seed, &claims, time);
            } else {
                with_tracker(|t| t.held.insert((job.region, job.key), time + HOLD_TICKS));
            }
            continue;
        }
        let base_y = match sample_terrain(&*host, level, &job) {
            TerrainVerdict::Unloaded => continue,
            TerrainVerdict::Refused => {
                refuse(&job, seed, &claims, time);
                continue;
            }
            TerrainVerdict::Ok { base_y } => base_y,
        };
        let placed = template_cells(host, level, &job, base_y).and_then(|cells| {
            // A turned piece grows away from its anchor: shift it back onto the spot that was sampled.
            let by = centring(&cells, job.piece_pos);
            let mut found = covered(host, level, &claims, &cells, by);
            if job.retry && found == Footprint::Clear {
                // Older saves anchored a piece a radius off its spot; one that stands there is not built twice.
                let old = [job.piece_pos[0] - job.sample_radius, job.piece_pos[1] - job.sample_radius];
                found = covered(host, level, &claims, &cells, old);
            }
            if found != Footprint::Clear {
                return Ok(found);
            }
            let at = [by[0], base_y, by[1]];
            let source = StructureTemplateSource::id(&job.template_id);
            level.place_template(host, &source, at, at, to_rotation(job.rot), StructureMirror::None).map(|()| found)
        });
        match placed {
            Ok(Footprint::Clear) => {
                with_tracker(|t| {
                    t.repicks.remove(&(job.region, job.key));
                    t.held.remove(&(job.region, job.key));
                });
                discovery::with_site_mut(job.region, job.key, |site| apply_placed(site, job.piece_index, base_y));
                // Spec 5.5: at most one template per tick for the whole server.
                return;
            }
            Ok(Footprint::Taken) => {
                refuse(&job, seed, &claims, time);
                // Reading a footprint is the costly part: one a tick.
                return;
            }
            Ok(Footprint::Unloaded) | Err(StructureTemplateError::UnloadedChunk { .. }) => {
                // Reading a footprint is the costly part: one a tick, and this one not again at once.
                with_tracker(|t| t.held.insert((job.region, job.key), time + UNLOADED_HOLD_TICKS));
                return;
            }
            Err(err) => {
                log::warn!(
                    "Foundry Settlements: placing faction template '{}' at {:?} failed: {err:?}",
                    job.template_id,
                    job.piece_pos
                );
                if job.is_initial {
                    with_tracker(|t| t.held.insert((job.region, job.key), time + HOLD_TICKS));
                } else {
                    discovery::with_site_mut(job.region, job.key, |site| skip_growth_slot(site, job.piece_index));
                }
                return;
            }
        }
    }
}

/// Pure helper used by tests to verify one-template-per-tick queue execution with a mock placer.
#[cfg(test)]
pub(crate) fn run_one_tick_with(
    sites: &mut [(RegionCoord, crate::core::sites::Site)],
    players: &[Pos],
    mut terrain: impl FnMut(&BuildJob) -> TerrainVerdict,
    mut place: impl FnMut(&BuildJob, [i32; 3]) -> Result<(), StructureTemplateError>,
) -> Option<(RegionCoord, SiteKey, u16)> {
    let queue = plan_queue(sites, players);
    for job in queue {
        match terrain(&job) {
            TerrainVerdict::Unloaded => continue,
            TerrainVerdict::Refused => {
                if !job.is_initial {
                    if let Some((_, s)) = sites.iter_mut().find(|(r, s)| *r == job.region && s.key == job.key) {
                        skip_growth_slot(s, job.piece_index);
                    }
                }
                continue;
            }
            TerrainVerdict::Ok { base_y } => {
                let at = [job.piece_pos[0] - job.sample_radius, base_y, job.piece_pos[1] - job.sample_radius];
                match place(&job, at) {
                    Ok(()) => {
                        if let Some((_, s)) = sites.iter_mut().find(|(r, s)| *r == job.region && s.key == job.key) {
                            apply_placed(s, job.piece_index, base_y);
                        }
                        return Some((job.region, job.key, job.piece_index));
                    }
                    Err(StructureTemplateError::UnloadedChunk { .. }) => continue,
                    Err(_) => return None,
                }
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::sites::{Site, SiteKey, SiteState};

    fn planned(n: u8, pos: [i32; 2]) -> Site {
        Site {
            key: SiteKey::Founded { epoch: 1, n },
            pos,
            y: None,
            faction: 0,
            state: SiteState::Planned,
            name: format!("Site{n}"),
            style: "medieval_oak".to_owned(),
            population: 3.0,
            wealth: 0.0,
            tier: 0,
            last_tick: 0,
            ruined_at: None,
            built: 0,
            looted: Vec::new(),
            rechecked: 0,
        }
    }

    #[test]
    fn places_at_most_one_template_per_tick_and_skips_unloaded() {
        let mut sites = vec![
            ([0, 0], planned(0, [200, 0])), // nearest, but unloaded chunk
            ([0, 0], planned(1, [300, 0])), // second nearest, succeeds
            ([0, 0], planned(2, [400, 0])), // waits for next tick
        ];
        let players = vec![[0, 64, 0]];
        let mut placed = Vec::new();

        let first = run_one_tick_with(
            &mut sites,
            &players,
            |_| TerrainVerdict::Ok { base_y: 64 },
            |job, _| {
                if job.key == (SiteKey::Founded { epoch: 1, n: 0 }) {
                    return Err(StructureTemplateError::UnloadedChunk { chunk: [12, 0] });
                }
                placed.push(job.key);
                Ok(())
            },
        );

        assert_eq!(first, Some(([0, 0], SiteKey::Founded { epoch: 1, n: 1 }, 0)));
        assert_eq!(placed.len(), 1, "at most one template placed per tick");
        assert_eq!(sites[0].1.state, SiteState::Planned, "unloaded site stays Planned");
        assert_eq!(sites[0].1.built, 0);
        assert_eq!(sites[1].1.state, SiteState::Inhabited);
        assert_eq!(sites[1].1.built, 1);
        assert_eq!(sites[2].1.state, SiteState::Planned, "third site waits for next tick");

        // Second tick builds site 2 (assuming site 0 is still unloaded).
        let second = run_one_tick_with(
            &mut sites,
            &players,
            |_| TerrainVerdict::Ok { base_y: 64 },
            |job, _| {
                if job.key == (SiteKey::Founded { epoch: 1, n: 0 }) {
                    return Err(StructureTemplateError::UnloadedChunk { chunk: [12, 0] });
                }
                placed.push(job.key);
                Ok(())
            },
        );
        assert_eq!(second, Some(([0, 0], SiteKey::Founded { epoch: 1, n: 2 }, 0)));
        assert_eq!(sites[2].1.state, SiteState::Inhabited);
        assert_eq!(sites[2].1.built, 1);
    }

    #[test]
    fn colony_grows_one_piece_per_tick_and_resumes_after_restart() {
        let mut s = planned(0, [300, 0]);
        s.population = 15.0; // enough for pieces 0, 1 (7), 2 (10), 3 (13)
        let mut sites = vec![([0, 0], s)];
        let players = vec![[0, 64, 0]];

        for expected_piece in 0..4u16 {
            let res = run_one_tick_with(&mut sites, &players, |_| TerrainVerdict::Ok { base_y: 68 }, |_, _| Ok(()));
            assert_eq!(res, Some(([0, 0], SiteKey::Founded { epoch: 1, n: 0 }, expected_piece)));
            assert_eq!(sites[0].1.built, expected_piece + 1);
        }
        // Now built == 4, threshold = 4 + 3*4 = 16 > 15 -> no more pieces.
        let none = run_one_tick_with(&mut sites, &players, |_| TerrainVerdict::Ok { base_y: 68 }, |_, _| Ok(()));
        assert_eq!(none, None);
    }
}
