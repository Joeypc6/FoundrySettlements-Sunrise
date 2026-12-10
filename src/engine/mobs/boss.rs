use crate::core::chronicle::What;
use crate::core::mobs::{self, Note, boss::{self, BossKind}};
use crate::engine::state::State;
use crate::tr;
use mod_api::*;
use std::sync::{LazyLock, Mutex};

struct Death {
    kind: BossKind,
    boss_name: String,
    killer: Option<u128>,
    killer_name: String,
    pos: [i32; 3],
    level: LevelRef,
}

#[derive(Default)]
struct Queue {
    pending: Vec<Death>,
    seen: std::collections::HashSet<u128>,
}

static DEATHS: LazyLock<Mutex<Queue>> = LazyLock::new(|| Mutex::new(Queue::default()));

impl Queue {
    fn push(&mut self, uuid: u128, death: Death) {
        if self.seen.insert(uuid) { self.pending.push(death); }
    }
}

fn loaded_level(levels: &dyn Levels, wanted: LevelRef) -> Option<LevelRef> {
    let mut found = None;
    let result = levels.visit_levels(&mut |level| {
        if level == wanted { found = Some(level); std::ops::ControlFlow::Break(()) }
        else { std::ops::ControlFlow::Continue(()) }
    });
    if result.is_ok() { found } else { None }
}

fn should_place_remains(enabled: bool, already_placed: bool, kind: BossKind, killer_camp: bool, has_hall: bool) -> bool {
    enabled && !already_placed && (kind != BossKind::Dragon || (killer_camp && has_hall))
}

pub fn register(_r: &mut dyn Registrar) {}

pub fn living_death(host: &mut dyn ServerHost, event: &mut LivingDeathEvent<'_>) {
    let Some(kind) = BossKind::parse(event.kind) else { return };
    let Some(entity) = host.entity(event.entity) else { return };
    let (Some(uuid), Some(at)) = (entity.uuid(host), entity.position(&*host)) else { return };
    let Some(level) = entity.level(&*host) else { return };
    let attacker = u32::try_from(event.source.causing).ok().filter(|id| *id > 0).and_then(|id| host.entity(id));
    let killer = attacker.and_then(|e| e.uuid(host)).map(|u| if u == crate::engine::FAKE_UUID { crate::engine::acting_colonist().unwrap_or(u) } else { u });
    let killer_name = attacker.and_then(|e| e.name(&*host)).unwrap_or_else(|| "Unknown".into());
    let boss_name = entity.name(&*host).unwrap_or_else(|| crate::core::short(event.kind).replace('_', " "));
    let mut q = DEATHS.lock().unwrap_or_else(|e| e.into_inner());
    q.push(uuid, Death { kind, boss_name, killer, killer_name, pos: at.map(|v| v.floor() as i32), level });
}

fn place(host: &mut dyn ServerHost, level: LevelRef, center: [i32; 3], kind: BossKind) {
    let mut candidates = Vec::new();
    for dx in -8i32..=8 {
        for dy in -8i32..=8 {
            for dz in -8i32..=8 {
                candidates.push((dx * dx + dy * dy + dz * dz, [center[0] + dx, center[1] + dy, center[2] + dz]));
            }
        }
    }
    candidates.sort_unstable();
    let Some((_, pos)) = candidates.into_iter().find(|(_, p)| {
        let below = [p[0], p[1] - 1, p[2]];
        level.block_state(&*host, *p).is_some_and(|s| host.block_states().is_air(s) == Some(true))
            && level.block_face_sturdy(&*host, below, BlockFace::Up, SupportType::Full) == Some(true)
    }) else { return };
    let state = {
        let states = host.block_states();
        states.metadata().and_then(|m| m.key(mobs::BOSS_REMAINS).and_then(|k| m.default_state(k).ok()).and_then(|s| m.with(s, "boss", kind.state_value()).ok()))
    };
    if let Some(state) = state {
        let _ = level.set_block(host, pos, state, BlockUpdateFlags::CLIENTS);
    }
}

pub fn level_tick(host: &mut dyn ServerHost, _level: LevelRef, state: &mut State, now: u64) {
    let deaths = std::mem::take(&mut DEATHS.lock().unwrap_or_else(|e| e.into_inner()).pending);
    for death in deaths {
        let mut remains_placed = false;
        let killer_camp = death.killer.and_then(|id| state.camps.iter().position(|c| id == c.owner || c.members.contains(&id) || c.colonists.iter().any(|p| p.uuid == id)));
        for (i, camp) in state.camps.iter_mut().enumerate() {
            if host.level(crate::engine::DIMENSION) != Some(death.level) && killer_camp != Some(i) { continue; }
            if !boss::counts_for_camp(camp, death.kind, death.pos, death.killer) { continue; }
            camp.chronicle_add(What::Boss, death.boss_name.clone(), now);
            for colonist in &mut camp.colonists {
                colonist.thoughts.add(&mobs::GREAT_BEAST_SLAIN, now, &colonist.traits);
            }
            crate::engine::tell(host, camp, || tr!("message.foundry_settlements.mobs_boss_slain", "%s slew the %s.", &death.killer_name, &death.boss_name));
            if should_place_remains(state.rules.boss_remains, remains_placed, death.kind, killer_camp == Some(i), camp.hall.is_some()) {
                let level = if death.kind == BossKind::Dragon { host.level(crate::engine::DIMENSION) } else { Some(death.level) };
                if let Some(level) = level.and_then(|level| loaded_level(host.levels(), level)) {
                    place(host, level, boss::remains_pos(camp, death.kind, death.pos), death.kind);
                    remains_placed = true;
                }
            }
            state.dirty = true;
        }
    }
}

pub fn note(_host: &mut dyn ServerHost, _state: &mut State, _note: &Note) {}

pub fn reset() {
    *DEATHS.lock().unwrap_or_else(|e| e.into_inner()) = Queue::default();
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::ops::ControlFlow;

    struct Loaded(Vec<LevelRef>);
    impl Levels for Loaded {
        fn visit_levels(&self, visit: &mut dyn FnMut(LevelRef) -> ControlFlow<()>) -> Result<ControlFlow<()>, ServerReadError> {
            for &level in &self.0 {
                if visit(level).is_break() { return Ok(ControlFlow::Break(())); }
            }
            Ok(ControlFlow::Continue(()))
        }
    }

    #[test]
    fn loaded_handle_requires_exact_dimension_epoch_and_generation() {
        let epoch = WorldEpoch::new(1);
        let overworld = LevelRef::new(epoch, DimensionKey::OVERWORLD);
        let nether = LevelRef::with_generation(epoch, DimensionKey::NETHER, 2);
        let levels = Loaded(vec![overworld, nether]);
        assert_eq!(loaded_level(&levels, nether), Some(nether));
        assert_eq!(loaded_level(&levels, LevelRef::new(epoch, DimensionKey::NETHER)), None);
        assert_eq!(loaded_level(&levels, LevelRef::with_generation(WorldEpoch::new(2), DimensionKey::NETHER, 2)), None);
        assert_eq!(loaded_level(&Loaded(vec![overworld]), nether), None);
    }

    #[test]
    fn duplicate_death_is_queued_only_once() {
        let mut queue = Queue::default();
        let death = || Death { kind: BossKind::Wither, boss_name: "Wither".into(), killer: None, killer_name: "Unknown".into(), pos: [0, 64, 0], level: LevelRef::new(WorldEpoch::new(1), DimensionKey::NETHER) };
        queue.push(7, death());
        queue.push(7, death());
        assert_eq!(queue.pending.len(), 1);
        queue.pending.clear();
        queue.push(7, death());
        assert!(queue.pending.is_empty());
    }

    #[test]
    fn nearby_non_dragon_remains_do_not_require_a_colony_killer() {
        for kind in [BossKind::Wither, BossKind::Warden] {
            assert!(should_place_remains(true, false, kind, false, false));
            assert!(!should_place_remains(true, true, kind, false, false));
            assert!(!should_place_remains(false, false, kind, false, false));
        }
        assert!(!should_place_remains(true, false, BossKind::Dragon, false, true));
        assert!(!should_place_remains(true, false, BossKind::Dragon, true, false));
        assert!(should_place_remains(true, false, BossKind::Dragon, true, true));
    }
}
