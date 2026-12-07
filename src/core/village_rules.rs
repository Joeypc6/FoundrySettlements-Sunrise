//! VILLAGES: the pure decisions of "no vanilla villages" (specs/VILLAGES.md 0.2 and 2); hooks only ask here.

use serde::{Deserialize, Serialize};

pub const VILLAGER: &str = "minecraft:villager";
pub const TRADER: &str = "minecraft:wandering_trader";
pub const IRON_GOLEM: &str = "minecraft:iron_golem";
pub const TRADERS_RULE: &str = "minecraft:spawn_wandering_traders";
pub const RAIDS_RULE: &str = "minecraft:raids";
pub const GOLEM_COLONIST_RANGE: f64 = 16.0;

/// `Unknown` until the world's saved rules are read: nothing is blocked or discarded then.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Unknown,
    Removed,
    Vanilla,
}

/// Vanilla's spawn reasons; `Other` is one this mod does not list and never blocks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reason {
    Natural,
    ChunkGeneration,
    Spawner,
    TrialSpawner,
    Event,
    MobSummoned,
    Triggered,
    Structure,
    Reinforcement,
    Jockey,
    Patrol,
    Breeding,
    SpawnItemUse,
    Dispenser,
    Command,
    Conversion,
    Load,
    DimensionTravel,
    Bucket,
    Other,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Spawn {
    Allow,
    Block,
}

/// What the queue does with a joined villager or trader.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Drain {
    Hold,
    Keep,
    Discard,
    Convert,
}

pub fn is_person(kind: &str) -> bool {
    kind == VILLAGER || kind == TRADER
}

pub fn spawn(kind: &str, reason: Reason, mode: Mode) -> Spawn {
    use Reason as R;
    let blocked = mode == Mode::Removed
        && match reason {
            R::MobSummoned if kind == IRON_GOLEM => true,
            R::Natural | R::ChunkGeneration | R::Spawner | R::TrialSpawner | R::Event | R::MobSummoned | R::Triggered | R::Structure | R::Reinforcement | R::Jockey | R::Patrol | R::Breeding | R::SpawnItemUse | R::Dispenser => is_person(kind),
            R::Command | R::Conversion | R::Load | R::DimensionTravel | R::Bucket | R::Other => false,
        };
    if blocked { Spawn::Block } else { Spawn::Allow }
}

/// `baby_now` is read at the drain: vanilla sets a newborn's age only after it joined.
pub fn drain(mode: Mode, convert: bool, kind: &str, from_disk: bool, from_cure: bool, baby_now: bool) -> Drain {
    match mode {
        Mode::Unknown => Drain::Hold,
        Mode::Vanilla => Drain::Keep,
        Mode::Removed if !is_person(kind) => Drain::Keep,
        Mode::Removed if baby_now && !from_disk && !from_cure => Drain::Discard,
        Mode::Removed if convert => Drain::Convert,
        Mode::Removed => Drain::Keep,
    }
}

pub fn siege_cancelled(mode: Mode) -> bool {
    mode == Mode::Removed
}

/// Stopgap for villager-summoned iron golems (which skip `finalize_spawn`): cancel only when all conditions hold.
pub fn cancel_golem_join(kind: &str, mode: Mode, player_created: Option<bool>, in_claim: bool, colonist_near: bool) -> bool {
    kind == IRON_GOLEM && mode == Mode::Removed && player_created == Some(false) && in_claim && colonist_near
}

pub fn colonist_within_range(golem: [f64; 3], colonist: [f64; 3]) -> bool {
    let dx = golem[0] - colonist[0];
    let dy = golem[1] - colonist[1];
    let dz = golem[2] - colonist[2];
    dx * dx + dy * dy + dz * dz <= GOLEM_COLONIST_RANGE * GOLEM_COLONIST_RANGE
}

/// The values the two game rules had before this mod turned them off, saved with the world.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct VillageRules {
    pub traders_before: Option<bool>,
    pub raids_before: Option<bool>,
}

impl VillageRules {
    /// The game rule writes this mode needs, given what `read` says each rule holds now.
    pub fn sync(&mut self, mode: Mode, read: impl Fn(&str) -> Option<bool>) -> Vec<(&'static str, bool)> {
        [(TRADERS_RULE, &mut self.traders_before), (RAIDS_RULE, &mut self.raids_before)]
            .into_iter()
            .filter_map(|(id, backup)| {
                let current = read(id)?;
                let want = match mode {
                    Mode::Unknown => return None,
                    Mode::Removed => {
                        backup.get_or_insert(current);
                        false
                    }
                    Mode::Vanilla => backup.take()?,
                };
                (want != current).then_some((id, want))
            })
            .collect()
    }

    pub fn encode(&self) -> String {
        serde_json::to_string(self).expect("village rules always serialize")
    }

    pub fn decode(text: &str) -> Result<VillageRules, String> {
        serde_json::from_str(text).map_err(|e| e.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Reason as R;

    const BLOCKED: [Reason; 14] = [R::Natural, R::ChunkGeneration, R::Spawner, R::TrialSpawner, R::Event, R::MobSummoned, R::Triggered, R::Structure, R::Reinforcement, R::Jockey, R::Patrol, R::Breeding, R::SpawnItemUse, R::Dispenser];
    const ALLOWED: [Reason; 6] = [R::Command, R::Conversion, R::Load, R::DimensionTravel, R::Bucket, R::Other];
    const MODES: [Mode; 3] = [Mode::Unknown, Mode::Removed, Mode::Vanilla];

    #[test]
    fn villagers_and_traders_are_blocked_by_the_listed_reasons_in_removed_mode_only() {
        for mode in MODES {
            for kind in [VILLAGER, TRADER] {
                for reason in BLOCKED {
                    let want = if mode == Mode::Removed { Spawn::Block } else { Spawn::Allow };
                    assert_eq!(spawn(kind, reason, mode), want, "{kind} {reason:?} {mode:?}");
                }
                for reason in ALLOWED {
                    assert_eq!(spawn(kind, reason, mode), Spawn::Allow, "{kind} {reason:?} {mode:?}");
                }
            }
        }
    }

    #[test]
    fn colonists_and_zombie_villagers_are_never_blocked() {
        for mode in MODES {
            for kind in ["foundry_settlements:colonist", "minecraft:zombie_villager"] {
                for reason in BLOCKED.into_iter().chain(ALLOWED) {
                    assert_eq!(spawn(kind, reason, mode), Spawn::Allow, "{kind} {reason:?} {mode:?}");
                }
            }
        }
    }

    #[test]
    fn a_summoned_golem_is_cancelled_in_removed_mode_only() {
        for mode in MODES {
            for reason in BLOCKED.into_iter().chain(ALLOWED) {
                let want = if mode == Mode::Removed && reason == R::MobSummoned { Spawn::Block } else { Spawn::Allow };
                assert_eq!(spawn(IRON_GOLEM, reason, mode), want, "{reason:?} {mode:?}");
            }
        }
    }

    #[test]
    fn a_newborn_is_discarded_by_its_age_at_the_drain() {
        for convert in [true, false] {
            assert_eq!(drain(Mode::Removed, convert, VILLAGER, false, false, true), Drain::Discard);
        }
        for (from_disk, from_cure) in [(true, false), (false, true)] {
            assert_eq!(drain(Mode::Removed, true, VILLAGER, from_disk, from_cure, true), Drain::Convert);
            assert_eq!(drain(Mode::Removed, false, VILLAGER, from_disk, from_cure, true), Drain::Keep);
        }
        assert_eq!(drain(Mode::Removed, true, TRADER, false, false, false), Drain::Convert);
        assert_eq!(drain(Mode::Removed, false, VILLAGER, false, false, false), Drain::Keep);
    }

    #[test]
    fn the_drain_holds_while_unknown_and_keeps_in_vanilla() {
        for convert in [true, false] {
            for from_disk in [true, false] {
                for from_cure in [true, false] {
                    for baby in [true, false] {
                        assert_eq!(drain(Mode::Unknown, convert, VILLAGER, from_disk, from_cure, baby), Drain::Hold);
                        assert_eq!(drain(Mode::Vanilla, convert, VILLAGER, from_disk, from_cure, baby), Drain::Keep);
                    }
                }
            }
        }
    }

    #[test]
    fn sieges_are_cancelled_in_removed_mode_only() {
        assert_eq!(MODES.map(siege_cancelled), [false, true, false]);
    }

    #[test]
    fn the_backup_is_taken_once_and_restored_in_vanilla() {
        let mut v = VillageRules::default();
        assert_eq!(v.sync(Mode::Removed, |_| Some(true)), [(TRADERS_RULE, false), (RAIDS_RULE, false)]);
        assert_eq!(v.sync(Mode::Removed, |_| Some(false)), []);
        assert_eq!((v.traders_before, v.raids_before), (Some(true), Some(true)));
        assert_eq!(v.sync(Mode::Removed, |_| Some(true)).len(), 2, "turned on by hand, turned off again");
        assert_eq!(v.sync(Mode::Vanilla, |_| Some(false)), [(TRADERS_RULE, true), (RAIDS_RULE, true)]);
        assert_eq!(v, VillageRules::default());
        assert_eq!(v.sync(Mode::Vanilla, |_| Some(false)), [], "with no backup the rule is left alone");
    }

    #[test]
    fn a_players_own_false_stays_false() {
        let mut v = VillageRules::default();
        assert_eq!(v.sync(Mode::Removed, |_| Some(false)), []);
        assert_eq!(v.sync(Mode::Vanilla, |_| Some(false)), []);
    }

    #[test]
    fn unknown_mode_and_an_unreadable_rule_change_nothing() {
        let mut v = VillageRules::default();
        assert_eq!(v.sync(Mode::Unknown, |_| Some(true)), []);
        assert_eq!(v.sync(Mode::Removed, |_| None), []);
        assert_eq!(v, VillageRules::default());
    }

    #[test]
    fn the_backups_survive_a_save() {
        let v = VillageRules { traders_before: Some(true), raids_before: Some(false) };
        assert_eq!(VillageRules::decode(&v.encode()), Ok(v));
        assert_eq!(VillageRules::decode("{}"), Ok(VillageRules::default()));
        assert!(VillageRules::decode("x").is_err());
    }

    #[test]
    fn golem_join_is_cancelled_only_when_every_stopgap_condition_holds() {
        assert!(cancel_golem_join(IRON_GOLEM, Mode::Removed, Some(false), true, true));
        assert!(!cancel_golem_join(VILLAGER, Mode::Removed, Some(false), true, true));
        assert!(!cancel_golem_join(IRON_GOLEM, Mode::Unknown, Some(false), true, true));
        assert!(!cancel_golem_join(IRON_GOLEM, Mode::Vanilla, Some(false), true, true));
        assert!(!cancel_golem_join(IRON_GOLEM, Mode::Removed, Some(true), true, true));
        assert!(!cancel_golem_join(IRON_GOLEM, Mode::Removed, None, true, true));
        assert!(!cancel_golem_join(IRON_GOLEM, Mode::Removed, Some(false), false, true));
        assert!(!cancel_golem_join(IRON_GOLEM, Mode::Removed, Some(false), true, false));
    }

    #[test]
    fn colonist_range_for_golem_stopgap_is_sixteen_blocks() {
        assert!(colonist_within_range([0.0, 64.0, 0.0], [16.0, 64.0, 0.0]));
        assert!(colonist_within_range([0.0, 64.0, 0.0], [9.0, 73.0, 9.0]));
        assert!(!colonist_within_range([0.0, 64.0, 0.0], [16.01, 64.0, 0.0]));
        assert!(!colonist_within_range([0.0, 64.0, 0.0], [10.0, 74.0, 10.0]));
    }
}
