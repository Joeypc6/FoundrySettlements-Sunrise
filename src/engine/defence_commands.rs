//! `/foundry defence` and `/foundry mortar`: the settlement's devices, and where its mortars fire.

use super::commands::{Answer, player_of};
use super::state::{State, with_state};
use super::{camp_of, lang};
use crate::core::camp::Camp;
use crate::core::defences;
use crate::core::mortars::{self, MAX_RANGE, MIN_RANGE, MortarOrder, OrderRefusal, Shell};
use crate::core::permissions::Action;
use crate::core::{Line, Pos, line::coords};
use crate::line;
use mod_api::*;

pub(super) enum Order<'a> {
    List,
    Fire { at: Pos, rounds: u32, shell: Option<&'a str> },
    /// Look for targets again.
    Auto,
    Hold,
}

pub(super) fn run(host: &mut dyn ServerHost, source: &CommandSource, order: Order) -> Answer {
    let player = player_of(source)?;
    let at = player.body(&*host).and_then(|b| b.entity().position(&*host));
    let line = with_state(|state| answer(state, player.uuid(), at, order));
    let _ = host.commands().feedback(lang::text(&line), false);
    Ok(1)
}

fn answer(state: &mut State, who: u128, at: Option<[f64; 3]>, order: Order) -> Line {
    let Some(i) = camp_of(state, who, at) else { return line!("message.foundry_settlements.no_camp", "You have no camp.") };
    let camp = &mut state.camps[i];
    if matches!(order, Order::List) {
        return list(camp);
    }
    if !camp.can(who, Action::ManageDefences) {
        return line!("message.foundry_settlements.defence_denied", "Your rank may not command the defences.");
    }
    state.dirty = true;
    match order {
        Order::Auto | Order::Hold => {
            camp.defences.order = None;
            camp.defences.hold = matches!(order, Order::Hold);
            (camp.rt.defences.mortar_target, camp.rt.defences.on_order) = (None, false);
            if camp.defences.hold {
                line!("message.foundry_settlements.mortar_hold", "The mortars hold their fire.")
            } else {
                line!("message.foundry_settlements.mortar_auto", "The mortars look for siege camps and raiders by themselves.")
            }
        }
        Order::List => list(camp),
        Order::Fire { at, rounds, shell } => {
            let shell = match shell.map(|s| (s, Shell::parse(s))) {
                Some((_, None)) => return line!("message.foundry_settlements.mortar_shells", "The shells are blast, flame, pulse and starfall."),
                Some((_, known)) => known,
                None => None,
            };
            match mortars::order(&mut state.camps, i, MortarOrder { at, rounds, shell }) {
                Ok(()) => line!("message.foundry_settlements.mortar_ordered", "The mortars fire %s shells at %s.", rounds, coords(at)),
                Err(OrderRefusal::Protected) => line!("message.foundry_settlements.mortar_protected", "That is the land of a settlement you are not at war with."),
                Err(OrderRefusal::OutOfRange) => line!("message.foundry_settlements.mortar_range", "No mortar reaches it: they fire %s to %s blocks far.", MIN_RANGE as u32, MAX_RANGE as u32),
            }
        }
    }
}

fn list(camp: &Camp) -> Line {
    let d = &camp.defences;
    let armed = d.traps.iter().filter(|t| t.armed).count();
    let ready = d.turrets.iter().filter(|t| t.on && t.ammo > 0 && camp.working_turret(t.pos) && camp.rt.defences.powered.contains(&t.pos)).count();
    line!(
        "message.foundry_settlements.defence_list",
        "Traps armed: %s of %s. Turrets ready: %s of %s. Mortars: %s. Devices: %s of %s.",
        armed, d.traps.len(), ready, d.turrets.len(), d.mortars.len(), d.len(), defences::MAX_DEVICES
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::defences::Device;
    use crate::core::permissions::Rank;

    fn state() -> State {
        let mut state = State::default();
        let mut camp = Camp::new(1, "Ashford", [0, 64, 0]);
        camp.defences.track([0, 64, 0], Device::Mortar);
        camp.permissions.set_rank(2, Rank::Member);
        state.camps.push(camp);
        state
    }

    #[test]
    fn only_a_rank_that_manages_defences_aims_the_mortars() {
        let mut s = state();
        let fire = || Order::Fire { at: [40, 64, 0], rounds: 2, shell: Some("flame") };
        assert_eq!(answer(&mut s, 9, None, fire()).key, "message.foundry_settlements.no_camp");
        for order in [fire(), Order::Auto, Order::Hold] {
            assert_eq!(answer(&mut s, 2, None, order).key, "message.foundry_settlements.defence_denied");
        }
        assert_eq!(answer(&mut s, 2, None, Order::List).key, "message.foundry_settlements.defence_list");
        assert!(!s.camps[0].defences.hold);
        assert_eq!(s.camps[0].defences.order, None);
        assert_eq!(answer(&mut s, 1, None, fire()).key, "message.foundry_settlements.mortar_ordered");
        assert_eq!(s.camps[0].defences.order, Some(MortarOrder { at: [40, 64, 0], rounds: 2, shell: Some(Shell::Flame) }));
        assert_eq!(answer(&mut s, 1, None, Order::Hold).key, "message.foundry_settlements.mortar_hold");
        assert!(s.camps[0].defences.hold && s.camps[0].defences.order.is_none());
        assert_eq!(answer(&mut s, 1, None, Order::Fire { at: [2, 64, 0], rounds: 1, shell: None }).key, "message.foundry_settlements.mortar_range");
        assert_eq!(answer(&mut s, 1, None, Order::Fire { at: [40, 64, 0], rounds: 1, shell: Some("cheese") }).key, "message.foundry_settlements.mortar_shells");
    }

    #[test]
    fn a_member_may_look_at_a_mortar_but_not_switch_it() {
        use crate::engine::defences::click;
        use crate::engine::state::with_state;
        const OWNER: u128 = 0xDEF_851;
        const MEMBER: u128 = 0xDEF_852;
        let pos = [70_000, 64, 70_000];
        with_state(|s| {
            let mut camp = Camp::new(OWNER, "Farhold", pos);
            camp.defences.track(pos, Device::Mortar);
            camp.permissions.set_rank(MEMBER, Rank::Member);
            s.camps.push(camp);
        });
        let key = |who, sneaking| click(who, pos, Device::Mortar, sneaking, 0).unwrap().key;
        let on = || with_state(|s| s.camps.iter().find(|c| c.owner == OWNER).unwrap().defences.mortars[0].on);
        assert_ne!(key(MEMBER, false), "message.foundry_settlements.defence_denied");
        assert_eq!(key(MEMBER, true), "message.foundry_settlements.defence_denied");
        assert!(on());
        assert_eq!(key(OWNER, true), "message.foundry_settlements.defence_off");
        assert!(!on());
        with_state(|s| s.camps.retain(|c| c.owner != OWNER));
    }
}
