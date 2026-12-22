//! #750: a cook or smith who keeps finding the only station taken falls out a little with its user.

use super::camp::{Camp, TaskKind};
use super::jobs::JobKey;
use super::people::Standing;
use super::{ColonistId, Pos, Work};

/// Separate turns-away in one day before the pair's bond moves.
const REPEATS: u8 = 3;
/// Ticks between two turns-away for them to count separately.
const GAP: u64 = 200;
const BOND_DELTA: i32 = -2;

/// Turns-away seen for one waiting/using pair today.
#[derive(Clone, Copy, Debug, Default)]
pub struct Tally {
    day: u64,
    seen: u8,
    last: u64,
}

fn station_of(key: &JobKey) -> Option<Pos> {
    match key {
        JobKey::CookLoad { station }
        | JobKey::CookUnload { station }
        | JobKey::SmeltLoad { station }
        | JobKey::SmeltUnload { station } => Some(*station),
        _ => None,
    }
}

impl Camp {
    /// Call when colonist `i` looks for work and gets `got`; only observes, never changes dispatch.
    pub(crate) fn note_station_contention(&mut self, i: usize, got: Option<Work>, now: u64) {
        let c = &self.colonists[i];
        let Some(work) = c.hired.filter(|w| matches!(w, Work::Cook | Work::Smith)) else {
            return;
        };
        if got == Some(work)
            || self
                .rt
                .board
                .iter()
                .any(|j| j.key.work() == work && !self.rt.claims.contains_key(&j.key))
        {
            return;
        }
        let used: Vec<(usize, Pos)> = self
            .colonists
            .iter()
            .enumerate()
            .filter_map(|(n, o)| match &o.task.as_ref()?.kind {
                TaskKind::Job(key) => Some((n, station_of(key)?)),
                _ => None,
            })
            .collect();
        // A free second station means the wait is for material, not for room.
        if self
            .rt
            .smelters
            .iter()
            .any(|s| used.iter().all(|(_, p)| p != s))
        {
            return;
        }
        let user = used
            .iter()
            .find(|(n, _)| *n != i && self.colonists[*n].hired == Some(work));
        let Some(&(user, station)) = user else { return };
        let pair = (c.id, self.colonists[user].id);
        let day = now / super::thoughts::DAY;
        let tally = self.rt.station_waits.entry(pair).or_default();
        if tally.day != day {
            *tally = Tally {
                day,
                seen: 0,
                last: 0,
            };
        }
        if tally.seen >= REPEATS || (tally.seen > 0 && now < tally.last + GAP) {
            return;
        }
        tally.seen += 1;
        tally.last = now;
        if tally.seen == REPEATS {
            self.station_quarrel(pair.0, pair.1, station, now);
        }
    }

    fn station_quarrel(&mut self, a: ColonistId, b: ColonistId, station: Pos, now: u64) {
        let (Some(ia), Some(ib)) = (self.index(a), self.index(b)) else {
            return;
        };
        for (x, y) in [(ia, ib), (ib, ia)] {
            let (id, name) = (self.colonists[y].id.0, self.colonists[y].name.clone());
            let c = &mut self.colonists[x];
            c.bonds.note_station(id, station, now);
            if c.bonds.adjust_colonist(id, BOND_DELTA) == Some(Standing::Rival) {
                c.memory
                    .record(now, super::people::EventKind::Rival { name });
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::camp::Task;
    use crate::core::people::CauseKind;

    const STATION: Pos = [3, 64, 3];

    fn kitchen() -> (Camp, ColonistId, ColonistId) {
        let mut camp = Camp::new(7, "Ironhold", [0, 64, 0]);
        let a = camp.enlist(100, "Alda", 0);
        let b = camp.enlist(101, "Bram", 0);
        for c in &mut camp.colonists {
            c.hired = Some(Work::Cook);
        }
        camp.rt.smelters = vec![STATION];
        camp.colonists[1].task = Some(Task::new(
            TaskKind::Job(JobKey::CookLoad { station: STATION }),
            vec![],
            vec![],
            0,
        ));
        (camp, a, b)
    }

    #[test]
    fn repeated_turns_away_move_the_bond_once_a_day_and_keep_the_station() {
        let (mut camp, a, b) = kitchen();
        for t in 0..10 {
            camp.note_station_contention(0, None, t * GAP);
        }
        assert_eq!(camp.colonists[0].bonds.colonist(b.0), BOND_DELTA);
        assert_eq!(camp.colonists[1].bonds.colonist(a.0), BOND_DELTA);
        let cause = camp.colonists[0].bonds.causes[&b.0][0];
        assert_eq!(
            (cause.kind, cause.station),
            (CauseKind::Station, Some(STATION))
        );
    }

    #[test]
    fn one_wait_or_quick_retries_do_not_count() {
        let (mut camp, _, b) = kitchen();
        for t in 0..10 {
            camp.note_station_contention(0, None, t);
        }
        assert_eq!(camp.colonists[0].bonds.colonist(b.0), 0);
    }

    #[test]
    fn a_second_station_or_a_sleeping_partner_stops_contention() {
        let (mut camp, _, b) = kitchen();
        camp.rt.smelters.push([5, 64, 3]);
        for t in 0..10 {
            camp.note_station_contention(0, None, t * GAP);
        }
        camp.rt.smelters.pop();
        camp.colonists[1].task = None;
        for t in 10..20 {
            camp.note_station_contention(0, None, t * GAP);
        }
        assert_eq!(camp.colonists[0].bonds.colonist(b.0), 0);
    }
}
