//! TS4 engine side, placed parts: the placed-part blocks and their ledger, the pass that rots them, what a
//! break drops, and the ledger's save.
//!
//! The ledger ([`BOOK`]) is a static of its own, apart from the camps' `State`: a hook that fires inside a
//! block change (a placement, a break's drops) must reach it without the state lock. Rule: never hold the
//! book across a host call (a host call may fire a hook of ours that takes it again); copy out, then call.

use super::state::State;
use crate::core::part_items::PartData;
use crate::core::part_spoil::{self, HeldPart, PartBook, PlacedPart, Stage, Where};
use mod_api::*;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};

static BOOK: Mutex<PartBook> = Mutex::new(PartBook { parts: Vec::new() });
static CAP: AtomicUsize = AtomicUsize::new(part_spoil::MAX_PLACED);
static NOW: AtomicU64 = AtomicU64::new(0);

/// The game time of the last tick (hooks that have no level to ask read it).
pub fn now() -> u64 {
    NOW.load(Ordering::Relaxed)
}

pub fn set_now(t: u64) {
    NOW.store(t, Ordering::Relaxed);
}

/// Runs `f` on the ledger. Never call a host function inside `f`.
pub fn book<T>(f: impl FnOnce(&mut PartBook) -> T) -> T {
    f(&mut BOOK.lock().unwrap_or_else(|e| e.into_inner()))
}

/// A copy of every row.
pub fn rows() -> Vec<PlacedPart> {
    book(|b| b.parts.clone())
}

/// The cap of placed parts (`Rules.max_placed_parts`), refreshed every tick.
pub fn set_cap(n: i32) {
    CAP.store(n.max(1) as usize, Ordering::Relaxed);
}

pub fn cap() -> usize {
    CAP.load(Ordering::Relaxed)
}

/// The world closed.
pub fn reset() {
    book(|b| b.parts.clear());
}

pub fn encode() -> String {
    book(|b| ::serde_json::to_string(b).unwrap_or_default())
}

/// Replaces the ledger with the saved one (older saves have none).
pub fn decode(text: &str) {
    let loaded: PartBook = ::serde_json::from_str(text).unwrap_or_default();
    book(|b| *b = loaded);
}

/// A part stack carrying the rot: the plain item for a fresh part.
pub fn part_stack(host: &dyn Host, item: &str, hp: f32, rot: f32, stamp: u64, rate: Option<f32>) -> Option<ItemStack> {
    let key = host.item_key(&Identifier::parse(item).ok()?)?;
    let stack = ItemStack::new(key, 1)?;
    let data = PartData { hp: hp.clamp(0.0, 1.0), age: rot.max(0.0) * part_spoil::PART_ROT_DAYS, stamp };
    let res = super::part_item::with_part_rate(host, &ItemResource::of(&stack), data, rate)?;
    res.to_stack(1)
}

fn state_of(host: &dyn Host, level: LevelRef, pos: [i32; 3]) -> Option<BlockState> {
    level.block_state(host, pos)
}

fn block_id(host: &dyn Host, level: LevelRef, pos: [i32; 3]) -> Option<String> {
    state_of(host, level, pos)?.block().id(host).map(str::to_owned)
}

/// The stage and frost a placed part block shows.
fn read_props(host: &dyn Host, state: BlockState) -> Option<(String, bool)> {
    let states = host.block_states();
    let meta = states.metadata()?;
    let stage = state.property(&*meta, "stage").ok().flatten()?.to_string();
    let frozen = state.property(&*meta, "frozen").ok().flatten().is_some_and(|v| v == "true");
    Some((stage, frozen))
}

/// Makes the block at `pos` show `stage` and `frozen`, writing only what differs.
pub fn sync_props(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], stage: Stage, frozen: bool) {
    let Some(state) = state_of(&*host, level, pos) else { return };
    let Some((have_stage, have_frozen)) = read_props(&*host, state) else { return };
    if have_stage != stage.name() {
        let _ = level.set_block_property(host, pos, "stage", stage.name(), BlockUpdateFlags::CLIENTS);
    }
    if have_frozen != frozen {
        let _ = level.set_block_property(host, pos, "frozen", if frozen { "true" } else { "false" }, BlockUpdateFlags::CLIENTS);
    }
}

/// What a placed part block at `pos` reads as to a room scan: its own id, or the rotten pseudo id.
pub fn scan_id(host: &dyn Host, level: LevelRef, pos: [i32; 3], id: &str) -> Option<String> {
    if !part_spoil::is_part_block(id) {
        return None;
    }
    let (stage, _) = read_props(host, state_of(host, level, pos)?)?;
    (stage == "rotten").then(|| part_spoil::ROTTEN_BLOCK.to_owned())
}

/// Sets the part down as a block (the caller adds the ledger row after). `Err` leaves nothing behind.
pub fn set_block_for(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], item: &str, stage: Stage, frozen: bool) -> Result<(), String> {
    let block = part_spoil::block_of_item(item).ok_or("not a part")?;
    let state = {
        let states = host.block_states();
        states.metadata().and_then(|meta| meta.default_state(meta.key(&block)?).ok())
    }
    .ok_or("unknown block")?;
    match level.set_block(host, pos, state, BlockUpdateFlags::CLIENTS) {
        Ok(true) => {}
        _ => return Err("the block was refused".into()),
    }
    sync_props(host, level, pos, stage, frozen);
    Ok(())
}

/// The ledger row at `pos`, if any.
pub fn row_at(pos: [i32; 3]) -> Option<PlacedPart> {
    book(|b| b.at(pos).cloned())
}

/// The part at `pos` as one item stack (what breaking or ledger loss gives back), its rot settled to `now`
/// at the rate it last had (`rate` 1 when unknown).
fn stack_of_row(host: &dyn Host, row: &PlacedPart, now: u64, rate: f32) -> Option<ItemStack> {
    let rot = part_spoil::part_advance(row.rot, rate, now.saturating_sub(row.last));
    part_stack(host, &row.item, row.hp, rot, now, None)
}

// -------------------------------------------------------------------------------------- the world ops

/// `World::place_part`: the Sim sets its part down. The cell must be air on a sturdy top.
pub fn place_part(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], part: &HeldPart, owner: Option<u128>, now: u64) -> Result<(), crate::core::Reason> {
    use crate::core::Reason;
    let below = block_id(&*host, level, [pos[0], pos[1] - 1, pos[2]]);
    if !below.as_deref().is_some_and(part_spoil::sturdy_top) {
        return Err(Reason::Refused("no sturdy floor for a part".into()));
    }
    let free = level.block_state(&*host, pos).is_some_and(|s| {
        let states = host.block_states();
        states.is_air(s) == Some(true) || states.replaceable(s) == Some(true)
    });
    if !free {
        return Err(Reason::Refused("the cell is taken".into()));
    }
    let row = PlacedPart { pos, item: part.item.clone(), hp: part.hp, rot: part.rot, last: now, owner };
    let cap = cap();
    match book(|b| b.add(row.clone(), cap)) {
        Ok(()) => {}
        Err(part_spoil::BookError::Taken) => return Err(Reason::Refused("a part is already there".into())),
        Err(part_spoil::BookError::Full) => return Err(Reason::Refused("the world holds no more placed parts".into())),
    }
    if let Err(e) = set_block_for(host, level, pos, &part.item, part_spoil::stage(part.rot), false) {
        book(|b| b.remove(pos));
        return Err(Reason::Refused(e));
    }
    Ok(())
}

/// `World::take_part`: the Sim picks the part up (the block and the row go).
pub fn take_part(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], now: u64) -> Result<HeldPart, crate::core::Reason> {
    use crate::core::Reason;
    let row = row_at(pos).ok_or_else(|| Reason::Refused("no part there".into()))?;
    if block_id(&*host, level, pos).as_deref().and_then(part_spoil::item_of_block).as_deref() != Some(row.item.as_str()) {
        return Err(Reason::Refused("the part is gone".into()));
    }
    // Block first, row second: a hook the removal fires still finds the row.
    if !level.remove_block(host, pos, false) {
        return Err(Reason::Refused("the part would not come away".into()));
    }
    book(|b| b.remove(pos));
    Ok(HeldPart { item: row.item, hp: row.hp, rot: row.rot, stamp: now })
}

// ------------------------------------------------------------------------------------------- the pass

/// The context of a placed part at `pos` from the camps' rooms and ice boxes.
fn ctx_at(state: &State, pos: [i32; 3]) -> part_spoil::PartCtx {
    let below = [pos[0], pos[1] - 1, pos[2]];
    let camp = state.camps.iter().find(|c| c.in_rooms(pos) || c.freezer.at(below).is_some() || c.room_t(pos).is_some());
    match camp {
        Some(c) => c.part_ctx_at(pos, Where::Placed, part_spoil::FALLBACK_C),
        None => part_spoil::PartCtx::new(Where::Placed),
    }
}

/// The Jade lines of the placed part at `pos` (empty when none stands there).
pub fn jade_lines(state: &State, pos: [i32; 3]) -> Vec<crate::core::Line> {
    let Some(row) = row_at(pos) else { return Vec::new() };
    let rate = part_spoil::part_rate(&ctx_at(state, pos));
    part_spoil::jade_lines(&crate::core::modules::item_name(&row.item), row.rot, rate)
}

/// The part context of a holder standing at `pos` (a player or a Sim).
pub fn held_ctx(state: &State, pos: [i32; 3], w: Where) -> part_spoil::PartCtx {
    let camp = state.camps.iter().find(|c| c.room_t(pos).is_some());
    match camp {
        Some(c) => c.part_ctx_at(pos, w, part_spoil::FALLBACK_C),
        None => part_spoil::PartCtx::new(w),
    }
}

/// Every [`part_spoil::PASS`] ticks: each placed part settles at its place's rate, shows its stage and frost,
/// and a part whose block is gone leaves the ledger (the item is spawned where it stood: nothing is lost).
pub fn placed_pass(host: &mut dyn ServerHost, level: LevelRef, state: &State, now: u64) {
    let all = rows();
    for row in all {
        let Some(have) = block_id(&*host, level, row.pos) else { continue }; // unloaded: settles when it loads
        let expect = part_spoil::block_of_item(&row.item);
        if expect.as_deref() != Some(have.as_str()) {
            // The block is gone (blast, a world edit, creative): the part comes back as an item.
            book(|b| b.remove(row.pos));
            let rate = part_spoil::part_rate(&ctx_at(state, row.pos));
            if let Some(stack) = stack_of_row(&*host, &row, now, rate) {
                let _ = level.spawn_item(host, f64::from(row.pos[0]) + 0.5, f64::from(row.pos[1]) + 0.3, f64::from(row.pos[2]) + 0.5, stack, 10);
            }
            continue;
        }
        let ctx = ctx_at(state, row.pos);
        let rate = part_spoil::part_rate(&ctx);
        let stage = book(|b| b.settle(row.pos, rate, now));
        let Some(stage) = stage else { continue };
        sync_props(host, level, row.pos, stage, rate == 0.0);
    }
}

// ------------------------------------------------------------------------------------------- the hooks

/// The Part of the 15 part items: placing one makes a ledger row from the stack in hand.
pub struct PartItemPart;

#[mod_api::sunrise_part]
impl ItemPart for PartItemPart {
    fn on_block_placed_by(&self, host: &mut dyn ServerHost, event: &mut OnBlockPlacedByEvent<'_>) {
        let Some(item) = event.stack.item().id(&*host).map(str::to_owned) else { return };
        if !part_spoil::is_loose_part(&item) {
            return;
        }
        let data = super::part_item::resource_part(&ItemResource::of(event.stack)).unwrap_or_default();
        let now = event.level.game_time(&*host).unwrap_or(0).max(0) as u64;
        // A stack nobody settled rotted in the hands (or on the ground) since its stamp, at most the despawn time.
        let stamp = if data.stamp == 0 { now } else { data.stamp };
        let rot = part_spoil::settle_held(part_spoil::rot_of_age(data.age), part_spoil::HELD_PART_MULT, part_spoil::lazy_dt(now, stamp));
        let owner = event.placer.map(|p| p.uuid());
        let row = PlacedPart { pos: event.pos, item, hp: data.hp, rot, last: now, owner };
        let cap = cap();
        let added = book(|b| b.add(row.clone(), cap));
        if added.is_err() {
            // The world is full of placed parts (or one is already here): the block goes, the part comes back.
            let _ = event.level.remove_block(host, event.pos, false);
            if let (Some(placer), Some(stack)) = (event.placer, part_stack(&*host, &row.item, row.hp, rot, now, None)) {
                let _ = placer.give_stack(host, stack);
                let _ = placer.action_bar(host, super::lang::text(&crate::line!("message.foundry_settlements.part_cap", "This world holds no more placed body parts.")));
            }
            return;
        }
        sync_props(host, event.level, event.pos, part_spoil::stage(rot), false);
    }
}

/// A player breaks a placed part (the `break_block` hook, after the claim checks passed): the ledger row goes
/// and the part drops as an item with its rot (the block's loot table is empty); creative breaks drop nothing.
/// A block nobody placed (a command, a structure) drops as a rotten part: it has no known age.
pub fn broken(host: &mut dyn ServerHost, event: &BreakBlockEvent<'_>) {
    let Some(id) = event.state.block().id(&*host).map(str::to_owned) else { return };
    let Some(item) = part_spoil::item_of_block(&id) else { return };
    let pos = event.pos;
    let now = now();
    let row = book(|b| b.remove(pos));
    let (hp, rot) = row.as_ref().map_or((1.0, 1.0), |r| (r.hp, r.rot));
    let player = host.players().acting_player();
    if player.is_some_and(|p| p.game_mode(&*host) == Some(GameMode::Creative)) {
        return;
    }
    let Some(stack) = part_stack(&*host, &item, hp, rot, now, None) else { return };
    let level = player.and_then(|p| p.level(&*host)).or_else(|| host.level(super::DIMENSION));
    if let Some(level) = level {
        let _ = level.spawn_item(host, f64::from(pos[0]) + 0.5, f64::from(pos[1]) + 0.3, f64::from(pos[2]) + 0.5, stack, 10);
    }
}

/// The registration: the item part on every natural part item.
pub fn register(r: &mut dyn Registrar) {
    for item in crate::core::body::natural_part_items() {
        let key = r.item_key(item);
        r.item_part(key, PartItemPart);
    }
}
