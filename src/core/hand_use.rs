use super::body::{Body, Kind, Side, State};
use super::camp::Camp;
use super::{ColonistId, Reason, Slot, World};

pub const MIN_HAND_EFFICIENCY: f32 = 0.25;

pub fn threshold(rules: &super::rules::Rules) -> f32 {
    rules.hand_min_efficiency_percent.clamp(0, 100) as f32 / 100.0
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Requirement {
    Single,
    TwoHanded,
    WeaponAndShield,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WorkingHands {
    pub left: bool,
    pub right: bool,
}

impl WorkingHands {
    pub fn main_hand(self) -> Option<Side> {
        if self.right { Some(Side::Right) } else if self.left { Some(Side::Left) } else { None }
    }

    pub fn off_hand(self) -> Option<Side> {
        if self.left && self.right { Some(Side::Left) } else { None }
    }

    pub fn supports(self, requirement: Requirement) -> bool {
        match requirement {
            Requirement::Single => self.left || self.right,
            Requirement::TwoHanded | Requirement::WeaponAndShield => self.left && self.right,
        }
    }
}

pub fn working_hands(body: &Body, min_efficiency: f32) -> WorkingHands {
    fn works(body: &Body, side: Side, min_efficiency: f32) -> bool {
        let Some(arm) = body.find(Kind::Arm, side) else { return false };
        match body.parts[arm].state {
            State::Missing => false,
            State::Fitted { .. } => body.eff(arm) > 0.0 && body.eff(arm) >= min_efficiency,
            State::Natural => {
                let Some(hand) = body.children(arm).into_iter().find(|&i| body.parts[i].kind == Kind::Hand && body.parts[i].side == side) else { return false };
                !body.is_missing(hand) && body.chain(arm) > 0.0 && body.chain(arm) >= min_efficiency
            }
        }
    }
    WorkingHands { left: works(body, Side::Left, min_efficiency), right: works(body, Side::Right, min_efficiency) }
}

/// Whether `hands` can keep an item in `slot`; `two_handed` is a bow or a crossbow.
pub fn can_hold(hands: WorkingHands, slot: Slot, two_handed: bool) -> bool {
    match slot {
        Slot::MainHand => hands.supports(if two_handed { Requirement::TwoHanded } else { Requirement::Single }),
        Slot::OffHand => hands.off_hand().is_some(),
        _ => true,
    }
}

fn check_hold(body: &Body, slot: Slot, two_handed: bool, min_efficiency: f32) -> Result<(), Reason> {
    if can_hold(working_hands(body, min_efficiency), slot, two_handed) { Ok(()) } else { Err(Reason::Refused("no crew hands".into())) }
}

pub fn check_equip(body: &Body, slot: Slot, item: Option<&str>, min_efficiency: f32) -> Result<(), Reason> {
    if item.is_none() { return Ok(()); }
    check_hold(body, slot, false, min_efficiency)
}

pub fn equip(body: &Body, world: &mut dyn World, id: ColonistId, slot: Slot, item: Option<&str>, min_efficiency: f32) -> Result<(), Reason> {
    if let Some(item) = item {
        check_hold(body, slot, super::ranged::is_ranged(&*world, item), min_efficiency)?;
    }
    world.equip(id, slot, item)
}

impl Camp {
    /// #582: what a lost or hurt hand can no longer hold goes to the inventory, else it drops.
    pub(crate) fn release_lost_hands(&mut self, i: usize, w: &mut dyn World) {
        let c = &self.colonists[i];
        let (id, uuid) = (c.id, c.uuid);
        let hands = working_hands(&c.body, threshold(&self.rt.rules));
        if hands.supports(Requirement::TwoHanded) || c.body.is_dead() || self.rt.body_dead.contains(&id) {
            return;
        }
        for (slot, item) in w.equipment(id) {
            // The lights pass made this one from nothing; it is no real item, and that pass takes it away.
            if slot == Slot::OffHand && super::lights::item_light_level(&item) > 0 {
                continue;
            }
            if !can_hold(hands, slot, super::ranged::is_ranged(&*w, &item)) && matches!(w.release_held(id, slot), Ok(true)) {
                self.cancel_draw(uuid);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hands(body: &Body) -> WorkingHands { working_hands(body, MIN_HAND_EFFICIENCY) }

    #[test]
    fn configured_threshold_changes_working_hands() {
        let mut body = Body::new();
        let arm = body.find(Kind::Arm, Side::Right).unwrap();
        body.parts[arm].scar = 0.7;
        let mut rules = super::super::rules::Rules::default();
        assert!(working_hands(&body, threshold(&rules)).right);
        rules.set("hand_min_efficiency_percent", "40").unwrap();
        assert!(!working_hands(&body, threshold(&rules)).right);
        rules.set("hand_min_efficiency_percent", "0").unwrap();
        body.force_state(arm, State::Missing);
        assert!(!working_hands(&body, threshold(&rules)).right);
    }

    #[test]
    fn healthy_and_missing_hands_select_the_usable_side() {
        let mut body = Body::new();
        assert_eq!(hands(&body).main_hand(), Some(Side::Right));
        assert_eq!(hands(&body).off_hand(), Some(Side::Left));
        body.force_state(body.find(Kind::Hand, Side::Right).unwrap(), State::Missing);
        assert_eq!(hands(&body).main_hand(), Some(Side::Left));
        assert_eq!(hands(&body).off_hand(), None);
        assert!(hands(&body).supports(Requirement::Single));
        assert!(!hands(&body).supports(Requirement::TwoHanded));
        assert!(!hands(&body).supports(Requirement::WeaponAndShield));
        body.force_state(body.find(Kind::Arm, Side::Left).unwrap(), State::Missing);
        assert_eq!(hands(&body).main_hand(), None);
        assert!(!hands(&body).supports(Requirement::Single));
    }

    #[test]
    fn injuries_and_threshold_control_whole_arm_efficiency() {
        let mut body = Body::new();
        let arm = body.find(Kind::Arm, Side::Right).unwrap();
        let hand = body.find(Kind::Hand, Side::Right).unwrap();
        body.parts[arm].scar = 0.5;
        body.parts[hand].scar = 0.5;
        assert!(hands(&body).right);
        body.parts[hand].scar = 0.51;
        assert!(!hands(&body).right);
        assert!(working_hands(&body, 0.20).right);
    }

    #[test]
    fn fitted_arm_and_hand_restore_function_at_their_efficiency() {
        let mut body = Body::new();
        let arm = body.find(Kind::Arm, Side::Right).unwrap();
        let hand = body.find(Kind::Hand, Side::Left).unwrap();
        body.force_state(arm, State::Fitted { item: "bionic_arm".into(), efficiency: 0.25 });
        body.force_state(hand, State::Fitted { item: "prosthetic_hand".into(), efficiency: 0.24 });
        assert!(hands(&body).right);
        assert!(!hands(&body).left);
        body.force_state(hand, State::Fitted { item: "bionic_hand".into(), efficiency: 1.25 });
        assert!(hands(&body).supports(Requirement::TwoHanded));
        assert!(hands(&body).supports(Requirement::WeaponAndShield));
    }

    #[test]
    fn absent_hand_part_does_not_count_as_working() {
        let mut body = Body::new();
        let hand = body.find(Kind::Hand, Side::Right).unwrap();
        body.parts[hand].kind = Kind::Foot;
        assert!(!hands(&body).right);
    }

    #[test]
    fn equip_slots_follow_working_hands_and_allow_clearing() {
        let mut body = Body::new();
        body.force_state(body.find(Kind::Arm, Side::Right).unwrap(), State::Missing);
        assert!(check_equip(&body, Slot::MainHand, Some("sword"), MIN_HAND_EFFICIENCY).is_ok());
        assert!(check_equip(&body, Slot::OffHand, Some("shield"), MIN_HAND_EFFICIENCY).is_err());
        assert!(check_equip(&body, Slot::OffHand, None, MIN_HAND_EFFICIENCY).is_ok());
        body.force_state(body.find(Kind::Arm, Side::Left).unwrap(), State::Missing);
        assert!(check_equip(&body, Slot::MainHand, Some("sword"), MIN_HAND_EFFICIENCY).is_err());
        assert!(check_equip(&body, Slot::MainHand, None, MIN_HAND_EFFICIENCY).is_ok());
        assert!(check_equip(&body, Slot::Head, Some("helmet"), MIN_HAND_EFFICIENCY).is_ok());
    }
}
