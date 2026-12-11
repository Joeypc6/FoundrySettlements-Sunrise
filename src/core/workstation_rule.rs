//! Production blocks belong in their own building (`data/foundry_settlements/workstation_buildings.json`):
//! refused in any other building or living room, allowed outside with a work time and quality penalty.

use super::blueprint::Blueprint;
use super::building;
use super::camp::{BuildOrder, Camp};
use super::construction::Kind;
use super::line::Line;
use super::rooms::Role;
use super::{short, Pos};
use crate::line;
use serde::Deserialize;
use std::collections::BTreeMap;
use std::sync::OnceLock;

#[derive(Deserialize)]
pub struct Rules {
    pub outside: Penalty,
    pub blocks: BTreeMap<String, Vec<String>>,
}

/// What working outside the right building costs.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
pub struct Penalty {
    pub work_time_percent: u32,
    pub quality_steps: u8,
}

impl Penalty {
    pub fn scale_ticks(self, ticks: u32) -> u32 {
        (u64::from(ticks) * u64::from(self.work_time_percent) / 100).min(u64::from(u32::MAX)) as u32
    }

    /// `index` (0 awful .. 6 legendary) lowered by the penalty's steps, to at least 0.
    pub fn lower(self, index: usize) -> usize {
        index.saturating_sub(usize::from(self.quality_steps))
    }
}

pub fn rules() -> &'static Rules {
    static RULES: OnceLock<Rules> = OnceLock::new();
    RULES.get_or_init(|| {
        serde_json::from_str(include_str!(
            "../../data/foundry_settlements/workstation_buildings.json"
        ))
        .expect("valid workstation_buildings.json")
    })
}

pub fn is_production(block: &str) -> bool {
    rules().blocks.contains_key(block)
}

/// Whether `block` belongs in the building `id` (any spelling of its id).
pub fn belongs(block: &str, id: &str) -> bool {
    let want = building::file_id(id);
    want.is_some()
        && rules()
            .blocks
            .get(block)
            .is_some_and(|ids| ids.iter().any(|b| building::file_id(b) == want))
}

/// What stands around a block, where the camp knows it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Site {
    /// Inside the plot of a building (its id).
    Building(String),
    /// Inside a bedroom, dining room or the like.
    Living,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Violation {
    pub block: String,
    pub site: Site,
}

impl Violation {
    pub fn line(&self) -> Line {
        let site = match &self.site {
            Site::Building(id) => building::title(id).to_lowercase(),
            Site::Living => "house".to_owned(),
        };
        let homes: Vec<String> = rules()
            .blocks
            .get(&self.block)
            .map(|ids| ids.iter().map(|i| building::title(i)).collect())
            .unwrap_or_default();
        line!(
            "error.foundry_settlements.workstation_wrong_building",
            "A %s can't stand in a %s. It belongs in: %s. Outside, it works slowly and its products are worse.",
            short(&self.block).replace('_', " "),
            site,
            homes.join(", ")
        )
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verdict {
    Right,
    Outside,
    Wrong,
}

fn is_known_building(id: &str) -> bool {
    building::canonical(id).is_some() || matches!(id, "residence" | "townhall")
}

fn building_of(o: &BuildOrder) -> Option<String> {
    o.blueprint.building_id().filter(|id| is_known_building(id))
}

fn volume((a, b): (Pos, Pos)) -> i64 {
    (0..3).map(|k| i64::from(b[k] - a[k] + 1)).product()
}

impl Camp {
    /// The building plot or living room around `at`, if the camp knows one (the smallest plot wins).
    pub fn site_at(&self, at: Pos) -> Option<Site> {
        let inside = |(a, b): (Pos, Pos)| (0..3).all(|k| a[k] <= at[k] && at[k] <= b[k]);
        let order = self
            .orders
            .iter()
            .filter(|o| !o.ghosts && o.kind != Kind::Remove && inside(o.plot()))
            .filter_map(|o| building_of(o).map(|id| (volume(o.plot()), id)))
            .min_by_key(|(v, _)| *v);
        if let Some((_, id)) = order {
            return Some(Site::Building(id));
        }
        let living = [
            Role::Bedroom,
            Role::PrisonCell,
            Role::Dining,
            Role::Rec,
            Role::Barracks,
            Role::PrisonBarracks,
        ];
        self.rt
            .rooms
            .room_at(at)
            .filter(|r| living.contains(&r.role))
            .map(|_| Site::Living)
    }

    pub fn workstation_verdict(&self, block: &str, at: Pos) -> Verdict {
        match self.site_at(at) {
            Some(Site::Building(id)) if belongs(block, &id) => Verdict::Right,
            Some(_) => Verdict::Wrong,
            None => Verdict::Outside,
        }
    }

    /// The penalty of the production block at `at` (seen by the last scan) outside its building, else none.
    pub fn workstation_penalty(&self, at: Pos) -> Option<Penalty> {
        let block = &self.rt.production.iter().find(|(p, _)| *p == at)?.1;
        (self.workstation_verdict(block, at) != Verdict::Right).then_some(rules().outside)
    }

    /// `ticks` of work at the block `at`, longer outside its building.
    pub fn workstation_ticks(&self, at: Pos, ticks: u32) -> u32 {
        self.workstation_penalty(at)
            .map_or(ticks, |p| p.scale_ticks(ticks))
    }

    /// How many production blocks stand outside their building (for the one-time notice).
    pub fn misplaced_workstations(&self) -> usize {
        self.rt
            .production
            .iter()
            .filter(|(p, b)| self.workstation_verdict(b, *p) != Verdict::Right)
            .count()
    }

    /// Queues the once-only notice about workstations that already stand in the wrong place.
    pub fn notice_misplaced_workstations(&mut self) {
        if self.workstation_notice {
            return;
        }
        let n = self.misplaced_workstations();
        if n > 0 {
            self.workstation_notice = true;
            self.rt.notices.push(line!(
                "message.foundry_settlements.workstation_notice",
                "%s production blocks stand outside their own building. Work there is slower and its products are worse.",
                n
            ));
        }
    }

    /// Jade's line for the production block at `at`.
    pub fn workstation_lines(&self, at: Pos) -> Vec<Line> {
        match self.workstation_penalty(at) {
            Some(p) => vec![line!(
                "message.foundry_settlements.jade_outside_building",
                "Outside its building: work takes %s%% of the time, quality %s tier lower",
                p.work_time_percent,
                p.quality_steps
            )],
            None => Vec::new(),
        }
    }
}

/// Where a blueprint puts a production block that does not belong: a building's blueprint is checked
/// against its own building, a loose block against the site it would stand on.
pub fn check_blueprint(camp: &Camp, bp: &Blueprint, origin: Pos, rot: u8) -> Option<Violation> {
    let own = bp.building_id().filter(|id| is_known_building(id));
    bp.parts
        .iter()
        .filter(|p| is_production(&p.block))
        .find_map(|p| match &own {
            Some(id) => (!belongs(&p.block, id)).then(|| Violation {
                block: p.block.clone(),
                site: Site::Building(id.clone()),
            }),
            None => {
                let r = super::blueprint::rotate(p.at, rot);
                let at = [origin[0] + r[0], origin[1] + r[1], origin[2] + r[2]];
                match camp.site_at(at) {
                    Some(site) if !matches!(&site, Site::Building(id) if belongs(&p.block, id)) => {
                        Some(Violation {
                            block: p.block.clone(),
                            site,
                        })
                    }
                    _ => None,
                }
            }
        })
}

#[cfg(test)]
#[path = "tests/workstation_rule_tests.rs"]
mod tests;
