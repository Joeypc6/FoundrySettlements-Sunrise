//! Debug `/foundry body set|heal`: puts a colonist's part in a named state the way surgery or loss would, so the
//! look (`Look.limbs`), `can_wear` and `strip_unwearable` react. Pure.

use super::bionics::{self, Tier};
use super::body::{Body, Damage, Kind, Rest, Rng, Side, State};

/// A state the command can set.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Want {
    Missing,
    Natural,
    Fitted(Tier),
}

/// Part names: a kind's name, optionally `right_` or `left_` in front (no prefix: every side).
pub fn parse_part(word: &str) -> Option<(Kind, Option<Side>)> {
    let w = word.to_lowercase();
    let (side, name) = if let Some(r) = w.strip_prefix("right_") {
        (Some(Side::Right), r.to_owned())
    } else if let Some(r) = w.strip_prefix("left_") {
        (Some(Side::Left), r.to_owned())
    } else {
        (None, w)
    };
    ALL.iter().copied().find(|k| format!("{k:?}").to_lowercase() == name).map(|k| (k, side))
}

const ALL: [Kind; 20] = [
    Kind::Head, Kind::Brain, Kind::Eye, Kind::Ear, Kind::Jaw, Kind::Torso, Kind::Heart, Kind::Lung, Kind::Liver, Kind::Kidney, Kind::Stomach,
    Kind::Spine, Kind::Arm, Kind::Hand, Kind::Finger, Kind::Leg, Kind::Foot, Kind::Toe, Kind::Nose, Kind::Neck,
];

/// `Err` carries the reason.
pub fn parse_state(word: &str) -> Result<Want, &'static str> {
    match word.to_lowercase().as_str() {
        "missing" => Ok(Want::Missing),
        "natural" => Ok(Want::Natural),
        "peg" | "wooden" => Ok(Want::Fitted(Tier::Wooden)),
        "simple" => Ok(Want::Fitted(Tier::Simple)),
        "bionic" => Ok(Want::Fitted(Tier::Bionic)),
        "advanced" => Ok(Want::Fitted(Tier::Advanced)),
        "relic" => Ok(Want::Fitted(Tier::Relic)),
        _ => Err("unknown state"),
    }
}

/// Sets every matching part; returns how many changed, or why not.
pub fn set(body: &mut Body, kind: Kind, side: Option<Side>, want: Want) -> Result<usize, String> {
    let idx: Vec<usize> = body.all(kind).into_iter().filter(|&i| side.is_none_or(|s| body.parts[i].side == s)).collect();
    if idx.is_empty() {
        return Err("no such part".to_owned());
    }
    let state = match want {
        Want::Missing => State::Missing,
        Want::Natural => State::Natural,
        Want::Fitted(t) => match bionics::DEFS.iter().find(|d| d.slot == kind && d.tier == t).and_then(|d| Some((d.id, bionics::efficiency_of(d.id)?))) {
            Some((id, efficiency)) => State::Fitted { item: id.to_owned(), efficiency },
            None => return Err(format!("no {t:?} {kind:?} exists")),
        },
    };
    for &i in &idx {
        body.force_state(i, state.clone());
    }
    Ok(idx.len())
}

/// Wounds the named part (every side with no `side`) for `amount` hit points of `damage`: the way a part is
/// aimed at for a test, where a real hit picks a part by coverage. Returns how many parts took it.
pub fn hit_part(body: &mut Body, kind: Kind, side: Option<Side>, damage: Damage, amount: f32) -> Result<usize, String> {
    let idx: Vec<usize> = body.all(kind).into_iter().filter(|&i| side.is_none_or(|s| body.parts[i].side == s) && !body.is_missing(i)).collect();
    if idx.is_empty() {
        return Err("no such part".to_owned());
    }
    for &i in &idx {
        body.hurt(i, amount, damage);
    }
    Ok(idx.len())
}

/// Puts the body down without killing it: cuts the legs, then the arms, feet, hands and the torso, each to one hit
/// point short of destroyed (they bleed and hurt, none is lost), until the colonist is down. Never the head, the
/// brain or the heart. Returns whether the body is down now.
pub fn down(body: &mut Body) -> bool {
    use super::downed::status;
    for kind in [Kind::Leg, Kind::Arm, Kind::Foot, Kind::Hand, Kind::Torso] {
        if status(body).is {
            break;
        }
        for i in body.all(kind) {
            let left = body.parts[i].hp();
            if !body.is_missing(i) && matches!(body.parts[i].state, State::Natural) && left > 1.0 {
                body.hurt(i, left - 1.0, Damage::Cut);
            }
        }
    }
    status(body).is && body.death().is_none()
}

/// Lets `hours` pass for one body, an hour at a time, moving about; stops when it dies.
pub fn age(body: &mut Body, rng: &mut Rng, hours: u32) {
    for _ in 0..hours {
        if body.death().is_some() {
            break;
        }
        body.tick(rng, 1.0, Rest::Active);
    }
}

/// Restores every natural part: states, wounds and blood.
pub fn heal(body: &mut Body) {
    body.ensure_neck();
    let fresh = Body::new();
    if fresh.parts.len() == body.parts.len() {
        for (p, f) in body.parts.iter_mut().zip(fresh.parts) {
            p.state = f.state;
            p.injuries.clear();
            p.scar = 0.0;
            p.scar_marks = 0;
        }
    }
    body.blood = 1.0;
}

impl super::camp::Camp {
    /// Debug (op): puts a part of colonist `i` in a state; the camp reads it at once (a fitted leg stands
    /// them up).
    pub fn debug_set_part(&mut self, i: usize, w: &mut dyn super::World, kind: Kind, side: Option<Side>, want: Want, now: u64) -> Result<usize, String> {
        let n = set(&mut self.colonists[i].body, kind, side, want)?;
        self.strip_unwearable(i, w);
        self.sync_body(i, w, now);
        Ok(n)
    }

    /// Debug (op): gives colonist `i` every natural part back, read at once.
    pub fn debug_heal_body(&mut self, i: usize, w: &mut dyn super::World, now: u64) {
        heal(&mut self.colonists[i].body);
        self.sync_body(i, w, now);
    }

    /// Debug (op): `hours` of bleeding, clotting and healing for colonist `i` alone, at once.
    pub fn debug_age_body(&mut self, i: usize, w: &mut dyn super::World, hours: u32, now: u64) {
        let c = &mut self.colonists[i];
        age(&mut c.body, &mut c.body_rng, hours);
        self.sync_body(i, w, now);
    }

    /// Debug (op): a non-lethal downing of colonist `i` (see [`down`]); the camp reads the new state at once.
    pub fn debug_down(&mut self, i: usize, w: &mut dyn super::World, now: u64) -> bool {
        let downed = down(&mut self.colonists[i].body);
        self.sync_body(i, w, now);
        downed
    }

    /// Debug (op): wounds a named part of colonist `i`; the camp reads the new state at once. Death is possible, as
    /// for any hit: a head or brain hit of enough hit points kills.
    pub fn debug_hit_part(&mut self, i: usize, w: &mut dyn super::World, damage: Damage, amount: f32, kind: Kind, side: Option<Side>, now: u64) -> Result<usize, String> {
        let n = hit_part(&mut self.colonists[i].body, kind, side, damage, amount)?;
        self.sync_body(i, w, now);
        Ok(n)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn down_puts_the_body_down_alive_and_bleeding_never_touching_the_head_brain_or_heart() {
        let mut b = Body::new();
        assert!(down(&mut b));
        assert!(b.death().is_none(), "{:?}", b.death());
        assert!(crate::core::downed::status(&b).is);
        assert!(b.bleed_rate() > 0.0, "the cuts bleed");
        for kind in [Kind::Head, Kind::Brain, Kind::Heart, Kind::Neck] {
            assert!(b.all(kind).iter().all(|&i| b.parts[i].injuries.is_empty()), "{kind:?} untouched");
        }
        // Nothing is lost: every limb is still there.
        assert!(b.all(Kind::Leg).iter().chain(b.all(Kind::Arm).iter()).all(|&i| !b.is_missing(i)));
        // Twice over still alive.
        assert!(down(&mut b) && b.death().is_none());
    }

    #[test]
    fn down_works_on_a_body_missing_its_legs_or_already_hurt() {
        let mut b = Body::new();
        assert_eq!(set(&mut b, Kind::Leg, None, Want::Missing), Ok(2));
        assert!(down(&mut b), "no legs: down already, or downed by the arms");
        assert!(b.death().is_none());
    }

    #[test]
    fn hit_part_aims_where_told_and_a_brain_hit_can_kill() {
        let mut b = Body::new();
        assert_eq!(hit_part(&mut b, Kind::Leg, Some(Side::Left), Damage::Cut, 5.0), Ok(1));
        let left = b.all(Kind::Leg).into_iter().find(|&i| b.parts[i].side == Side::Left).unwrap();
        let right = b.all(Kind::Leg).into_iter().find(|&i| b.parts[i].side == Side::Right).unwrap();
        assert!(!b.parts[left].injuries.is_empty() && b.parts[right].injuries.is_empty());
        // The colony sim's rule: a cut of 40 on a 25-hp head destroys it. The command's random pick can land there.
        assert_eq!(hit_part(&mut b, Kind::Head, None, Damage::Cut, 40.0), Ok(1));
        assert_eq!(b.death(), Some(crate::core::body::Death::Brain));
    }

    use crate::core::body_look::can_wear;
    use crate::core::Slot;

    #[test]
    fn words_map_to_parts_and_states() {
        assert_eq!(parse_part("right_arm"), Some((Kind::Arm, Some(Side::Right))));
        assert_eq!(parse_part("nose"), Some((Kind::Nose, None)));
        assert_eq!(parse_part("neck"), Some((Kind::Neck, None)));
        assert_eq!(parse_part("left_eye"), Some((Kind::Eye, Some(Side::Left))));
        assert_eq!(parse_part("tail"), None);
        assert_eq!(parse_state("peg"), Ok(Want::Fitted(Tier::Wooden)));
        assert_eq!(parse_state("wooden"), Ok(Want::Fitted(Tier::Wooden)));
        assert_eq!(parse_state("relic"), Ok(Want::Fitted(Tier::Relic)));
        assert_eq!(parse_state("missing"), Ok(Want::Missing));
    }

    #[test]
    fn skill_set_reads_back_and_clamps() {
        use crate::core::{camp::Camp, Work};
        let mut camp = Camp::new(7, "Test", [0, 64, 0]);
        let id = camp.recruit(100, "Doc", 0).unwrap();
        let i = camp.index(id).unwrap();
        assert_eq!(Work::parse("tinkering"), None);
        assert_eq!(Work::parse("medicine"), Some(Work::Doctor));
        let w = Work::parse("doctor").unwrap();
        assert_eq!(camp.colonists[i].set_skill(w, 8), 8);
        assert_eq!(camp.colonists[i].skill(Work::Doctor), 8);
        assert_eq!(camp.colonists[i].set_skill(w, 99), 10);
        assert_eq!(camp.colonists[i].set_skill(w, -5), 1);
        assert_eq!(camp.colonists[i].skill(Work::Doctor), 1);
    }

    #[test]
    fn setting_changes_the_look_and_wear_then_heal_restores() {
        let mut b = Body::new();
        assert_eq!(set(&mut b, Kind::Leg, None, Want::Missing), Ok(2));
        assert!(!can_wear(&b, Slot::Legs));
        assert!(crate::core::body_look::limb_states(&b) != Default::default());
        assert_eq!(set(&mut b, Kind::Leg, Some(Side::Left), Want::Fitted(Tier::Bionic)), Ok(1));
        assert!(can_wear(&b, Slot::Legs));
        assert!(set(&mut b, Kind::Jaw, None, Want::Fitted(Tier::Bionic)).is_err());
        assert_eq!(set(&mut b, Kind::Nose, None, Want::Missing), Ok(1));
        heal(&mut b);
        assert!(can_wear(&b, Slot::Feet));
        assert!(crate::core::body_look::limb_states(&b).is_natural());
        assert!(b.is_unhurt());
    }
}
