use super::allegiance;
use super::data::AnimalDef;
use super::{AnimalData, Flags, MasterRef, Order, Owner, Settings};
use crate::core::Pos;
use crate::core::claims::Claim;
use crate::core::permissions::Action;
use std::collections::{HashSet, VecDeque};

pub const TAME_COOLDOWN: u64 = 12_000;
pub const REVENGE_TICKS: u64 = 600;
pub const REVENGE_STEP_TICKS: u64 = 10;
pub const REVENGE_MAX_DIST: f64 = 24.0;
pub const REVENGE_MIN_DAMAGE: f32 = 2.0;
pub const FOLLOW_START_DIST: f64 = 6.0;
pub const FOLLOW_TELEPORT_DIST: f64 = 32.0;
pub const STAY_RADIUS: i32 = 2;

const BORN_COLONY_PREFIX: &str = "foundry.born.c.";
const BORN_PLAYER_PREFIX: &str = "foundry.born.p.";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    Disabled,
    AlreadyTamed,
    Corpse,
    Untameable,
    Cooldown,
    NeedsDowned,
    HostileLocked,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FollowStep {
    Idle,
    Walk,
    Teleport,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RevengeStep {
    End,
    Chase,
    Attack,
}

pub fn chance(s: u32, wildness: f32) -> f32 {
    let w = wildness.clamp(0.0, 1.0);
    if w >= 1.0 {
        return 0.0;
    }
    ((0.04 + 0.03 * (s.min(20) as f32)) * 2.0 * (1.0 - w)).clamp(0.0, 1.0)
}

pub fn colonist_may(def: &AnimalDef, s: u32) -> bool {
    def.tameable() && def.wildness() < 1.0 && s >= u32::from(def.min_handling())
}

pub fn attempt_refusal(def: &AnimalDef, data: &AnimalData, downed: bool, rules: &Settings, now: u64) -> Option<Refusal> {
    if !rules.animals || !rules.taming {
        return Some(Refusal::Disabled);
    }
    if data.corpse.is_some() {
        return Some(Refusal::Corpse);
    }
    if data.owner.is_some() {
        return Some(Refusal::AlreadyTamed);
    }
    if !def.tameable() || def.wildness() >= 1.0 {
        return Some(Refusal::Untameable);
    }
    if def.tame_only_when_downed() {
        if !allegiance::hostile_taming_enabled() {
            return Some(Refusal::HostileLocked);
        }
        if !downed {
            return Some(Refusal::NeedsDowned);
        }
    }
    if now < data.next_tame {
        return Some(Refusal::Cooldown);
    }
    None
}

pub fn may_attempt(def: &AnimalDef, data: &AnimalData, downed: bool, rules: &Settings, now: u64) -> bool {
    attempt_refusal(def, data, downed, rules, now).is_none()
}

pub fn owner_of(data: &AnimalData) -> Option<Owner> {
    data.owner
}

pub fn offspring_owner(parent: Option<Owner>, partner: Option<Owner>) -> Option<Owner> {
    parent.or(partner)
}

pub fn revenge_chance(base: f32, rules: &Settings) -> f32 {
    let scale = rules.tame_revenge_percent.max(0) as f32 / 100.0;
    (base.max(0.0) * scale).clamp(0.0, 1.0)
}

pub fn revenge_tame_chance(def: &AnimalDef, rules: &Settings) -> f32 {
    revenge_chance(def.revenge_tame(), rules)
}

pub fn revenge_harm_chance(def: &AnimalDef, rules: &Settings) -> f32 {
    revenge_chance(def.revenge_harm(), rules)
}

pub fn roll_succeeds(p: f32, roll_per_million: u32) -> bool {
    let p = p.clamp(0.0, 1.0);
    if p <= 0.0 {
        return false;
    }
    if p >= 1.0 {
        return true;
    }
    (roll_per_million as f32) / 1_000_000.0 < p
}

pub fn choose_owner(player: u128, pos: Pos, claims: &[(u32, Claim)]) -> Owner {
    for (colony_id, claim) in claims {
        if *colony_id != 0 && claim.holds(pos) && claim.can(player, Action::ManageHuts) {
            return Owner::Colony(*colony_id);
        }
    }
    Owner::Player(player)
}

pub fn may_manage(owner: Owner, player: u128, claims: &[(u32, Claim)], op_bypass: bool) -> bool {
    match owner {
        Owner::Player(p) => player == p || op_bypass,
        Owner::Colony(cid) => claims
            .iter()
            .find(|(id, _)| *id == cid)
            .map_or(op_bypass, |(_, c)| c.perms.can_with_bypass(player, c.owner, Action::ManageHuts, op_bypass)),
    }
}

pub fn veto_conversion(flags: Flags) -> bool {
    flags.tamed || flags.downed || flags.corpse
}

pub fn veto_mooshroom_shear(kind: &str, item: &str, flags: Flags) -> bool {
    kind == "minecraft:mooshroom" && item == "minecraft:shears" && veto_conversion(flags)
}

pub fn keep_from_despawn(flags: Flags) -> bool {
    flags.tamed || flags.downed || flags.corpse
}

/// Vanilla's despawn check sets a mob's idle count back within this range of a player.
const AWAKE_NEAR: f64 = 32.0;

/// Whether the idle count of a mob kept from that check is set back for it: from 100 ticks on it no longer strolls.
pub fn stays_awake(flags: Flags, at: [f64; 3], players: &[[f64; 3]]) -> bool {
    keep_from_despawn(flags) && players.iter().any(|p| (0..3).map(|i| (p[i] - at[i]).powi(2)).sum::<f64>() < AWAKE_NEAR * AWAKE_NEAR)
}

// Hard refusal for people and bosses that no data pack may undo.
pub fn forbidden_kind(kind: &str) -> bool {
    matches!(
        kind,
        "minecraft:player" | "foundry_settlements:colonist" | "minecraft:ender_dragon" | "minecraft:wither" | "minecraft:warden"
    ) || crate::core::raiders::unit_id(kind).is_some()
}

pub fn forbidden_tag(tag: &str) -> bool {
    matches!(tag, "foundry_raid" | "foundry.risen" | "foundry.visitor" | "foundry.hive_locked")
}

// Only rideable equines, llamas and camels get vanilla `Tame: 1b` so they can be saddled and ridden.
pub fn needs_vanilla_tame_flag(kind: &str) -> bool {
    matches!(
        kind,
        "minecraft:horse"
            | "minecraft:donkey"
            | "minecraft:mule"
            | "minecraft:llama"
            | "minecraft:trader_llama"
            | "minecraft:camel"
    )
}

pub fn follow_step(dist_sq: f64) -> FollowStep {
    if dist_sq > FOLLOW_TELEPORT_DIST * FOLLOW_TELEPORT_DIST {
        FollowStep::Teleport
    } else if dist_sq > FOLLOW_START_DIST * FOLLOW_START_DIST {
        FollowStep::Walk
    } else {
        FollowStep::Idle
    }
}

pub fn revenge_step(now: u64, until: u64, dist_sq: f64, in_reach: bool, downed: bool) -> RevengeStep {
    if downed || now >= until || dist_sq > REVENGE_MAX_DIST * REVENGE_MAX_DIST {
        RevengeStep::End
    } else if in_reach {
        RevengeStep::Attack
    } else {
        RevengeStep::Chase
    }
}

pub fn revenge_damage(attack_damage: Option<f64>) -> f32 {
    attack_damage.unwrap_or(0.0).max(f64::from(REVENGE_MIN_DAMAGE)) as f32
}

pub fn apply_tame(data: &mut AnimalData, owner: Owner, master: Option<MasterRef>, now: u64, max_food: f32) {
    data.owner = Some(owner);
    data.next_tame = 0;
    data.order = Order::Free;
    data.master = master;
    if data.fed_at == 0 && max_food > 0.0 {
        data.food = max_food;
        data.fed_at = now;
    }
}

/// Whether the owner a creature's own mod saved may still be taken over (#157).
pub fn own_tame_due(def: &AnimalDef, data: Option<&AnimalData>) -> bool {
    def.own_taming.is_some() && data.is_none_or(|d| !d.own_tamed && d.owner.is_none() && d.corpse.is_none())
}

/// #157: Foundry taming never touches an animal its own mod tames as a kind, or already has an owner for.
pub fn own_mod_handles(def: &AnimalDef, mod_owner: Option<u128>) -> bool {
    def.own_taming.is_some() && (!def.tameable() || mod_owner.is_some())
}

/// #157: the adoption pass's work list, each entity once however claims overlap, a few taken per tick.
#[derive(Default)]
pub(crate) struct Adoption {
    queue: VecDeque<u32>,
    queued: HashSet<u32>,
}

impl Adoption {
    /// Looks through every claim; without a kind that its own mod tames nothing is looked at.
    pub fn scan(&mut self, kinds: &HashSet<String>, claims: &[(u32, Claim)], mut visit: impl FnMut(&Claim, &mut dyn FnMut(u32, &str))) {
        if kinds.is_empty() {
            return;
        }
        for (_, claim) in claims {
            visit(claim, &mut |id, kind| {
                if kinds.contains(kind) && self.queued.insert(id) {
                    self.queue.push_back(id);
                }
            });
        }
    }

    pub fn take(&mut self, budget: usize) -> Vec<u32> {
        let ids: Vec<u32> = self.queue.drain(..budget.min(self.queue.len())).collect();
        for id in &ids {
            self.queued.remove(id);
        }
        ids
    }
}

pub fn apply_release(data: &mut AnimalData) {
    data.owner = None;
    data.order = Order::Free;
    data.master = None;
    data.bonded = None;
    data.training = [0; 4];
    data.train_want = [false; 4];
    data.next_train = 0;
    data.decay_at = 0;
    data.made_persistent = false;
}

/// A tamed hostile kind changes no blocks: silverfish would hide in stone, ravagers trample crops.
pub fn blocks_griefing(tamed: bool, def: Option<&AnimalDef>) -> bool {
    tamed && def.is_some_and(AnimalDef::tame_only_when_downed)
}

/// Whether release lets the animal despawn again: only persistence Foundry set, and nothing a despawn would lose.
pub fn may_despawn_again(def: Option<&AnimalDef>, data: &AnimalData, named: bool, equipped: bool) -> bool {
    data.made_persistent && !named && !equipped && def.is_some_and(AnimalDef::tame_only_when_downed)
}

pub fn apply_give_to_colony(data: &mut AnimalData, colony_id: u32) {
    data.owner = Some(Owner::Colony(colony_id));
    data.order = Order::Free;
    data.master = None;
}

pub fn encode_born_tag(owner: Owner) -> String {
    match owner {
        Owner::Colony(cid) => format!("{BORN_COLONY_PREFIX}{cid}"),
        Owner::Player(uuid) => format!("{BORN_PLAYER_PREFIX}{uuid:032x}"),
    }
}

pub fn decode_born_tag(tag: &str) -> Option<Owner> {
    if let Some(rest) = tag.strip_prefix(BORN_COLONY_PREFIX) {
        return rest.parse::<u32>().ok().filter(|&id| id != 0).map(Owner::Colony);
    }
    if let Some(rest) = tag.strip_prefix(BORN_PLAYER_PREFIX) {
        return u128::from_str_radix(rest, 16).ok().map(Owner::Player);
    }
    None
}
