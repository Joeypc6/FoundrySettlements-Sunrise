//! REL: a player pairs a mining mentor with an apprentice; jobs they complete together teach the apprentice.

use super::camp::{Camp, Colonist};
use super::journal::Milestone;
use super::permissions::Action;
use super::{ColonistId, Line, Pos, Work, manhattan};
use crate::line;
use serde::{Deserialize, Serialize};

/// The one profession that can be taught so far.
pub const MENTOR_WORK: Work = Work::Mine;
/// Skill a mentor needs.
pub const MENTOR_SKILL: u32 = 4;
/// Skill at which the apprentice works on their own and the pairing ends.
pub const INDEPENDENT_SKILL: u32 = 3;
/// Bonus XP for one pair of completed jobs.
pub const MENTOR_XP: u32 = 2;
/// How close in time and space the two completions must be.
const WINDOW_TICKS: u64 = 200;
const RANGE: u32 = 8;

/// Saved on the apprentice.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Mentorship {
    pub mentor: ColonistId,
    /// The completion times already credited, so none counts twice.
    #[serde(default)]
    mentor_used: Option<u64>,
    #[serde(default)]
    own_used: Option<u64>,
}

impl Camp {
    fn check_mentor_rights(&self, player: u128) -> Result<(), Line> {
        if self.can(player, Action::ManageHuts) {
            return Ok(());
        }
        Err(line!(
            "message.foundry_settlements.no_manage_huts",
            "Your rank may not manage huts."
        ))
    }

    /// Pairs `apprentice` with `mentor`, or says why they cannot be.
    pub fn pair_mentor(
        &mut self,
        player: u128,
        apprentice: ColonistId,
        mentor: ColonistId,
        now: u64,
    ) -> Result<(), Line> {
        self.check_mentor_rights(player)?;
        let (Some(a), Some(m)) = (self.index(apprentice), self.index(mentor)) else {
            return Err(line!(
                "mentor.foundry_settlements.missing",
                "Both colonists must be in the camp."
            ));
        };
        let grown = |c: &Colonist| !c.is_child(now) && c.prisoner.is_none();
        if a == m || !grown(&self.colonists[a]) || !grown(&self.colonists[m]) {
            return Err(line!(
                "mentor.foundry_settlements.unfit",
                "A mentor and an apprentice must be two adults of the camp."
            ));
        }
        if self.colonists[m].skill(MENTOR_WORK) < MENTOR_SKILL
            || self.colonists[m].mentorship.is_some()
        {
            return Err(line!(
                "mentor.foundry_settlements.unqualified",
                "A mentor needs Mining level %s and no mentor of their own.",
                MENTOR_SKILL
            ));
        }
        if self.colonists[a].skill(MENTOR_WORK) >= INDEPENDENT_SKILL
            || self
                .colonists
                .iter()
                .any(|c| c.mentorship.is_some_and(|p| p.mentor == apprentice))
        {
            return Err(line!(
                "mentor.foundry_settlements.no_need",
                "An apprentice needs Mining below level %s and no apprentice of their own.",
                INDEPENDENT_SKILL
            ));
        }
        self.colonists[a].mentorship = Some(Mentorship {
            mentor,
            mentor_used: None,
            own_used: None,
        });
        Ok(())
    }

    /// Ends the apprentice's pairing; whether there was one.
    pub fn end_mentorship(&mut self, player: u128, apprentice: ColonistId) -> Result<bool, Line> {
        self.check_mentor_rights(player)?;
        Ok(self
            .index(apprentice)
            .is_some_and(|i| self.colonists[i].mentorship.take().is_some()))
    }

    /// Colonist `i` completed a job of `work` at `at`.
    pub(crate) fn note_mentored_work(&mut self, i: usize, work: Work, at: Pos, now: u64) {
        if work != MENTOR_WORK {
            return;
        }
        let id = self.colonists[i].id;
        self.rt.mentor_done.insert(id, (now, at));
        let paired: Vec<usize> = (0..self.colonists.len())
            .filter(|&a| {
                self.colonists[a]
                    .mentorship
                    .is_some_and(|p| a == i || p.mentor == id)
            })
            .collect();
        for a in paired {
            self.share_lesson(a, now);
        }
    }

    fn share_lesson(&mut self, a: usize, now: u64) {
        let Some(mut pair) = self.colonists[a].mentorship else {
            return;
        };
        if self.colonists[a].skill(MENTOR_WORK) >= INDEPENDENT_SKILL {
            self.colonists[a].mentorship = None;
            return;
        }
        let done = |id: ColonistId| {
            self.rt
                .mentor_done
                .get(&id)
                .copied()
                .filter(|&(t, _)| now.saturating_sub(t) <= WINDOW_TICKS)
        };
        let (Some((own, here)), Some((theirs, there))) =
            (done(self.colonists[a].id), done(pair.mentor))
        else {
            return;
        };
        let used = |last: Option<u64>, t| last.is_some_and(|u| t <= u);
        if used(pair.own_used, own)
            || used(pair.mentor_used, theirs)
            || manhattan(here, there) > RANGE
        {
            return;
        }
        let Some(m) = self.index(pair.mentor) else {
            return;
        };
        let name = self.colonists[m].name.clone();
        pair.own_used = Some(own);
        pair.mentor_used = Some(theirs);
        self.colonists[a].mentorship = Some(pair);
        // At least 1 XP, so a low passion slows a lesson but never voids it.
        self.gain_at_least(a, MENTOR_WORK, MENTOR_XP, 1, now);
        self.colonists[a]
            .journal
            .record(now, Milestone::FirstLesson { mentor: name });
        if self.colonists[a].skill(MENTOR_WORK) >= INDEPENDENT_SKILL {
            self.colonists[a].mentorship = None;
        }
    }
}
