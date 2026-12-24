//! #529: a colonist's shield and its melee crits, both worked out Foundry-side (pure: no world, no camp).
//!
//! The engine reports each blow with the attacker's position (`Hit::from`); the camp asks [`blocks`] whether a
//! raised shield in the front half stops it, and [`wear`] how much the shield takes. [`crit_bonus`] is the
//! vanilla 1.5x of a strike made while truly falling.

use super::{Hit, Vec3};

/// A hostile this close (blocks) makes the colonist raise its shield.
pub const RAISE_RANGE: f64 = 4.0;
/// Archers and other shooters count from this far.
pub const RANGED_RANGE: f64 = 16.0;
/// Ticks an axe hit keeps the shield down (vanilla: 5 s).
pub const DISABLE_TICKS: u64 = 100;
/// Vanilla's multiplier for a strike made while falling.
pub const CRIT_FACTOR: f32 = 1.5;
/// A hop only pays off when the target is this far or less (blocks).
pub const HOP_RANGE: f64 = 3.0;
/// A fall of at least this many blocks counts as falling (vanilla needs `fallDistance > 0`; a hop's peak gives a little).
pub const FALL_MIN: f64 = 0.05;

/// A shield item (vanilla `shield` and modded `*_shield`).
pub fn is_shield(item: &str) -> bool {
    let short = item.rsplit(':').next().unwrap_or(item);
    short == "shield" || short.ends_with("_shield")
}

/// An axe: its hit disables a shield for a while.
pub fn is_axe(item: &str) -> bool {
    item.rsplit(':').next().unwrap_or(item).ends_with("_axe")
}

/// Damage types a shield stops (vanilla's `bypasses_shield` ones, fire, fall, drowning, magic and the like, are not here).
pub fn blockable(source: &str) -> bool {
    let short = source.rsplit(':').next().unwrap_or(source);
    matches!(
        short,
        "mob_attack" | "mob_attack_no_aggro" | "player_attack" | "arrow" | "mob_projectile" | "thrown" | "trident" | "fireball" | "unattributed_fireball" | "wither_skull" | "sting" | "spit" | "explosion" | "player_explosion"
    )
}

/// Whether the damage comes from a shot rather than a blow.
pub fn is_projectile(source: &str) -> bool {
    matches!(
        source.rsplit(':').next().unwrap_or(source),
        "arrow" | "mob_projectile" | "thrown" | "trident" | "fireball" | "unattributed_fireball" | "wither_skull" | "spit"
    )
}

fn horizontal(a: Vec3, b: Vec3) -> (f64, f64) {
    (b[0] - a[0], b[2] - a[2])
}

/// Whether `target` lies in the front half of something at `pos` looking along `yaw_deg` (Minecraft yaw: 0 faces +Z).
pub fn faces(pos: Vec3, yaw_deg: f32, target: Vec3) -> bool {
    let (dx, dz) = horizontal(pos, target);
    if dx.abs() < 1e-6 && dz.abs() < 1e-6 {
        return true;
    }
    let yaw = f64::from(yaw_deg).to_radians();
    let (fx, fz) = (-yaw.sin(), yaw.cos());
    fx * dx + fz * dz >= 0.0
}

/// The yaw (degrees) that looks from `pos` at `target`.
pub fn yaw_to(pos: Vec3, target: Vec3) -> f32 {
    let (dx, dz) = horizontal(pos, target);
    (-dx).atan2(dz).to_degrees() as f32
}

/// What a shield did with one blow.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Blocked {
    /// Durability the shield loses.
    pub wear: i32,
    /// An axe disables the shield.
    pub disabled: bool,
}

/// Whether a raised shield in the offhand stops `hit` for a colonist at `pos` facing `yaw_deg`.
/// `raised` is whether a hostile is close enough that the shield is up; `disabled` is an axe's cooldown still running.
pub fn blocks(hit: &Hit, offhand: Option<&str>, pos: Vec3, yaw_deg: f32, raised: bool, disabled: bool) -> Option<Blocked> {
    if disabled || !raised || !offhand.is_some_and(is_shield) || !blockable(&hit.source) {
        return None;
    }
    if !hit.from.is_some_and(|from| faces(pos, yaw_deg, from)) {
        return None;
    }
    Some(Blocked { wear: wear(hit.raw), disabled: hit.weapon.as_deref().is_some_and(is_axe) })
}

/// Vanilla's shield wear: nothing under 3 damage, else `1 + floor(damage)`.
pub fn wear(raw: f32) -> i32 {
    if raw < 3.0 { 0 } else { 1 + raw.floor() as i32 }
}

/// Whether the shield should be up: a hostile within [`RAISE_RANGE`], or a shooter within [`RANGED_RANGE`].
pub fn should_raise(pos: Vec3, hostiles: impl IntoIterator<Item = (Vec3, bool)>) -> bool {
    hostiles.into_iter().any(|(at, shoots)| {
        let (dx, dz) = horizontal(pos, at);
        let d2 = dx * dx + dz * dz + (at[1] - pos[1]).powi(2);
        let range = if shoots { RANGED_RANGE } else { RAISE_RANGE };
        d2 <= range * range
    })
}

/// The extra damage of a crit: half of what the strike dealt, only while truly falling (not on the ground, not climbing or swimming).
pub fn crit_bonus(dealt: f32, fall_distance: f64, on_ground: bool, climbing: bool, in_water: bool) -> f32 {
    if dealt <= 0.0 || on_ground || climbing || in_water || fall_distance < FALL_MIN {
        return 0.0;
    }
    dealt * (CRIT_FACTOR - 1.0)
}

/// Whether a colonist should hop before a strike: the target is close, it stands on the ground and nothing makes the jump unsafe.
pub fn should_hop(target_distance: f64, on_ground: bool, safe: bool) -> bool {
    on_ground && safe && target_distance <= HOP_RANGE
}

/// Blocks a hop must not land on or beside (fire, lava, water, magma, cactus, berry bushes, snow, webs).
pub fn hazardous_block(id: &str) -> bool {
    let short = id.rsplit(':').next().unwrap_or(id);
    matches!(short, "lava" | "fire" | "soul_fire" | "water" | "magma_block" | "cactus" | "campfire" | "soul_campfire" | "sweet_berry_bush" | "powder_snow" | "cobweb" | "wither_rose")
}

/// Ticks before the swing lands at which a hop starts: the jump peaks near 6 and the strike should fall.
pub const HOP_LEAD: u32 = 9;

/// Whether the swing lands within `HOP_LEAD` ticks: `worked` grows by `speed * 100` a tick toward `pace * 100`.
pub fn hop_due(worked: u32, pace: u32, speed: f32) -> bool {
    if speed <= 0.0 {
        return false;
    }
    let left = (pace * 100).saturating_sub(worked) as f32;
    left / (speed * 100.0) <= HOP_LEAD as f32
}

/// What to do with the shield's raised state.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Raise {
    Up,
    Down,
    Keep,
}

/// The raise/lower state machine: `up` is whether the shield is raised now, `want` whether it should be
/// (a hostile in range, the shield ready, the colonist neither swinging, shooting nor downed).
pub fn raise_step(up: bool, want: bool) -> Raise {
    match (up, want) {
        (false, true) => Raise::Up,
        (true, false) => Raise::Down,
        _ => Raise::Keep,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hit(source: &str, weapon: Option<&str>, raw: f32, from: Option<Vec3>) -> Hit {
        Hit { raw, fin: raw, source: source.into(), weapon: weapon.map(str::to_owned), attacker: None, part: None, ray: None, height: None, aim: None, from, struck_as: None }
    }

    #[test]
    fn hop_is_due_by_remaining_ticks_at_any_speed() {
        // pace 20 ticks: 2000 units of work
        assert!(!hop_due(0, 20, 1.0));
        assert!(hop_due(1100, 20, 1.0));
        assert!(!hop_due(1000, 20, 1.0));
        assert!(hop_due(1000, 20, 1.5));
        assert!(!hop_due(1000, 20, 0.5));
        assert!(hop_due(1550, 20, 0.5));
        assert!(!hop_due(1500, 20, 0.5));
        assert!(hop_due(2000, 20, 0.5));
        assert!(!hop_due(0, 20, 0.0));
    }

    #[test]
    fn shield_ids() {
        assert!(is_shield("minecraft:shield"));
        assert!(is_shield("mod:tower_shield"));
        assert!(!is_shield("minecraft:shears"));
        assert!(is_axe("minecraft:iron_axe"));
        assert!(!is_axe("minecraft:iron_pickaxe"));
    }

    #[test]
    fn front_half_only() {
        let here = [0.0, 64.0, 0.0];
        // yaw 0 faces +Z
        assert!(faces(here, 0.0, [0.0, 64.0, 3.0]));
        assert!(!faces(here, 0.0, [0.0, 64.0, -3.0]));
        assert!(faces(here, 0.0, [3.0, 64.0, 0.01]));
        // yaw 90 faces -X
        assert!(faces(here, 90.0, [-3.0, 64.0, 0.0]));
        assert!(!faces(here, 90.0, [3.0, 64.0, 0.0]));
        let yaw = yaw_to(here, [5.0, 64.0, 0.0]);
        assert!(faces(here, yaw, [5.0, 64.0, 0.0]));
    }

    #[test]
    fn blocks_from_the_front_only() {
        let here = [0.0, 64.0, 0.0];
        let front = hit("minecraft:mob_attack", Some("minecraft:iron_sword"), 6.0, Some([0.0, 64.0, 2.0]));
        let back = hit("minecraft:mob_attack", Some("minecraft:iron_sword"), 6.0, Some([0.0, 64.0, -2.0]));
        let shield = Some("minecraft:shield");
        assert_eq!(blocks(&front, shield, here, 0.0, true, false), Some(Blocked { wear: 7, disabled: false }));
        assert_eq!(blocks(&back, shield, here, 0.0, true, false), None);
    }

    #[test]
    fn needs_raised_ready_shield_and_blockable_damage() {
        let here = [0.0, 64.0, 0.0];
        let blow = hit("minecraft:mob_attack", None, 4.0, Some([0.0, 64.0, 2.0]));
        assert!(blocks(&blow, Some("minecraft:shield"), here, 0.0, false, false).is_none());
        assert!(blocks(&blow, Some("minecraft:shield"), here, 0.0, true, true).is_none());
        assert!(blocks(&blow, Some("minecraft:torch"), here, 0.0, true, false).is_none());
        assert!(blocks(&blow, None, here, 0.0, true, false).is_none());
        let fire = hit("minecraft:in_fire", None, 4.0, Some([0.0, 64.0, 2.0]));
        assert!(blocks(&fire, Some("minecraft:shield"), here, 0.0, true, false).is_none());
        let unknown = hit("minecraft:mob_attack", None, 4.0, None);
        assert!(blocks(&unknown, Some("minecraft:shield"), here, 0.0, true, false).is_none());
    }

    #[test]
    fn arrows_are_blocked_and_an_axe_disables() {
        let here = [0.0, 64.0, 0.0];
        let arrow = hit("minecraft:arrow", None, 2.0, Some([0.0, 64.0, 9.0]));
        assert_eq!(blocks(&arrow, Some("minecraft:shield"), here, 0.0, true, false), Some(Blocked { wear: 0, disabled: false }));
        let axe = hit("minecraft:mob_attack", Some("minecraft:iron_axe"), 5.0, Some([0.0, 64.0, 1.0]));
        assert!(blocks(&axe, Some("minecraft:shield"), here, 0.0, true, false).unwrap().disabled);
    }

    #[test]
    fn wear_follows_vanilla() {
        assert_eq!(wear(2.9), 0);
        assert_eq!(wear(3.0), 4);
        assert_eq!(wear(7.5), 8);
    }

    #[test]
    fn raises_for_close_hostiles_and_far_shooters() {
        let here = [0.0, 64.0, 0.0];
        assert!(should_raise(here, [([0.0, 64.0, 3.0], false)]));
        assert!(!should_raise(here, [([0.0, 64.0, 10.0], false)]));
        assert!(should_raise(here, [([0.0, 64.0, 10.0], true)]));
        assert!(!should_raise(here, std::iter::empty()));
    }

    #[test]
    fn crit_only_while_falling() {
        assert_eq!(crit_bonus(6.0, 0.4, false, false, false), 3.0);
        assert_eq!(crit_bonus(6.0, 0.0, true, false, false), 0.0);
        assert_eq!(crit_bonus(6.0, 0.4, true, false, false), 0.0);
        assert_eq!(crit_bonus(6.0, 0.4, false, true, false), 0.0);
        assert_eq!(crit_bonus(6.0, 0.4, false, false, true), 0.0);
        assert_eq!(crit_bonus(6.0, 0.0, false, false, false), 0.0);
        assert_eq!(crit_bonus(0.0, 0.4, false, false, false), 0.0);
    }

    #[test]
    fn raise_state_machine() {
        assert_eq!(raise_step(false, true), Raise::Up);
        assert_eq!(raise_step(true, true), Raise::Keep);
        assert_eq!(raise_step(true, false), Raise::Down);
        assert_eq!(raise_step(false, false), Raise::Keep);
    }

    #[test]
    fn hops_only_when_cheap_and_safe() {
        assert!(should_hop(2.0, true, true));
        assert!(!should_hop(2.0, false, true));
        assert!(!should_hop(2.0, true, false));
        assert!(!should_hop(5.0, true, true));
    }
}
