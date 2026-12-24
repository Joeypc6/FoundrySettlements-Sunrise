//! #480 to #482: the AE2 food, organ and corpse cells and the body bag. Rules: `core::net_cells`. Every AE2 call is in `on`.

use super::lang;
use super::part_item::{self, Spoil};
use super::state::{self, State};
use crate::core::net_cells::{
    self, BAGGED_BODY, BAGGED_COMPONENT, BODY_BAG, BagError, Clock, Group, Unbagged,
};
use crate::core::part_items::PartData;
use crate::core::part_spoil::{self, Where};
use crate::core::{Line, Pos, corpses, perish};
use crate::line;
use mod_api::text::TextStyle;
use mod_api::*;
use std::ops::ControlFlow;
use std::sync::Mutex;

#[cfg(feature = "ae2")]
pub use on::ensure_registered;

const CELL_STATE: &str = "foundry_settlements:cell_state";
const RADIUS: f64 = 48.0;
const LAST_SLOT: u32 = 40;
const VOID_Y: f64 = -64.0;

/// Tokens of the bags a cell listed since the last pass.
static SEEN: Mutex<Vec<u128>> = Mutex::new(Vec::new());

fn floor(p: [f64; 3]) -> Pos {
    [
        p[0].floor() as i32,
        p[1].floor() as i32,
        p[2].floor() as i32,
    ]
}

fn item(host: &dyn Host, id: &str) -> Option<ItemStack> {
    ItemStack::new(host.item_key(&Identifier::parse(id).ok()?)?, 1)
}

pub fn component_types(event: &mut ComponentTypesEvent<'_>) {
    event.register(ComponentType::new(BAGGED_COMPONENT));
    event.register(ComponentType::new(CELL_STATE));
}

pub fn register(r: &mut dyn Registrar) {
    let key = r.item_key(BAGGED_BODY);
    r.item_part(key, BaggedPart);
    #[cfg(feature = "ae2")]
    on::register(r);
}

// ----------------------------------------------------------------------------------- components

fn number(tag: Option<&Tag>) -> Option<f32> {
    match tag {
        Some(Tag::Float(bits)) => Some(f32::from_bits(*bits)),
        Some(Tag::Int(i)) => Some(*i as f32),
        _ => None,
    }
}

/// The clock of a rot component; a stamp of 0 is none.
fn clock_of(tag: &Tag, rot: f32) -> Clock {
    let stamp = match tag.get("stamp") {
        Some(Tag::Long(v)) => (*v).max(0) as u64,
        Some(Tag::Int(v)) => (*v).max(0) as u64,
        _ => 0,
    };
    Clock {
        rot,
        stamp: (stamp > 0).then_some(stamp),
        rate: number(tag.get("rate")),
    }
}

struct Bag {
    token: u128,
    name: String,
    clock: Clock,
}

fn bag_tag(token: u128, name: &str, clock: Clock) -> Tag {
    let mut fields = vec![
        (
            "token",
            Tag::String(format!("{token:032x}").as_str().into()),
        ),
        ("name", Tag::String(name.into())),
        ("rot", Tag::Float(clock.rot.to_bits())),
        ("stamp", Tag::Long(clock.stamp.unwrap_or(0) as i64)),
    ];
    if let Some(rate) = clock.rate {
        fields.push(("rate", Tag::Float(rate.to_bits())));
    }
    Tag::compound(fields)
}

fn read_bag(tag: &Tag) -> Option<Bag> {
    let Some(Tag::String(token)) = tag.get("token") else {
        return None;
    };
    let token = u128::from_str_radix(&token.to_string_lossy(), 16).ok()?;
    let name = match tag.get("name") {
        Some(Tag::String(s)) => s.to_string_lossy(),
        _ => String::new(),
    };
    Some(Bag {
        token,
        name,
        clock: clock_of(tag, number(tag.get("rot")).unwrap_or(0.0)),
    })
}

fn resource_bag(res: &ItemResource) -> Option<Bag> {
    read_bag(&res.component(&ComponentId::new(BAGGED_COMPONENT)?)?)
}

fn with_bag(
    host: &dyn Host,
    stack: &ItemStack,
    token: u128,
    name: &str,
    clock: Clock,
) -> Option<ItemStack> {
    let id = ComponentId::new(BAGGED_COMPONENT)?;
    ItemResource::of(stack)
        .with_component(host, &id, bag_tag(token, name, clock))
        .ok()?
        .to_stack(stack.count())
}

// ----------------------------------------------------------------------------------- thawing

fn has_clock(id: &str) -> bool {
    part_spoil::is_loose_part(id) || perish::is_food(id) || id == BAGGED_BODY
}

/// `stack` with its clock running again from `now`; None when it was not frozen.
fn thawed(host: &dyn Host, stack: &ItemStack, now: u64) -> Option<ItemStack> {
    let id = stack.item().id(host)?;
    let res = ItemResource::of(stack);
    let now = now.max(1);
    if part_spoil::is_loose_part(id) {
        let data = part_item::resource_part(&res)?;
        if data.stamp != 0 || part_item::resource_rate(&res) != Some(0.0) {
            return None;
        }
        return part_item::with_part_rate(host, &res, PartData { stamp: now, ..data }, None)?
            .to_stack(stack.count());
    }
    if id == BAGGED_BODY {
        let bag = resource_bag(&res)?;
        if !bag.clock.is_frozen() {
            return None;
        }
        return with_bag(host, stack, bag.token, &bag.name, bag.clock.thawed(now));
    }
    if !perish::is_food(id) {
        return None;
    }
    let spoil = part_item::resource_spoil(&res)?;
    if spoil.stamp != 0 || spoil.rate != Some(0.0) {
        return None;
    }
    part_item::with_spoil(
        host,
        stack,
        Spoil {
            rot: spoil.rot,
            stamp: now,
            rate: None,
        },
    )
}

/// A bagged body carried where it rots at `rate`; None when nothing worth writing changed.
fn settled(host: &dyn Host, stack: &ItemStack, rate: f32, now: u64) -> Option<ItemStack> {
    let bag = resource_bag(&ItemResource::of(stack))?;
    let next = net_cells::settle_body(bag.clock, rate, now);
    let same = bag.clock.stamp.is_some()
        && bag.clock.rate == Some(rate)
        && next.rot - bag.clock.rot < 0.01;
    if same {
        None
    } else {
        with_bag(host, stack, bag.token, &bag.name, next)
    }
}

/// A stack with a clock met outside a cell: thawed, a bagged body settled at `rate`, its bag noted in `seen`.
fn met(
    host: &dyn Host,
    stack: &ItemStack,
    rate: Option<f32>,
    now: u64,
    seen: &mut Vec<u128>,
) -> Option<ItemStack> {
    let thaw = thawed(host, stack, now);
    if stack.item().id(host) != Some(BAGGED_BODY) {
        return thaw;
    }
    let current = thaw.as_ref().unwrap_or(stack);
    seen.extend(resource_bag(&ItemResource::of(current)).map(|b| b.token));
    let settle = rate.and_then(|r| settled(host, current, r, now));
    settle.or(thaw)
}

fn note_seen(state: &mut State, seen: &[u128], now: u64) {
    if seen.is_empty() {
        return;
    }
    for camp in &mut state.camps {
        if camp.saw_bags(seen, now) {
            state.dirty = true;
        }
    }
}

/// Every [`part_spoil::PASS`] ticks: frozen stacks in inventories, on the ground and in colonists' cargo run again.
pub fn pass(host: &mut dyn ServerHost, level: LevelRef, state: &mut State, now: u64) {
    let mut seen = std::mem::take(&mut *SEEN.lock().unwrap_or_else(|e| e.into_inner()));
    for player in host.players().server_players() {
        if player.level(&*host) != Some(level) {
            continue;
        }
        let Some(here) = player
            .body(&*host)
            .and_then(|body| body.entity().position(&*host))
        else {
            continue;
        };
        let ctx = super::part_block::held_ctx(state, floor(here), Where::HeldPlayer);
        let rate = if ctx.in_freezer_room {
            0.0
        } else {
            perish::rate(ctx.room_c.unwrap_or(20.0))
        };
        inventory(host, player, rate, now, &mut seen);
        ground(host, level, here, now, &mut seen);
    }
    for cargo in state.cargo.values_mut() {
        for stack in cargo.stacks.iter_mut() {
            if !stack.item().id(&*host).is_some_and(has_clock) {
                continue;
            }
            if let Some(new) = met(&*host, stack, None, now, &mut seen) {
                *stack = new;
                state.dirty = true;
            }
        }
    }
    note_seen(state, &seen, now);
}

fn inventory(
    host: &mut dyn ServerHost,
    player: PlayerRef,
    rate: f32,
    now: u64,
    seen: &mut Vec<u128>,
) {
    let h: &dyn Host = &*host;
    let found: Vec<(u32, ItemStack)> = player
        .with_inventory(h, |view| {
            view.iter()
                .filter(|(slot, _)| *slot <= LAST_SLOT)
                .filter_map(|(slot, v)| {
                    v.item()
                        .id(h)
                        .is_some_and(has_clock)
                        .then(|| v.project().map(|s| (slot, s)))
                        .flatten()
                })
                .collect()
        })
        .unwrap_or_default();
    for (slot, stack) in found {
        if let Some(new) = met(&*host, &stack, Some(rate), now, seen) {
            let _ = player.set_inventory_slot(host, slot, Some(new));
        }
    }
}

fn ground(
    host: &mut dyn ServerHost,
    level: LevelRef,
    here: [f64; 3],
    now: u64,
    seen: &mut Vec<u128>,
) {
    let (min, max) = (
        [here[0] - RADIUS, here[1] - 32.0, here[2] - RADIUS],
        [here[0] + RADIUS, here[1] + 32.0, here[2] + RADIUS],
    );
    let mut found: Vec<(ItemEntityRef, ItemStack)> = Vec::new();
    let _ = level.visit_entities_in(&*host, min, max, &mut |e| {
        if let Some(ie) = host.item_entity(e) {
            if let Some(Some(stack)) = ie.with_stack(&*host, |v| {
                v.item()
                    .id(&*host)
                    .is_some_and(has_clock)
                    .then(|| v.project())
                    .flatten()
            }) {
                found.push((ie, stack));
            }
        }
        ControlFlow::Continue(())
    });
    for (entity, stack) in found {
        if let Some(new) = met(&*host, &stack, None, now, seen) {
            let _ = entity.set_stack(host, Some(new));
        }
    }
}

/// A container is opened: its frozen stacks run again, each back into its own slot.
pub fn container_opened(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3]) {
    let now = level.game_time(&*host).unwrap_or(0).max(0) as u64;
    let Some(cap) = level.capability(host, &ITEMS, pos, None) else {
        return;
    };
    let mut seen = Vec::new();
    for slot in 0..cap.size(host) {
        let n = cap.amount(host, slot);
        if n == 0 {
            continue;
        }
        let Some(res) = cap.resource(host, slot) else {
            continue;
        };
        if !res.item().id(&*host).is_some_and(has_clock) {
            continue;
        }
        let Some(stack) = res.to_stack(1) else {
            continue;
        };
        let Some(new) = met(&*host, &stack, None, now, &mut seen) else {
            continue;
        };
        let new = ItemResource::of(&new);
        // All or nothing: a container that will not take it back keeps the stack as it was.
        let _ = host.transaction(|h, tx| {
            let out = cap.extract_at(h, tx, slot, &res, n).map_err(|_| ())?;
            let back = cap.insert_at(h, tx, slot, &new, n).map_err(|_| ())?;
            if out == n && back == n {
                Ok(())
            } else {
                Err(())
            }
        });
    }
    let _ = state::try_with_state(|s| note_seen(s, &seen, now));
}

// ----------------------------------------------------------------------------------- the body bag

/// The body lying at `pos` into the bag `token`; None while the state is held.
pub(super) fn bag_record(
    player: u128,
    pos: Pos,
    token: u128,
    now: u64,
) -> Option<Result<(String, f32), BagError>> {
    state::try_with_state(|s| {
        let ctx = super::part_block::held_ctx(s, pos, Where::HeldPlayer);
        let rate = perish::rate(ctx.room_c.unwrap_or(15.0));
        for camp in &mut s.camps {
            match camp.bag_corpse(player, pos, token, rate, now) {
                Err(BagError::NoCorpse) => {}
                out => {
                    s.dirty |= out.is_ok();
                    return out;
                }
            }
        }
        Err(BagError::NoCorpse)
    })
}

/// The body of bag `token` out at `at`; None while the state is held.
pub(super) fn unbag_record(
    player: u128,
    token: u128,
    rot: f32,
    at: Pos,
    now: u64,
) -> Option<Result<Unbagged, BagError>> {
    state::try_with_state(|s| {
        for camp in &mut s.camps {
            match camp.unbag_corpse(player, token, rot, at, now) {
                Err(BagError::NoCorpse) => {}
                out => {
                    s.dirty |= out.is_ok();
                    return out;
                }
            }
        }
        Err(BagError::NoCorpse)
    })
}

/// The bag `token` is gone for good; its things fall at `at`, or at the camp's centre with none.
pub(super) fn drop_record(token: u128, at: Option<Pos>) -> bool {
    state::try_with_state(|s| {
        for camp in &mut s.camps {
            let here = at.unwrap_or(camp.center);
            if camp.destroy_bagged(token, here) {
                s.dirty = true;
                return true;
            }
        }
        false
    })
    .unwrap_or(false)
}

fn refusal(error: BagError) -> Line {
    match error {
        BagError::NoCorpse => line!(
            "message.foundry_settlements.bag_no_body",
            "No body of a colony is in this."
        ),
        BagError::NotYours => line!(
            "message.foundry_settlements.bag_not_yours",
            "You may not move the dead of this colony."
        ),
        BagError::Carried => line!(
            "message.foundry_settlements.bag_carried",
            "Someone is carrying that body."
        ),
        BagError::Full => line!(
            "message.foundry_settlements.bag_full",
            "The colony cannot keep track of any more bodies."
        ),
    }
}

fn busy() -> Line {
    line!(
        "message.foundry_settlements.bag_busy",
        "Try again in a moment."
    )
}

fn set_hand(host: &mut dyn ServerHost, player: PlayerRef, hand: Hand, stack: ItemStack) -> bool {
    let Some(living) = player
        .body(&*host)
        .and_then(|body| host.living(body.entity()))
    else {
        return false;
    };
    living.set_hand_item(host, hand, Some(stack)) == Ok(true)
}

fn bag_up(
    host: &mut dyn ServerHost,
    player: PlayerRef,
    level: LevelRef,
    hand: Hand,
    pos: Pos,
) -> Line {
    let (Some(bag), Ok(air)) = (item(&*host, BAGGED_BODY), air(&*host)) else {
        return busy();
    };
    let mut bytes = [0u8; 16];
    if getrandom::getrandom(&mut bytes).is_err() {
        return busy();
    }
    let token = u128::from_le_bytes(bytes);
    let who = player.uuid();
    let now = level.game_time(&*host).unwrap_or(0).max(0) as u64;
    let (name, rot) = match bag_record(who, pos, token, now) {
        Some(Ok(taken)) => taken,
        Some(Err(why)) => return refusal(why),
        None => return busy(),
    };
    let clock = Clock {
        rot,
        stamp: Some(now.max(1)),
        rate: None,
    };
    let Some(full) = with_bag(&*host, &bag, token, &name, clock) else {
        let _ = unbag_record(who, token, rot, pos, now);
        return busy();
    };
    super::damage::excuse(pos);
    let _ = level.set_block(host, pos, air, BlockUpdateFlags::CLIENTS);
    if !set_hand(host, player, hand, full.clone()) {
        let _ = level.spawn_item(
            host,
            f64::from(pos[0]) + 0.5,
            f64::from(pos[1]) + 0.3,
            f64::from(pos[2]) + 0.5,
            full,
            10,
        );
    }
    line!(
        "message.foundry_settlements.bag_taken",
        "%s's body is in the bag.",
        name
    )
}

fn air(host: &dyn ServerHost) -> Result<BlockState, ()> {
    let states = host.block_states();
    states
        .metadata()
        .and_then(|meta| meta.default_state(meta.key("minecraft:air")?).ok())
        .ok_or(())
}

fn lay_down(
    host: &mut dyn ServerHost,
    player: PlayerRef,
    level: LevelRef,
    hand: Hand,
    stack: &ItemStack,
    to: Pos,
) -> Line {
    let Some(bag) = resource_bag(&ItemResource::of(stack)) else {
        return refusal(BagError::NoCorpse);
    };
    if !super::legacy_bodies::safe_placement(&*host, level, to) {
        return line!(
            "message.foundry_settlements.bag_no_room",
            "There is no room here to lay the body down."
        );
    }
    let Some(empty) = item(&*host, BODY_BAG) else {
        return busy();
    };
    let now = level.game_time(&*host).unwrap_or(0).max(0) as u64;
    let rot = net_cells::settle_body(bag.clock, 0.0, now).rot;
    let out = match unbag_record(player.uuid(), bag.token, rot, to, now) {
        Some(Ok(out)) => out,
        Some(Err(why)) => return refusal(why),
        None => return busy(),
    };
    set_hand(host, player, hand, empty);
    match out {
        Unbagged::Laid(name) => line!(
            "message.foundry_settlements.bag_laid",
            "You lay %s's body down.",
            name
        ),
        Unbagged::Remains(name) => line!(
            "message.foundry_settlements.bag_remains",
            "Only the belongings of %s are left.",
            name
        ),
    }
}

/// An empty bag used on a lying body takes it; a full one used on a block lays it there.
pub fn use_item_on_block(host: &mut dyn ServerHost, event: &mut UseItemOnBlockEvent<'_>) -> Flow {
    if event.phase != UsePhase::ItemAfterBlock {
        return Flow::Continue;
    }
    let Some(stack) = event.click.stack else {
        return Flow::Continue;
    };
    let (full, empty) = {
        let id = stack.item().id(&*host);
        (id == Some(BAGGED_BODY), id == Some(BODY_BAG))
    };
    if !full && !empty {
        return Flow::Continue;
    }
    let Some(player) = host.player(event.click.player) else {
        return Flow::Continue;
    };
    let Some(level) = player.level(&*host) else {
        return Flow::Continue;
    };
    let (pos, face) = (event.click.pos, event.click.hit.face);
    if empty
        && !level
            .block_state(&*host, pos)
            .is_some_and(|s| s.block().id(&*host) == Some(corpses::BLOCK))
    {
        return Flow::Continue;
    }
    let said = if host.level(super::DIMENSION) != Some(level) {
        line!(
            "message.foundry_settlements.bag_overworld",
            "A body can only be laid down in the overworld."
        )
    } else if full {
        lay_down(
            host,
            player,
            level,
            event.click.hand,
            stack,
            [pos[0] + face[0], pos[1] + face[1], pos[2] + face[2]],
        )
    } else {
        bag_up(host, player, level, event.click.hand, pos)
    };
    let _ = player.action_bar(host, lang::text(&said));
    *event.cancellation_result = InteractionResult::SuccessServer;
    Flow::Cancel
}

/// A bagged body never despawns: at the end of its life a new item takes its place.
pub fn item_expire(host: &mut dyn ServerHost, event: &mut ItemExpireEvent) {
    let found = event.item.with_stack(&*host, |v| {
        (v.item().id(&*host) == Some(BAGGED_BODY))
            .then(|| v.project())
            .flatten()
    });
    let Some(Some(stack)) = found else { return };
    let entity = event.item.entity();
    let (Some(at), Some(level)) = (entity.position(&*host), entity.level(&*host)) else {
        return;
    };
    if event.item.set_stack(host, None) != Ok(true) {
        event.extra_life = 6000;
        return;
    }
    if !matches!(
        level.spawn_item(host, at[0], at[1], at[2], stack.clone(), 10),
        Ok(Some(_))
    ) {
        let _ = event.item.set_stack(host, Some(stack));
        event.extra_life = 6000;
    }
}

struct BaggedPart;

#[mod_api::sunrise_part]
impl ItemPart for BaggedPart {
    fn item_destroyed(&self, host: &mut dyn ServerHost, event: &mut ItemDestroyedEvent<'_, '_>) {
        let Some(bag) = resource_bag(&ItemResource::of(event.stack)) else {
            return;
        };
        let at = event.item.entity().position(&*host).map(floor);
        drop_record(bag.token, at);
    }

    /// The void destroys without telling `item_destroyed`.
    fn on_entity_item_update(&self, event: &mut OnEntityItemUpdateEvent<'_>) -> Flow {
        let fallen = event.subject.with_view(|view| {
            (view.position()[1] < VOID_Y)
                .then(|| view.with_stack(|v| v.project()).flatten())
                .flatten()
        });
        if let Some(bag) = fallen
            .flatten()
            .and_then(|s| resource_bag(&ItemResource::of(&s)))
        {
            drop_record(bag.token, None);
        }
        Flow::Continue
    }
}

// ----------------------------------------------------------------------------------- client

fn group_line(group: Group) -> Text {
    match group {
        Group::Food => crate::tr!(
            "tooltip.foundry_settlements.food_cell",
            "Holds only food. Nothing spoils inside."
        ),
        Group::Organ => crate::tr!(
            "tooltip.foundry_settlements.organ_cell",
            "Holds only body parts. Nothing rots inside."
        ),
        Group::Corpse => crate::tr!(
            "tooltip.foundry_settlements.corpse_cell",
            "Holds only bodies. Nothing rots inside."
        ),
    }
}

pub fn tooltip(host: &dyn ClientHost, event: &mut ItemTooltipEvent<'_>) {
    let Some(id) = event.stack.item().id(host) else {
        return;
    };
    let lines: Vec<Text> = if let Some(cell) = net_cells::cell_of(id) {
        vec![group_line(cell.group)]
    } else if id == BODY_BAG {
        vec![crate::tr!(
            "tooltip.foundry_settlements.body_bag",
            "Use it on a lying body to take the body with you."
        )]
    } else if id == BAGGED_BODY {
        let Some(bag) = event
            .stack
            .project()
            .and_then(|s| resource_bag(&ItemResource::of(&s)))
        else {
            return;
        };
        let stage = match corpses::stage_of(bag.clock.rot) {
            corpses::Stage::Fresh => {
                crate::tr!("tooltip.foundry_settlements.bagged_fresh", "Fresh")
            }
            corpses::Stage::Rotting => {
                crate::tr!("tooltip.foundry_settlements.bagged_rotting", "Rotting")
            }
            corpses::Stage::Dessicated => {
                crate::tr!("tooltip.foundry_settlements.bagged_dry", "Dried out")
            }
        };
        let mut lines = vec![
            crate::tr!(
                "tooltip.foundry_settlements.bagged_name",
                "Body of %s",
                bag.name
            ),
            stage,
        ];
        if bag.clock.is_frozen() {
            lines.push(crate::tr!(
                "tooltip.foundry_settlements.spoil_frozen",
                "Frozen: does not spoil"
            ));
        }
        lines
    } else {
        return;
    };
    for (i, text) in lines.into_iter().enumerate() {
        let mut style = TextStyle::default();
        style.color = Some("#aaaaaa".to_owned());
        let at = (i + 1).min(event.lines.len());
        let _ = event.lines.insert(at, text.with_style(style), u32::MAX);
    }
}

#[cfg(feature = "ae2")]
fn fill_tab(host: &dyn Host, event: &mut BuildCreativeModeTabContentsEvent<'_>) {
    for id in net_cells::items() {
        if let Some(stack) = item(host, &id) {
            let _ = event.output.insert(
                CreativeTabPlacement::Last,
                stack,
                CreativeTabVisibility::Both,
            );
        }
    }
}

/// The cells and their parts are in the creative tab only with AE2.
pub fn creative_tab(host: &mut HostSide<'_>, event: &mut BuildCreativeModeTabContentsEvent<'_>) {
    if event.tab != "foundry_settlements:main" {
        return;
    }
    match host {
        HostSide::Server(host) => {
            let host = &mut **host;
            mod_api::if_installed!(host, ae2, {
                fill_tab(&*host, event);
            });
        }
        HostSide::Client(host) => {
            let host = &mut **host;
            mod_api::if_installed!(host, ae2, {
                fill_tab(&*host, event);
            });
        }
    }
}

#[cfg(feature = "ae2")]
mod on {
    use super::*;
    use crate::core::net_cells::{Cell, Stored, TYPES};
    use ::ae2::api::hosts::{self, CellHandler, CellInventory, CellStatus};
    use ::ae2::api::{Actionable, AeKey, KeyType};
    use std::sync::{Once, OnceLock};

    /// How many frozen forms are remembered for the keys they came from.
    const MAX_ALIASES: usize = 1024;

    static CELL_KEYS: OnceLock<Vec<(ItemKey, Cell)>> = OnceLock::new();
    /// `(given, stored)`: a crafting job takes back what it put in by the key it gave.
    static ALIASES: Mutex<Vec<(AeKey, AeKey, u64)>> = Mutex::new(Vec::new());
    /// Ticks an alias lasts: longer, and the time in the cell would count as rot in what comes out by the old key.
    const ALIAS_TICKS: u64 = 1200;
    static HANDLER: Handler = Handler;

    pub(super) fn register(r: &mut dyn Registrar) {
        let keys = net_cells::cells()
            .map(|c| (r.item_key(&c.id()), c))
            .collect();
        let _ = CELL_KEYS.set(keys);
    }

    /// Gives AE2 the cells and the veto, once a process.
    pub fn ensure_registered() {
        static ONCE: Once = Once::new();
        ONCE.call_once(|| match hosts::register_cell_handler(&HANDLER) {
            Ok(()) => hosts::register_cell_veto(veto),
            Err(e) => log::error!("AE2 refused the food, organ and corpse cells: {e:?}"),
        });
    }

    fn veto(_host: &dyn Host, key: &AeKey) -> bool {
        key.key_type() == KeyType::Items && net_cells::group_of(key.id()).is_some()
    }

    fn patch_of(key: &AeKey) -> Option<Compound> {
        let hex = key.components();
        if hex.is_empty() {
            return Some(Compound::default());
        }
        let bytes: Vec<u8> = (0..hex.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(hex.get(i..i + 2)?, 16).ok())
            .collect::<Option<_>>()?;
        match Tag::from_network_bytes(&bytes, None).ok()? {
            (Tag::Compound(patch), _) => Some(patch),
            _ => None,
        }
    }

    fn rekey(key: &AeKey, patch: Compound) -> Option<AeKey> {
        let hex: String = if patch.is_empty() {
            String::new()
        } else {
            Tag::Compound(patch)
                .to_network_bytes()
                .ok()?
                .iter()
                .map(|b| format!("{b:02x}"))
                .collect()
        };
        Some(AeKey::item(
            key.id(),
            &hex,
            key.fuzzy_search_value(),
            key.fuzzy_search_max_value(),
        ))
    }

    fn frozen_fields(clock: Clock) -> [(&'static str, Tag); 2] {
        [
            ("stamp", Tag::Long(clock.stamp.unwrap_or(0) as i64)),
            ("rate", Tag::Float(clock.rate.unwrap_or(0.0).to_bits())),
        ]
    }

    /// The key a cell stores for `key`; None for food that has rotted away.
    fn cold(key: &AeKey, now: u64) -> Option<AeKey> {
        let group = net_cells::group_of(key.id())?;
        let component = match group {
            Group::Food => part_spoil::SPOIL_COMPONENT,
            Group::Organ => crate::core::part_items::COMPONENT,
            Group::Corpse => BAGGED_COMPONENT,
        };
        let mut patch = patch_of(key)?;
        let Some(tag) = patch.get_str(component).cloned() else {
            return Some(key.clone());
        };
        if clock_of(&tag, 0.0).is_frozen() {
            return Some(key.clone());
        }
        let new = match group {
            Group::Food => {
                let Some(days) = perish::rot_days(key.id()) else {
                    return Some(key.clone());
                };
                match net_cells::freeze_food(
                    clock_of(&tag, number(tag.get("rot")).unwrap_or(0.0)),
                    days,
                    now,
                ) {
                    Stored::Plain => None,
                    Stored::Frozen(c) => {
                        let [stamp, rate] = frozen_fields(c);
                        Some(Tag::compound([
                            ("rot", Tag::Float(c.rot.to_bits())),
                            stamp,
                            rate,
                        ]))
                    }
                    Stored::Spoiled => return None,
                }
            }
            Group::Organ => {
                let hp = number(tag.get("hp")).unwrap_or(1.0);
                let rot = part_spoil::rot_of_age(number(tag.get("age")).unwrap_or(0.0));
                match net_cells::freeze_part(clock_of(&tag, rot), hp, now) {
                    Stored::Plain => None,
                    Stored::Frozen(c) => {
                        let [stamp, rate] = frozen_fields(c);
                        let age = Tag::Float((c.rot * part_spoil::PART_ROT_DAYS).to_bits());
                        Some(Tag::compound([
                            ("hp", Tag::Float(hp.to_bits())),
                            ("age", age),
                            stamp,
                            rate,
                        ]))
                    }
                    Stored::Spoiled => return None,
                }
            }
            Group::Corpse => {
                let Some(bag) = read_bag(&tag) else {
                    return Some(key.clone());
                };
                Some(bag_tag(
                    bag.token,
                    &bag.name,
                    net_cells::freeze_body(bag.clock, now),
                ))
            }
        };
        match new {
            Some(tag) => {
                patch.insert(component.into(), tag);
            }
            None => {
                patch.remove_str(component);
            }
        }
        rekey(key, patch)
    }

    fn remember(given: &AeKey, stored: &AeKey) {
        let mut aliases = ALIASES.lock().unwrap_or_else(|e| e.into_inner());
        aliases.retain(|(g, s, _)| g != given || s != stored);
        if aliases.len() >= MAX_ALIASES {
            aliases.remove(0);
        }
        aliases.push((
            given.clone(),
            stored.clone(),
            super::super::part_block::now(),
        ));
    }

    fn stored_as(given: &AeKey) -> Vec<AeKey> {
        let aliases = ALIASES.lock().unwrap_or_else(|e| e.into_inner());
        aliases
            .iter()
            .filter(|(g, _, at)| {
                g == given && super::super::part_block::now().saturating_sub(*at) <= ALIAS_TICKS
            })
            .map(|(_, s, _)| s.clone())
            .collect()
    }

    /// AE2's item cell for one group, keeping what goes in frozen.
    struct Cold {
        group: Group,
        inner: Box<dyn CellInventory>,
    }

    impl CellInventory for Cold {
        fn insert(&mut self, key: &AeKey, amount: i64, mode: Actionable) -> i64 {
            if key.key_type() != KeyType::Items || net_cells::group_of(key.id()) != Some(self.group)
            {
                return 0;
            }
            let Some(stored) = cold(key, super::super::part_block::now()) else {
                return 0;
            };
            let taken = self.inner.insert(&stored, amount, mode);
            if taken > 0 && mode == Actionable::Modulate && stored != *key {
                remember(key, &stored);
            }
            taken
        }

        fn extract(&mut self, key: &AeKey, amount: i64, mode: Actionable) -> i64 {
            let mut got = self.inner.extract(key, amount, mode);
            if got < amount {
                for stored in stored_as(key) {
                    if stored != *key {
                        got += self.inner.extract(&stored, amount - got, mode);
                    }
                }
            }
            got
        }

        fn list(&self) -> Vec<(AeKey, i64)> {
            let out = self.inner.list();
            if self.group == Group::Corpse {
                let tokens = out
                    .iter()
                    .filter(|(k, _)| k.id() == BAGGED_BODY)
                    .filter_map(|(k, _)| patch_of(k)?.get_str(BAGGED_COMPONENT).and_then(read_bag));
                let mut seen = SEEN.lock().unwrap_or_else(|e| e.into_inner());
                for bag in tokens {
                    if !seen.contains(&bag.token) {
                        seen.push(bag.token);
                    }
                }
            }
            out
        }

        fn status(&self) -> CellStatus {
            self.inner.status()
        }

        fn idle_drain(&self) -> f64 {
            self.inner.idle_drain()
        }

        fn persist(&mut self, stack: &mut ItemStack) -> bool {
            let changed = self.inner.persist(stack);
            if changed {
                let code = match self.inner.status() {
                    CellStatus::Empty => 0,
                    CellStatus::TypesFull => 2,
                    CellStatus::Full => 3,
                    _ => 1,
                };
                if let Tag::Compound(patch) = Tag::compound([(CELL_STATE, Tag::Int(code))]) {
                    let _ = stack.apply_components(&patch);
                }
            }
            changed
        }

        fn is_preferred_for(&self, key: &AeKey) -> bool {
            self.inner.is_preferred_for(key)
        }
    }

    fn cell_of_stack(stack: &ItemStack) -> Option<Cell> {
        let key = stack.item();
        CELL_KEYS
            .get()?
            .iter()
            .find(|(k, _)| *k == key)
            .map(|(_, c)| *c)
    }

    struct Handler;

    impl CellHandler for Handler {
        fn is_cell(&self, item: &str) -> bool {
            net_cells::cell_of(item).is_some()
        }

        fn open(&self, host: &dyn Host, stack: &ItemStack) -> Option<Box<dyn CellInventory>> {
            let cell = net_cells::cell_of(stack.item().id(host)?)?;
            let size = cell.size();
            let inner =
                hosts::basic_cell(host, stack, KeyType::Items, size.bytes, TYPES, size.drain);
            Some(Box::new(Cold {
                group: cell.group,
                inner,
            }))
        }

        fn status(&self, stack: &ItemStack) -> CellStatus {
            match ComponentId::new(CELL_STATE).and_then(|id| ItemResource::of(stack).component(&id))
            {
                Some(Tag::Int(1)) => CellStatus::NotEmpty,
                Some(Tag::Int(2)) => CellStatus::TypesFull,
                Some(Tag::Int(3)) => CellStatus::Full,
                _ => CellStatus::Empty,
            }
        }

        fn idle_drain(&self, stack: &ItemStack) -> f64 {
            cell_of_stack(stack).map_or(0.0, |c| c.size().drain)
        }

        fn drive_sprite(&self, stack: &ItemStack) -> Option<&'static str> {
            cell_of_stack(stack).map(Cell::drive_sprite)
        }

        fn preserves(&self, _stack: &ItemStack) -> bool {
            true
        }
    }
}
