//! The Work window's data: one row per colonist; job names and icons come from `Work::ALL` on the client.

use super::build::Targets;
use super::ids::{Act, Id};
use super::paper::targets;
use super::view::{Body, Txt, View};
use super::wire::{MAX_STR, Reader, Writer};
use crate::core::camp::{Camp, Colonist};
use crate::core::hall::shown_priority;
use crate::core::hand_use;
use crate::core::passions::Passion;
use crate::core::people::Trait;
use crate::core::permissions::Action;
use crate::core::screens::{Click, Screen};
use crate::core::rules::Rules;
use crate::core::{Slot, WORKS, Work};

pub const MAX_WORK_ROWS: usize = 300;
const ROW_BUDGET: usize = 26_000;
const NOT_HIRED: u8 = u8::MAX;

/// Whether the game refuses every job of `work` to `c`, as `Camp::choose` and `Camp::can_fight` do.
pub fn cant_do(rules: &Rules, c: &Colonist, work: Work) -> bool {
    let unfit = match work {
        Work::Mine | Work::Hunt | Work::Fish => hand_use::check_equip(&c.body, Slot::MainHand, Some("tool"), hand_use::threshold(rules)).is_err(),
        Work::Firefight => c.has(Trait::Pyromaniac),
        _ => false,
    };
    unfit || c.incapable(work)
}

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
    /// One bit per `Work::ALL` index: the colonist can never do that work as they are.
    pub cant: u32,
    /// The stories of its past that rule work out, with the bits of that work.
    pub stories: Vec<(u32, Txt)>,
}

impl WorkRow {
    pub fn cant(&self, i: usize) -> bool {
        self.cant & (1 << i) != 0
    }

    /// The part of its past that rules work `i` out.
    pub fn story(&self, i: usize) -> Option<&Txt> {
        self.stories.iter().find(|(works, _)| works & (1 << i) != 0).map(|(_, title)| title)
    }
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
            w.u32(row.cant);
            w.u8(row.stories.len() as u8);
            for (works, title) in &row.stories {
                w.u32(*works);
                title.write(w);
            }
        }
    }

    pub(super) fn read(r: &mut Reader) -> Option<WorkView> {
        let simple = r.bool()?;
        let more = r.u16()?;
        let n = r.count(8 + 3 * WORKS)?;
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
            let mut row = WorkRow { name, child, hired, prio: [0; WORKS], skill: [0; WORKS], passion: [Passion::None; WORKS], cant: 0, stories: Vec::new() };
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
            row.cant = r.u32().filter(|v| v >> WORKS == 0)?;
            for _ in 0..r.u8().filter(|n| *n <= 2)? {
                row.stories.push((r.u32().filter(|v| v >> WORKS == 0)?, Txt::read(r, 0)?));
            }
            rows.push(row);
        }
        Some(WorkView { simple, more, rows })
    }
}

pub fn view(camp: &Camp, viewer: u128, scroll: u16) -> (View, Targets) {
    let mut t = targets(Screen::Work, Vec::new());
    let (mut rows, mut more, mut bytes) = (Vec::new(), 0u16, 0);
    let registry = crate::core::backstories::live();
    for c in camp.colonists.iter().filter(|c| c.prisoner.is_none()) {
        let stories: Vec<(u32, Txt)> = c.backstory.stories(&registry).filter(|s| s.disabled() != 0).map(|s| (s.disabled(), Txt::from(&s.title))).collect();
        bytes += 9 + c.name.len().min(MAX_STR) + 3 * WORKS + stories.iter().map(|(_, title)| match title {
            Txt::Key { key, .. } => 10 + key.len(),
            Txt::Lit(s) => 10 + s.len().min(MAX_STR),
            _ => 10,
        }).sum::<usize>();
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
            cant: Work::ALL.iter().filter(|w| cant_do(&camp.rt.rules, c, **w)).fold(0u32, |bits, w| bits | 1 << w.index()),
            stories,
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
        Act::ScheduleOpen => Some(Click::Open(Screen::SCHEDULE)),
        Act::WorkCell => {
            let cell = usize::from(id.row);
            let colonist = *t.citizens.get(usize::from(id.scroll) + cell / WORKS)?;
            Some(Click::Priority { id: colonist, work: Work::ALL[cell % WORKS] })
        }
        _ => None,
    }
}
