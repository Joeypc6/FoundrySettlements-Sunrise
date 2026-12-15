use super::state::{Cargo, State};
use mod_api::*;

fn field(name: &str) -> JavaString { JavaString::from(name) }
fn record_key(actor: u128, id: u64) -> JavaString { field(&format!("{actor:032x}:{id:016x}")) }
fn parse_key(key: &JavaString) -> Option<(u128, u64)> {
    let key = key.to_string().ok()?;
    let (actor, id) = key.split_once(':')?;
    if actor.len() != 32 || id.len() != 16 { return None; }
    let (actor, id) = (u128::from_str_radix(actor, 16).ok()?, u64::from_str_radix(id, 16).ok()?);
    if record_key(actor, id) != field(&key) { return None; }
    Some((actor, id))
}

fn encodable(tag: &Tag) -> bool {
    Vec::<u8>::try_from(tag).ok().and_then(|bytes| Tag::try_from(bytes).ok()).as_ref() == Some(tag)
}

fn same(a: &ItemStack, b: &ItemStack) -> bool {
    a.count() == b.count() && ItemResource::of(a).matches(b)
}

fn encode(host: &dyn Host, stack: &ItemStack) -> Option<Compound> {
    let raw = stack.to_nbt(host)?;
    if !encodable(&Tag::Compound(raw.clone())) || !same(stack, &ItemStack::from_nbt(host, &raw)?) { return None; }
    Some(raw)
}

pub(crate) struct Prepared { stacks: Vec<ItemStack>, slot: usize, record: Compound }

impl Prepared {
    pub(crate) fn set_requester(&mut self, requester: u128) {
        self.record.insert(field("requester"), Tag::String(field(&format!("{requester:032x}"))));
    }
}

pub(crate) fn prepare(host: &dyn Host, stacks: &[ItemStack], slot: usize) -> Option<Prepared> {
    prepare_with(stacks, slot, |stack| encode(host, stack))
}

fn prepare_with(stacks: &[ItemStack], slot: usize, mut encode_stack: impl FnMut(&ItemStack) -> Option<Compound>) -> Option<Prepared> {
    if slot >= Cargo::SLOTS { return None; }
    let selected = stacks.get(slot)?;
    if selected.count() == 0 { return None; }
    let one = ItemResource::of(selected).to_stack(1)?;
    let original = encode_stack(selected)?;
    let one_raw = encode_stack(&one)?;
    let remaining = if selected.count() > 1 {
        Some(ItemResource::of(selected).to_stack(selected.count() - 1)?)
    } else { None };
    let remaining_raw = match &remaining { Some(stack) => Some(encode_stack(stack)?), None => None };
    let mut cargo = Vec::with_capacity(stacks.len());
    for stack in stacks { cargo.push(Tag::Compound(encode_stack(stack)?)); }
    let cargo_tag = Tag::List(cargo);
    let mut wrapper = Compound::new();
    wrapper.insert(field("cargo"), cargo_tag);
    wrapper.insert(field("selected"), Tag::Compound(original));
    wrapper.insert(field("one"), Tag::Compound(one_raw));
    wrapper.insert(field("slot"), Tag::Int(i32::try_from(slot).ok()?));
    if let Some(raw) = remaining_raw { wrapper.insert(field("remaining"), Tag::Compound(raw)); }
    wrapper.insert(field("status"), Tag::Byte(0));
    if !encodable(&Tag::Compound(wrapper.clone())) { return None; }
    Some(Prepared { stacks: stacks.to_vec(), slot, record: wrapper })
}

pub(crate) fn reserve_in(state: &mut State, actor: u128, slot: usize, prepared: &Prepared) -> Option<(u64, ItemStack)> {
    if !state.loaded || slot != prepared.slot { return None; }
    let current = &state.cargo.get(&actor)?.stacks;
    if current.len() != prepared.stacks.len() || !current.iter().zip(&prepared.stacks).all(|(a,b)| same(a,b)) { return None; }
    let records = match &state.actor_reservations {
        None => None,
        Some(Tag::Compound(records)) => Some(records),
        _ => return None,
    };
    let mut max_id = match &state.actor_reservations_sequence {
        None => 0,
        Some(Tag::Long(n)) if *n >= 0 => *n as u64,
        _ => return None,
    };
    if let Some(records) = records {
        for (key, _) in records.iter() { max_id = max_id.max(parse_key(key)?.1); }
    }
    let id = max_id.checked_add(1).filter(|id| *id <= i64::MAX as u64)?;
    let key = record_key(actor, id);
    let mut records = records.cloned().unwrap_or_default();
    records.insert(key, Tag::Compound(prepared.record.clone()));
    if !encodable(&Tag::Compound(records.clone())) { return None; }
    let one = state.cargo.get_mut(&actor)?.take_exact_slot(slot, &prepared.stacks[slot])?;
    state.actor_reservations = Some(Tag::Compound(records));
    state.actor_reservations_sequence = Some(Tag::Long(id as i64));
    state.actor_reservations_active.insert((actor, id));
    state.dirty = true;
    Some((id, one))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Outcome { Accepted, Refused, Ambiguous }

pub(crate) fn finish_in(state: &mut State, actor: u128, id: u64, outcome: Outcome) -> bool {
    if !state.actor_reservations_active.contains(&(actor, id)) { return false; }
    let Some(Tag::Compound(records)) = state.actor_reservations.as_mut() else { return false };
    let key = record_key(actor, id);
    let Some(Tag::Compound(raw)) = records.get(&key) else { return false };
    if raw.get(&field("status")) != Some(&Tag::Byte(0)) { return false; }
    match outcome {
        Outcome::Accepted => { records.remove(&key); }
        Outcome::Refused => {
            let mut raw = raw.clone();
            raw.insert(field("status"), Tag::Byte(1));
            records.insert(key, Tag::Compound(raw));
        }
        Outcome::Ambiguous => {},
    }
    state.actor_reservations_active.remove(&(actor, id));
    state.dirty = true;
    true
}

pub(crate) fn claim_candidates(state: &State, after: Option<(u128,u64)>, limit: usize) -> Vec<(u128,u64,Tag)> {
    let Some(Tag::Compound(records)) = &state.actor_reservations else { return Vec::new() };
    let mut candidates: Vec<_> = records.iter().filter_map(|(key, raw)| {
        let (actor, id) = parse_key(key)?;
        let Tag::Compound(record) = raw else { return None };
        if record.get(&field("status")) != Some(&Tag::Byte(1)) { return None; }
        Some((actor, id, raw.clone()))
    }).collect();
    candidates.sort_by_key(|(actor,id,_)| (*actor,*id));
    let start = after.map_or(0, |cursor| candidates.partition_point(|(actor,id,_)| (*actor,*id) <= cursor));
    let count = limit.min(candidates.len());
    if candidates.is_empty() { return candidates; }
    (0..count).map(|i| candidates[(start + i) % candidates.len()].clone()).collect()
}

pub(crate) struct Claim { raw: Tag, one: ItemStack, limit: u32 }

pub(crate) fn prepare_claim(host: &dyn Host, raw: &Tag) -> Option<Claim> {
    let Tag::Compound(record) = raw else { return None };
    if record.get(&field("status")) != Some(&Tag::Byte(1)) { return None; }
    let Tag::Compound(one_raw) = record.get(&field("one"))? else { return None };
    let one = ItemStack::from_nbt(host, one_raw)?;
    if one.count() != 1 || encode(host, &one).as_ref() != Some(one_raw) { return None; }
    let Tag::Compound(selected_raw) = record.get(&field("selected"))? else { return None };
    let selected = ItemStack::from_nbt(host, selected_raw)?;
    if selected.count() == 0 || !ItemResource::of(&selected).matches(&one) || encode(host, &selected).as_ref() != Some(selected_raw) { return None; }
    let Tag::Int(slot) = record.get(&field("slot"))? else { return None };
    let slot = usize::try_from(*slot).ok()?;
    if slot >= Cargo::SLOTS { return None; }
    let Tag::List(cargo) = record.get(&field("cargo"))? else { return None };
    if cargo.get(slot) != Some(&Tag::Compound(selected_raw.clone())) { return None; }
    for entry in cargo {
        let Tag::Compound(stack_raw) = entry else { return None };
        let stack = ItemStack::from_nbt(host, stack_raw)?;
        if stack.count() == 0 || encode(host, &stack).as_ref() != Some(stack_raw) { return None; }
    }
    match (selected.count(), record.get(&field("remaining"))) {
        (1, None) => {},
        (count, Some(Tag::Compound(remaining_raw))) if count > 1 => {
            let remaining = ItemStack::from_nbt(host, remaining_raw)?;
            if remaining.count() != count - 1 || !ItemResource::of(&selected).matches(&remaining) || encode(host, &remaining).as_ref() != Some(remaining_raw) { return None; }
        }
        _ => return None,
    }
    let limit = match ItemResource::of(&one).value(host, &ComponentId::new("minecraft:max_stack_size")?) {
        Some(Tag::Int(n)) => u32::try_from(n).ok()?,
        _ => return None,
    };
    if limit == 0 { return None; }
    Some(Claim { raw: raw.clone(), one, limit })
}

fn refused_record(state: &State, actor: u128, id: u64) -> Option<Tag> {
    let Some(Tag::Compound(records)) = &state.actor_reservations else { return None };
    let key = record_key(actor, id);
    let Tag::Compound(record) = records.get(&key)? else { return None };
    (record.get(&field("status")) == Some(&Tag::Byte(1))).then(|| Tag::Compound(record.clone()))
}

pub(crate) fn refund(host: &mut dyn ServerHost, actor: u128, id: u64) {
    let raw = super::state::with_state(|state| {
        persist_refusal(state, actor, id, |state| super::state::persist(host, state))
    });
    if let Some(claim) = raw.and_then(|raw| prepare_claim(host, &raw)) {
        recover(host, actor, id, &claim);
    }
}

fn persist_refusal(state: &mut State, actor: u128, id: u64, mut persist: impl FnMut(&mut State) -> bool) -> Option<Tag> {
    if !finish_in(state, actor, id, Outcome::Refused) { return None; }
    if !persist(state) && !persist(state) { return None; }
    refused_record(state, actor, id)
}

pub(crate) fn recover(host: &mut dyn ServerHost, actor: u128, id: u64, claim: &Claim) -> bool {
    recover_with(host, actor, id, claim, super::state::persist)
}

fn recover_with(
    host: &mut dyn ServerHost,
    actor: u128,
    id: u64,
    claim: &Claim,
    mut persist: impl FnMut(&mut dyn ServerHost, &mut State) -> bool,
) -> bool {
    use super::state::with_state;
    let key = record_key(actor, id);
    let cargo = with_state(|state| {
        if refused_record(state, actor, id).as_ref() != Some(&claim.raw) || (state.dirty && !persist(host, state)) {
            return Some(false);
        }
        let previous_stacks = state.cargo.get(&actor).map(|cargo| cargo.stacks.clone());
        if !claim_in(state, actor, id, claim) { return None; }
        if persist(host, state) { return Some(true); }
        if let Some(stacks) = previous_stacks {
            state.cargo.get_mut(&actor).unwrap().stacks = stacks;
        } else {
            state.cargo.remove(&actor);
        }
        restore_refusal(state, &key, claim);
        Some(false)
    });
    if let Some(result) = cargo { return result; }

    let Tag::Compound(record) = &claim.raw else { return false };
    let Some(Tag::String(requester)) = record.get(&field("requester")) else { return false };
    let Some(requester) = requester.to_string().ok().and_then(|s| u128::from_str_radix(&s, 16).ok()) else { return false };
    let Some(player) = host.player(requester) else { return false };
    if !host.transaction_matches(None) { return false; }

    // A world drop can be vetoed at outer commit. Inventory insertion and the attachment can abort together.
    let resource = ItemResource::of(&claim.one);
    let mut removed = false;
    let committed = host.with_transaction_scope(&mut |host, tx| {
        let absent = with_state(|state| {
            !state.camps.iter().any(|camp| camp.by_uuid(actor).is_some())
                && refused_record(state, actor, id).as_ref() == Some(&claim.raw)
        });
        if !absent { return false; }
        let destination = player.with_inventory(host, |inventory| {
            (0..36).find_map(|slot| match inventory.get(slot) {
                None => Some((slot, 0)),
                Some(view) if view.count() < claim.limit && view.project().is_some_and(|stack| resource.matches(&stack)) => Some((slot, view.count())),
                _ => None,
            })
        }).flatten();
        let Some((slot, before)) = destination else { return false };
        let place = ItemPlace::PlayerSlot { player: requester, slot: slot as i32 };
        if !matches!(place.insert(host, tx, &resource, 1), Ok(1)) { return false; }
        let resident = player.with_inventory(host, |inventory| {
            inventory.get(slot).is_some_and(|view| {
                view.count() == before + 1 && view.project().is_some_and(|stack| resource.matches(&stack))
            })
        });
        if resident != Some(true) { return false; }
        with_state(|state| {
            if refused_record(state, actor, id).as_ref() != Some(&claim.raw) { return false; }
            let Some(Tag::Compound(records)) = state.actor_reservations.as_mut() else { return false };
            records.remove(&key);
            removed = true;
            state.dirty = true;
            persist(host, state)
        })
    });
    if matches!(committed, Ok(true)) { return true; }
    if removed {
        with_state(|state| restore_refusal(state, &key, claim));
    }
    false
}

fn restore_refusal(state: &mut State, key: &JavaString, claim: &Claim) {
    let Some(Tag::Compound(records)) = state.actor_reservations.as_mut() else { return };
    records.insert(key.clone(), claim.raw.clone());
    state.dirty = true;
}

pub(crate) fn claim_in(state: &mut State, actor: u128, id: u64, claim: &Claim) -> bool {
    if state.camps.iter().flat_map(|camp| &camp.colonists).filter(|colonist| colonist.uuid == actor).take(2).count() != 1 { return false; }
    let Some(Tag::Compound(records)) = &state.actor_reservations else { return false };
    if records.get(&record_key(actor,id)) != Some(&claim.raw) { return false; }
    if let Some(cargo) = state.cargo.get_mut(&actor) {
        if !cargo.return_exact_one(&claim.one, claim.limit) { return false; }
    } else {
        let mut cargo = Cargo::default();
        if !cargo.return_exact_one(&claim.one, claim.limit) { return false; }
        state.cargo.insert(actor, cargo);
    }
    let Some(Tag::Compound(records)) = state.actor_reservations.as_mut() else { unreachable!() };
    records.remove(&record_key(actor,id));
    state.dirty = true;
    true
}

pub(super) fn load(data: &Compound, state: &mut State) {
    state.actor_reservations = data.get(&field("actor_reservations")).cloned();
    state.actor_reservations_sequence = data.get(&field("actor_reservations_sequence")).cloned();
    state.actor_reservations_active.clear();
    if let Some(raw) = &state.actor_reservations {
        match raw {
            Tag::Compound(records) if records.iter().all(|(key, value)| parse_key(key).is_some() && matches!(value, Tag::Compound(_))) => {},
            _ => log::error!("Foundry Settlements: malformed actor reservations retained for investigation"),
        }
    }
}

pub(super) fn save(data: &mut Compound, state: &State) {
    if let Some(raw) = &state.actor_reservations { data.insert(field("actor_reservations"), raw.clone()); }
    if let Some(raw) = &state.actor_reservations_sequence { data.insert(field("actor_reservations_sequence"), raw.clone()); }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mod_api::prelude::ItemsHost;
    use mod_api::testing::FakeHost;

    fn fixture() -> (FakeHost, ItemStack, Prepared) {
        let mut host = FakeHost::new();
        let id = Identifier::parse("minecraft:splash_potion").unwrap();
        host.registries.resolve_items(vec![id.clone()]).unwrap();
        let resource = ItemResource::of(&ItemStack::of(host.item_key(&id).unwrap()));
        let resource = resource.with_component(&host, &ComponentId::new("minecraft:custom_name").unwrap(), Tag::String("exact".into())).unwrap();
        let stack = resource.to_stack(2).unwrap();
        let mut record = Compound::new();
        record.insert(field("status"), Tag::Byte(0));
        record.insert(field("one"), Tag::Compound(Compound::new()));
        let prepared = Prepared { stacks: vec![stack.clone()], slot: 0, record };
        (host, stack, prepared)
    }

    fn state_with_actor(stack: ItemStack) -> State {
        let mut state = State::default();
        state.loaded = true;
        let mut camp = crate::core::camp::Camp::new(9, "test", [0, 0, 0]);
        camp.enlist(1, "actor", 0);
        state.camps.push(camp);
        state.cargo.entry(1).or_default().stacks.push(stack);
        state
    }

    #[test]
    fn stale_slot_and_unencodable_attachment_do_not_debit() {
        let (_host, stack, prepared) = fixture();
        let mut state = state_with_actor(stack.clone());
        assert!(prepare_with(&state.cargo[&1].stacks, 0, |_| None).is_none());
        assert_eq!(state.cargo[&1].stacks[0].count(), 2);
        state.cargo.get_mut(&1).unwrap().stacks[0].set_count(1).unwrap();
        assert!(reserve_in(&mut state, 1, 0, &prepared).is_none());
        assert_eq!(state.cargo[&1].stacks[0].count(), 1);
        state.cargo.get_mut(&1).unwrap().stacks[0] = stack;
        state.actor_reservations = Some(Tag::Int(7));
        assert!(reserve_in(&mut state, 1, 0, &prepared).is_none());
        assert_eq!(state.cargo[&1].stacks[0].count(), 2);
    }

    #[test]
    fn refused_item_claims_once_only_into_original_present_actor() {
        let (_host, stack, prepared) = fixture();
        let mut state = state_with_actor(stack);
        let (id, one) = reserve_in(&mut state, 1, 0, &prepared).unwrap();
        assert!(finish_in(&mut state, 1, id, Outcome::Refused));
        let raw = claim_candidates(&state, None, 1)[0].2.clone();
        let claim = Claim { raw, one, limit: 2 };
        assert!(!claim_in(&mut state, 2, id, &claim));
        state.camps[0].colonists.clear();
        assert!(!claim_in(&mut state, 1, id, &claim));
        let cargo = state.cargo.remove(&1).unwrap();
        assert!(!claim_in(&mut state, 1, id, &claim));
        state.cargo.insert(1, cargo);
        state.camps[0].enlist(1, "actor", 0);
        state.cargo.get_mut(&1).unwrap().stacks[0].set_count(2).unwrap();
        state.cargo.get_mut(&1).unwrap().stacks.resize(Cargo::SLOTS, prepared.stacks[0].clone());
        assert!(!claim_in(&mut state, 1, id, &claim));
        state.cargo.get_mut(&1).unwrap().stacks[0].set_count(1).unwrap();
        assert!(claim_in(&mut state, 1, id, &claim));
        assert!(!claim_in(&mut state, 1, id, &claim));
        assert_eq!(state.cargo[&1].stacks[0].count(), 2);
    }

    #[test]
    fn failed_refund_settlement_preserves_exact_item_across_immediate_reload() {
        use super::super::state::{CODEC, QUEUE_TEST_LOCK, load_from, save_to, with_state};

        let _guard = QUEUE_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        for orphan in [false, true] {
            let save_key = mod_api::testing::install_attachment_fixture("foundry_settlements",
                AttachmentDescriptor::new("foundry_settlements:camps", Compound::new).serialize(CODEC));
            let (mut host, stack, _) = fixture();
            let mut prepared = prepare(&host, std::slice::from_ref(&stack), 0).unwrap();
            let level = host.level.level();
            host.players.join(10, 22, level);
            prepared.set_requester(9);
            let mut initial = state_with_actor(stack);
            let (id, _) = reserve_in(&mut initial, 1, 0, &prepared).unwrap();
            if orphan {
                initial.camps[0].colonists.clear();
                initial.cargo.remove(&1);
            }
            assert!(finish_in(&mut initial, 1, id, Outcome::Refused));
            let (_, _, raw) = claim_candidates(&initial, None, 1).pop().unwrap();
            let claim = prepare_claim(&host, &raw).unwrap();
            assert!(save_to(&save_key, &mut host, &mut initial));
            let previous = with_state(|state| std::mem::replace(state, initial));
            if orphan {
                assert!(!recover_with(&mut host, 1, id, &claim, |_, _| panic!("the requester is offline")));
                assert!(host.players.get(10).unwrap().slots.is_empty(), "a different online player gets nothing");
            }
            let recipient = host.players.join(9, 21, level);
            if orphan {
                let full = ItemResource::of(&claim.one).to_stack(claim.limit).unwrap();
                for slot in 0..36 {
                    let stack = if slot % 2 == 0 { full.clone() } else { ItemStack::of(claim.one.item()) };
                    recipient.slots.insert(slot, stack);
                }
                assert!(!recover_with(&mut host, 1, id, &claim, |_, _| panic!("the requester has no room")));
                assert_eq!(host.players.get(9).unwrap().slots.len(), 36);
                assert!(host.players.get(9).unwrap().given.is_empty(), "full inventory must never overflow");
                host.players.get_mut(9).unwrap().slots.clear();
                let Tag::Compound(mut legacy) = claim.raw.clone() else { unreachable!() };
                legacy.remove(&field("requester"));
                let legacy_claim = prepare_claim(&host, &Tag::Compound(legacy)).unwrap();
                let key = record_key(1, id);
                with_state(|state| {
                    restore_refusal(state, &key, &legacy_claim);
                    assert!(save_to(&save_key, &mut host, state));
                });
                assert!(!recover_with(&mut host, 1, id, &legacy_claim, |_, _| panic!("legacy orphan has no requester")));
                assert!(host.players.get(9).unwrap().slots.is_empty());
                with_state(|state| {
                    restore_refusal(state, &key, &claim);
                    assert!(save_to(&save_key, &mut host, state));
                });
            }
            let mut writes = 0;
            assert!(!recover_with(&mut host, 1, id, &claim, |_, _| {
                writes += 1;
                false
            }));
            assert_eq!(writes, 1, "settlement reached the injected failure");
            with_state(|state| {
                assert_eq!(refused_record(state, 1, id), Some(claim.raw.clone()));
                assert_eq!(state.cargo.get(&1).map(|cargo| cargo.stacks[0].count()), if orphan { None } else { Some(1) });
            });
            assert!(host.players.get(9).unwrap().slots.is_empty(), "a failed orphan write aborts inventory insertion");

            let mut reloaded = State::default();
            load_from(&save_key, &mut host, &mut reloaded);
            let (_, _, raw) = claim_candidates(&reloaded, None, 1).pop().unwrap();
            let claim = prepare_claim(&host, &raw).unwrap();
            with_state(|state| *state = reloaded);
            assert!(recover_with(&mut host, 1, id, &claim, |host, state| save_to(&save_key, host, state)));
            assert!(!recover_with(&mut host, 1, id, &claim, |host, state| save_to(&save_key, host, state)));
            let mut settled = State::default();
            load_from(&save_key, &mut host, &mut settled);
            assert!(refused_record(&settled, 1, id).is_none());
            if orphan {
                let recipient = host.players.get(9).unwrap();
                assert!(recipient.given.is_empty(), "the successful retry must stay in inventory");
                let slots = &recipient.slots;
                assert_eq!(slots.len(), 1);
                assert!(same(slots.values().next().unwrap(), &claim.one));
            } else {
                assert_eq!(settled.cargo[&1].stacks[0].count(), 2);
            }
            with_state(|state| *state = previous);
        }
    }

    #[test]
    fn initial_refusal_write_retries_and_keeps_failed_writes_unsettled() {
        use super::super::state::{CODEC, QUEUE_TEST_LOCK, load_from, save_to, with_state};

        let _guard = QUEUE_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        for transient in [true, false] {
            let save_key = mod_api::testing::install_attachment_fixture("foundry_settlements",
                AttachmentDescriptor::new("foundry_settlements:camps", Compound::new).serialize(CODEC));
            let (mut host, stack, _) = fixture();
            let prepared = prepare(&host, std::slice::from_ref(&stack), 0).unwrap();
            let mut initial = state_with_actor(stack);
            let (id, _) = reserve_in(&mut initial, 1, 0, &prepared).unwrap();
            assert!(save_to(&save_key, &mut host, &mut initial));

            let mut attempts = 0;
            let refusal = persist_refusal(&mut initial, 1, id, |state| {
                attempts += 1;
                transient && attempts == 2 && save_to(&save_key, &mut host, state)
            });
            assert_eq!(attempts, 2);
            assert_eq!(refusal.is_some(), transient);
            assert_eq!(initial.cargo[&1].stacks[0].count(), 1);
            assert_eq!(initial.dirty, !transient);

            let mut reloaded = State::default();
            load_from(&save_key, &mut host, &mut reloaded);
            assert_eq!(reloaded.cargo[&1].stacks[0].count(), 1);
            assert_eq!(claim_candidates(&reloaded, None, 1).len(), usize::from(transient));
            if !transient {
                // Nothing on disk establishes refusal. An interrupted or ambiguous launch stays held.
                assert!(!finish_in(&mut reloaded, 1, id, Outcome::Refused));
                reloaded = initial;
            }

            let (_, _, raw) = claim_candidates(&reloaded, None, 1).pop().unwrap();
            let claim = prepare_claim(&host, &raw).unwrap();
            let previous = with_state(|state| std::mem::replace(state, reloaded));
            assert!(recover_with(&mut host, 1, id, &claim, |host, state| save_to(&save_key, host, state)));
            assert!(!recover_with(&mut host, 1, id, &claim, |host, state| save_to(&save_key, host, state)));
            let mut settled = State::default();
            load_from(&save_key, &mut host, &mut settled);
            assert!(claim_candidates(&settled, None, 1).is_empty());
            assert_eq!(settled.cargo[&1].stacks[0].count(), 2);
            with_state(|state| *state = previous);
        }
    }

    #[test]
    fn older_save_without_reservation_fields_accepts_a_new_reservation() {
        let (_host, stack, prepared) = fixture();
        let mut state = state_with_actor(stack);
        load(&Compound::new(), &mut state);
        assert!(claim_candidates(&state, None, 10).is_empty());
        assert!(reserve_in(&mut state, 1, 0, &prepared).is_some());
    }

    #[test]
    fn reload_retains_claimable_inflight_and_malformed_raw() {
        let (_host, stack, prepared) = fixture();
        let mut state = state_with_actor(stack);
        let (id, _) = reserve_in(&mut state, 1, 0, &prepared).unwrap();
        let mut saved = Compound::new();
        save(&mut saved, &state);
        let mut loaded = State::default();
        load(&saved, &mut loaded);
        assert!(claim_candidates(&loaded, None, 10).is_empty());
        assert!(!finish_in(&mut loaded, 1, id, Outcome::Refused));
        assert!(finish_in(&mut state, 1, id, Outcome::Refused));
        save(&mut saved, &state);
        load(&saved, &mut loaded);
        assert_eq!(claim_candidates(&loaded, None, 10).len(), 1);
        saved.insert(field("actor_reservations"), Tag::Int(13));
        load(&saved, &mut loaded);
        let mut again = Compound::new();
        save(&mut again, &loaded);
        assert_eq!(again.get(&field("actor_reservations")), Some(&Tag::Int(13)));
    }

    #[test]
    fn ambiguous_outcome_stays_held_and_malformed_keys_block_new_debit() {
        let (_host, stack, prepared) = fixture();
        let mut state = state_with_actor(stack);
        let (id, _) = reserve_in(&mut state, 1, 0, &prepared).unwrap();
        assert!(finish_in(&mut state, 1, id, Outcome::Ambiguous));
        assert!(!finish_in(&mut state, 1, id, Outcome::Refused));
        assert!(claim_candidates(&state, None, 10).is_empty());
        let Some(Tag::Compound(records)) = &mut state.actor_reservations else { panic!() };
        records.insert(field("bad-key"), Tag::Int(7));
        state.cargo.get_mut(&1).unwrap().stacks[0] = prepared.stacks[0].clone();
        assert!(reserve_in(&mut state, 1, 0, &prepared).is_none());
        assert_eq!(state.cargo[&1].stacks[0].count(), 2);
    }

    #[test]
    fn rotating_candidates_reach_records_beyond_first_batch() {
        let mut state = State::default();
        let mut records = Compound::new();
        for id in 1..=20 {
            let mut raw = Compound::new();
            raw.insert(field("status"), Tag::Byte(1));
            records.insert(record_key(1, id), Tag::Compound(raw));
        }
        state.actor_reservations = Some(Tag::Compound(records));
        let first = claim_candidates(&state, None, 16);
        assert_eq!(first.len(), 16);
        let last = &first[15];
        let next = claim_candidates(&state, Some((last.0,last.1)), 16);
        assert!(next.iter().any(|(_,id,_)| *id == 20));
    }

    #[test]
    fn completed_ids_are_not_reused_after_reload() {
        let (_host, stack, prepared) = fixture();
        let mut state = state_with_actor(stack);
        let (first, _) = reserve_in(&mut state, 1, 0, &prepared).unwrap();
        assert!(finish_in(&mut state, 1, first, Outcome::Accepted));
        let mut data = Compound::new();
        save(&mut data, &state);
        let mut reloaded = state_with_actor(prepared.stacks[0].clone());
        load(&data, &mut reloaded);
        let (second, _) = reserve_in(&mut reloaded, 1, 0, &prepared).unwrap();
        assert!(second > first);
        assert!(!finish_in(&mut reloaded, 1, first, Outcome::Accepted));
    }

    #[test]
    fn sole_item_refusal_reloads_and_recreates_only_unique_actors_empty_cargo() {
        let (host, mut stack, _) = fixture();
        stack.set_count(1).unwrap();
        let mut state = state_with_actor(stack.clone());
        let prepared = prepare(&host, &state.cargo[&1].stacks, 0).unwrap();
        let (id, _) = reserve_in(&mut state, 1, 0, &prepared).unwrap();
        assert!(state.cargo[&1].stacks.is_empty());
        assert!(finish_in(&mut state, 1, id, Outcome::Refused));
        let mut saved = Compound::new();
        save(&mut saved, &state);
        let mut loaded = state_with_actor(stack.clone());
        loaded.cargo.remove(&1);
        load(&saved, &mut loaded);
        let raw = claim_candidates(&loaded, None, 1)[0].2.clone();
        let claim = prepare_claim(&host, &raw).unwrap();
        loaded.camps[0].colonists.clear();
        assert!(!claim_in(&mut loaded, 1, id, &claim));
        assert!(!loaded.cargo.contains_key(&1));
        loaded.camps[0].enlist(1, "actor", 0);
        loaded.camps[0].enlist(1, "duplicate", 0);
        assert!(!claim_in(&mut loaded, 1, id, &claim));
        assert!(!loaded.cargo.contains_key(&1));
        loaded.camps[0].colonists.pop();
        assert!(claim_in(&mut loaded, 1, id, &claim));
        assert!(same(&loaded.cargo[&1].stacks[0], &stack));
        assert!(!claim_in(&mut loaded, 1, id, &claim));
    }

    #[test]
    fn malformed_unselected_cargo_is_retained_and_not_claimed() {
        let (host, stack, _) = fixture();
        let mut state = state_with_actor(stack.clone());
        state.cargo.get_mut(&1).unwrap().stacks.push(stack);
        let prepared = prepare(&host, &state.cargo[&1].stacks, 0).unwrap();
        let (id, _) = reserve_in(&mut state, 1, 0, &prepared).unwrap();
        assert!(finish_in(&mut state, 1, id, Outcome::Refused));
        let Some(Tag::Compound(records)) = &mut state.actor_reservations else { panic!() };
        let key = record_key(1, id);
        let Some(Tag::Compound(record)) = records.get(&key) else { panic!() };
        let mut record = record.clone();
        let Some(Tag::List(cargo)) = record.get(&field("cargo")) else { panic!() };
        let mut cargo = cargo.clone();
        cargo[1] = Tag::Compound(Compound::new());
        record.insert(field("cargo"), Tag::List(cargo));
        let malformed = Tag::Compound(record);
        records.insert(key.clone(), malformed.clone());
        assert!(prepare_claim(&host, &malformed).is_none());
        let mut saved = Compound::new();
        save(&mut saved, &state);
        let mut loaded = State::default();
        load(&saved, &mut loaded);
        let Some(Tag::Compound(records)) = &loaded.actor_reservations else { panic!() };
        assert_eq!(records.get(&key), Some(&malformed));
    }
}
