//! #497: the fletcher's hut makes Foundry bows for hunters who have none.

use super::camp::Camp;
use super::craft_permission::{Answer, Station};
use super::hand_use::{Requirement, working_hands};
use super::jobs::{Detail, Job, JobKey};
use super::{Slot, Work, World};

/// The Foundry bows, strongest first. Each is a `minecraft:bow` counted by its weapon profile.
pub const BOWS: [&str; 3] = [
    "foundry_settlements:greatbow",
    "foundry_settlements:recurve_bow",
    "foundry_settlements:short_bow",
];

/// The registered item behind a counted id.
pub fn native_id(item: &str) -> &str {
    if BOWS.contains(&item) {
        "minecraft:bow"
    } else {
        item
    }
}

fn is_bow(w: &dyn World, item: &str) -> bool {
    BOWS.contains(&item) || w.item_in_tag(item, super::ranged::WEAPONS)
}

impl Camp {
    /// One bow at a time, while a hunter lacks one and none is spare.
    pub(crate) fn plan_fletching(&self, w: &dyn World, board: &mut Vec<Job>) {
        let Some(at) = self
            .workplaces
            .iter()
            .find(|p| {
                p.building_id() == "fletcher"
                    && p.upgrading.is_none()
                    && super::modules::enabled(self, p.id)
                    && super::modules::recipes_on(self, p.id)
            })
            .map(|p| p.station)
        else {
            return;
        };
        let threshold = super::hand_use::threshold(&self.rt.rules);
        let lacking = self
            .colonists
            .iter()
            .filter(|c| {
                c.hired == Some(Work::Hunt)
                    && c.prisoner.is_none()
                    && working_hands(&c.body, threshold).supports(Requirement::TwoHanded)
                    && !w
                        .equipment(c.id)
                        .get(&Slot::MainHand)
                        .is_some_and(|i| is_bow(w, i))
                    && !w.cargo(c.id).keys().any(|i| is_bow(w, i))
                    && w.stowed_ranged(c.id).is_none()
            })
            .count() as u32;
        if lacking == 0 {
            return;
        }
        let stored: u32 = self
            .supply_containers(w)
            .into_iter()
            .flat_map(|p| {
                w.container(p)
                    .unwrap_or_default()
                    .into_keys()
                    .map(move |item| (p, item))
            })
            .filter(|(_, item)| is_bow(w, item))
            .map(|(p, item)| self.available(w, p, &item))
            .sum();
        let carried: u32 = self
            .colonists
            .iter()
            .filter(|c| !c.guards() && c.hired != Some(Work::Hunt))
            .flat_map(|c| w.cargo(c.id))
            .filter(|(item, _)| is_bow(w, item))
            .map(|(_, n)| n)
            .sum();
        let making =
            |key: &JobKey| matches!(key, JobKey::Make { item } if BOWS.contains(&item.as_str()));
        let claimed = self.rt.claims.keys().filter(|key| making(key)).count() as u32;
        if lacking <= stored.saturating_add(carried).saturating_add(claimed)
            || board.iter().any(|job| making(&job.key))
        {
            return;
        }
        let recipe = BOWS
            .into_iter()
            .filter(|bow| self.crafting.answer(bow) != Some(Answer::Refused))
            .find_map(|bow| {
                w.recipes_making(bow).into_iter().find(|c| {
                    c.station == Station::Table
                        && c.recipe
                            .inputs
                            .iter()
                            .all(|(item, n)| self.stock(w, item) >= *n)
                })
            })
            .map(|c| c.recipe);
        if let Some(recipe) = recipe {
            let key = JobKey::Make {
                item: recipe.output.clone(),
            };
            board.push(Job {
                key,
                at,
                urgent: false,
                detail: Detail::Prepare { recipe, times: 1 },
            });
        }
    }
}
