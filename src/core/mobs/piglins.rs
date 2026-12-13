//! MOBS 11.1: the Piglin gold faction: whose goodwill counts, stance, gifts, kills and what it spares.

use crate::core::Creature;
use crate::core::camp::Camp;
use crate::core::factions::{Faction, FactionKind, MAX, NEUTRAL_AT, Status, Why};
use crate::core::traders::Offer;
use crate::line;

pub const PIGLIN: &str = "minecraft:piglin";
pub const BRUTE: &str = "minecraft:piglin_brute";
pub const GIFT_ITEM: &str = "minecraft:gold_ingot";
pub const INGOTS_PER_POINT: u32 = 4;
/// The stock id of a strider sold with its saddle; no item, so it is spawned instead of delivered.
pub const SADDLED_STRIDER: &str = "foundry_settlements:saddled_strider";
pub const STRIDER_ICON: &str = "minecraft:strider_spawn_egg";
pub const ALLY_ONLY: &str = "minecraft:ancient_debris";
pub const RESTOCK_DAYS: u64 = 3;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PiglinStance {
    Friendly,
    Vanilla,
    Hostile,
}

/// Whom a piglin is going for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Prey {
    Colonist,
    Player(u128),
}

/// Whether the prey is one of ours: any colonist, or a player `ours` accepts.
pub fn turns_on(prey: Option<Prey>, ours: impl FnOnce(u128) -> bool) -> bool {
    match prey {
        Some(Prey::Colonist) => true,
        Some(Prey::Player(p)) => ours(p),
        None => false,
    }
}

pub fn is_piglin(kind: &str) -> bool {
    kind == PIGLIN || kind == BRUTE
}

fn goodwill_in(camp: &Camp) -> f32 {
    camp.factions.get(FactionKind::Piglins.slot()).map_or(FactionKind::Piglins.start(), |f| f.goodwill)
}

/// The colony whose goodwill counts for `player`: the best they own, else the best they are a member of.
pub fn counting_camp(camps: &[Camp], player: u128) -> Option<usize> {
    let best = |of: &dyn Fn(&Camp) -> bool| {
        camps.iter().enumerate().filter(|(_, c)| of(c)).max_by(|a, b| goodwill_in(a.1).total_cmp(&goodwill_in(b.1))).map(|(i, _)| i)
    };
    best(&|c| c.owner == player).or_else(|| best(&|c| c.permissions.is_member(player, c.owner)))
}

/// `None`: a player with no colony, for whom piglins are vanilla.
pub fn player_stance(camps: &[Camp], player: u128) -> Option<PiglinStance> {
    counting_camp(camps, player).map(|i| stance(camps[i].factions.get(FactionKind::Piglins.slot())))
}

/// Hostile follows the faction status, which only clears again at [`NEUTRAL_AT`].
pub fn stance(faction: Option<&Faction>) -> PiglinStance {
    match faction {
        Some(f) if f.status == Status::Hostile => PiglinStance::Hostile,
        Some(f) if f.goodwill.round() >= NEUTRAL_AT => PiglinStance::Friendly,
        _ => PiglinStance::Vanilla,
    }
}

/// Whether a piglin trades: it must like the player, be grown and not be going for them.
pub fn deals(stance: Option<PiglinStance>, baby: bool, after_player: bool) -> bool {
    stance == Some(PiglinStance::Friendly) && !baby && !after_player
}

/// Whether a piglin keeps the target it chose on a player of this stance.
pub fn keeps_player(stance: PiglinStance, provoked: bool) -> bool {
    stance != PiglinStance::Friendly || provoked
}

pub fn gift_goodwill(ingots: u32) -> f32 {
    (ingots / INGOTS_PER_POINT) as f32
}

/// How many of the `held` ingots a gift would use; `None` when it would change nothing.
pub fn gift_cost(camps: &[Camp], player: u128, held: u32) -> Option<u32> {
    let i = counting_camp(camps, player)?;
    let room = (MAX - goodwill_in(&camps[i])).ceil().max(0.0);
    let points = gift_goodwill(held).min(room);
    (points >= 1.0).then(|| points as u32 * INGOTS_PER_POINT)
}

/// Credits the gift paid with `used` ingots to the player's counting colony.
pub fn gift(camps: &mut [Camp], player: u128, used: u32, now: u64) {
    if let Some(i) = counting_camp(camps, player) {
        apply(&mut camps[i], Why::Gift, gift_goodwill(used), now);
    }
}

/// A player killed a piglin or brute; whether a colony took note.
pub fn killed(camps: &mut [Camp], player: u128, brute: bool, now: u64) -> bool {
    let Some(i) = counting_camp(camps, player) else { return false };
    let why = if brute { Why::KillBrute } else { Why::KillPiglin };
    apply(&mut camps[i], why, why.fixed().unwrap_or(0.0), now);
    true
}

fn apply(camp: &mut Camp, why: Why, delta: f32, now: u64) {
    let id = FactionKind::Piglins.slot();
    let applied = camp.factions.change_goodwill(id, delta, why, now);
    let Some(name) = camp.factions.get(id).map(|f| f.name.clone()) else { return };
    if applied.delta != 0.0 {
        camp.rt.jail.notes.push(line!("message.foundry_settlements.goodwill_moved", "%s: %s goodwill (%s).", name.clone(), format!("{:+.0}", applied.delta), why.title()));
    }
    if applied.after != applied.before {
        camp.rt.jail.notes.push(match applied.after {
            Status::Hostile => line!("message.foundry_settlements.faction_hostile", "%s is now hostile.", name),
            Status::Ally => line!("message.foundry_settlements.faction_ally", "%s is now allied.", name),
            Status::Neutral => line!("message.foundry_settlements.faction_neutral", "%s is now neutral.", name),
        });
    }
}

/// Whether the camp's guards leave this creature alone: a piglin not going for the colony's people.
pub fn spares(camp: &Camp, creature: &Creature) -> bool {
    camp.rt.mob_rules.piglin_faction
        && is_piglin(&creature.kind)
        && !creature.mad
        && !creature.carrying_loot
        && !turns_on(creature.prey, |p| camp.permissions.is_member(p, camp.owner))
        && camp.factions.get(FactionKind::Piglins.slot()).is_none_or(|f| f.status != Status::Hostile)
}

/// Value units of the Nether goods, priced only by mob sellers so caravans don't start trading them.
pub fn worth(item: &str) -> Option<u32> {
    Some(match item {
        "minecraft:blackstone" => 3,
        "minecraft:nether_wart" => 8,
        "minecraft:quartz" => 12,
        "minecraft:magma_cream" => 20,
        SADDLED_STRIDER => 200,
        ALLY_ONLY => 450,
        _ => return None,
    })
}

pub fn player_ally(camps: &[Camp], player: u128) -> bool {
    counting_camp(camps, player).is_some_and(|i| camps[i].factions.get(FactionKind::Piglins.slot()).is_some_and(|f| f.status == Status::Ally))
}

/// The day a stock period starts, never 0 so a fresh seller is always rolled.
pub fn restock_day(day: u64) -> u64 {
    day / RESTOCK_DAYS * RESTOCK_DAYS + 1
}

pub fn roll(uuid: u128, period: u64, salt: u64) -> u64 {
    let mut z = (uuid as u64) ^ ((uuid >> 64) as u64) ^ period.wrapping_mul(0x9e37_79b9_7f4a_7c15) ^ salt.wrapping_mul(0xd1b5_4a32_d192_ed03);
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    z ^ (z >> 31)
}

/// One period's stock: each row of the data map with 1 to its `left` lots.
pub fn offers(uuid: u128, period: u64, base: &[Offer]) -> Vec<Offer> {
    base.iter()
        .enumerate()
        .map(|(i, o)| Offer { left: 1 + (roll(uuid, period, i as u64) % u64::from(o.left.max(1))) as u32, ..o.clone() })
        .collect()
}
