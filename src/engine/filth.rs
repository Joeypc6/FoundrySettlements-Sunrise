//! FILTH (FL1), engine side: the filth block's states, `/foundry filth ...`, the Jade line, and the stubs the
//! later slices fill (the random tick: FL5; the death and explosion queues: FL2).

use super::commands::{Answer, int, player_of, with_view, word};
use super::lang::{lit, text};
use crate::core::camp::Camp;
use crate::core::filth::{BLOCK, Kind, OLD_BLOOD, OLD_VOMIT, Walker, rubble_slow};
use crate::core::room_info::cleanliness_line;
use crate::core::{Line, Pos, Reason, World, poison};
use crate::line;
use crate::{tr, trx};
use mod_api::*;
use std::collections::VecDeque;
use std::ops::ControlFlow;
use std::sync::Mutex;

/// The filth a block state holds: the filth block's `kind` and `level`, an old decal one level thick.
pub fn read(host: &dyn Host, state: BlockState, id: &str) -> Option<(Kind, u8)> {
    match id {
        OLD_BLOOD => Some((Kind::Blood, 1)),
        OLD_VOMIT => Some((Kind::Vomit, 1)),
        BLOCK => {
            let states = host.block_states();
            let meta = states.metadata()?;
            let kind = state.property(&*meta, "kind").ok().flatten().and_then(|k| Kind::from_key(&k.to_string()))?;
            let level = state.property(&*meta, "level").ok().flatten().and_then(|l| l.to_string().parse().ok())?;
            Some((kind, level))
        }
        _ => None,
    }
}

/// Sets the filth block at `p` over air or other filth, or removes the filth there.
pub fn write(host: &mut dyn ServerHost, level: LevelRef, p: Pos, filth: Option<(Kind, u8)>) -> Result<(), Reason> {
    let refused = |why: &str| Reason::Refused(why.into());
    let old = level.block_state(&*host, p).ok_or(Reason::Unloaded)?;
    let here = old.block().id(&*host).and_then(|id| read(&*host, old, id));
    if here.is_none() && (filth.is_none() || host.block_states().is_air(old) != Some(true)) {
        return Err(refused("not filth"));
    }
    let next = {
        let states = host.block_states();
        let meta = states.metadata().ok_or_else(|| refused("no block states"))?;
        match filth {
            None => meta.key("minecraft:air").and_then(|k| meta.default_state(k).ok()),
            Some((kind, thickness)) => meta
                .key(BLOCK)
                .and_then(|k| meta.default_state(k).ok())
                .and_then(|s| meta.with(s, "kind", kind.key()).ok())
                .and_then(|s| meta.with(s, "level", &thickness.clamp(1, 5).to_string()).ok()),
        }
        .ok_or_else(|| refused("unknown block"))?
    };
    if next == old {
        return Ok(());
    }
    match level.set_block(host, p, next, BlockUpdateFlags::CLIENTS) {
        Ok(true) => Ok(()),
        _ => Err(refused("decal refused")),
    }
}

/// The filth block's part.
pub struct FilthPart;

#[mod_api::sunrise_part]
impl BlockPart for FilthPart {
    /// Always taken: the snow template's own random tick would melt the filth in light. Touches no state.
    /// FL5 puts the weathering here.
    fn random_tick(&self, _level: &mut dyn LevelWriteHost, _event: &mut RandomTickEvent) -> Flow {
        Flow::Cancel
    }
}

pub fn register(r: &mut dyn Registrar) {
    let key = r.block_key(BLOCK);
    r.block_part(key, FilthPart);
}

/// FILTH-FL3: how often rubble underfoot is looked at.
pub const SLOW_EVERY: u64 = 5;
const SPEED: &str = "minecraft:movement_speed";
const RUBBLE_MODIFIER: &str = "foundry_settlements:rubble";

/// Gives `entity` the rubble modifier `want` (0: none), writing only when it differs from what it has.
fn set_slow(host: &mut dyn ServerHost, entity: EntityRef, want: f64) {
    let Some(living) = host.living(entity) else { return };
    let mut has = 0.0;
    // Read from the entity, not remembered: the modifier is transient and goes with a reload or a relog.
    let _ = living.visit_attribute_modifiers(&*host, SPEED, &mut |m| {
        if m.id == RUBBLE_MODIFIER {
            has = m.amount;
            ControlFlow::Break(())
        } else {
            ControlFlow::Continue(())
        }
    });
    if (has - want).abs() < 1e-9 {
        return;
    }
    let Ok(id) = Identifier::parse(RUBBLE_MODIFIER) else { return };
    if want == 0.0 {
        living.remove_attribute_modifier(host, SPEED, &id);
    } else {
        living.replace_attribute_modifier(host, SPEED, AttributeModifier::new(id, want, AttributeOperation::AddMultipliedTotal), ModifierLifetime::Transient);
    }
}

/// What the rubble in the entity's feet cell takes off its speed.
fn underfoot(host: &dyn ServerHost, level: LevelRef, who: Walker, entity: EntityRef) -> f64 {
    let Some(at) = entity.position(host) else { return 0.0 };
    // A hair up, so a floor a little lower than a block (a path) still reads the cell above it.
    let cell = [at[0].floor() as i32, (at[1] + 0.1).floor() as i32, at[2].floor() as i32];
    let Some(state) = level.block_state(host, cell) else { return 0.0 };
    rubble_slow(who, state.block().id(host).and_then(|id| read(host, state, id)))
}

/// Server only: every [`SLOW_EVERY`] ticks, each online player and each colonist walks slower in rubble.
/// Called after the tick has let go of the state; the attribute writes run no hook of this mod.
pub fn slow_pass(host: &mut dyn ServerHost, level: LevelRef, time: u64) {
    if time % SLOW_EVERY != 0 {
        return;
    }
    let Some((players_too, colonists)) = super::state::try_with_state(|s| {
        (s.rules.rubble_slows_players, s.camps.iter().flat_map(|c| c.colonists.iter().map(|c| c.uuid)).collect::<Vec<_>>())
    }) else {
        return;
    };
    for p in host.players().server_players() {
        // A player gone to another dimension, or the rule turned off, loses the modifier.
        let who = Walker::Player { slowed: players_too };
        let want = if p.level(&*host) == Some(level) { underfoot(&*host, level, who, p.entity()) } else { 0.0 };
        set_slow(host, p.entity(), want);
    }
    for uuid in colonists {
        let Some(e) = level.entity_by_uuid(&*host, EntityUuid(uuid)) else { continue };
        let want = underfoot(&*host, level, Walker::Colonist, e);
        set_slow(host, e, want);
    }
}

/// Deaths and explosions waiting for the tick (FL2 drains them): their hooks fire under the state lock and
/// must not take it. Their own queues, so a mob farm can't crowd out `state::defer`.
pub const DEATHS_MAX: usize = 64;
pub const EXPLOSIONS_MAX: usize = 16;
pub const CELLS_PER_EXPLOSION: usize = 8;
static DEATHS: Mutex<VecDeque<(String, Pos)>> = Mutex::new(VecDeque::new());
static EXPLOSIONS: Mutex<VecDeque<Vec<Pos>>> = Mutex::new(VecDeque::new());

fn push<T>(queue: &Mutex<VecDeque<T>>, max: usize, item: T) {
    let mut q = queue.lock().unwrap_or_else(|e| e.into_inner());
    if q.len() < max {
        q.push_back(item);
    }
}

fn drain<T>(queue: &Mutex<VecDeque<T>>) -> Vec<T> {
    queue.lock().unwrap_or_else(|e| e.into_inner()).drain(..).collect()
}

pub fn note_death(kind: &str, pos: Pos) {
    push(&DEATHS, DEATHS_MAX, (kind.to_owned(), pos));
}

pub fn note_explosion(mut cells: Vec<Pos>) {
    cells.truncate(CELLS_PER_EXPLOSION);
    push(&EXPLOSIONS, EXPLOSIONS_MAX, cells);
}

pub fn take_deaths() -> Vec<(String, Pos)> {
    drain(&DEATHS)
}

pub fn take_explosions() -> Vec<Vec<Pos>> {
    drain(&EXPLOSIONS)
}

/// `living_death`: what an animal or monster of the overworld leaves where it dies. Takes no state.
pub fn death(host: &mut dyn ServerHost, event: &LivingDeathEvent<'_>) {
    if crate::core::filth_sources::death_filth(event.kind).is_none() {
        return;
    }
    let Some(entity) = host.entity(event.entity) else { return };
    // A small slime is a drop in itself.
    if matches!(event.kind, "minecraft:slime" | "minecraft:magma_cube") && host.living(entity).and_then(|l| l.max_health(&*host)).is_none_or(|h| h <= 1.0) {
        return;
    }
    if entity.level(&*host) != host.level(super::DIMENSION) {
        return;
    }
    if let Some(at) = entity.position(&*host) {
        note_death(event.kind, crate::core::filth_sources::feet_cell(at));
    }
}

/// `explosion_detonate`: the broken cells that keep a floor under them. Takes no state.
pub fn explosion(dimension: &str, blocks: &[Pos]) {
    if dimension != super::DIMENSION {
        return;
    }
    let broken: std::collections::HashSet<Pos> = blocks.iter().copied().collect();
    let floor: Vec<Pos> = blocks.iter().copied().filter(|p| !broken.contains(&[p[0], p[1] - 1, p[2]])).take(CELLS_PER_EXPLOSION).collect();
    if !floor.is_empty() {
        note_explosion(floor);
    }
}

/// The queues are the world's: a stopped server forgets them.
pub fn reset() {
    take_deaths();
    take_explosions();
}

fn thickness_line(kind: Kind, level: u8) -> Line {
    line!("message.foundry_settlements.filth_jade", "%s, thickness %s", kind.line(), level)
}

/// Jade on a filth block.
#[cfg_attr(not(feature = "jade"), allow(dead_code))]
pub fn jade_line(host: &mut dyn ServerHost, pos: Pos) -> Option<Line> {
    let host: &dyn ServerHost = host;
    let level = host.level(super::DIMENSION)?;
    let state = level.block_state(host, pos)?;
    let (kind, thickness) = read(host, state, state.block().id(host)?)?;
    Some(thickness_line(kind, thickness))
}

/// The block cell the player stands in.
fn feet(host: &dyn ServerHost, source: &CommandSource) -> Result<Pos, Box<Text>> {
    let at = player_of(source)?.entity().position(host).ok_or_else(|| Box::new(tr!("message.foundry_settlements.where_are_you", "Where are you?")))?;
    // A hair up: standing on a decal's block or a path is still the cell above the floor.
    Ok([at[0].floor() as i32, (at[1] + 0.1).floor() as i32, at[2].floor() as i32])
}

fn run(host: &mut dyn ServerHost, source: &CommandSource, f: impl FnOnce(&mut Camp, &mut super::world::SunriseWorld<'_, '_>, Pos) -> Vec<Text>) -> Answer {
    let at = feet(&*host, source)?;
    with_view(host, source, |camp, w| f(camp, w, at))
}

fn kind_of(cmd: &CommandInvocation) -> Result<Kind, Box<Text>> {
    let name = word(cmd, "kind").unwrap_or_default();
    Kind::from_key(name).ok_or_else(|| {
        let all: Vec<&str> = Kind::ALL.iter().map(|k| k.key()).collect();
        Box::new(tr!("message.foundry_settlements.filth_unknown", "Filth kinds: %s", all.join(", ")))
    })
}

/// The cleanliness of the room holding `at`; `None` outdoors.
fn room_clean(camp: &mut Camp, w: &dyn World, at: Pos) -> Option<f32> {
    camp.rescan_rooms(w);
    camp.rt.rooms.room_at(at).map(|r| r.stats.cleanliness)
}

fn report(camp: &mut Camp, w: &dyn World, at: Pos) -> Vec<Text> {
    let cells = camp.filth_cells(w);
    let mut out = vec![trx!("message.foundry_settlements.filth_total", "Filth on this land: %s cells", lit(cells.len().to_string()))];
    for kind in Kind::ALL {
        let (mut n, mut levels) = (0u32, 0u32);
        for (_, k, level) in &cells {
            if *k == kind {
                n += 1;
                levels += u32::from(*level);
            }
        }
        if n > 0 {
            out.push(trx!("message.foundry_settlements.filth_row", "%s: %s cells, thickness %s", text(&kind.line()), lit(n.to_string()), lit(levels.to_string())));
        }
    }
    out.push(match room_clean(camp, w, at) {
        Some(c) => trx!("message.foundry_settlements.filth_room", "This room: cleanliness %s (%s)", lit(format!("{c:.2}")), text(&cleanliness_line(c))),
        None => tr!("message.foundry_settlements.filth_outdoors", "You are not in a room."),
    });
    out
}

pub fn commands() -> Vec<CommandRegistration> {
    vec![
        Command::op("foundry filth", 2).executes(|host, source, _| run(host, source, |camp, w, at| report(camp, w, at))),
        Command::op("foundry filth kitchen", 2).executes(|host, source, _| {
            run(host, source, |camp, w, at| {
                let clean = room_clean(camp, w, at);
                let chance = lit(format!("{:.1}", poison::p_kitchen(clean) * 100.0));
                vec![match clean {
                    Some(c) => trx!("message.foundry_settlements.filth_kitchen", "Kitchen cleanliness %s (%s): %s%% of batches poisoned", lit(format!("{c:.2}")), text(&cleanliness_line(c)), chance),
                    None => trx!("message.foundry_settlements.filth_kitchen_outdoors", "Outdoors: %s%% of batches poisoned", chance),
                }]
            })
        }),
        Command::op("foundry filth add <kind:word> <level:integer(1,5)>", 2).executes(|host, source, cmd| {
            let kind = kind_of(cmd)?;
            let level = int(cmd, "level").unwrap_or(1).clamp(1, 5) as u8;
            run(host, source, move |camp, w, at| {
                // A debug write: the `filth` rule does not stop it.
                let settings = std::mem::take(&mut camp.rt.filth.settings);
                let added = camp.add_filth(w, at, kind, level);
                camp.rt.filth.settings = settings;
                vec![if added {
                    match w.filth_at(at) {
                        Some((k, l)) => trx!("message.foundry_settlements.filth_added", "Filth added. Underfoot: %s", text(&thickness_line(k, l))),
                        None => tr!("message.foundry_settlements.filth_added_beside", "Filth added beside you."),
                    }
                } else {
                    tr!("message.foundry_settlements.filth_no_place", "No filth fits here (colony land, plain air over a solid floor).")
                }]
            })
        }),
        Command::op("foundry filth fill <kind:word>", 2).executes(|host, source, cmd| {
            let kind = kind_of(cmd)?;
            run(host, source, move |camp, w, at| {
                vec![match camp.fill_filth(w, at, kind) {
                    Some(n) => trx!("message.foundry_settlements.filth_filled", "%s on %s floor cells", text(&kind.line()), lit(n.to_string())),
                    None => tr!("message.foundry_settlements.filth_outdoors", "You are not in a room."),
                }]
            })
        }),
        Command::op("foundry filth clear", 2).executes(|host, source, _| {
            run(host, source, |camp, w, at| vec![trx!("message.foundry_settlements.filth_cleared", "Cleared %s filth cells", lit(camp.clear_filth_around(w, at).to_string()))])
        }),
        Command::op("foundry filth weather", 2).executes(|host, source, _| {
            run(host, source, |camp, w, at| vec![trx!("message.foundry_settlements.filth_weathered", "Weathering changed %s filth cells", lit(camp.weather_filth(w, at).to_string()))])
        }),
    ]
}
