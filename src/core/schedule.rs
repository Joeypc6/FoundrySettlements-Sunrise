//! Day plans (#746): 24 clock hours per colonist, each Anything, Work, Sleep or Leisure.

use serde::{Deserialize, Serialize};

use super::camp::{Camp, TaskKind, emergency_rank, idle};
use super::jobs::JobKey;
use super::{ColonistId, Line, World};
use crate::line;

pub const HOURS: usize = 24;
/// A Work or Leisure hour still sends to bed a colonist with less rest than this, until it has `RESTED`.
pub(crate) const EXHAUSTED: f32 = 10.0;
pub(crate) const RESTED: f32 = 40.0;

/// The clock hour (0..24) of a game day time; day time 0 is 06:00.
pub fn hour_of(day_time: u64) -> usize {
    ((day_time % 24_000) / 1_000 + 6) as usize % HOURS
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum HourKind {
    #[default]
    Anything,
    Work,
    Sleep,
    Leisure,
}

impl HourKind {
    pub const ALL: [HourKind; 4] = [
        HourKind::Anything,
        HourKind::Work,
        HourKind::Sleep,
        HourKind::Leisure,
    ];

    pub fn name(self) -> &'static str {
        match self {
            HourKind::Anything => "anything",
            HourKind::Work => "work",
            HourKind::Sleep => "sleep",
            HourKind::Leisure => "leisure",
        }
    }

    pub fn parse(s: &str) -> Option<HourKind> {
        HourKind::ALL.into_iter().find(|k| k.name() == s)
    }

    /// The kind a click paints next; a right click goes back.
    pub fn stepped(self, back: bool) -> HourKind {
        let step = if back { HourKind::ALL.len() - 1 } else { 1 };
        HourKind::ALL[(self as usize + step) % HourKind::ALL.len()]
    }

    pub fn line(self) -> Line {
        match self {
            HourKind::Anything => line!("ui.foundry_settlements.schedule_anything", "Anything"),
            HourKind::Work => line!("ui.foundry_settlements.schedule_work", "Work"),
            HourKind::Sleep => line!("ui.foundry_settlements.schedule_sleep", "Sleep"),
            HourKind::Leisure => line!("ui.foundry_settlements.schedule_leisure", "Free time"),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DayPlan(pub [HourKind; HOURS]);

impl DayPlan {
    pub fn is_clear(&self) -> bool {
        self.0.iter().all(|k| *k == HourKind::Anything)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Preset {
    DayShift,
    NightShift,
    Clear,
}

impl Preset {
    pub const ALL: [Preset; 3] = [Preset::DayShift, Preset::NightShift, Preset::Clear];

    pub fn parse(s: &str) -> Option<Preset> {
        match s {
            "day" => Some(Preset::DayShift),
            "night" => Some(Preset::NightShift),
            "clear" => Some(Preset::Clear),
            _ => None,
        }
    }

    pub fn plan(self) -> DayPlan {
        let day = |hour: usize| match hour {
            6..18 => HourKind::Work,
            18..22 => HourKind::Leisure,
            _ => HourKind::Sleep,
        };
        match self {
            Preset::DayShift => DayPlan(std::array::from_fn(day)),
            // Twelve hours apart, so the two shifts never work at the same time.
            Preset::NightShift => DayPlan(std::array::from_fn(|h| day((h + 12) % HOURS))),
            Preset::Clear => DayPlan::default(),
        }
    }

    pub fn line(self) -> Line {
        match self {
            Preset::DayShift => line!("ui.foundry_settlements.schedule_day_shift", "Day shift"),
            Preset::NightShift => {
                line!("ui.foundry_settlements.schedule_night_shift", "Night shift")
            }
            Preset::Clear => line!("ui.foundry_settlements.schedule_clear", "Clear"),
        }
    }
}

/// An edit of day plans.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Change {
    /// The next kind for one hour (the previous on a right click).
    Paint {
        id: ColonistId,
        hour: u8,
    },
    Set {
        id: ColonistId,
        hour: u8,
        kind: HourKind,
    },
    Preset {
        id: ColonistId,
        preset: Preset,
    },
    Copy {
        from: ColonistId,
        to: ColonistId,
    },
    /// Opposite shifts for two colonists who don't get on.
    Split {
        day: ColonistId,
        night: ColonistId,
    },
}

impl Camp {
    pub(crate) fn hour_kind(&self, i: usize, w: &dyn World) -> HourKind {
        let plan = &self.colonists[i].day_plan;
        if plan.is_clear() {
            HourKind::Anything
        } else {
            plan.0[hour_of(w.day_time())]
        }
    }

    /// Whether colonist `i`'s plan keeps it off ordinary jobs now.
    pub(crate) fn off_hours(&self, i: usize, w: &dyn World) -> bool {
        matches!(self.hour_kind(i, w), HourKind::Sleep | HourKind::Leisure)
    }

    /// Whether the plan says it is time to sleep; `None` leaves it to night and day.
    pub(crate) fn scheduled_bedtime(&self, i: usize, w: &dyn World) -> Option<bool> {
        match self.hour_kind(i, w) {
            HourKind::Anything => None,
            HourKind::Sleep => Some(true),
            HourKind::Work | HourKind::Leisure => {
                let c = &self.colonists[i];
                let sleeping = c.asleep
                    || c.task
                        .as_ref()
                        .is_some_and(|t| matches!(t.kind, TaskKind::Sleep));
                Some(c.rest < EXHAUSTED || (sleeping && c.rest < RESTED))
            }
        }
    }

    /// Work that is done whatever the plan says: fighting, fire, rescue and care of the helpless.
    pub(crate) fn emergency_job(&self, i: usize, key: &JobKey) -> bool {
        match key {
            JobKey::Rescue { .. } | JobKey::FeedPatient { .. } => true,
            JobKey::Treat { patient } => {
                *patient == self.colonists[i].id.0
                    || self.rt.downed.contains(&ColonistId(*patient))
                    || self
                        .colonists
                        .iter()
                        .any(|c| c.id.0 == *patient && c.body.bleed_rate() > 0.0)
            }
            _ => emergency_rank(key) < 2,
        }
    }

    /// Puts down what the new hour does not allow.
    pub(crate) fn schedule_step(&mut self, i: usize, w: &dyn World) {
        let id = self.colonists[i].id;
        let kind = self.hour_kind(i, w);
        let task = self.colonists[i].task.as_ref().map(|t| &t.kind);
        let stop = if matches!(kind, HourKind::Sleep | HourKind::Leisure) {
            // Only when those hours begin: an order given later in them is still carried out.
            self.rt.off_shift.insert(id)
                && matches!(task, Some(TaskKind::Job(key))
                    // A surgeon does not leave a patient on the table.
                    if !self.emergency_job(i, key) && !matches!(key, JobKey::Operate { .. }))
        } else {
            self.rt.off_shift.remove(&id);
            kind == HourKind::Work
                && matches!(task, Some(TaskKind::Recreate { .. }))
                && self.colonists[i].recreation.breakdown.is_none()
        };
        if stop {
            self.abort(i);
            self.colonists[i].status = idle();
        }
    }

    pub(crate) fn change_schedule(&mut self, change: Change, back: bool) {
        match change {
            Change::Paint { id, hour } => self.edit_plan(id, |p| {
                if let Some(slot) = p.0.get_mut(hour as usize) {
                    *slot = slot.stepped(back);
                }
            }),
            Change::Set { id, hour, kind } => self.edit_plan(id, |p| {
                if let Some(slot) = p.0.get_mut(hour as usize) {
                    *slot = kind;
                }
            }),
            Change::Preset { id, preset } => self.edit_plan(id, |p| *p = preset.plan()),
            Change::Copy { from, to } => {
                if let Some(plan) = self
                    .colonists
                    .iter()
                    .find(|c| c.id == from)
                    .map(|c| c.day_plan)
                {
                    self.edit_plan(to, |p| *p = plan);
                }
            }
            Change::Split { day, night } => {
                self.edit_plan(day, |p| *p = Preset::DayShift.plan());
                self.edit_plan(night, |p| *p = Preset::NightShift.plan());
            }
        }
    }

    fn edit_plan(&mut self, id: ColonistId, edit: impl FnOnce(&mut DayPlan)) {
        if let Some(c) = self
            .colonists
            .iter_mut()
            .find(|c| c.id == id && c.prisoner.is_none())
        {
            edit(&mut c.day_plan);
            self.rt.dispatch_now = true;
        }
    }
}
