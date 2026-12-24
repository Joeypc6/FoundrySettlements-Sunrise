//! BP1: how a vanilla hit becomes a wound, and which worn armour piece guards the part it lands on.
//!
//! Pure: no world, no camp. [`apply_hit`] is what `Camp::apply_hits` runs for every hit the engine
//! reports, so the tests drive it with a bare [`Body`].

use super::bionics::{self, Tier};
use super::armour_data::ArmourEntry;
use super::body::{Blow, Body, DAMAGE_SCALE, FLAME_BURN, Damage, Death, HitKind, Kind, Rng, Side, State, damage_kind, height_weight};
use super::damage_types::ArmourCategory;
use super::garments::Garment;
use super::operations::part_line;
use super::surgery::PartRef;
use super::camp::Camp;
use super::{Hit, Line, Work};

/// Every worn layer, outermost first.
pub type Armour = Vec<ArmourEntry>;

/// The worn armour with the garments under it, outer layer first; unknown armour stays unknown.
pub fn dressed(armour: Option<Armour>, garments: &[Garment]) -> Option<Armour> {
    let mut layers = armour?;
    let mut under: Vec<&Garment> = garments.iter().collect();
    under.sort_by_key(|g| std::cmp::Reverse(g.layer));
    layers.extend(under.iter().map(|g| ArmourEntry { rating: g.armour(), coverage: g.coverage }));
    Some(layers)
}

/// The layers guarding a part; none on a missing part or the foot a wooden leg replaced.
pub(crate) fn guards<'a>(armour: &'a Armour, kind: Kind, state: &State) -> impl Iterator<Item = &'a ArmourEntry> + use<'a> {
    let bare = match state {
        State::Missing => true,
        // A peg foot cannot wear a boot.
        State::Fitted { item, .. } => matches!(kind, Kind::Foot | Kind::Toe) && bionics::def(item).is_some_and(|d| d.tier == Tier::Wooden),
        _ => false,
    };
    armour.iter().filter(move |e| !bare && e.coverage.covers_body_part(kind))
}

/// Rolls every guarding layer: penetration lowers the rating, then a layer deflects (below half the
/// rating), halves (below the rating; sharp turns blunt) or lets the blow pass. Returns what is left.
pub fn armour_roll(rng: &mut Rng, armour: &Armour, (kind, state): (Kind, &State), mut category: ArmourCategory, mut amount: f32, penetration: f32) -> (f32, ArmourCategory) {
    for layer in guards(armour, kind, state) {
        let rating = layer.rating.for_category(category) - penetration.clamp(0.0, 1.0);
        if rating <= 0.0 {
            continue;
        }
        let roll = rng.f32();
        if roll < rating / 2.0 {
            return (0.0, category);
        }
        if roll < rating {
            amount /= 2.0;
            if category == ArmourCategory::Sharp {
                category = ArmourCategory::Blunt;
            }
        }
    }
    (amount, category)
}

/// A blow on one part: what [`armour_roll`] lets through, as what category, and what the gear there wears.
fn strike(rng: &mut Rng, armour: Option<&Armour>, source: &str, (kind, state): (Kind, &State), category: ArmourCategory, blow: f32, penetration: f32) -> (f32, ArmourCategory, Option<PartWear>) {
    if !armour_applies(source) {
        return (blow, category, None);
    }
    let (amount, left) = match armour {
        Some(a) => armour_roll(rng, a, (kind, state), category, blow, penetration),
        None => (blow, category),
    };
    (amount, left, part_wear(kind, state, blow, blow - amount, penetration))
}

/// The same roll for a target with no [`Body`] of its own (a raider): the part is picked on a healthy frame.
/// Last: whether the armour turned a sharp blow blunt.
pub fn raider_roll(rng: &mut Rng, armour: &Armour, source: &str, kind: HitKind, blow: f32, penetration: f32) -> (f32, Option<PartWear>, bool) {
    let (damage, category, organ_reach) = match kind {
        HitKind::Wound(damage) => (damage, damage.armour_category(), None),
        HitKind::Profiled(profile) => (profile.injury, profile.armour, profile.organ_reach),
        HitKind::Instant | HitKind::Diffuse => return (blow, None, false),
    };
    let frame = Body::new();
    let part = &frame.parts[frame.pick_with_organ_reach(rng, damage, organ_reach)];
    let (amount, left, wear) = strike(rng, Some(armour), source, (part.kind, &part.state), category, blow, penetration);
    (amount, wear, left != category)
}

/// Whether worn armour can stop this source at all (vanilla's `bypasses_armor` sources cannot be).
pub fn armour_applies(source: &str) -> bool {
    !matches!(
        source.rsplit(':').next(),
        Some("fall" | "fly_into_wall" | "ender_pearl" | "stalagmite" | "in_wall" | "cramming" | "drown" | "starve" | "freeze" | "magic" | "indirect_magic" | "wither" | "sonic_boom" | "generic" | "dry_out" | "outside_border")
    )
}

/// Whether the attacker's weapon or natural attack is what strikes, so its penetration counts.
pub fn weapon_strikes(source: &str) -> bool {
    matches!(source.rsplit(':').next(), Some("mob_attack" | "player_attack" | "mob_attack_no_aggro" | "arrow" | "trident"))
}

/// A colonist attacker's aim skill, from the camp that has it.
pub fn colonist_aim(camps: &[Camp], uuid: u128) -> Option<u32> {
    camps.iter().find_map(|camp| {
        let id = camp.by_uuid(uuid)?;
        camp.colonists.iter().find(|c| c.id == id).map(|c| c.skill(Work::Guard).max(c.skill(Work::Hunt)))
    })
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
pub fn aim_part(body: &Body, rng: &mut Rng, skill: u32, damage: Damage, organ_reach: Option<bool>, armour: Option<&Armour>, height: Option<f32>) -> Option<(Kind, Side)> {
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
            } * height_weight(p.kind, height);
            let bare = armour.is_some_and(|a| guards(a, p.kind, &p.state).next().is_none());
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
    let part = aim_part(body, rng, skill, damage, organ_reach, armour, hit.height)?;
    Some(Hit { part: Some(part), ..hit.clone() })
}

/// What one hit did.
#[derive(Clone, Debug, PartialEq)]
pub struct Landed {
    pub blows: Vec<Blow>,
    /// Health points the body lost, before [`DAMAGE_SCALE`].
    pub dealt: f32,
    pub death: Option<Death>,
    /// What the gear over the struck part wears.
    pub wear: Option<PartWear>,
    pub outcome: ArmourOutcome,
    /// The outer part the blow struck and the injury it made after armour; None for instant and diffuse harm.
    pub struck: Option<usize>,
    pub damage: Option<Damage>,
}

/// How the armour over the struck part took a blow.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ArmourOutcome {
    Deflect,
    Reduce,
    Penetrate,
}

/// What the hit debug overlay tells of one blow.
#[derive(Clone, Debug, PartialEq)]
pub struct HitReport {
    pub part: Line,
    pub organ: Option<Line>,
    pub damage: Damage,
    pub armour: ArmourOutcome,
    /// Health points lost, in vanilla's scale.
    pub lost: f32,
}

impl Landed {
    /// The overlay's account of this blow on `body`; None where no part was struck.
    pub fn report(&self, body: &Body) -> Option<HitReport> {
        let line = |i: usize| PartRef::of(body, i).map(part_line);
        let organ = self.blows.iter().map(|b| b.part).find(|&i| body.parts[i].inside);
        Some(HitReport { part: line(self.struck?)?, organ: organ.and_then(line), damage: self.damage?, armour: self.outcome, lost: self.dealt })
    }
}

/// Durability damage owed by the gear covering one part.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PartWear {
    pub kind: Kind,
    pub damage: f32,
}

/// The absorbed damage plus the share of the blow the weapon's penetration drives into the piece.
pub(super) fn part_wear(kind: Kind, state: &State, blow: f32, absorbed: f32, penetration: f32) -> Option<PartWear> {
    let damage = (absorbed + blow * penetration.clamp(0.0, 1.0)).min(blow);
    let bare = matches!(state, State::Missing) || matches!(state, State::Fitted { item, .. } if matches!(kind, Kind::Foot | Kind::Toe) && bionics::def(item).is_some_and(|d| d.tier == Tier::Wooden));
    (!bare && damage > 0.0).then_some(PartWear { kind, damage })
}

/// Puts a hit on a body. With `armour` the layers over the part it lands on are rolled on `fin`
/// (vanilla's own armour reduction is removed from colonists); without it `fin` stands whole.
pub fn apply_hit(body: &mut Body, rng: &mut Rng, hit: &Hit, armour: Option<&Armour>) -> Landed {
    apply_hit_in(body, rng, hit, armour, 1.0)
}

/// [`apply_hit`] with the room's infection factor (`infection::cleanliness_factor`; 1.0 outdoors or unknown).
pub fn apply_hit_in(body: &mut Body, rng: &mut Rng, hit: &Hit, armour: Option<&Armour>, cleanliness_factor: f32) -> Landed {
    let kind = damage_kind(&hit.source, hit.weapon.as_deref(), hit.attacker.as_deref());
    apply_hit_kind(body, rng, hit, armour, cleanliness_factor, kind, 0.0)
}

pub fn apply_hit_kind(body: &mut Body, rng: &mut Rng, hit: &Hit, armour: Option<&Armour>, cleanliness_factor: f32, kind: HitKind, penetration: f32) -> Landed {
    apply_hit_profiled(body, rng, hit, armour, cleanliness_factor, kind, penetration, 1.0)
}

/// [`apply_hit_kind`] with a factor on how deep the remaining damage reaches.
#[allow(clippy::too_many_arguments)]
pub(crate) fn apply_hit_profiled(body: &mut Body, rng: &mut Rng, hit: &Hit, armour: Option<&Armour>, cleanliness_factor: f32, kind: HitKind, penetration: f32, depth_mult: f32) -> Landed {
    let mut blows = Vec::new();
    let mut wear = None;
    let (mut outcome, mut struck, mut injury) = (ArmourOutcome::Penetrate, None, None);
    match kind {
        HitKind::Instant => body.slay(),
        HitKind::Diffuse => blows = body.damage_diffuse_cold(rng, hit.fin * DAMAGE_SCALE, hit.source.rsplit(':').next() == Some("freeze")),
        HitKind::Wound(_) | HitKind::Profiled(_) => {
            let (mut kind, category, mut bleed, mut pain, organ_reach, spread, mut destroy) = match kind {
                HitKind::Wound(kind) => (kind, kind.armour_category(), None, None, None, 0.0, 0.0),
                HitKind::Profiled(profile) => (profile.injury, profile.armour, profile.bleed, profile.pain, profile.organ_reach, profile.spread, profile.destroy),
                _ => unreachable!(),
            };
            let picked = hit
                .part
                .or_else(|| hit.ray.map(|r| (r.part.kind, r.part.side)))
                .and_then(|(k, s)| body.find(k, s))
                .unwrap_or_else(|| body.pick_at_height(rng, kind, organ_reach, hit.height));
            let outer = body.landing(picked);
            let part = &body.parts[outer];
            let (amount, left, worn) = strike(rng, armour, &hit.source, (part.kind, &part.state), category, hit.fin, penetration);
            if left != category {
                (kind, bleed, pain, destroy) = (Damage::Blunt, None, None, 0.0);
            }
            wear = worn;
            (struck, injury) = (Some(outer), Some(kind));
            outcome = if amount <= 0.0 {
                ArmourOutcome::Deflect
            } else if left != category || amount < hit.fin - 1e-4 {
                ArmourOutcome::Reduce
            } else {
                ArmourOutcome::Penetrate
            };
            if amount <= 0.0 {
                return Landed { blows, dealt: 0.0, death: body.death(), wear, outcome, struck, damage: injury };
            }
            let idx = match hit.ray {
                Some(ray) => body.route_deep_hit(outer, &ray, kind, amount * depth_mult, organ_reach),
                None => outer,
            };
            if !body.parts[idx].inside {
                struck = Some(idx);
            }
            let ctx = super::body::HurtCtx::roll(rng, cleanliness_factor);
            let parent = body.parts[idx].parent.filter(|&p| !body.is_missing(p));
            let mut parent_amount = parent.map_or(0.0, |p| (amount * spread).min(body.parts[p].hp() / DAMAGE_SCALE));
            if parent_amount < 1.0 { parent_amount = 0.0; }
            if let Some(p) = parent.filter(|_| parent_amount > 0.0) {
                for _ in 0..2 {
                    let mut trial = body.clone();
                    trial.hurt_spill(idx, (amount - parent_amount) * DAMAGE_SCALE, kind, ctx, bleed, pain);
                    parent_amount = parent_amount.min(trial.parts[p].hp() / DAMAGE_SCALE);
                    if parent_amount < 1.0 { parent_amount = 0.0; break; }
                }
            }
            blows.extend(body.hurt_spill(idx, (amount - parent_amount) * DAMAGE_SCALE, kind, ctx, bleed, pain));
            if let Some(p) = parent.filter(|_| parent_amount > 0.0) {
                blows.push(body.hurt_ctx(p, parent_amount * DAMAGE_SCALE, super::body::Damage::Blunt, ctx));
            }
            if let Some(first) = blows.first_mut() {
                body.destroy_or_crack(rng, first, destroy);
            }
            if hit.ray.is_some_and(|r| r.burning) && !body.is_missing(outer) {
                blows.push(body.hurt_ctx(outer, FLAME_BURN * DAMAGE_SCALE, super::body::Damage::Burn, ctx));
            }
        }
    }
    Landed { dealt: blows.iter().map(|b| b.damage).sum::<f32>() / DAMAGE_SCALE, death: body.death(), blows, wear, outcome, struck, damage: injury }
}
