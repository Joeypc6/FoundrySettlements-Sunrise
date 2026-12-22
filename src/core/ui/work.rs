//! The Work window's data: one row per colonist; job names and icons come from `Work::ALL` on the client.

use super::build::Targets;
use super::ids::{Act, Id};
use super::paper::targets;
use super::view::{Body, Txt, View};
use super::wire::{MAX_STR, Reader, Writer};
use crate::core::camp::Camp;
use crate::core::hall::shown_priority;
use crate::core::passions::Passion;
use crate::core::permissions::Action;
use crate::core::screens::{Click, Screen};
use crate::core::{WORKS, Work};

pub const MAX_WORK_ROWS: usize = 300;
const ROW_BUDGET: usize = 26_000;
const NOT_HIRED: u8 = u8::MAX;

#[derive(Clone, Debug, PartialEq)]
pub struct WorkRow {
    pub name: String,
    /// A child does no work.
    pub child: bool,
    /// The hired job's index in `Work::ALL`: that cell stays at 1.
    pub hired: Option<u8>,
    /// 0 is off, 1 to 4 by importance.
    pub prio: [u8; WORKS],
    pub skill: [u8; WORKS],
    pub passion: [Passion; WORKS],
}

#[derive(Clone, Debug, PartialEq)]
pub struct WorkView {
    /// On/off boxes instead of priority numbers.
    pub simple: bool,
    /// Colonists left out because the window's byte budget is full.
    pub more: u16,
    pub rows: Vec<WorkRow>,
}

impl WorkView {
    pub(super) fn write(&self, w: &mut Writer) {
        w.bool(self.simple);
        w.u16(self.more);
        w.u16(self.rows.len().min(MAX_WORK_ROWS) as u16);
        for row in self.rows.iter().take(MAX_WORK_ROWS) {
            w.str(&row.name);
            w.bool(row.child);
            w.u8(row.hired.unwrap_or(NOT_HIRED));
            row.prio.iter().chain(&row.skill).for_each(|v| w.u8(*v));
            row.passion.iter().for_each(|p| w.u8(*p as u8));
        }
    }

    pub(super) fn read(r: &mut Reader) -> Option<WorkView> {
        let simple = r.bool()?;
        let more = r.u16()?;
        let n = r.count(4 + 3 * WORKS)?;
        if n > MAX_WORK_ROWS {
            return None;
        }
        let mut rows = Vec::with_capacity(n);
        for _ in 0..n {
            let name = r.str()?;
            let child = r.bool()?;
            let hired = match r.u8()? {
                NOT_HIRED => None,
                w if usize::from(w) < WORKS => Some(w),
                _ => return None,
            };
            let mut row = WorkRow { name, child, hired, prio: [0; WORKS], skill: [0; WORKS], passion: [Passion::None; WORKS] };
            for v in &mut row.prio {
                *v = r.u8().filter(|p| *p <= 4)?;
            }
            for v in &mut row.skill {
                *v = r.u8()?;
            }
            for v in &mut row.passion {
                *v = match r.u8()? {
                    0 => Passion::None,
                    1 => Passion::Interested,
                    2 => Passion::Burning,
                    _ => return None,
                };
            }
            rows.push(row);
        }
        Some(WorkView { simple, more, rows })
    }
}

pub fn view(camp: &Camp, viewer: u128, scroll: u16) -> (View, Targets) {
    let mut t = targets(Screen::Work, Vec::new());
    let (mut rows, mut more, mut bytes) = (Vec::new(), 0u16, 0);
    for c in camp.colonists.iter().filter(|c| c.prisoner.is_none()) {
        bytes += 4 + c.name.len().min(MAX_STR) + 3 * WORKS;
        if rows.len() == MAX_WORK_ROWS || bytes > ROW_BUDGET {
            more = more.saturating_add(1);
            continue;
        }
        t.citizens.push(c.id);
        rows.push(WorkRow {
            name: c.name.clone(),
            child: c.child_until.is_some(),
            hired: c.hired.map(|w| w.index() as u8),
            prio: Work::ALL.map(|w| shown_priority(c, w)),
            skill: Work::ALL.map(|w| c.skill(w).min(255) as u8),
            passion: Work::ALL.map(|w| c.passions.get(w)),
        });
    }
    let view = View {
        title: Txt::from(crate::line!("screen.foundry_settlements.work_title", "%s - work priorities", &camp.name)),
        scroll,
        manage: camp.can(viewer, Action::ManageHuts),
        edit_perms: camp.can(viewer, Action::EditPermissions),
        hidden_tabs: 0, extra_tabs: Vec::new(),
        body: Body::Work(WorkView { simple: camp.simple_work, more, rows }),
    };
    (view, t)
}

/// A cell's id counts from the first shown colonist: `(row - scroll) * WORKS + work`.
pub fn resolve(t: &Targets, id: Id) -> Option<Click> {
    match id.act {
        Act::Close => Some(Click::Close),
        Act::Back => Some(Click::Open(Screen::Camp)),
        Act::SheetTab => super::sheet::resolve(t, id),
        Act::WorkMode => Some(Click::WorkMode),
        Act::WorkCell => {
            let cell = usize::from(id.row);
            let colonist = *t.citizens.get(usize::from(id.scroll) + cell / WORKS)?;
            Some(Click::Priority { id: colonist, work: Work::ALL[cell % WORKS] })
        }
        _ => None,
    }
}
