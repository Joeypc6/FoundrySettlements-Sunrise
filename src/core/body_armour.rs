//! BP1: how a vanilla hit becomes a wound, and which worn armour piece guards the part it lands on.
//!
//! Pure: no world, no camp. [`apply_hit`] is what `Camp::apply_hits` runs for every hit the engine
//! reports, so the tests drive it with a bare [`Body`].

use super::bionics::{self, Tier};
use super::body::{Blow, Body, DAMAGE_SCALE, Damage, Death, HitKind, Kind, Rng, Side, State, damage_kind};
use super::{Hit, Slot};
use std::collections::BTreeMap;

/// Armour points and toughness per slot, in [`Slot::ARMOUR`] order (head, chest, legs, feet).
pub type Armour = [(f32, f32); 4];

/// Vanilla armour `(points, toughness)` for one worn item id (0, 0 for unknown or non-armour items).
pub fn armour_stats(item_id: &str) -> (f32, f32) {
    let short = item_id.rsplit(':').next().unwrap_or(item_id);
    match short {
        "leather_helmet" | "leather_boots" | "chainmail_boots" | "golden_boots" | "copper_boots" => (1.0, 0.0),
        "leather_leggings" | "chainmail_helmet" | "golden_helmet" | "iron_helmet" | "iron_boots" | "turtle_helmet" | "copper_helmet" => (2.0, 0.0),
        "leather_chestplate" | "golden_leggings" | "copper_leggings" => (3.0, 0.0),
        "chainmail_leggings" | "copper_chestplate" => (4.0, 0.0),
        "chainmail_chestplate" | "golden_chestplate" | "iron_leggings" => (5.0, 0.0),
        "iron_chestplate" => (6.0, 0.0),
        "diamond_helmet" | "diamond_boots" => (3.0, 2.0),
        "diamond_leggings" => (6.0, 2.0),
        "diamond_chestplate" => (8.0, 2.0),
        "netherite_helmet" | "netherite_boots" => (3.0, 3.0),
        "netherite_leggings" => (6.0, 3.0),
        "netherite_chestplate" => (8.0, 3.0),
        _ => (0.0, 0.0),
    }
}

/// Builds per-slot [`Armour`] from a colonist's equipped items map.
pub fn armour_from_equipment(worn: &BTreeMap<Slot, String>) -> Armour {
    let mut out: Armour = [(0.0, 0.0); 4];
    for (i, slot) in Slot::ARMOUR.iter().enumerate() {
        if let Some(id) = worn.get(slot) {
            out[i] = armour_stats(id);
        }
    }
    out
}

/// The armour slot that guards a part, `None` when nothing can: a missing part, hands and fingers
/// (gloves are not armour), and the foot a wooden leg replaced.
pub fn slot_for(kind: Kind, state: &State) -> Option<Slot> {
    match state {
        State::Missing => return None,
        // A peg foot cannot wear a boot.
        State::Fitted { item, .. } if matches!(kind, Kind::Foot | Kind::Toe) && bionics::def(item).is_some_and(|d| d.tier == Tier::Wooden) => return None,
        _ => {}
    }
    Some(match kind {
        Kind::Head | Kind::Brain | Kind::Eye | Kind::Ear | Kind::Nose | Kind::Jaw => Slot::Head,
        Kind::Torso | Kind::Heart | Kind::Lung | Kind::Liver | Kind::Kidney | Kind::Stomach | Kind::Spine | Kind::Arm => Slot::Chest,
        Kind::Leg => Slot::Legs,
        Kind::Foot | Kind::Toe => Slot::Feet,
        Kind::Hand | Kind::Finger | Kind::Neck => return None,
    })
}

/// Minecraft's own armour formula: `raw x (1 - clamp(max(p/5, p - raw/(2 + t/4)), 0, 20)/25)`.
pub fn reduce(raw: f32, (points, toughness): (f32, f32)) -> f32 {
    let guarded = (points / 5.0).max(points - raw / (2.0 + toughness / 4.0)).clamp(0.0, 20.0);
    raw * (1.0 - guarded / 25.0)
}

/// Aim skill of an NPC attacker that is not a colonist: raiders by role, any other mob unskilled.
pub fn npc_aim(attacker: &str) -> u32 {
    match super::raids::raider(attacker) {
        Some((_, super::raids::Role::Melee)) => 4,
        Some((_, super::raids::Role::Archer)) => 5,
        Some((_, super::raids::Role::Chief)) => 8,
        None => 2,
    }
}

/// The part an NPC of `skill` picks: unskilled blows go to torso and limbs, skilled ones to head, neck and bare parts.
pub fn aim_part(body: &Body, rng: &mut Rng, skill: u32, damage: Damage, organ_reach: Option<bool>, armour: Option<&Armour>) -> Option<(Kind, Side)> {
    let max = super::people::MAX_LEVEL;
    let t = (skill.clamp(1, max) - 1) as f32 / (max - 1) as f32;
    let present: Vec<(usize, f32)> = body
        .parts
        .iter()
        .enumerate()
        .filter(|(_, p)| !matches!(p.state, State::Missing))
        .filter_map(|(i, p)| {
            let weight = match p.kind {
                Kind::Torso => 0.46 * (1.0 - 0.5 * t),
                Kind::Arm => 0.12 * (1.0 - 0.5 * t),
                Kind::Leg => 0.14 * (1.0 - 0.5 * t),
                Kind::Hand | Kind::Foot => 0.03,
                Kind::Head => 0.02 + 0.40 * t,
                Kind::Neck => 0.01 + 0.20 * t,
                _ => return None,
            };
            let bare = armour.is_some_and(|a| {
                slot_for(p.kind, &p.state)
                    .and_then(|s| Slot::ARMOUR.iter().position(|x| *x == s))
                    .is_none_or(|k| a[k].0 <= 0.0)
            });
            Some((i, if bare { weight * (1.0 + 2.0 * t) } else { weight }))
        })
        .collect();
    let mut roll = rng.f32() * present.iter().map(|p| p.1).sum::<f32>();
    let outer = present.iter().find(|p| {
        roll -= p.1;
        roll < 0.0
    });
    let mut idx = outer.or(present.last())?.0;
    let inner: Vec<usize> = body.children(idx).into_iter().filter(|&c| body.parts[c].inside && !body.is_missing(c)).collect();
    if matches!(body.parts[idx].state, State::Natural) && !inner.is_empty() && organ_reach != Some(false) && rng.chance(damage.inside_chance()) {
        let mut roll = rng.f32() * inner.iter().map(|&c| body.parts[c].coverage).sum::<f32>();
        idx = *inner
            .iter()
            .find(|&&c| {
                roll -= body.parts[c].coverage;
                roll < 0.0
            })
            .unwrap_or(&inner[0]);
    }
    Some((body.parts[idx].kind, body.parts[idx].side))
}

/// `hit` with the NPC attacker's chosen part, when no physical contact point decided it.
pub fn aimed(body: &Body, rng: &mut Rng, hit: &Hit, kind: HitKind, armour: Option<&Armour>) -> Option<Hit> {
    let skill = hit.aim?;
    if hit.part.is_some() || hit.ray.is_some() {
        return None;
    }
    let (damage, organ_reach) = match kind {
        HitKind::Wound(damage) => (damage, None),
        HitKind::Profiled(profile) => (profile.injury, profile.organ_reach),
        HitKind::Instant | HitKind::Diffuse => return None,
    };
    let part = aim_part(body, rng, skill, damage, organ_reach, armour)?;
    Some(Hit { part: Some(part), ..hit.clone() })
}

/// What one hit did.
#[derive(Clone, Debug, PartialEq)]
pub struct Landed {
    pub blows: Vec<Blow>,
    /// Health points the body lost, before [`DAMAGE_SCALE`].
    pub dealt: f32,
    pub death: Option<Death>,
}

/// Puts a hit on a body. With `armour` the part it lands on is guarded by its own slot's piece (the
/// engine's `fin`, which spreads one armour value over the whole body, is not used); without it the
/// vanilla result `fin` stands for the whole hit.
pub fn apply_hit(body: &mut Body, rng: &mut Rng, hit: &Hit, armour: Option<&Armour>) -> Landed {
    apply_hit_in(body, rng, hit, armour, 1.0)
}

/// [`apply_hit`] with the room's infection factor (`infection::cleanliness_factor`; 1.0 outdoors or unknown).
pub fn apply_hit_in(body: &mut Body, rng: &mut Rng, hit: &Hit, armour: Option<&Armour>, cleanliness_factor: f32) -> Landed {
    let kind = damage_kind(&hit.source, hit.weapon.as_deref(), hit.attacker.as_deref());
    apply_hit_kind(body, rng, hit, armour, cleanliness_factor, kind)
}

pub fn apply_hit_kind(body: &mut Body, rng: &mut Rng, hit: &Hit, armour: Option<&Armour>, cleanliness_factor: f32, kind: HitKind) -> Landed {
    let mut blows = Vec::new();
    match kind {
        HitKind::Instant => body.slay(),
        HitKind::Diffuse => blows = body.damage_diffuse_cold(rng, hit.fin * DAMAGE_SCALE, hit.source.rsplit(':').next() == Some("freeze")),
        HitKind::Wound(_) | HitKind::Profiled(_) => {
            let (kind, bleed, pain, organ_reach, spread) = match kind {
                HitKind::Wound(kind) => (kind, None, None, None, 0.0),
                HitKind::Profiled(profile) => (profile.injury, profile.bleed, profile.pain, profile.organ_reach, profile.spread),
                _ => unreachable!(),
            };
            let picked = hit
                .part
                .or_else(|| hit.ray.map(|r| (r.part.kind, r.part.side)))
                .and_then(|(k, s)| body.find(k, s))
                .unwrap_or_else(|| body.pick_with_organ_reach(rng, kind, organ_reach));
            let outer = body.landing(picked);
            let amount = match armour {
                Some(a) => match slot_for(body.parts[outer].kind, &body.parts[outer].state).and_then(|s| Slot::ARMOUR.iter().position(|x| *x == s)) {
                    Some(k) => reduce(hit.raw, a[k]),
                    None => hit.raw,
                },
                None => hit.fin,
            };
            let idx = match hit.ray {
                Some(ray) => body.route_deep_hit(outer, &ray, kind, amount, organ_reach),
                None => outer,
            };
            let ctx = super::body::HurtCtx::roll(rng, cleanliness_factor);
            let parent = body.parts[idx].parent.filter(|&p| !body.is_missing(p));
            let mut parent_amount = parent.map_or(0.0, |p| (amount * spread).min(body.parts[p].hp() / DAMAGE_SCALE));
            if parent_amount < 1.0 { parent_amount = 0.0; }
            if let Some(p) = parent.filter(|_| parent_amount > 0.0) {
                for _ in 0..2 {
                    let mut trial = body.clone();
                    trial.hurt_ctx_profile(idx, (amount - parent_amount) * DAMAGE_SCALE, kind, ctx, bleed, pain);
                    parent_amount = parent_amount.min(trial.parts[p].hp() / DAMAGE_SCALE);
                    if parent_amount < 1.0 { parent_amount = 0.0; break; }
                }
            }
            blows.push(body.hurt_ctx_profile(idx, (amount - parent_amount) * DAMAGE_SCALE, kind, ctx, bleed, pain));
            if let Some(p) = parent.filter(|_| parent_amount > 0.0) {
                blows.push(body.hurt_ctx(p, parent_amount * DAMAGE_SCALE, super::body::Damage::Blunt, ctx));
            }
        }
    }
    Landed { dealt: blows.iter().map(|b| b.damage).sum::<f32>() / DAMAGE_SCALE, death: body.death(), blows }
}
