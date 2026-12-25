//! #679: why a colonist is idle. A colonist with no job says what is missing and how to fix it; the
//! work the player switched off is never taken (`Camp::choose` only offers work with a priority).

use super::camp::Camp;
use super::{Line, Work};
use crate::line;

const STATUS_PREFIX: &str = "status.foundry_settlements.idle_why_";

/// Whether a status is "Idle" or an idle reason (the colonist does nothing).
pub fn is_idle_status(key: &str) -> bool {
    key == "status.foundry_settlements.idle" || key.starts_with(STATUS_PREFIX)
}

/// What a hired colonist of `work` lacks when its profession has nothing to do, with the fix.
pub fn work_reason(work: Work) -> Line {
    match work {
        Work::Build => line!("status.foundry_settlements.idle_why_build", "Builder without a job: place a building order"),
        Work::Farm => line!("status.foundry_settlements.idle_why_farm", "Farmer without a field: mark a farm zone"),
        Work::Mine => line!("status.foundry_settlements.idle_why_mine", "Miner without a dig order: mark an area to dig"),
        Work::Haul => line!("status.foundry_settlements.idle_why_haul", "Hauler with nothing to carry: mark a stockpile"),
        Work::Smith => line!("status.foundry_settlements.idle_why_smith", "Smith without a bench or bill: build a forge and set a bill"),
        Work::Cook => line!("status.foundry_settlements.idle_why_cook", "Cook without a kitchen: build a kitchen"),
        Work::Guard => line!("status.foundry_settlements.idle_why_guard", "Guard without a post: build a guard post"),
        Work::Doctor => line!("status.foundry_settlements.idle_why_doctor", "Doctor without patients: nobody needs care"),
        Work::Lumber => line!("status.foundry_settlements.idle_why_lumber", "Lumberjack without trees: mark a woodcutting zone"),
        Work::Research => line!("status.foundry_settlements.idle_why_research", "Researcher without a bench: build a research bench"),
        Work::Ranch => line!("status.foundry_settlements.idle_why_ranch", "Rancher without animals: build a pen"),
        Work::Operate => line!("status.foundry_settlements.idle_why_operate", "Operator without a machine: place a machine to run"),
        Work::Firefight => line!("status.foundry_settlements.idle_why_firefight", "Firefighter without a fire: nothing to put out"),
        Work::Hunt => line!("status.foundry_settlements.idle_why_hunt", "Hunter without game: mark animals to hunt"),
        Work::Clean => line!("status.foundry_settlements.idle_why_clean", "Cleaner with nothing dirty: all is clean"),
        Work::Tailor => line!("status.foundry_settlements.idle_why_tailor", "Tailor without a bench or bill: build a loom and set a bill"),
        Work::Craft => line!("status.foundry_settlements.idle_why_craft", "Crafter without a bench or bill: build a workbench and set a bill"),
        Work::Art => line!("status.foundry_settlements.idle_why_art", "Artist without a commission: set a sculpture bill"),
        Work::Warden => line!("status.foundry_settlements.idle_why_warden", "Warden without prisoners: build a jail"),
        Work::Fish => line!("status.foundry_settlements.idle_why_fish", "Fisher without water: build a fishing hut by the water"),
        Work::Electrician => line!("status.foundry_settlements.idle_why_electrician", "Electrician without work: no cable to lay or repair"),
    }
}

impl Camp {
    /// The idle status of colonist `i`, which found nothing to do: why, and how to fix it.
    pub(crate) fn idle_reason(&self, i: usize) -> Line {
        let c = &self.colonists[i];
        if Work::ALL.iter().all(|w| c.priorities.get(*w).is_none()) {
            return line!("status.foundry_settlements.idle_why_all_off", "All work is off: set a priority in the work table");
        }
        if self.rt.board.iter().any(|j| self.job_priority(c, &j.key).is_some()) {
            return line!("status.foundry_settlements.idle_why_taken", "The open work is taken by others");
        }
        match c.hired.filter(|w| c.priorities.get(*w).is_some()) {
            Some(work) => work_reason(work),
            None => line!("status.foundry_settlements.idle_why_none", "Nothing to do: add orders, zones or buildings"),
        }
    }

    /// Whether a shortage still on record is the one colonist `i`'s status names.
    fn still_waits(&self, i: usize) -> bool {
        let c = &self.colonists[i];
        self.rt.material_status.contains_key(&c.id) || self.rt.backoff.values().any(|(_, why)| why.line() == c.status)
    }

    /// Sets the idle status unless an earlier failure already explains it.
    pub(crate) fn note_idle(&mut self, i: usize) {
        let key = self.colonists[i].status.key.to_string();
        if key.starts_with("status.foundry_settlements.no_") || key == "status.foundry_settlements.missing_part" || key == "status.foundry_settlements.part_rotten" {
            return;
        }
        if key == "status.foundry_settlements.waiting_for" && self.still_waits(i) {
            return;
        }
        self.colonists[i].status = self.idle_reason(i);
    }
}
