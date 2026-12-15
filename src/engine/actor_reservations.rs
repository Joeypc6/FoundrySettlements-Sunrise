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
    pub(crate) fn set_drop_position(&mut self, position: [f64; 3]) {
        self.record.insert(field("drop_at"), Tag::List(position.into_iter().map(|v| Tag::Double(v.to_bits())).collect()));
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
        if !finish_in(state, actor, id, Outcome::Refused) { return None; }
        refused_record(state, actor, id)
    });
    if raw.and_then(|raw| prepare_claim(host, &raw)).is_some_and(|claim| recover(host, actor, id, &claim)) {
        return;
    }
    super::state::with_state(|state| { super::state::persist(host, state); });
}

pub(crate) fn recover(host: &mut dyn ServerHost, actor: u128, id: u64, claim: &Claim) -> bool {
    use super::state::{persist, with_state};
    if with_state(|state| claim_in(state, actor, id, claim)) {
        with_state(|state| { persist(host, state); });
        return true;
    }
    let Tag::Compound(record) = &claim.raw else { return false };
    let Some(Tag::List(position)) = record.get(&field("drop_at")) else { return false };
    let [Tag::Double(x), Tag::Double(y), Tag::Double(z)] = position.as_slice() else { return false };
    let at = [*x, *y, *z].map(f64::from_bits);
    if !at.iter().all(|v| v.is_finite()) { return false; }
    let Some(level) = host.level(super::DIMENSION) else { return false };
    if !level.is_loaded(host, at.map(|v| v.floor() as i32)) { return false; }

    let key = record_key(actor, id);
    let mut held = record.clone();
    held.insert(field("status"), Tag::Byte(0));
    let held = Tag::Compound(held);
    let locked = with_state(|state| {
        if !hold_orphan(state, actor, id, claim, &held) { return false; }
        if persist(host, state) { return true; }
        settle_orphan(state, &key, &held, claim, false);
        false
    });
    if !locked { return false; }

    let delivered = matches!(level.spawn_item(host, at[0], at[1] + 0.5, at[2], claim.one.clone(), 10), Ok(Some(_)));
    with_state(|state| {
        if settle_orphan(state, &key, &held, claim, delivered) { persist(host, state); }
    });
    delivered
}

fn hold_orphan(state: &mut State, actor: u128, id: u64, claim: &Claim, held: &Tag) -> bool {
    if state.camps.iter().any(|camp| camp.by_uuid(actor).is_some())
        || refused_record(state, actor, id).as_ref() != Some(&claim.raw)
    {
        return false;
    }
    let Some(Tag::Compound(records)) = state.actor_reservations.as_mut() else { return false };
    records.insert(record_key(actor, id), held.clone());
    state.dirty = true;
    true
}

fn settle_orphan(state: &mut State, key: &JavaString, held: &Tag, claim: &Claim, delivered: bool) -> bool {
    let Some(Tag::Compound(records)) = state.actor_reservations.as_mut() else { return false };
    if records.get(key) != Some(held) { return false; }
    if delivered { records.remove(key); }
    else { records.insert(key.clone(), claim.raw.clone()); }
    state.dirty = true;
    true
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
    fn actor_removed_during_refused_spawn_leaves_one_recoverable_drop() {
        let (_host, stack, mut prepared) = fixture();
        prepared.set_drop_position([2.5, 64.0, 3.5]);
        let mut state = state_with_actor(stack);
        let (id, one) = reserve_in(&mut state, 1, 0, &prepared).unwrap();

        // Simulate a synchronous spawn callback removing the actor and its cargo before refusal.
        state.camps.clear();
        state.cargo.remove(&1);
        assert!(finish_in(&mut state, 1, id, Outcome::Refused));
        let raw = refused_record(&state, 1, id).unwrap();
        assert!(matches!(&raw, Tag::Compound(record) if record.get(&field("drop_at")).is_some()));
        let claim = Claim { raw, one, limit: 64 };
        assert!(!claim_in(&mut state, 1, id, &claim));
        let Tag::Compound(mut record) = claim.raw.clone() else { unreachable!() };
        record.insert(field("status"), Tag::Byte(0));
        let held = Tag::Compound(record);
        assert!(hold_orphan(&mut state, 1, id, &claim, &held));
        assert!(!hold_orphan(&mut state, 1, id, &claim, &held));

        let mut saved = Compound::new();
        save(&mut saved, &state);
        let mut reloaded = State::default();
        load(&saved, &mut reloaded);
        assert!(claim_candidates(&reloaded, None, 1).is_empty());

        let key = record_key(1, id);
        assert!(settle_orphan(&mut state, &key, &held, &claim, false));
        assert!(hold_orphan(&mut state, 1, id, &claim, &held));
        assert!(settle_orphan(&mut state, &key, &held, &claim, true));
        assert!(!hold_orphan(&mut state, 1, id, &claim, &held));
        assert!(claim_candidates(&state, None, 1).is_empty());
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
