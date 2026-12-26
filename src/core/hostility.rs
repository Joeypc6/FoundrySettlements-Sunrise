//! #192: what a colonist does about a nearby hostile (fight, run to shelter, carry on) and where it shelters.

use super::camp::{Camp, Colonist, TaskKind, idle};
use super::jobs::JobKey;
use super::{ColonistId, Pos, Vec3, dist2, traits};
use serde::{Deserialize, Serialize};

/// The hostility response the leader sets, per colonist or for the colony.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Response {
    #[default]
    Attack,
    Flee,
    Ignore,
}

impl Response {
    pub const ALL: [Response; 3] = [Response::Attack, Response::Flee, Response::Ignore];

    pub fn next(self) -> Response {
        match self {
            Response::Attack => Response::Flee,
            Response::Flee => Response::Ignore,
            Response::Ignore => Response::Attack,
        }
    }

    pub fn name_key(self) -> &'static str {
        match self {
            Response::Attack => "ui.foundry_settlements.response_attack",
            Response::Flee => "ui.foundry_settlements.response_flee",
            Response::Ignore => "ui.foundry_settlements.response_ignore",
        }
    }
}

/// What a threatened colonist does now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum React {
    Fight,
    Flee,
    CarryOn,
}

/// The response a colonist goes by: children flee, then its own choice, else Attack for a guard, else the colony's.
pub fn effective(own: Option<Response>, colony: Response, guard: bool, child: bool, stands_ground: bool) -> Response {
    if child {
        return Response::Flee;
    }
    match own.unwrap_or(if guard { Response::Attack } else { colony }) {
        Response::Flee if stands_ground => Response::Attack,
        r => r,
    }
}

/// A cornered colonist told to flee fights back; a downed one does nothing.
pub fn react(response: Response, cornered: bool, child: bool, down: bool) -> React {
    if down {
        return React::CarryOn;
    }
    match response {
        Response::Attack => React::Fight,
        Response::Flee if cornered && !child => React::Fight,
        Response::Flee => React::Flee,
        Response::Ignore => React::CarryOn,
    }
}

/// The nearest shelter the colonist gets to before the threat does.
pub fn refuge(places: impl IntoIterator<Item = Pos>, from: Vec3, threat: Vec3) -> Option<Pos> {
    places.into_iter().filter(|&p| dist2(from, p) <= dist2(threat, p)).min_by(|&a, &b| dist2(from, a).total_cmp(&dist2(from, b)))
}

impl Camp {
    pub fn response_of(&self, c: &Colonist) -> Response {
        if c.drafted {
            return Response::Attack;
        }
        let child = c.is_child(self.rt.last_tick.unwrap_or(0));
        // Someone who never fights may still be told to carry on.
        if c.incapable_of_violence() && c.response.unwrap_or(self.response) != Response::Ignore {
            return Response::Flee;
        }
        effective(c.response, self.response, c.guards(), child, traits::stands_ground(&c.traits))
    }

    /// The shelters of colonist `i`: the built huts, the town hall and its own bed.
    pub(crate) fn shelters(&self, i: usize) -> impl Iterator<Item = Pos> + '_ {
        let bed = self.colonists[i].bed.filter(|b| self.rt.beds.contains(b));
        self.workplaces.iter().filter(|h| h.tier > 0).map(|h| h.station).chain(self.hall).chain(bed)
    }

    pub fn set_response(&mut self, id: ColonistId, response: Option<Response>) -> bool {
        let Some(i) = self.index(id) else { return false };
        self.colonists[i].response = response;
        self.stand_down(i);
        true
    }

    pub fn set_default_response(&mut self, response: Response) {
        self.response = response;
        for i in 0..self.colonists.len() {
            if self.colonists[i].response.is_none() {
                self.stand_down(i);
            }
        }
    }

    /// Drops a fight, flight or post so the next tick decides again.
    fn stand_down(&mut self, i: usize) {
        if self.colonists[i].drafted {
            return;
        }
        let kind = self.colonists[i].task.as_ref().map(|t| &t.kind);
        if matches!(kind, Some(TaskKind::Flee | TaskKind::Post | TaskKind::Job(JobKey::Defend { .. }))) {
            self.abort(i);
            self.colonists[i].status = idle();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn own_choice_beats_the_colony_default_and_guards_attack_unless_told() {
        use Response::{Attack, Flee, Ignore};
        assert_eq!(effective(None, Flee, false, false, false), Flee);
        assert_eq!(effective(None, Ignore, false, false, false), Ignore);
        assert_eq!(effective(Some(Attack), Flee, false, false, false), Attack);
        assert_eq!(effective(None, Flee, true, false, false), Attack);
        assert_eq!(effective(Some(Flee), Attack, true, false, false), Flee);
    }

    #[test]
    fn children_flee_and_brawlers_never_do() {
        use Response::{Attack, Flee, Ignore};
        assert_eq!(effective(Some(Attack), Attack, false, true, false), Flee);
        assert_eq!(effective(Some(Flee), Attack, false, false, true), Attack);
        assert_eq!(effective(Some(Ignore), Attack, false, false, true), Ignore);
    }

    #[test]
    fn cornered_fleers_fight_back_and_the_downed_do_nothing() {
        assert_eq!(react(Response::Attack, false, false, false), React::Fight);
        assert_eq!(react(Response::Flee, false, false, false), React::Flee);
        assert_eq!(react(Response::Flee, true, false, false), React::Fight);
        assert_eq!(react(Response::Flee, true, true, false), React::Flee);
        assert_eq!(react(Response::Ignore, true, false, false), React::CarryOn);
        for r in Response::ALL {
            assert_eq!(react(r, true, false, true), React::CarryOn);
        }
    }

    #[test]
    fn refuge_is_the_nearest_shelter_not_past_the_threat() {
        let at = [0.5, 64.0, 0.5];
        let threat = [5.5, 64.0, 0.5];
        assert_eq!(refuge([[8, 64, 0], [-12, 64, 0], [-30, 64, 0]], at, threat), Some([-12, 64, 0]));
        assert_eq!(refuge([[8, 64, 0]], at, threat), None);
    }

    /// One round-by-tick duel: a vanilla zombie (20 hp, 3 damage, a bite a second) against colonists swinging at `pace` ticks for `dmg`.
    fn zombie_fight(colonists: usize, dmg: f32, pace: u64, armour: Option<&crate::core::body_armour::Armour>) -> (bool, usize) {
        use crate::core::{Hit, body::{Body, Rng}, body_armour::apply_hit};
        let mut bodies: Vec<(Body, Rng)> = (0..colonists).map(|n| (Body::new(), Rng::new(7 + n as u64))).collect();
        let hit = Hit { raw: 3.0, fin: 3.0, source: "minecraft:mob_attack".into(), weapon: None, attacker: Some("minecraft:zombie".into()), part: None, ray: None, height: None, aim: None, from: None, struck_as: None };
        let mut zombie = 20.0_f32;
        for tick in 1..=1200u64 {
            if tick % pace == 0 {
                let up = bodies.iter().filter(|(b, _)| b.death().is_none() && !b.capacities().is_downed()).count();
                zombie -= dmg * up as f32;
            }
            if zombie <= 0.0 {
                break;
            }
            if tick % 20 == 0 {
                if let Some((b, r)) = bodies.iter_mut().find(|(b, _)| b.death().is_none() && !b.capacities().is_downed()) {
                    apply_hit(b, r, &hit, armour);
                }
            }
        }
        (zombie <= 0.0, bodies.iter().filter(|(b, _)| b.death().is_some()).count())
    }

    #[test]
    fn three_unarmed_colonists_beat_one_zombie_alive() {
        assert_eq!(zombie_fight(3, 1.0, crate::core::camp::attack_pace(None), None), (true, 0));
    }

    #[test]
    fn one_armed_colonist_beats_one_zombie() {
        let (won, dead) = zombie_fight(1, 6.0, crate::core::camp::attack_pace(Some("minecraft:iron_sword")), None);
        assert!(won && dead == 0);
    }

    #[test]
    fn a_fist_and_a_sword_swing_at_a_players_pace() {
        use crate::core::attack_speed::{Modifier, Operation, pace};
        let from_speed_delta = |amount| pace(&[Modifier { operation: Operation::AddValue, amount }]);
        assert_eq!((pace(&[]), from_speed_delta(-2.4), from_speed_delta(-3.1)), (5, 13, 23));
    }
}
