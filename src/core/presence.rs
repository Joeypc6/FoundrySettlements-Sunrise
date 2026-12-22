//! FACTIONS-EVO S3: faction presence, leader NPCs, damage/kill/loot goodwill, and site ruin.
//! Pure simulation logic: no `mod_api` types.

use super::camp::Camp;
use super::diplomacy::{self, Precept, Roster};
use super::evolution::EvoState;
use super::factions::{FactionKind, Status, Why};
use super::goodwill::Killer;
use super::permissions::Action;
use super::raiders;
use super::raids::{Culture, Role};
use super::rules::Rules;
use super::sites::{Site, SiteKey, SiteState};
use super::Pos;
use crate::line;

/// Distance (blocks, 2D) within which an inhabited faction site activates and spawns NPCs.
pub const ACTIVE_REACH: i32 = 192;
/// Radius (blocks, 2D) of a faction site for chest looting and town-hall break detection.
pub const SITE_RADIUS: i32 = 96;
/// Distance (blocks, 2D) within which a hostile faction's known colony grants destruction goodwill.
pub const REWARD_REACH: i32 = 4096;
/// Colonist entity id used for colony presence NPCs.
pub const COLONIST_KIND: &str = "foundry_settlements:colonist";

/// Role of a spawned faction presence NPC.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NpcRole {
    Civilian,
    Guard,
    Leader,
}

/// A planned NPC to spawn when a faction site activates.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlannedNpc {
    pub role: NpcRole,
    pub kind: &'static str,
    pub name: Option<String>,
    pub offset: [i32; 2],
    pub tier: u8,
    pub colour: &'static str,
    pub is_colony: bool,
}

/// Deferred engine hook events for faction presence NPCs, chests, and town halls.
#[derive(Clone, Debug, PartialEq)]
pub enum Note {
    Joined {
        entity: u32,
        region: [i32; 2],
        site: SiteKey,
        activation: u64,
    },
    Damaged {
        entity: u32,
        attacker: u32,
        ranged: bool,
        hp: f32,
    },
    Killed {
        entity: u32,
        uuid: u128,
        faction: u8,
        region: [i32; 2],
        site: SiteKey,
        is_leader: bool,
        is_colony_entity: bool,
        killer_entity: Option<u32>,
    },
    ContainerOpened {
        player: u128,
        pos: Pos,
    },
    HallBroken {
        player: u128,
        pos: Pos,
    },
}

/// Result of killing one faction presence NPC.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct KillOutcome {
    pub site_destroyed: bool,
    pub leader_killed: bool,
    pub counted_evolution_kill: bool,
    pub rewarded_factions: Vec<u8>,
}

/// Result of destroying a faction colony or camp.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DestroyOutcome {
    pub destroyed: bool,
    pub rewarded_factions: Vec<u8>,
}

/// Vanilla dye colour name to RGB hex for faction-coloured leather armour.
pub fn faction_colour_rgb(colour: &str) -> u32 {
    match colour {
        "blue" => 0x3C44AA,
        "green" => 0x5E7C16,
        "brown" => 0x835432,
        "black" => 0x1D1D21,
        "lime" => 0x80C71F,
        "purple" => 0x8932B8,
        "red" => 0xB02E26,
        "yellow" => 0xFED83D,
        "light_gray" => 0x9D9D97,
        _ => 0xF9FFFE,
    }
}

/// Number of NPCs to spawn for a site (`min(floor(population), cap)`).
pub fn desired_count(population: f32, cap: i32) -> usize {
    if cap <= 0 || !population.is_finite() || population < 1.0 {
        return 0;
    }
    (population.floor() as usize).min(cap as usize)
}

/// Number of guards for a colony site (`1 + tier + extra_defenders`, capped at `total`).
pub fn guard_count(total: usize, tier: u8, beliefs: &[Precept]) -> usize {
    (1 + usize::from(tier) + diplomacy::extra_defenders(beliefs) as usize).min(total)
}

/// Maps a faction culture string to [`Culture`].
pub fn culture_of(kind: FactionKind) -> Culture {
    match kind.culture() {
        Some("pirates") => Culture::Pirate,
        Some("amazons") => Culture::Amazon,
        Some("egyptians") => Culture::Egyptian,
        Some("norsemen") => Culture::Norsemen,
        _ => Culture::Barbarian,
    }
}

/// Deterministic ring offsets around a site centre so spawned NPCs do not stack on one block.
fn spawn_offset(index: usize) -> [i32; 2] {
    const RING: [[i32; 2]; 16] = [
        [3, 0],
        [-3, 0],
        [0, 3],
        [0, -3],
        [5, 5],
        [-5, 5],
        [5, -5],
        [-5, -5],
        [8, 0],
        [-8, 0],
        [0, 8],
        [0, -8],
        [10, 6],
        [-10, 6],
        [10, -6],
        [-10, -6],
    ];
    let base = RING[index % RING.len()];
    let lap = (index / RING.len()) as i32;
    [base[0] + lap * 2, base[1] - lap * 2]
}

/// Plans the NPCs to spawn when `site` activates.
pub fn plan_npcs(site: &Site, roster: &Roster, cap: i32) -> Vec<PlannedNpc> {
    if site.state != SiteState::Inhabited {
        return Vec::new();
    }
    let count = desired_count(site.population, cap);
    if count == 0 {
        return Vec::new();
    }
    let Some(kind) = FactionKind::from_id(site.faction) else {
        return Vec::new();
    };
    let row = roster.get(site.faction);
    let beliefs: &[Precept] = row.map_or(&[], |r| r.beliefs.as_slice());
    let is_seat = row.is_some_and(|r| r.seat == Some(site.key));
    let leader_alive = row.is_some_and(|r| r.leader_dead_at.is_none());
    let spawn_leader = is_seat && leader_alive;
    let leader_display = row.map(|r| format!("{} {}", kind.leader_title().en, r.leader));
    let colour = kind.colour();
    let is_colony = site.is_colony();

    let mut out = Vec::with_capacity(count);
    if is_colony {
        let guards = guard_count(count, site.tier, beliefs);
        for i in 0..count {
            let (role, name) = if i == 0 && spawn_leader {
                (NpcRole::Leader, leader_display.clone())
            } else if i < guards {
                (NpcRole::Guard, None)
            } else {
                (NpcRole::Civilian, None)
            };
            out.push(PlannedNpc {
                role,
                kind: COLONIST_KIND,
                name,
                offset: spawn_offset(i),
                tier: site.tier,
                colour,
                is_colony: true,
            });
        }
    } else {
        let culture = culture_of(kind);
        let chiefs = if spawn_leader {
            (count / 10).max(1)
        } else {
            (count / 10).max(usize::from(count >= 4))
        };
        let archers = (count * 3) / 10;
        for i in 0..count {
            let (role, raider_role, name) = if i == 0 && spawn_leader {
                (NpcRole::Leader, Role::Chief, leader_display.clone())
            } else if i < chiefs {
                (NpcRole::Guard, Role::Chief, None)
            } else if i < chiefs + archers {
                (NpcRole::Guard, Role::Archer, None)
            } else {
                (NpcRole::Guard, Role::Melee, None)
            };
            out.push(PlannedNpc {
                role,
                kind: raiders::kind_of(culture, raider_role),
                name,
                offset: spawn_offset(i),
                tier: site.tier,
                colour,
                is_colony: false,
            });
        }
    }
    out
}

/// Whether a vanilla damage type string represents a ranged attack (FACTIONS-EVO 3.3: x1.5 vs melee x2).
pub fn is_ranged_damage(damage_type: &str) -> bool {
    let short = damage_type.rsplit(':').next().unwrap_or(damage_type);
    matches!(
        short,
        "arrow"
            | "trident"
            | "thrown"
            | "fireball"
            | "unattributed_fireball"
            | "wither_skull"
            | "indirect_magic"
            | "mob_projectile"
            | "wind_charge"
            | "spit"
    )
}

fn answers_for(camp: &Camp, killer: Killer) -> bool {
    match killer {
        Killer::Player(p) => camp.can(p, Action::ManageHuts),
        Killer::Colonist(uuid) => camp.by_uuid(uuid).is_some(),
    }
}

fn dist2_2d(a: [i32; 2], b: [i32; 2]) -> i64 {
    let dx = i64::from(a[0]) - i64::from(b[0]);
    let dz = i64::from(a[1]) - i64::from(b[1]);
    dx * dx + dz * dz
}

fn push_goodwill_note(camp: &mut Camp, faction: u8, delta: f32, why: Why) {
    if delta == 0.0 {
        return;
    }
    let Some(name) = camp.factions.get(faction).map(|f| f.name.clone()) else {
        return;
    };
    camp.rt.jail.notes.push(line!(
        "message.foundry_settlements.goodwill_moved",
        "%s: %s goodwill (%s).",
        name,
        crate::core::line::signed(&format!("{delta:+.0}")),
        why.title()
    ));
}

/// Applies damage goodwill (ranged hp x1.5, melee hp x2) to every camp answering for `killer`.
pub fn apply_damage(camps: &mut [Camp], faction: u8, killer: Killer, ranged: bool, hp: f32, now: u64) -> bool {
    if hp <= 0.0 || !hp.is_finite() {
        return false;
    }
    let mut changed = false;
    for camp in camps.iter_mut().filter(|c| answers_for(c, killer)) {
        let applied = camp.factions.damage(faction, ranged, hp, now);
        if applied.delta != 0.0 {
            changed = true;
        }
    }
    changed
}

/// Applies chest-looting goodwill (-5, once per chest) in an inhabited faction colony.
pub fn apply_chest_loot(site: &mut Site, camps: &mut [Camp], player: u128, chest_pos: Pos, now: u64) -> bool {
    if site.state != SiteState::Inhabited || !site.is_colony() {
        return false;
    }
    if !site.record_looted(chest_pos) {
        return false;
    }
    let faction = site.faction;
    for camp in camps.iter_mut().filter(|c| answers_for(c, Killer::Player(player))) {
        let applied = camp.factions.record(faction, Why::LootChest, now);
        push_goodwill_note(camp, faction, applied.delta, Why::LootChest);
    }
    true
}

/// Applies the death of a faction presence NPC: population -1, evolution kill input, leader penalty,
/// and site destruction if population falls below 1.
#[allow(clippy::too_many_arguments)]
pub fn apply_member_kill(
    site: &mut Site,
    roster: &mut Roster,
    camps: &mut [Camp],
    evo: &mut EvoState,
    rules: &Rules,
    is_leader: bool,
    killer: Option<Killer>,
    count_evo_kill: bool,
    faction_clock: u64,
    now: u64,
) -> KillOutcome {
    let mut out = KillOutcome::default();
    if site.state != SiteState::Inhabited {
        return out;
    }
    site.population = (site.population - 1.0).max(0.0);
    if killer.is_some() && count_evo_kill {
        evo.today.killed(rules);
        out.counted_evolution_kill = true;
    }
    if is_leader {
        roster.leader_killed(site.faction, now);
        out.leader_killed = true;
        if let Some(k) = killer {
            for camp in camps.iter_mut().filter(|c| answers_for(c, k)) {
                let applied = camp.factions.record(site.faction, Why::KillLeader, now);
                push_goodwill_note(camp, site.faction, applied.delta, Why::KillLeader);
            }
        }
    }
    if site.population < 1.0 {
        let destroyed = destroy_site(site, roster, camps, evo, rules, killer, faction_clock, now);
        out.site_destroyed = destroyed.destroyed;
        out.rewarded_factions = destroyed.rewarded_factions;
    }
    out
}

/// Destroys an inhabited faction colony or camp: sets state to `Ruined`, clears seat, feeds
/// evolution destroy input, updates `Camp.known`, penalizes goodwill with the destroyed faction,
/// and rewards non-hostile factions at war with them that have a known colony within 4096 blocks.
#[allow(clippy::too_many_arguments)]
pub fn destroy_site(
    site: &mut Site,
    roster: &mut Roster,
    camps: &mut [Camp],
    evo: &mut EvoState,
    rules: &Rules,
    killer: Option<Killer>,
    faction_clock: u64,
    now: u64,
) -> DestroyOutcome {
    if site.state != SiteState::Inhabited {
        return DestroyOutcome::default();
    }
    let is_colony = site.is_colony();
    let faction = site.faction;
    let key = site.key;
    let pos = site.pos;

    site.ruin(faction_clock);
    roster.clear_seat(faction, key);
    evo.today.destroyed(rules);

    for camp in camps.iter_mut() {
        for known in &mut camp.known {
            if known.key == key {
                known.state = SiteState::Ruined;
            }
        }
    }

    let mut rewarded = Vec::new();
    if let Some(k) = killer {
        let enemies = roster.enemies_of(faction);
        let reward_why = if is_colony {
            Why::EnemyColonyDestroyed
        } else {
            Why::EnemyCampDestroyed
        };
        for camp in camps.iter_mut().filter(|c| answers_for(c, k)) {
            let applied = camp.factions.colony_destroyed(faction, now);
            push_goodwill_note(camp, faction, applied.delta, Why::ColonyDestroyed);

            for id in reward_enemies(camp, &enemies, faction, pos, reward_why, now) {
                if !rewarded.contains(&id) {
                    rewarded.push(id);
                }
            }
        }
    }

    DestroyOutcome {
        destroyed: true,
        rewarded_factions: rewarded,
    }
}

/// Rewards `camp` with each non-hostile faction of `enemies` that has a known site near the destroyed one.
pub fn reward_enemies(camp: &mut Camp, enemies: &[u8], destroyed: u8, pos: [i32; 2], why: Why, now: u64) -> Vec<u8> {
    let reach2 = i64::from(REWARD_REACH) * i64::from(REWARD_REACH);
    let mut rewarded = Vec::new();
    for &enemy_id in enemies {
        if enemy_id == destroyed {
            continue;
        }
        let non_hostile = camp.factions.get(enemy_id).is_some_and(|f| !f.locked() && f.status != Status::Hostile);
        let has_known_near = camp.known.iter().any(|known| {
            known.faction == enemy_id
                && matches!(known.state, SiteState::Inhabited | SiteState::Planned)
                && dist2_2d(known.pos, pos) <= reach2
        });
        if !non_hostile || !has_known_near {
            continue;
        }
        let bonus = camp.factions.record(enemy_id, why, now);
        push_goodwill_note(camp, enemy_id, bonus.delta, why);
        rewarded.push(enemy_id);
    }
    rewarded
}

#[cfg(test)]
#[path = "tests/presence_tests.rs"]
mod presence_tests;
