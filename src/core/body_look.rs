//! BN2: how a colonist's body shows on its model (spec BN2-model): missing limbs, eyes, ears, jaw and nose, wooden
//! and bionic parts, bionic organ cues, and which armour or garment pieces fit what is left.
//!
//! Pure: no engine types. The engine turns a [`LimbSig`] (what the server sends as `Look.limbs`) into limb lengths
//! ([`dims`]), overlay parts ([`overlay_ids`]) and the pieces of armour and clothing that may be drawn
//! ([`armour_parts`], [`garment_lens`]). Gore ON or OFF (`core::gore`) only picks the overlay ids and atlas:
//! lengths and the armour rules are identical in both modes.

use super::bionics::{self, Tier};
use super::body::{Body, Kind, Side, State};
use super::gore::{self, GoreMode};
use super::Slot;
use serde::Deserialize;
use std::sync::OnceLock;

/// The face and limb slots, in wire order (R/L = the person's side; the model's x = -5 arm is the right one).
pub const LIMB_SLOTS: [(Kind, Side); 14] = [
    (Kind::Arm, Side::Right),
    (Kind::Arm, Side::Left),
    (Kind::Hand, Side::Right),
    (Kind::Hand, Side::Left),
    (Kind::Leg, Side::Right),
    (Kind::Leg, Side::Left),
    (Kind::Foot, Side::Right),
    (Kind::Foot, Side::Left),
    (Kind::Eye, Side::Right),
    (Kind::Eye, Side::Left),
    (Kind::Ear, Side::Right),
    (Kind::Ear, Side::Left),
    (Kind::Jaw, Side::Center),
    (Kind::Nose, Side::Center),
];

/// The organs with a visible bionic cue on the torso (never shown missing or natural).
pub const ORGAN_SLOTS: [Kind; 3] = [Kind::Heart, Kind::Stomach, Kind::Spine];

/// Limb slots plus organ cues: the length of `Look.limbs`.
pub const SLOT_COUNT: usize = LIMB_SLOTS.len() + ORGAN_SLOTS.len();

/// The length of a whole arm or leg in texels.
pub const FULL: u8 = 12;

/// What one slot looks like.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LimbState {
    Natural,
    Missing,
    Fitted(Tier),
}

/// The state of every slot (`LIMB_SLOTS`, then `ORGAN_SLOTS`): the key models are baked and cached under.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LimbSig(pub [LimbState; SLOT_COUNT]);

impl Default for LimbSig {
    fn default() -> Self {
        LimbSig([LimbState::Natural; SLOT_COUNT])
    }
}

impl LimbSig {
    pub fn is_natural(&self) -> bool {
        *self == LimbSig::default()
    }

    fn slot(&self, kind: Kind, side: Side) -> LimbState {
        LIMB_SLOTS.iter().position(|s| *s == (kind, side)).map_or(LimbState::Natural, |i| self.0[i])
    }

    fn organ(&self, kind: Kind) -> LimbState {
        ORGAN_SLOTS.iter().position(|k| *k == kind).map_or(LimbState::Natural, |i| self.0[LIMB_SLOTS.len() + i])
    }

    /// The signature with one limb slot set (tests and the debug command).
    pub fn with(mut self, kind: Kind, side: Side, state: LimbState) -> LimbSig {
        if let Some(i) = LIMB_SLOTS.iter().position(|s| *s == (kind, side)) {
            self.0[i] = state;
        } else if let Some(i) = ORGAN_SLOTS.iter().position(|k| *k == kind) {
            self.0[LIMB_SLOTS.len() + i] = state;
        }
        self
    }

    /// A stable text key for caches.
    pub fn key(&self) -> String {
        encode(self).iter().map(|b| char::from(b'0' + b)).collect()
    }
}

/// Whether a part, or anything above it, is gone; the tier of a prosthetic standing in for it.
fn state_of(body: &Body, idx: usize) -> LimbState {
    let mut cur = Some(idx);
    while let Some(i) = cur {
        if matches!(body.parts[i].state, State::Missing) {
            return LimbState::Missing;
        }
        cur = body.parts[i].parent;
    }
    match &body.parts[idx].state {
        State::Fitted { item, .. } => bionics::def(item).map_or(LimbState::Natural, |d| LimbState::Fitted(d.tier)),
        _ => LimbState::Natural,
    }
}

/// The signature of a body. A part under a fitted one reads natural (the prosthetic covers it); fingers and toes
/// have no visual; a missing or natural organ has no cue.
pub fn limb_states(body: &Body) -> LimbSig {
    let mut sig = LimbSig::default();
    for (i, (kind, side)) in LIMB_SLOTS.iter().enumerate() {
        if let Some(idx) = body.find(*kind, *side) {
            sig.0[i] = state_of(body, idx);
        }
    }
    for (i, kind) in ORGAN_SLOTS.iter().enumerate() {
        if let Some(idx) = body.find(*kind, Side::Center) {
            if let LimbState::Fitted(t) = state_of(body, idx) {
                sig.0[LIMB_SLOTS.len() + i] = LimbState::Fitted(t);
            }
        }
    }
    sig
}

// ---------------------------------------------------------------------------------------------- the wire

/// `Look.limbs`: one byte per slot, 0 natural, 1 missing, 2 wooden, 3 simple, 4 bionic, 5 advanced, 6 relic. Empty (an old
/// client or save) is all natural; a short vector reads natural past its end; an unknown byte reads natural.
pub fn encode(sig: &LimbSig) -> Vec<u8> {
    sig.0
        .iter()
        .map(|s| match s {
            LimbState::Natural => 0,
            LimbState::Missing => 1,
            LimbState::Fitted(Tier::Wooden) => 2,
            LimbState::Fitted(Tier::Simple) => 3,
            LimbState::Fitted(Tier::Bionic) => 4,
            LimbState::Fitted(Tier::Advanced) => 5,
            LimbState::Fitted(Tier::Relic) => 6,
        })
        .collect()
}

pub fn decode(bytes: &[u8]) -> LimbSig {
    let mut sig = LimbSig::default();
    for (i, b) in bytes.iter().take(SLOT_COUNT).enumerate() {
        sig.0[i] = match b {
            1 => LimbState::Missing,
            2 => LimbState::Fitted(Tier::Wooden),
            3 => LimbState::Fitted(Tier::Simple),
            4 => LimbState::Fitted(Tier::Bionic),
            5 => LimbState::Fitted(Tier::Advanced),
            6 => LimbState::Fitted(Tier::Relic),
            _ => LimbState::Natural,
        };
    }
    sig
}

// ---------------------------------------------------------------------------------------------- lengths

/// A limb's drawn length.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Len {
    Hidden,
    Px(u8),
}

/// Arm and leg lengths, index 0 the person's right, 1 the left (model parts `right_arm`, `left_arm`, ...).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Dims {
    pub arm: [Len; 2],
    pub leg: [Len; 2],
}

fn arm_len(sig: &LimbSig, side: Side) -> Len {
    match (sig.slot(Kind::Arm, side), sig.slot(Kind::Hand, side)) {
        (LimbState::Missing, _) => Len::Hidden,
        (LimbState::Fitted(_), _) => Len::Px(FULL),
        // The hand is gone, or a wooden one stands in: the arm ends at the wrist.
        (LimbState::Natural, LimbState::Natural) => Len::Px(FULL),
        (LimbState::Natural, _) => Len::Px(9),
    }
}

fn leg_len(sig: &LimbSig, side: Side) -> Len {
    match (sig.slot(Kind::Leg, side), sig.slot(Kind::Foot, side)) {
        (LimbState::Missing, _) => Len::Hidden,
        (LimbState::Fitted(Tier::Wooden), _) => Len::Px(6),
        (LimbState::Fitted(_), _) => Len::Px(FULL),
        (LimbState::Natural, LimbState::Natural) => Len::Px(FULL),
        (LimbState::Natural, _) => Len::Px(10),
    }
}

pub fn dims(sig: &LimbSig) -> Dims {
    Dims { arm: [arm_len(sig, Side::Right), arm_len(sig, Side::Left)], leg: [leg_len(sig, Side::Right), leg_len(sig, Side::Left)] }
}

/// The length of a model part by name (`right_arm`, `left_leg`, ...); `None` for the head and body.
pub fn part_len(sig: &LimbSig, part: &str) -> Option<Len> {
    let d = dims(sig);
    match part {
        "right_arm" => Some(d.arm[0]),
        "left_arm" => Some(d.arm[1]),
        "right_leg" => Some(d.leg[0]),
        "left_leg" => Some(d.leg[1]),
        _ => None,
    }
}

/// Lowered pose: how far (model px, 12 = the leg height) the model drops so the torso rests on the ground. Only when
/// BOTH legs are missing; a peg, a prosthetic or bionic on either side, or one missing leg gives 0. Renderer only:
/// hitbox and eye height stay.
pub fn model_drop_sig(sig: &LimbSig) -> f32 {
    if dims(sig).leg == [Len::Hidden, Len::Hidden] { FULL as f32 } else { 0.0 }
}

/// [`model_drop_sig`] for a body.
pub fn model_drop(body: &Body) -> f32 {
    model_drop_sig(&limb_states(body))
}

/// Whether the working (right) hand can hold an item: the arm and the hand are there (a wooden hand holds).
pub fn holds_item(sig: &LimbSig) -> bool {
    sig.slot(Kind::Arm, Side::Right) != LimbState::Missing && sig.slot(Kind::Hand, Side::Right) != LimbState::Missing
}

// ---------------------------------------------------------------------------------------------- overlays

fn tier_name(t: Tier) -> &'static str {
    match t {
        Tier::Wooden => "wooden",
        Tier::Simple => "simple",
        Tier::Bionic => "bionic",
        Tier::Advanced => "advanced",
        Tier::Relic => "relic",
    }
}

/// The overlay part ids of the whole signature for `mode`: the table's stable ids (`shoulder_cap_r`, `eyepatch_l`,
/// `plate_arm_bionic_r`, `strap`, `chest_port`, ...), or their raw twins with gore ON (`stump_raw_arm_r`, ...).
pub fn overlay_ids(sig: &LimbSig, mode: GoreMode) -> Vec<&'static str> {
    let mut out = Vec::new();
    for (i, (kind, side)) in LIMB_SLOTS.iter().enumerate() {
        let state = sig.0[i];
        // What hangs off a missing or prosthetic parent is not drawn on its own.
        let parent_ok = match kind {
            Kind::Hand => sig.slot(Kind::Arm, *side) == LimbState::Natural,
            Kind::Foot => sig.slot(Kind::Leg, *side) == LimbState::Natural,
            _ => true,
        };
        if parent_ok {
            out.extend(gore::limb_overlay(mode, *kind, *side, state));
        }
    }
    // The strap goes with the clean eyepatch; the raw socket has none.
    if mode == GoreMode::Off && [Side::Right, Side::Left].iter().any(|s| sig.slot(Kind::Eye, *s) == LimbState::Missing) {
        out.push("strap");
    }
    for kind in ORGAN_SLOTS {
        out.extend(gore::limb_overlay(mode, kind, Side::Center, sig.organ(kind)));
    }
    out
}

/// The torso cues of bionic organs are drawn only on a torso nothing covers.
pub fn torso_cues_visible(garment_torso: bool, chest_armour: bool) -> bool {
    !garment_torso && !chest_armour
}

/// Whether an overlay id is a torso cue.
pub fn is_torso_cue(id: &str) -> bool {
    matches!(id, "chest_port" | "belly_port" | "spine_strip")
}

/// The id of an overlay part for a tier, as the table spells it (used by `gore::limb_overlay`).
pub(crate) fn plate_id(kind: Kind, tier: Tier, side: Side) -> Option<String> {
    let s = side_suffix(side);
    Some(match (kind, tier) {
        (Kind::Arm, Tier::Wooden) | (Kind::Leg, Tier::Wooden) => return None,
        (Kind::Arm, t) => format!("plate_arm_{}{s}", tier_name(t)),
        (Kind::Leg, t) => format!("plate_leg_{}{s}", tier_name(t)),
        _ => return None,
    })
}

pub(crate) fn side_suffix(side: Side) -> &'static str {
    match side {
        Side::Right => "_r",
        Side::Left => "_l",
        Side::Center => "",
    }
}

// ---------------------------------------------------------------------------------------------- the part table

/// One box of the overlay model (`src/core/limb_parts.json`, written by `tools/make_limbs.py`).
#[derive(Deserialize, Debug)]
pub struct PartSpec {
    pub id: String,
    /// The gore-ON twin of this part (same box and uv, raw art in `limbs_gore.png`).
    pub on: Option<String>,
    /// The model part it hangs off: `head`, `body`, `right_arm`, ...
    pub parent: String,
    pub origin: [f32; 3],
    pub size: [f32; 3],
    pub grow: f32,
    pub uv: [i32; 2],
    pub mirror: bool,
    /// Shown whenever this other part is (a peg's cuff).
    pub with: Option<String>,
}

pub fn parts() -> &'static [PartSpec] {
    static TABLE: OnceLock<Vec<PartSpec>> = OnceLock::new();
    TABLE.get_or_init(|| serde_json::from_str(include_str!("limb_parts.json")).expect("limb_parts.json is generated valid"))
}

/// The static spelling of an overlay id from the table (`None` for an id the table does not have).
pub fn static_id(id: &str) -> Option<&'static str> {
    parts().iter().find_map(|p| if p.id == id { Some(p.id.as_str()) } else { p.on.as_deref().filter(|o| *o == id) })
}

/// Whether the table part `p` is shown for the ids `shown` (its own id, its raw twin, or the part it goes with).
pub fn part_shown(p: &PartSpec, shown: &[&str]) -> bool {
    shown.iter().any(|s| *s == p.id || p.on.as_deref() == Some(*s)) || p.with.as_deref().is_some_and(|w| shown.contains(&w))
}

// ---------------------------------------------------------------------------------------------- armour and clothing

/// Whether the leg on `side` is a peg (wooden): the item stays equipped, but its leggings leg and boot do not draw.
fn peg_leg(sig: &LimbSig, side: Side) -> bool {
    sig.slot(Kind::Leg, side) == LimbState::Fitted(Tier::Wooden)
}

/// The model parts of armour slot `slot` (0 head, 1 chest, 2 legs, 3 feet) that fit the body, with their length:
/// chest sleeves skip a missing arm and shorten with the hand; leggings skip a missing or peg leg and are 10 px
/// without a foot; boots only on a leg with a foot (a peg has none). Helmets and the chest/leg body always.
pub fn armour_parts(sig: &LimbSig, slot: usize) -> Vec<(&'static str, Len)> {
    let full = Len::Px(FULL);
    let shown = |name: &'static str| part_len(sig, name).filter(|l| *l != Len::Hidden).map(|l| (name, l));
    match slot {
        0 => vec![("head", full), ("hat", full)],
        1 => std::iter::once(("body", full)).chain(["right_arm", "left_arm"].into_iter().filter_map(shown)).collect(),
        2 => std::iter::once(("body", full))
            .chain(["right_leg", "left_leg"].into_iter().filter(|n| !peg_leg(sig, side_of(n))).filter_map(shown))
            .collect(),
        _ => ["right_leg", "left_leg"].into_iter().filter_map(shown).filter(|(_, l)| *l == full).collect(),
    }
}

fn side_of(part: &str) -> Side {
    if part.starts_with("right") { Side::Right } else { Side::Left }
}

/// The armour model parts a body hides, as `(slot, part)` for chest sleeves (slot 1), leggings legs (2) and boots (3):
/// a missing arm hides its sleeve; a missing or peg leg hides its leggings leg and boot. Worn items stay equipped.
pub fn armour_hidden_parts(sig: &LimbSig) -> Vec<(usize, &'static str)> {
    let mut out = Vec::new();
    for slot in 1..=3 {
        let shown = armour_parts(sig, slot);
        let candidates: &[&'static str] = if slot == 1 { &["right_arm", "left_arm"] } else { &["right_leg", "left_leg"] };
        out.extend(candidates.iter().filter(|c| !shown.iter().any(|(n, _)| n == *c)).map(|c| (slot, *c)));
    }
    out
}

/// The parts of a garment (`garment_parts`) that fit the body, with their length: no garment is drawn on a missing
/// limb; sleeves shorten with the hand, trouser legs with the foot or a peg.
pub fn garment_lens(sig: &LimbSig, parts: &[&'static str]) -> Vec<(&'static str, Len)> {
    parts
        .iter()
        .filter_map(|p| match part_len(sig, p) {
            Some(Len::Hidden) => None,
            Some(l) => Some((*p, l)),
            None => Some((*p, Len::Px(FULL))),
        })
        .collect()
}

// ---------------------------------------------------------------------------------------------- rules

/// Whether the colonist can put on armour or clothing for `slot`: the head and chest always; legs need one leg;
/// boots need a leg with a foot that is not a peg.
pub fn can_wear(body: &Body, slot: Slot) -> bool {
    let sig = limb_states(body);
    let d = dims(&sig);
    match slot {
        Slot::Legs => d.leg.iter().any(|l| *l != Len::Hidden),
        Slot::Feet => d.leg.iter().any(|l| *l == Len::Px(FULL)),
        _ => true,
    }
}

#[cfg(test)]
#[path = "tests/body_look_tests.rs"]
mod tests;
