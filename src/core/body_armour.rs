//! BP1: how a vanilla hit becomes a wound, and which worn armour piece guards the part it lands on.
//!
//! Pure: no world, no camp. [`apply_hit`] is what `Camp::apply_hits` runs for every hit the engine
//! reports, so the tests drive it with a bare [`Body`].

use super::bionics::{self, Tier};
use super::body::{Blow, Body, DAMAGE_SCALE, Death, HitKind, Kind, Rng, State, damage_kind};
use super::{Hit, Slot};

/// Armour points and toughness per slot, in [`Slot::ARMOUR`] order (head, chest, legs, feet).
pub type Armour = [(f32, f32); 4];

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
        Kind::Hand | Kind::Finger => return None,
    })
}

/// Minecraft's own armour formula: `raw x (1 - clamp(max(p/5, p - raw/(2 + t/4)), 0, 20)/25)`.
pub fn reduce(raw: f32, (points, toughness): (f32, f32)) -> f32 {
    let guarded = (points / 5.0).max(points - raw / (2.0 + toughness / 4.0)).clamp(0.0, 20.0);
    raw * (1.0 - guarded / 25.0)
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
    let mut blows = Vec::new();
    match damage_kind(&hit.source, hit.weapon.as_deref(), hit.attacker.as_deref()) {
        HitKind::Instant => body.slay(),
        HitKind::Diffuse => blows = body.damage_diffuse(rng, hit.fin * DAMAGE_SCALE),
        HitKind::Wound(kind) => {
            let picked = body.pick(rng, kind);
            let idx = body.landing(picked);
            let amount = match armour {
                Some(a) => match slot_for(body.parts[idx].kind, &body.parts[idx].state).and_then(|s| Slot::ARMOUR.iter().position(|x| *x == s)) {
                    Some(k) => reduce(hit.raw, a[k]),
                    None => hit.raw,
                },
                None => hit.fin,
            };
            let ctx = super::body::HurtCtx::roll(rng, cleanliness_factor);
            blows.push(body.hurt_ctx(idx, amount * DAMAGE_SCALE, kind, ctx));
        }
    }
    Landed { dealt: blows.iter().map(|b| b.damage).sum::<f32>() / DAMAGE_SCALE, death: body.death(), blows }
}
