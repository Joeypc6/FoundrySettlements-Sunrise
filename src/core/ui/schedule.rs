//! The day plan window (part of the Work tab): one row of 24 hours per colonist, painted by click.

use super::build::Targets;
use super::ids::{Act, Id};
use super::paper::targets;
use super::view::{Body, Txt, View};
use super::wire::{MAX_STR, Reader, Writer};
use crate::core::ColonistId;
use crate::core::camp::Camp;
use crate::core::permissions::Action;
use crate::core::schedule::{Change, DayPlan, HOURS, HourKind, Preset};
use crate::core::screens::{Click, Screen};

pub const MAX_SCHEDULE_ROWS: usize = 300;
const ROW_BUDGET: usize = 26_000;
const NOT_PICKED: u16 = u16::MAX;
const NO_BRUSH: u8 = u8::MAX;
/// How many spans of hours one day has.
const SPANS: usize = HOURS * (HOURS + 1) / 2;

/// The row of an [`Act::ScheduleFill`]: the shown row and the span between two hours, in either order.
pub fn span_row(shown: usize, a: usize, b: usize) -> u16 {
    let (from, to) = (a.min(b), a.max(b));
    (shown * SPANS + to * (to + 1) / 2 + from) as u16
}

/// The shown row and the first and last hour [`span_row`] packed.
fn span_of(row: u16) -> (usize, u8, u8) {
    let (shown, mut from) = (usize::from(row) / SPANS, usize::from(row) % SPANS);
    let mut to = 0;
    while from > to {
        to += 1;
        from -= to;
    }
    (shown, from as u8, to as u8)
}

#[derive(Clone, Debug, PartialEq)]
pub struct ScheduleRow {
    pub name: String,
    pub plan: DayPlan,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ScheduleView {
    /// The row whose colonist the presets and Copy act on.
    pub picked: Option<u16>,
    /// The next name pressed gets the picked plan.
    pub copying: bool,
    /// The kind a press or a drag paints; without one a press steps to the next kind.
    pub brush: Option<HourKind>,
    /// Colonists left out because the window's byte budget is full.
    pub more: u16,
    pub rows: Vec<ScheduleRow>,
}

impl ScheduleView {
    pub(super) fn write(&self, w: &mut Writer) {
        w.u16(self.picked.unwrap_or(NOT_PICKED));
        w.bool(self.copying);
        w.u8(self.brush.map_or(NO_BRUSH, |k| k as u8));
        w.u16(self.more);
        w.u16(self.rows.len().min(MAX_SCHEDULE_ROWS) as u16);
        for row in self.rows.iter().take(MAX_SCHEDULE_ROWS) {
            w.str(&row.name);
            row.plan.0.iter().for_each(|k| w.u8(*k as u8));
        }
    }

    pub(super) fn read(r: &mut Reader) -> Option<ScheduleView> {
        let picked = r.u16()?;
        let copying = r.bool()?;
        let brush = match r.u8()? {
            NO_BRUSH => None,
            k => Some(*HourKind::ALL.get(usize::from(k))?),
        };
        let more = r.u16()?;
        let n = r.count(2 + HOURS)?;
        if n > MAX_SCHEDULE_ROWS {
            return None;
        }
        let mut rows = Vec::with_capacity(n);
        for _ in 0..n {
            let name = r.str()?;
            let mut plan = DayPlan::default();
            for slot in &mut plan.0 {
                *slot = *HourKind::ALL.get(usize::from(r.u8()?))?;
            }
            rows.push(ScheduleRow { name, plan });
        }
        let picked = (picked != NOT_PICKED).then_some(picked);
        if picked.is_some_and(|p| usize::from(p) >= rows.len()) {
            return None;
        }
        Some(ScheduleView {
            picked,
            copying,
            brush,
            more,
            rows,
        })
    }
}

pub fn view(
    camp: &Camp,
    viewer: u128,
    screen: Screen,
    scroll: u16,
) -> Option<(View, Targets)> {
    let Screen::Schedule { picked, copying, brush } = screen else {
        return None;
    };
    let mut t = targets(screen, Vec::new());
    let (mut rows, mut more, mut bytes, mut at) = (Vec::new(), 0u16, 0, None);
    for c in camp.colonists.iter().filter(|c| c.prisoner.is_none()) {
        bytes += 2 + c.name.len().min(MAX_STR) + HOURS;
        if rows.len() == MAX_SCHEDULE_ROWS || bytes > ROW_BUDGET {
            more = more.saturating_add(1);
            continue;
        }
        if picked == Some(c.id) {
            at = Some(rows.len() as u16);
        }
        t.citizens.push(c.id);
        rows.push(ScheduleRow {
            name: c.name.clone(),
            plan: c.day_plan,
        });
    }
    let view = View {
        title: Txt::from(crate::line!(
            "screen.foundry_settlements.schedule_title",
            "%s - day plans",
            &camp.name
        )),
        scroll,
        manage: camp.can(viewer, Action::ManageSchedules),
        edit_perms: camp.can(viewer, Action::EditPermissions),
        hidden_tabs: 0,
        extra_tabs: Vec::new(),
        body: Body::Schedule(ScheduleView {
            picked: at,
            copying: copying && at.is_some(),
            brush,
            more,
            rows,
        }),
    };
    Some((view, t))
}

/// A cell's id counts from the first shown colonist: `(row - scroll) * HOURS + hour`.
pub fn resolve(t: &Targets, id: Id) -> Option<Click> {
    let Screen::Schedule { picked, copying, brush } = t.screen else {
        return None;
    };
    let fill = |id: ColonistId, from: u8, to: u8, right: bool, brush: HourKind| {
        let kind = if right { HourKind::Anything } else { brush };
        Click::Schedule(Change::Fill { id, from, to, kind })
    };
    let shown = |row: usize| t.citizens.get(usize::from(id.scroll) + row).copied();
    match id.act {
        Act::Close => Some(Click::Close),
        Act::Back => Some(Click::Open(Screen::Work)),
        Act::SheetTab => super::sheet::resolve(t, id),
        Act::ScheduleCell => {
            let cell = usize::from(id.row);
            let (who, hour) = (shown(cell / HOURS)?, (cell % HOURS) as u8);
            Some(match brush {
                Some(kind) => fill(who, hour, hour, id.right, kind),
                None => Click::Schedule(Change::Paint { id: who, hour }),
            })
        }
        Act::ScheduleFill => {
            let (row, from, to) = span_of(id.row);
            Some(fill(shown(row)?, from, to, id.right, brush?))
        }
        Act::ScheduleBrush => {
            let kind = *HourKind::ALL.get(usize::from(id.row))?;
            Some(Click::Open(Screen::Schedule {
                picked,
                copying,
                brush: (brush != Some(kind)).then_some(kind),
            }))
        }
        Act::ScheduleName => {
            let who = shown(usize::from(id.row))?;
            Some(match picked {
                Some(from) if copying && from != who => {
                    Click::Schedule(Change::Copy { from, to: who })
                }
                _ => Click::Open(Screen::Schedule {
                    picked: Some(who),
                    copying: false,
                    brush,
                }),
            })
        }
        Act::SchedulePreset => Some(Click::Schedule(Change::Preset {
            id: picked?,
            preset: *Preset::ALL.get(usize::from(id.row))?,
        })),
        Act::ScheduleCopy => Some(Click::Open(Screen::Schedule {
            picked: Some(picked?),
            copying: !copying,
            brush,
        })),
        _ => None,
    }
}
