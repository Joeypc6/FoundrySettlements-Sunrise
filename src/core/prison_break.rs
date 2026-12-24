//! EV14: prisoners plot an escape, then grab what they find and fight their way out.

use super::camp::{Camp, block_of};
use super::jail::WorldCell;
use super::{ColonistId, Slot, Vec3, World, dist2};
use crate::line;

/// Ticks between the warning and the break-out (two in-game hours).
pub const PLOT_TICKS: u64 = 2_000;
const STRIKE_EVERY: u64 = 20;
const STRIKE_REACH2: f64 = 3.0 * 3.0;
const ARMED_DAMAGE: f32 = 6.0;
const BARE_DAMAGE: f32 = 2.0;

impl Camp {
    fn plotters(&self) -> Vec<ColonistId> {
        self.prisoners()
            .into_iter()
            .map(|i| &self.colonists[i])
            .filter(|c| c.leaving.is_none() && !self.rt.downed.contains(&c.id) && !self.pvp.holds(c.id))
            .map(|c| c.id)
            .collect()
    }

    pub fn can_plot_break(&self) -> bool {
        self.jail_save.plot.is_none() && !self.plotters().is_empty()
    }

    pub(crate) fn plot_break(&mut self, now: u64) -> bool {
        if !self.can_plot_break() {
            return false;
        }
        self.jail_save.plot = Some(now + PLOT_TICKS);
        true
    }

    /// Runs a due plot; it waits while no plotter is in the loaded world and lapses without prisoners.
    pub(crate) fn plot_step(&mut self, w: &mut dyn World, now: u64, cells: &[WorldCell]) {
        let Some(due) = self.jail_save.plot else {
            return;
        };
        if self.prisoners().is_empty() {
            self.jail_save.plot = None;
            return;
        }
        if now < due {
            return;
        }
        let out: Vec<ColonistId> = self
            .plotters()
            .into_iter()
            .filter(|&id| w.colonist_pos(id).is_some())
            .collect();
        let Some(name) = out
            .first()
            .and_then(|&id| self.index(id))
            .map(|i| self.colonists[i].name.clone())
        else {
            return;
        };
        self.jail_save.plot = None;
        for id in out {
            self.start_leaving(w, id, true, now, cells);
        }
        self.rt.jail.notes.push(line!(
            "message.foundry_settlements.prison_break",
            "Prison break! %s is out of the cell.",
            name
        ));
    }

    /// An escapee hits the nearest able colonist in reach.
    pub(crate) fn fight_out(&mut self, w: &mut dyn World, id: ColonistId, pos: Vec3, now: u64) {
        if w.peaceful()
            || self.rt.downed.contains(&id)
            || self.rt.jail.strike_at.get(&id).is_some_and(|&t| now < t)
        {
            return;
        }
        let target = self
            .colonists
            .iter()
            .filter(|c| {
                c.prisoner.is_none()
                    && c.leaving.is_none()
                    && !c.body.is_dead()
                    && !self.rt.downed.contains(&c.id)
            })
            .filter_map(|c| Some((c.id, dist2(w.colonist_pos(c.id)?, block_of(pos)))))
            .filter(|t| t.1 <= STRIKE_REACH2)
            .min_by(|a, b| a.1.total_cmp(&b.1));
        let Some((victim, _)) = target else { return };
        let armed = w.equipment(id).contains_key(&Slot::MainHand);
        let bare = || self.index(id).and_then(|i| super::unarmed::live().strike(&self.colonists[i].body, BARE_DAMAGE));
        if let Some(damage) = if armed { Some(ARMED_DAMAGE) } else { bare() } {
            w.strike(id, victim, damage);
        }
        self.rt.jail.strike_at.insert(id, now + STRIKE_EVERY);
    }
}
