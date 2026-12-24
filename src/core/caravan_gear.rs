//! #86: what a party fights with, and the chests its pack animals wear.

use super::body::Kind;
use super::body_armour::{Armour, dressed};
use super::camp::{Camp, is_combat_weapon};
use super::caravan::{AnimalId, Caravan, CaravanState, TravelMode};
use super::{ColonistId, World};
use serde::{Deserialize, Serialize};

/// Strength a fully armoured member adds, and one with a weapon.
pub const ARMOUR_WORTH: f32 = 1.5;
pub const WEAPON_WORTH: f32 = 0.75;
/// The pack animals that have a vanilla chest to wear.
pub const CHEST_KINDS: [&str; 4] = [
    "minecraft:donkey",
    "minecraft:mule",
    "minecraft:llama",
    "minecraft:trader_llama",
];

/// A member's arms and armour as last seen in the world; a party gone alone has no entities to ask.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Kit {
    pub who: ColonistId,
    pub armour: f32,
    pub armed: bool,
}

/// Sharp protection over the body, 0 bare to 1 fully guarded; the torso counts twice.
pub fn armour_score(armour: &Armour) -> f32 {
    let guard = |kind: Kind| {
        let layers = armour.iter().filter(|e| e.coverage.covers_body_part(kind));
        layers
            .map(|e| e.rating.sharp.max(0.0))
            .sum::<f32>()
            .min(1.0)
    };
    (2.0 * guard(Kind::Torso) + guard(Kind::Head) + guard(Kind::Arm) + guard(Kind::Leg)) / 5.0
}

fn is_arm(w: &dyn World, item: &str) -> bool {
    is_combat_weapon(item)
        || w.ranged_profile(item).is_some()
        || (!item.starts_with("minecraft:") && w.registered_melee_rank(item).is_some())
}

/// Records the gear of the members who are in the world now; the others keep what was last seen.
pub(crate) fn note_kit(camp: &mut Camp, idx: usize, w: &dyn World) {
    let arms = camp.caravans[idx].cargo.keys().filter(|item| is_arm(w, item)).cloned().collect();
    camp.caravans[idx].trip.arms = arms;
    for id in camp.caravans[idx].members.clone() {
        let Some(i) = camp.index(id) else { continue };
        if w.colonist_pos(id).is_none() {
            continue;
        }
        let worn = dressed(
            Some(w.armour(id).unwrap_or_default()),
            camp.colonists[i].apparel.worn(),
        );
        let armed = w.equipment(id).values().any(|item| is_arm(w, item))
            || w.cargo(id).keys().any(|item| is_arm(w, item));
        let kit = Kit {
            who: id,
            armour: armour_score(&worn.unwrap_or_default()),
            armed,
        };
        let known = &mut camp.caravans[idx].trip.kit;
        match known.iter_mut().find(|k| k.who == id) {
            Some(old) => *old = kit,
            None => known.push(kit),
        }
    }
}

/// The party's strength in an off-map fight: guard skill, armour, and one weapon each at most.
pub(crate) fn strength(camp: &Camp, c: &Caravan, party: &[usize]) -> f32 {
    let mut people = 0.0;
    let mut armed = 0usize;
    for &i in party {
        let who = &camp.colonists[i];
        let kit = c.trip.kit.iter().find(|k| k.who == who.id);
        let armour = match kit {
            Some(k) => k.armour,
            None => {
                armour_score(&dressed(Some(Vec::new()), who.apparel.worn()).unwrap_or_default())
            }
        };
        armed += usize::from(kit.is_some_and(|k| k.armed));
        people += 1.0 + who.skill(super::Work::Guard) as f32 / 4.0 + ARMOUR_WORTH * armour;
    }
    let spare: u32 = c
        .cargo
        .iter()
        .filter(|(item, _)| is_combat_weapon(item) || super::taint::kinds(item).weapon || c.trip.arms.contains(*item))
        .map(|(_, n)| *n)
        .sum();
    people + WEAPON_WORTH * armed.saturating_add(spare as usize).min(party.len()) as f32
}

/// A loaded party is seen at home while it packs, and on the road when it walks in the world.
fn shows_bags(c: &Caravan) -> bool {
    match c.state {
        CaravanState::Packing => !c.cargo.is_empty(),
        CaravanState::Returned => false,
        _ => {
            matches!(c.mode, TravelMode::PlayerLed { .. })
                || c.trip.battle.as_ref().is_some_and(|b| b.live)
        }
    }
}

/// Puts chests on the pack animals of loaded parties and takes them off again.
pub(crate) fn saddlebags(camp: &mut Camp, w: &mut dyn World) {
    if camp.caravans.is_empty() {
        return;
    }
    let chested = |camp: &Camp, a: AnimalId| {
        camp.herd
            .iter()
            .any(|h| h.uuid == a && CHEST_KINDS.contains(&h.kind.as_str()))
    };
    let mut wanted: Vec<AnimalId> = Vec::new();
    for idx in 0..camp.caravans.len() {
        if !shows_bags(&camp.caravans[idx]) {
            continue;
        }
        for a in camp.caravans[idx].animals.clone() {
            if !chested(camp, a) {
                continue;
            }
            wanted.push(a);
            if !camp.caravans[idx].trip.bagged.contains(&a) && w.set_saddlebags(a, true) {
                camp.caravans[idx].trip.bagged.push(a);
            }
        }
    }
    for idx in 0..camp.caravans.len() {
        if camp.caravans[idx].trip.bagged.is_empty() {
            continue;
        }
        for a in std::mem::take(&mut camp.caravans[idx].trip.bagged) {
            // A dead or forgotten animal has nothing left to take off.
            if !camp.herd.iter().any(|h| h.uuid == a) && !camp.stowed(a) {
                continue;
            }
            let keep = if wanted.contains(&a) {
                // The party that wants them records them itself.
                shows_bags(&camp.caravans[idx])
                    || !camp.caravans.iter().any(|o| o.trip.bagged.contains(&a))
            } else {
                !w.set_saddlebags(a, false)
            };
            if keep && !camp.caravans[idx].trip.bagged.contains(&a) {
                camp.caravans[idx].trip.bagged.push(a);
            }
        }
    }
}
