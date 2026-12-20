//! Mob sellers (MOBS T0): the caravan's trade window, priced and settled against the clicking player's
//! inventory. Storage goes through [`Till`], so the trade flow runs under test.

use crate::core::mobs::seller::{self as trade, Held, Refusal, SellerData, SellerDef, Session};
use crate::core::screens::Screen;
use crate::core::traders::Act as Deal;
use crate::core::ui::{self, build::Targets, view::View};
use crate::core::Line;
use crate::engine::screens::{Open, Shown, no_camp};
use crate::engine::state::{State, try_with_state, with_state};
use crate::line;
use mod_api::*;
use std::collections::BTreeMap;
use std::sync::OnceLock;

pub const ATTACHMENT: &str = "foundry_settlements:seller";
pub const DATA_MAP: &str = "foundry_settlements:sellers";
const RECHECK_TICKS: u64 = 20;
const SAVE_KEY: &str = "json";

static SAVED: OnceLock<AttachmentKey<Compound>> = OnceLock::new();
const CODEC: AttachmentCodec<Compound> = AttachmentCodec { encode: |c, _| Ok(Some(c.clone())), decode: |c, _| Ok(c.clone()) };

struct SellersMap;

impl DataMap for SellersMap {
    type Entry = EntityTypeKey;
    type Value = SellerDef;

    fn id(&self) -> &str {
        DATA_MAP
    }

    fn decode(&self, value: &Tag) -> Option<SellerDef> {
        crate::engine::animals::decoded(DATA_MAP, value)
    }
}

pub fn register(r: &mut dyn Registrar) {
    if let Ok(key) = r.register_attachment_type(AttachmentDescriptor::new(ATTACHMENT, Compound::new).serialize(CODEC)) {
        let _ = SAVED.set(key);
    }
    r.register_data_map(SellersMap);
}

pub(crate) fn to_saved(data: &SellerData) -> Option<Compound> {
    let mut out = Compound::new();
    out.insert(JavaString::from(SAVE_KEY), Tag::ByteArray(::serde_json::to_vec(data).ok()?));
    Some(out)
}

pub(crate) fn from_saved(saved: &Compound) -> Option<SellerData> {
    let Some(Tag::ByteArray(bytes)) = saved.get(&JavaString::from(SAVE_KEY)) else { return None };
    ::serde_json::from_slice(bytes).map_err(|e| log::error!("a seller's saved data can't be read: {e}")).ok()
}

/// What a mob has saved; `Bad` is never reseeded.
#[derive(Debug, PartialEq)]
pub enum Stored {
    Absent,
    Bad,
    Data(SellerData),
}

/// The game storage a trade reads and writes.
pub trait Till {
    /// The live mob `player` may trade with now: present, alive, in their level and in reach.
    fn check(&self, host: &mut dyn ServerHost, player: u128, mob: u128) -> Result<EntityRef, Line>;
    fn def(&self, host: &mut dyn ServerHost, kind: &str) -> Option<SellerDef>;
    fn read(&self, host: &mut dyn ServerHost, mob: EntityRef) -> Stored;
    fn write(&self, host: &mut dyn ServerHost, tx: &TransactionContext, mob: EntityRef, data: &SellerData) -> Result<(), ()>;
    fn slots(&self, host: &mut dyn ServerHost, player: u128) -> Option<Vec<Option<Held>>>;
    fn set_slot(&self, host: &mut dyn ServerHost, tx: &TransactionContext, player: u128, slot: u32, stack: Option<(&str, u32)>) -> Result<(), ()>;
    fn max_stack(&self, host: &dyn ServerHost, item: &str) -> Option<u32>;
    fn tell(&self, host: &mut dyn ServerHost, player: u128, line: &Line);
    /// Per-kind refusals (piglin goodwill); may run with the state held.
    fn may_trade(&self, _host: &mut dyn ServerHost, _player: u128, _mob: EntityRef, _kind: &str) -> bool {
        true
    }
    /// Stock ids of a `kind` seller this player may not see or buy.
    fn hidden(&self, _player: u128, _kind: &str) -> &'static [&'static str] {
        &[]
    }
    /// A saddled strider beside `mob`; spawning isn't journaled, so a failed trade discards it.
    fn spawn_strider(&self, _host: &mut dyn ServerHost, _mob: EntityRef) -> Option<EntityRef> {
        None
    }
    fn discard(&self, _host: &mut dyn ServerHost, _entity: EntityRef) {}
}

fn gone() -> Line {
    line!("message.foundry_settlements.seller_gone", "The trader is out of reach.")
}

/// The player's inventory and the mob's attachment.
pub struct Game;

impl Till for Game {
    fn check(&self, host: &mut dyn ServerHost, player: u128, mob: u128) -> Result<EntityRef, Line> {
        let player = host.player(player).ok_or_else(gone)?;
        let body = player.body(&*host).ok_or_else(gone)?;
        if body.entity().is_alive(&*host) != Some(true) || player.is_spectator(&*host) == Some(true) {
            return Err(gone());
        }
        let level = player.level(&*host).ok_or_else(gone)?;
        let entity = level.entity_by_uuid(&*host, EntityUuid(mob)).filter(|e| e.is_alive(&*host) == Some(true)).ok_or_else(gone)?;
        let near = body.entity().position(&*host).zip(entity.position(&*host)).is_some_and(|(a, b)| trade::in_reach(a, b));
        if !near {
            return Err(gone());
        }
        Ok(entity)
    }

    fn def(&self, host: &mut dyn ServerHost, kind: &str) -> Option<SellerDef> {
        let tag = data_map_value(&*host, "minecraft:entity_type", kind, DATA_MAP).ok().flatten()?;
        crate::engine::animals::decoded(DATA_MAP, &tag)
    }

    fn read(&self, host: &mut dyn ServerHost, mob: EntityRef) -> Stored {
        let Some(saved) = SAVED.get() else { return Stored::Bad };
        match saved.get_existing(host, Holder::Entity(mob.id().get()), |v| v.cloned()) {
            Ok(None) => Stored::Absent,
            Ok(Some(data)) => from_saved(&data).map_or(Stored::Bad, Stored::Data),
            Err(_) => Stored::Bad,
        }
    }

    fn write(&self, host: &mut dyn ServerHost, _tx: &TransactionContext, mob: EntityRef, data: &SellerData) -> Result<(), ()> {
        let saved = SAVED.get().ok_or(())?;
        let data = to_saved(data).ok_or(())?;
        saved.set(host, Holder::Entity(mob.id().get()), data).map(|_| ()).map_err(|_| ())
    }

    fn slots(&self, host: &mut dyn ServerHost, player: u128) -> Option<Vec<Option<Held>>> {
        let player = host.player(player)?;
        let h: &dyn Host = &*host;
        player.with_inventory(h, |inv| {
            (0..trade::SLOTS)
                .map(|i| {
                    let view = inv.get(i)?;
                    if view.count() == 0 {
                        return None;
                    }
                    let item = view.item().id(h).unwrap_or_default().to_owned();
                    let plain = view.project().is_some_and(|stack| ItemResource::of(&ItemStack::of(stack.item())).matches(&stack));
                    Some(Held { item, count: view.count(), plain })
                })
                .collect()
        })
    }

    fn set_slot(&self, host: &mut dyn ServerHost, _tx: &TransactionContext, player: u128, slot: u32, stack: Option<(&str, u32)>) -> Result<(), ()> {
        let player = host.player(player).ok_or(())?;
        let stack = match stack {
            Some((item, count)) => {
                let key = Identifier::parse(item).ok().and_then(|id| host.item_key(&id)).ok_or(())?;
                Some(ItemStack::new(key, count).ok_or(())?)
            }
            None => None,
        };
        player.set_inventory_slot(host, slot, stack).map_err(|_| ())
    }

    fn max_stack(&self, host: &dyn ServerHost, item: &str) -> Option<u32> {
        let key = host.item_key(&Identifier::parse(item).ok()?)?;
        host.max_stack_size(key)
    }

    fn tell(&self, host: &mut dyn ServerHost, player: u128, line: &Line) {
        if let Some(player) = host.player(player) {
            let _ = player.tell(host, crate::engine::lang::text(line));
        }
    }

    fn may_trade(&self, host: &mut dyn ServerHost, player: u128, mob: EntityRef, kind: &str) -> bool {
        super::piglins::may_trade(&*host, player, mob, kind)
    }

    fn hidden(&self, player: u128, kind: &str) -> &'static [&'static str] {
        super::piglins::hidden_goods(player, kind)
    }

    fn spawn_strider(&self, host: &mut dyn ServerHost, mob: EntityRef) -> Option<EntityRef> {
        let level = mob.level(&*host)?;
        let at = mob.position(&*host)?;
        let saddle = host.item_key(&Identifier::parse("minecraft:saddle").ok()?)?;
        let saddle = ItemStack::new(saddle, 1)?;
        let strider = level.spawn_mob(host, "minecraft:strider", at, SpawnReason::Event)?;
        // Vanilla may seat a jockey on a fresh strider; the buyer pays for the strider only.
        let mut riders = Vec::new();
        let _ = strider.visit_passengers(&*host, &mut |rider| {
            riders.push(rider);
            std::ops::ControlFlow::Continue(())
        });
        for rider in riders {
            self.discard(host, rider);
        }
        if !host.living(strider).is_some_and(|l| l.set_equipment(host, EquipmentSlot::Saddle, Some(saddle)).is_ok_and(|ok| ok)) {
            self.discard(host, strider);
            return None;
        }
        if let Some(mob) = host.mob(strider) {
            let _ = mob.set_persistence_required(host);
        }
        Some(strider)
    }

    fn discard(&self, host: &mut dyn ServerHost, entity: EntityRef) {
        if !entity.discard(host) {
            log::warn!("could not discard a sold strider or its rider");
        }
    }
}

fn visible(mut data: SellerData, hidden: &[&str]) -> SellerData {
    data.stock.retain(|o| !hidden.contains(&o.item.as_str()));
    data
}

fn tell(till: &dyn Till, host: &mut dyn ServerHost, player: u128, line: Line) -> Option<Line> {
    till.tell(host, player, &line);
    Some(line)
}

fn close_menu(host: &mut dyn ServerHost, player: u128) {
    let Some(menu) = host.player(player).and_then(|p| p.container_menu(&*host)) else { return };
    let _ = menu.close_container(host);
}

/// The live mob and its usable data, or why the trade can't go on.
fn revalidate(till: &dyn Till, host: &mut dyn ServerHost, player: u128, mob: u128) -> Result<(EntityRef, SellerData), Line> {
    let entity = till.check(host, player, mob)?;
    let data = match till.read(host, entity) {
        Stored::Data(data) if data.usable() => data,
        _ => return Err(Refusal::Unusable.line()),
    };
    if !till.may_trade(host, player, entity, &data.kind) {
        return Err(line!("message.foundry_settlements.seller_refuses", "The trader will not trade with you."));
    }
    if data.closed_until > 0 {
        let now = host.level(crate::engine::DIMENSION).and_then(|l| l.game_time(&*host)).unwrap_or(0).max(0) as u64;
        if now < data.closed_until {
            return Err(line!("message.foundry_settlements.seller_refuses", "The trader will not trade with you."));
        }
    }
    Ok((entity, data))
}

/// Seeds the mob from the data map the first time; `false` if it cannot trade.
pub(crate) fn ensure(till: &dyn Till, host: &mut dyn ServerHost, mob: EntityRef, kind: &str, uuid: u128) -> bool {
    match till.read(host, mob) {
        Stored::Data(data) if data.usable() => true,
        Stored::Data(_) | Stored::Bad => {
            log::error!("the {kind} seller {uuid:032x} has unusable saved data");
            false
        }
        Stored::Absent => {
            let Some(def) = till.def(host, kind) else { return false };
            let data = def.seed(kind, (uuid as u64) ^ ((uuid >> 64) as u64));
            data.usable() && host.transaction(|h, tx| till.write(h, tx, mob, &data)).is_ok()
        }
    }
}

/// Opens the trade window of `mob` for `player`; `false` if it does not trade with them.
pub fn open(host: &mut dyn ServerHost, player: PlayerRef, mob: EntityRef) -> bool {
    let Some(uuid) = mob.uuid(host) else { return false };
    let Some(kind) = mob.kind(&*host).and_then(|k| k.id(&*host)).map(|k| k.as_str().to_owned()) else { return false };
    if !ensure(&Game, host, mob, &kind, uuid) {
        return false;
    }
    if let Err(why) = revalidate(&Game, host, player.uuid(), uuid) {
        tell(&Game, host, player.uuid(), why);
        return false;
    }
    crate::engine::screens::open_seller(host, player, uuid).is_ok()
}

fn session_of(s: &State, player: u128, mob: u128) -> Option<Session> {
    let open = s.screens.get(&player)?;
    match &open.shown {
        Shown::Seller(_, session) if open.screen == (Screen::Seller { mob }) => Some(session.clone()),
        _ => None,
    }
}

fn set_cart(s: &mut State, player: u128, cart: BTreeMap<String, i32>) {
    if let Some(Open { shown: Shown::Seller(_, session), .. }) = s.screens.get_mut(&player) {
        session.cart = cart;
    }
}

fn redraw(s: &mut State, player: u128, mob: u128, scroll: u16) {
    s.redraw.push((player, no_camp(), Screen::Seller { mob }, scroll));
}

fn viewers(s: &State, mob: u128) -> Vec<u128> {
    s.screens.iter().filter(|(_, o)| o.screen == (Screen::Seller { mob })).map(|(&p, _)| p).collect()
}

/// The window's contents and the session it starts with. An in-place redraw of an unchanged seller keeps the cart.
pub(crate) fn view(till: &dyn Till, host: &mut dyn ServerHost, player: u128, mob: u128, in_place: bool, scroll: u16) -> Option<(View, Targets, Session)> {
    let (_, data) = revalidate(till, host, player, mob).ok()?;
    let hidden = till.hidden(player, &data.kind);
    let data = visible(data, hidden);
    let slots = till.slots(host, player)?;
    let mut cart = if in_place { with_state(|s| session_of(s, player, mob)).filter(|x| x.rev == data.rev).map(|x| x.cart) } else { None }.unwrap_or_default();
    // `adjust` ignores goods it can't see, so a newly hidden one has to be dropped here.
    cart.retain(|item, _| !hidden.contains(&item.as_str()));
    for item in cart.keys().cloned().collect::<Vec<_>>() {
        trade::adjust(&data, &mut cart, &slots, &item, 0);
    }
    let (view, targets) = ui::sheet::seller_view(Screen::Seller { mob }, &data, &cart, &slots, player, scroll);
    Some((view, targets, Session { rev: data.rev, cart }))
}

/// One button of a seller's window; returns what the player was told. Item ids come from the server's targets.
pub(crate) fn press(till: &dyn Till, host: &mut dyn ServerHost, player: u128, mob: u128, act: &Deal, scroll: u16) -> Option<Line> {
    let (entity, data) = match revalidate(till, host, player, mob) {
        Ok(found) => found,
        Err(why) => {
            with_state(|s| s.screens.remove(&player));
            close_menu(host, player);
            return tell(till, host, player, why);
        }
    };
    let session = with_state(|s| session_of(s, player, mob))?;
    let empty = *act == Deal::Accept && session.cart.is_empty();
    if empty || data.rev != session.rev {
        let why = if empty { Refusal::Empty.line() } else { line!("message.foundry_settlements.seller_changed", "The offer changed.") };
        with_state(|s| redraw(s, player, mob, scroll));
        return tell(till, host, player, why);
    }
    match act {
        Deal::AdjustItem { item, delta } => {
            let slots = till.slots(host, player)?;
            let mut cart = session.cart;
            let shown = visible(data.clone(), till.hidden(player, &data.kind));
            trade::adjust(&shown, &mut cart, &slots, item, *delta);
            with_state(|s| {
                set_cart(s, player, cart);
                redraw(s, player, mob, scroll);
            });
            None
        }
        Deal::Reset => {
            with_state(|s| {
                set_cart(s, player, BTreeMap::new());
                redraw(s, player, mob, scroll);
            });
            None
        }
        Deal::Accept => {
            let hidden = till.hidden(player, &data.kind);
            if session.cart.keys().any(|item| hidden.contains(&item.as_str())) {
                with_state(|s| {
                    set_cart(s, player, BTreeMap::new());
                    redraw(s, player, mob, scroll);
                });
                return tell(till, host, player, line!("message.foundry_settlements.seller_changed", "The offer changed."));
            }
            accept(till, host, player, mob, entity, &data, &session, scroll)
        }
        _ => None,
    }
}

fn max_stacks(till: &dyn Till, host: &dyn ServerHost, data: &SellerData) -> BTreeMap<String, u32> {
    data.stock
        .iter()
        .map(|o| &o.item)
        .chain([&data.currency])
        .filter_map(|item| Some((item.clone(), till.max_stack(host, item)?)))
        .collect()
}

fn accept(till: &dyn Till, host: &mut dyn ServerHost, player: u128, mob: u128, entity: EntityRef, data: &SellerData, session: &Session, scroll: u16) -> Option<Line> {
    let slots = till.slots(host, player)?;
    let max = max_stacks(till, &*host, data);
    let deal = match trade::settle(data, &session.cart, &slots, &max) {
        Ok(deal) => deal,
        Err(why) => {
            with_state(|s| redraw(s, player, mob, scroll));
            return tell(till, host, player, why.line());
        }
    };
    let mut striders = Vec::new();
    for _ in 0..deal.striders {
        let Some(strider) = till.spawn_strider(host, entity) else {
            for strider in striders {
                till.discard(host, strider);
            }
            return finish(till, host, player, mob, scroll, Err(TransactionError::Unavailable));
        };
        striders.push(strider);
    }
    let result = host.transaction(|h, tx| {
        for (slot, stack) in &deal.writes {
            till.set_slot(h, tx, player, *slot, stack.as_ref().map(|(item, n)| (item.as_str(), *n)))?;
        }
        till.write(h, tx, entity, &deal.data)
    });
    if result.is_err() {
        for strider in striders {
            till.discard(host, strider);
        }
    }
    finish(till, host, player, mob, scroll, result)
}

/// Any transaction error means nothing happened: the cart and `rev` stay.
pub(crate) fn finish(till: &dyn Till, host: &mut dyn ServerHost, player: u128, mob: u128, scroll: u16, result: Result<(), TransactionError<()>>) -> Option<Line> {
    match result {
        Ok(()) => with_state(|s| {
            set_cart(s, player, BTreeMap::new());
            for viewer in viewers(s, mob) {
                redraw(s, viewer, mob, if viewer == player { scroll } else { 0 });
            }
            None
        }),
        Err(e) => {
            log::warn!("a mob trade was not committed: {e:?}");
            with_state(|s| redraw(s, player, mob, scroll));
            tell(till, host, player, line!("message.foundry_settlements.seller_failed", "The trade failed; nothing was changed."))
        }
    }
}

/// Closes the windows of mobs that can't trade any more; runs with the state held.
pub(crate) fn recheck(till: &dyn Till, host: &mut dyn ServerHost, state: &mut State) {
    let open: Vec<(u128, u128, u32)> = state
        .screens
        .iter()
        .filter_map(|(&player, o)| match (o.screen, &o.shown) {
            (Screen::Seller { mob }, Shown::Seller(_, session)) => Some((player, mob, session.rev)),
            _ => None,
        })
        .collect();
    for (player, mob, rev) in open {
        match revalidate(till, host, player, mob) {
            // Removed first: the close hook fires now and must find nothing to do.
            Err(why) => {
                state.screens.remove(&player);
                close_menu(host, player);
                tell(till, host, player, why);
            }
            Ok((_, data)) if data.rev != rev => redraw(state, player, mob, 0),
            Ok(_) => {}
        }
    }
}

pub fn level_tick(host: &mut dyn ServerHost, state: &mut State, now: u64) {
    if now % RECHECK_TICKS == 0 {
        recheck(&Game, host, state);
    }
}

/// New stock and purse for `mob`, closing its windows; runs with the state held.
pub(crate) fn restock(till: &dyn Till, host: &mut dyn ServerHost, state: &mut State, mob: EntityRef, uuid: u128, stock: Vec<crate::core::traders::Offer>, purse: u32, day: u64) -> bool {
    let Stored::Data(mut data) = till.read(host, mob) else { return false };
    data.restock(stock, purse, day);
    if host.transaction(|h, tx| till.write(h, tx, mob, &data)).is_err() {
        return false;
    }
    for player in viewers(state, uuid) {
        state.screens.remove(&player);
        close_menu(host, player);
    }
    true
}

/// A player left: drop their seller session.
pub fn forget(player: u128) {
    let _ = try_with_state(|s| {
        if s.screens.get(&player).is_some_and(|o| matches!(o.shown, Shown::Seller(..))) {
            s.screens.remove(&player);
        }
    });
}

#[cfg(test)]
#[path = "seller_tests.rs"]
mod tests;
