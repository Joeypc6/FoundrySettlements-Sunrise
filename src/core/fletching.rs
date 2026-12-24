//! #497: the fletcher's hut makes Foundry bows for hunters who have none.

use super::camp::Camp;
use super::craft_permission::{Answer, Station};
use super::hand_use::{Requirement, working_hands};
use super::jobs::JobKey;
use super::recipes::jobs::StepKind;
use super::{Slot, Work, World};

/// The Foundry bows, strongest first. Each is a `minecraft:bow` counted by its weapon profile.
pub const BOWS: [&str; 3] = [
    "foundry_settlements:greatbow",
    "foundry_settlements:recurve_bow",
    "foundry_settlements:short_bow",
];

/// Ticks between two reads of the bow recipes.
const RECIPES_EVERY: u64 = 1200;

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
    pub(crate) fn plan_fletching(&mut self, w: &dyn World) {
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
                self.contents(w, p)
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
            || self.craft_jobs.iter().any(|j| BOWS.contains(&j.item.as_str()))
        {
            return;
        }
        // Reading them walks every recipe of the game, so not on each pass.
        let now = w.time();
        if self
            .rt
            .bow_recipes
            .as_ref()
            .is_none_or(|(at, _)| now < *at || now - at >= RECIPES_EVERY)
        {
            let recipes = BOWS
                .into_iter()
                .flat_map(|bow| w.recipes_making(bow))
                .filter(|c| c.station == Station::Table)
                .map(|c| c.recipe)
                .collect();
            self.rt.bow_recipes = Some((now, recipes));
        }
        let recipe = self
            .rt
            .bow_recipes
            .iter()
            .flat_map(|(_, all)| all)
            .find(|r| {
                self.crafting.answer(&r.output) != Some(Answer::Refused)
                    && r.inputs.iter().all(|(item, n)| self.stock(w, item) >= *n)
            });
        let recipe = recipe.cloned();
        if let Some(recipe) = recipe {
            let key = JobKey::Make {
                item: recipe.output.clone(),
            };
            self.start_direct_craft(
                w,
                vec![StepKind::Direct {
                    key,
                    station: Station::Table,
                    spot: Some(at),
                    recipe,
                    times: 1,
                    tool: false,
                }],
            );
        }
    }
}
