//! MED: the rancher dresses a rescued animal's wounds under the colony's animal medicine rule.

use super::AnimalData;
use crate::core::body::{Medicine, tend_quality};
use crate::core::camp::Camp;
use crate::core::health::CreatureBody;
use crate::core::jobs::Stage;
use crate::core::medical_policy::MedicinePolicy;
use crate::core::medicine_pack::is_pack_medicine;
use crate::core::operations::best_medicine_for;
use crate::core::{Counts, Pos, Work, World};

/// The medicine for this animal (no item: bare hands); `None` when it is not to be tended.
fn choose(body: &CreatureBody, policy: MedicinePolicy, have: &dyn Fn(&str) -> u32) -> Option<(Option<&'static str>, Medicine)> {
    if policy == MedicinePolicy::NoCare || !body.needs_tend() {
        return None;
    }
    let cap = match policy {
        MedicinePolicy::Smart if body.bleed_rate() > 0.0 => MedicinePolicy::Medicine,
        MedicinePolicy::Smart => MedicinePolicy::Herbal,
        other => other,
    };
    Some(best_medicine_for(cap, have).map_or((None, Medicine::None), |(item, grade)| (Some(item), grade)))
}

/// The rancher's own medicine goes first; anything else only when it carries none the rule allows.
fn choose_pack_first(body: &CreatureBody, policy: MedicinePolicy, cargo: &Counts, stock: &dyn Fn(&str) -> u32) -> Option<(Option<&'static str>, Medicine)> {
    let packed = |m: &str| cargo.get(m).copied().unwrap_or(0);
    let own = choose(body, policy, &|m| if is_pack_medicine(m) { packed(m) } else { 0 })?;
    if own.0.is_some() {
        return Some(own);
    }
    choose(body, policy, &|m| packed(m) + stock(m))
}

/// Adds the stage that fetches the medicine; a missing item never holds up the rescue.
#[allow(clippy::too_many_arguments)]
pub(crate) fn fetch(camp: &Camp, w: &dyn World, target: u64, near: Pos, cargo: &Counts, stages: &mut Vec<Stage>, reserved: &mut Vec<(Pos, String, u32)>) {
    let Some(body) = w.animal_data(target).and_then(|d| d.body) else { return };
    let Some((Some(item), _)) = choose_pack_first(&body, camp.default_animal_med, cargo, &|m| camp.stock(w, m)) else { return };
    let _ = camp.fetch(w, item, 1, near, cargo, stages, reserved);
}

/// Tends once with what colonist `i` carries.
pub(crate) fn apply(camp: &mut Camp, i: usize, w: &mut dyn World, data: &mut AnimalData) {
    let Some(body) = data.body.as_mut() else { return };
    let id = camp.colonists[i].id;
    let cargo = w.cargo(id);
    let Some((item, medicine)) = choose_pack_first(body, camp.default_animal_med, &cargo, &|_| 0) else { return };
    if item.is_some_and(|m| w.consume(id, m).is_err()) {
        return;
    }
    let skill = camp.colonists[i].skill(Work::Doctor);
    body.tend(tend_quality(&mut camp.colonists[i].body_rng, skill, medicine, 1.0, 0.0));
}
