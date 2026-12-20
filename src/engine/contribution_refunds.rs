use super::state::{with_state, State};
use mod_api::*;

fn key(uuid: u128) -> JavaString { JavaString::from(format!("{uuid:032x}").as_str()) }
fn field() -> JavaString { JavaString::from("contribution_refunds") }
fn held_field() -> JavaString { JavaString::from("contribution_refunds_held") }

pub(super) fn load(data: &Compound, state: &mut State) {
    if let Some(Tag::Compound(raw)) = data.get(&field()) {
        state.contribution_refunds = raw.clone();
    }
    if let Some(Tag::Compound(raw)) = data.get(&held_field()) {
        state.contribution_refunds_held = raw.clone();
        if !raw.is_empty() {
            log::error!("Foundry Settlements: interrupted contribution refunds require manual investigation; their delivery outcome is unknown");
        }
    }
}

pub(super) fn save(data: &mut Compound, state: &State) {
    let mut held = state.contribution_refunds_held.clone();
    for (uuid, entry) in &state.contribution_refunds_in_flight {
        held.insert(key(*uuid), entry.clone());
    }
    data.insert(field(), Tag::Compound(state.contribution_refunds.clone()));
    data.insert(held_field(), Tag::Compound(held));
}

pub(crate) fn pending(uuid: u128) -> bool {
    with_state(|state| state.contribution_refunds.get(&key(uuid)).is_some() || state.contribution_refunds_held.get(&key(uuid)).is_some() || state.contribution_refunds_in_flight.contains_key(&uuid))
}

#[cfg(test)]
fn queue_in(state: &mut State, uuid: u128, raw: Compound) -> Result<(), Compound> {
    if !state.loaded || state.contribution_refunds.get(&key(uuid)).is_some() || state.contribution_refunds_held.get(&key(uuid)).is_some() || state.contribution_refunds_in_flight.contains_key(&uuid) {
        return Err(raw);
    }
    state.contribution_refunds.insert(key(uuid), Tag::Compound(raw));
    state.dirty = true;
    Ok(())
}

fn reserve_in(state: &mut State, uuid: u128, raw: Compound) -> bool {
    if !state.loaded || state.contribution_refunds.get(&key(uuid)).is_some() || state.contribution_refunds_held.get(&key(uuid)).is_some() || state.contribution_refunds_in_flight.contains_key(&uuid) {
        return false;
    }
    state.contribution_refunds_in_flight.insert(uuid, Tag::Compound(raw));
    state.dirty = true;
    true
}

pub(crate) fn reserve(uuid: u128, raw: Compound) -> bool {
    with_state(|state| reserve_in(state, uuid, raw))
}

pub(crate) fn finish_reservation(uuid: u128, delivered: bool) {
    with_state(|state| finish(state, uuid, delivered, false));
}

fn take(state: &mut State, uuid: u128) -> Option<Tag> {
    if state.contribution_refunds_in_flight.contains_key(&uuid) { return None; }
    let raw = state.contribution_refunds.remove(&key(uuid))?;
    state.contribution_refunds_in_flight.insert(uuid, raw.clone());
    Some(raw)
}

fn finish(state: &mut State, uuid: u128, delivered: bool, undecodable: bool) {
    let Some(raw) = state.contribution_refunds_in_flight.remove(&uuid) else { return };
    if delivered {
        state.contribution_refunds_warned.remove(&uuid);
        state.dirty = true;
    } else {
        state.contribution_refunds.insert(key(uuid), raw);
        if undecodable && state.contribution_refunds_warned.insert(uuid) {
            log::error!("Foundry Settlements: contribution refund for {uuid:032x} cannot be decoded; keeping it unchanged");
        }
    }
}

fn deliver<T: Clone>(stack: T, mut send: impl FnMut(T, bool) -> Result<Option<T>, ()>) -> bool {
    let rest = match send(stack.clone(), false) {
        Ok(None) => return true,
        Ok(Some(rest)) => rest,
        Err(()) => stack,
    };
    matches!(send(rest, true), Ok(None))
}

pub(crate) fn retry_player(host: &mut dyn ServerHost, uuid: u128) {
    if !pending(uuid) { return; }
    let Some(player) = host.player(uuid) else { return };
    let Some(entity) = player.body(&*host).map(|body| body.entity()) else { return };
    let Some(level) = player.level(&*host) else { return };
    if entity.is_alive(&*host) != Some(true) || entity.level(&*host) != Some(level) || entity.position(&*host).is_none() { return; }
    let Some(raw) = with_state(|state| take(state, uuid)) else { return };
    let stack = match &raw {
        Tag::Compound(data) => ItemStack::from_nbt(&*host, data).filter(|stack| stack.count() == 1),
        _ => None,
    };
    let Some(stack) = stack else {
        with_state(|state| finish(state, uuid, false, true));
        return;
    };
    let delivered = deliver(stack, |stack, drop| {
        if drop { player.drop_stack(host, stack, false).map_err(|_| ()) }
        else { player.give_stack(host, stack).map_err(|_| ()) }
    });
    with_state(|state| finish(state, uuid, delivered, false));
}

pub(crate) fn retry_all(host: &mut dyn ServerHost) {
    let uuids = with_state(|state| {
        if state.contribution_refunds.is_empty() { return Vec::new(); }
        state.contribution_refunds.iter().filter_map(|(name, _)| {
            name.to_string().ok().and_then(|name| u128::from_str_radix(&name, 16).ok())
        }).collect::<Vec<_>>()
    });
    for uuid in uuids { retry_player(host, uuid); }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry() -> Compound {
        let mut components = Compound::new();
        components.insert(JavaString::from("custom"), Tag::String(JavaString::from("exact")));
        let mut stack = Compound::new();
        stack.insert(JavaString::from("components"), Tag::Compound(components));
        stack.insert(JavaString::from("count"), Tag::Int(1));
        stack
    }

    #[test]
    fn reserved_item_is_saved_but_not_retried_until_finalized() {
        let mut state = State::default();
        state.loaded = true;
        let raw = entry();
        assert!(reserve_in(&mut state, 42, raw.clone()));
        assert!(!reserve_in(&mut state, 42, raw.clone()));
        assert!(take(&mut state, 42).is_none());
        let mut snapshot = Compound::new();
        save(&mut snapshot, &state);
        let mut reloaded = State::default();
        load(&snapshot, &mut reloaded);
        assert!(take(&mut reloaded, 42).is_none());
        assert_eq!(reloaded.contribution_refunds_held.get(&key(42)), Some(&Tag::Compound(raw.clone())));
        reloaded.loaded = true;
        assert!(!reserve_in(&mut reloaded, 42, raw.clone()));
        assert!(reserve_in(&mut reloaded, 44, raw.clone()));
        finish(&mut reloaded, 44, true, false);
        let mut again = Compound::new();
        save(&mut again, &reloaded);
        let mut twice_loaded = State::default();
        load(&again, &mut twice_loaded);
        assert!(take(&mut twice_loaded, 42).is_none());
        assert_eq!(twice_loaded.contribution_refunds_held.get(&key(42)), Some(&Tag::Compound(raw.clone())));
        finish(&mut state, 42, false, false);
        assert_eq!(take(&mut state, 42), Some(Tag::Compound(raw)));
        finish(&mut state, 42, true, false);
        assert!(take(&mut state, 42).is_none());
    }

    #[test]
    fn refused_withdrawal_releases_reservation_without_refund() {
        let mut state = State::default();
        state.loaded = true;
        assert!(reserve_in(&mut state, 43, entry()));
        finish(&mut state, 43, true, false);
        assert!(take(&mut state, 43).is_none());
        assert!(reserve_in(&mut state, 43, entry()));
    }

    #[test]
    fn refused_retry_relogin_and_delivery_once_preserve_exact_raw() {
        let mut state = State::default();
        let original = Tag::Compound(entry());
        state.contribution_refunds.insert(key(7), original.clone());
        assert_eq!(take(&mut state, 7), Some(original.clone()));
        assert!(take(&mut state, 7).is_none());
        finish(&mut state, 7, false, false);
        let mut data = Compound::new();
        save(&mut data, &state);
        let mut reloaded = State::default();
        load(&data, &mut reloaded);
        assert_eq!(take(&mut reloaded, 7), Some(original));
        finish(&mut reloaded, 7, true, false);
        assert!(take(&mut reloaded, 7).is_none());
    }

    #[test]
    fn all_refuse_then_one_retry_succeeds_without_an_extra_send() {
        let original = entry();
        let mut calls = Vec::new();
        assert!(!deliver(original.clone(), |stack, drop| {
            calls.push((stack, drop));
            Err(())
        }));
        assert_eq!(calls, vec![(original.clone(), false), (original.clone(), true)]);
        calls.clear();
        assert!(deliver(original.clone(), |stack, drop| {
            calls.push((stack, drop));
            Ok(None)
        }));
        assert_eq!(calls, vec![(original, false)]);
    }

    #[test]
    fn failed_delivery_keeps_one_exact_component_stack_across_save() {
        let mut state = State::default();
        state.loaded = true;
        let original = entry();
        assert!(queue_in(&mut state, 0x294201, original.clone()).is_ok());
        assert!(queue_in(&mut state, 0x294201, original.clone()).is_err());
        let raw = take(&mut state, 0x294201).unwrap();
        let mut in_flight = Compound::new();
        save(&mut in_flight, &state);
        let mut calls = 0;
        assert!(!deliver(raw.clone(), |stack, drop| {
            calls += 1;
            assert_eq!(stack, Tag::Compound(original.clone()));
            if drop { Err(()) } else { Ok(Some(stack)) }
        }));
        assert_eq!(calls, 2);
        finish(&mut state, 0x294201, false, false);
        let mut saved = Compound::new();
        save(&mut saved, &state);
        let mut held = State::default();
        load(&in_flight, &mut held);
        assert!(take(&mut held, 0x294201).is_none());
        assert_eq!(held.contribution_refunds_held.get(&key(0x294201)), Some(&Tag::Compound(original.clone())));
        let mut loaded = State::default();
        load(&saved, &mut loaded);
        let payable = take(&mut loaded, 0x294201).unwrap();
        let mut deliveries = 0;
        let delivered = deliver(payable, |stack, drop| {
            assert!(!drop);
            assert_eq!(stack, Tag::Compound(original.clone()));
            deliveries += 1;
            Ok(None)
        });
        assert_eq!(deliveries, 1);
        finish(&mut loaded, 0x294201, delivered, false);
        assert!(take(&mut loaded, 0x294201).is_none());
    }

    #[test]
    fn only_one_record_per_player_including_while_delivering() {
        let mut state = State::default();
        assert!(queue_in(&mut state, 1, entry()).is_err());
        state.loaded = true;
        assert!(queue_in(&mut state, 1, entry()).is_ok());
        assert!(queue_in(&mut state, 1, entry()).is_err());
        assert!(take(&mut state, 1).is_some());
        assert!(queue_in(&mut state, 1, entry()).is_err());
        finish(&mut state, 1, true, false);
        assert!(queue_in(&mut state, 1, entry()).is_ok());
    }

    #[test]
    fn in_flight_is_saved_and_undecodable_stays_raw() {
        let mut state = State::default();
        state.contribution_refunds.insert(key(8), Tag::Int(9));
        assert_eq!(take(&mut state, 8), Some(Tag::Int(9)));
        let mut data = Compound::new();
        save(&mut data, &state);
        let mut reloaded = State::default();
        load(&data, &mut reloaded);
        assert!(take(&mut reloaded, 8).is_none());
        assert_eq!(reloaded.contribution_refunds_held.get(&key(8)), Some(&Tag::Int(9)));
        reloaded.contribution_refunds_held.remove(&key(8));
        reloaded.contribution_refunds.insert(key(8), Tag::Int(9));
        assert_eq!(take(&mut reloaded, 8), Some(Tag::Int(9)));
        finish(&mut reloaded, 8, false, true);
        assert_eq!(take(&mut reloaded, 8), Some(Tag::Int(9)));
        finish(&mut reloaded, 8, false, true);
        assert_eq!(reloaded.contribution_refunds_warned.len(), 1);
    }
}
