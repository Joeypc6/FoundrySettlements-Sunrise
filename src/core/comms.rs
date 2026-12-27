//! #909 COMMS1: the Signal Console hails factions for a caravan or for help in a raid, and other players' settlements
//! for alliances, pacts and trades. What a settlement agreed to or waits for is saved in [`Comms`].

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use super::camp::{Camp, block_of};
use super::events::{Guest, Role};
use super::factions::{Status, Why};
use super::permissions::{Action, Rank};
use super::pod_launcher::Flight;
use super::traders::{self, DAY, centre, pick_name};
use super::{Arg, Counts, Line, Pos, Vec3, World, dist2};
use crate::line;

pub use super::airship_trader::RADIO_TELEGRAPH as SIGNAL_CONSOLE;

/// Ticks between two passes.
pub const EVERY: u64 = 20;
/// How long a proposal waits for its answer.
pub const PROPOSAL_TICKS: u64 = DAY;
/// How long a pact still holds after one side gave notice.
pub const PACT_NOTICE: u64 = DAY;
/// One faction sends fighters this often at most.
pub const AID_COOLDOWN: u64 = 2 * DAY;
/// How long the fighters are on their way: at least this, and up to twice it.
pub const AID_TRAVEL: u64 = 600;
/// How long they stay when the raid drags on.
pub const AID_STAY: u64 = DAY / 2;
/// How long fighters look for a way in before they give up and the goodwill comes back.
pub const AID_WAIT: u64 = 1_200;
/// Ticks between two offers to one settlement.
pub const HAIL_COOLDOWN: u64 = 200;
/// Ticks between two counts of the stockpile for the open Comms tab.
pub const STOCK_EVERY: u64 = 100;
const AID_REACH: f64 = 2.5;
const AID_DAMAGE: f32 = 6.0;
pub const MAX_PROPOSALS: usize = 8;
/// The most different goods, and the most of each, in one load.
pub const MAX_KINDS: usize = 16;
pub const MAX_COUNT: u32 = 4_096;

pub type Goods = BTreeMap<String, u32>;

/// What one settlement offers another.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Deal {
    Alliance,
    Pact,
    Trade { give: Goods, want: Goods },
}

/// An unanswered offer, kept by the settlement that made it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Proposal {
    pub id: u32,
    pub to: u32,
    pub deal: Deal,
    pub expires: u64,
    /// The goods of `give` were taken from the stockpile and wait here.
    #[serde(default)]
    pub held: bool,
}

/// A non-aggression pact with settlement `with`, saved on both sides.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Pact {
    pub with: u32,
    pub name: String,
    /// Notice was given: it holds until then.
    #[serde(default)]
    pub ends: Option<u64>,
}

/// Fighters of an allied faction on their way.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Aid {
    pub faction: u8,
    pub at: u64,
    pub count: u32,
    /// The goodwill the call cost.
    #[serde(default)]
    pub paid: f32,
}

/// Goods that come down by cargo pod at `at`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Delivery {
    pub at: u64,
    pub goods: Goods,
    /// The people heard why it waits: no open sky, or no room in the stores.
    pub told: bool,
    /// It is down (or never left): the rest only waits for room in the stores.
    pub landed: bool,
}

/// What this settlement paid for proposal `id` of settlement `to`, until the world tick swaps the goods.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Payment {
    pub to: u32,
    pub id: u32,
    pub goods: Goods,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Comms {
    pub next_id: u32,
    pub aid: Option<Aid>,
    /// When each faction was last asked for help.
    pub aid_calls: BTreeMap<u8, u64>,
    pub proposals: Vec<Proposal>,
    pub pacts: Vec<Pact>,
    pub payments: Vec<Payment>,
    pub deliveries: Vec<Delivery>,
    pub flights: Vec<Flight>,
}

impl Comms {
    pub fn is_empty(&self) -> bool {
        *self == Comms::default()
    }

    /// Every saved time a pause moves.
    pub(crate) fn stamps(&mut self) -> impl Iterator<Item = &mut u64> {
        self.aid
            .iter_mut()
            .map(|a| &mut a.at)
            .chain(self.aid_calls.values_mut())
            .chain(self.proposals.iter_mut().map(|p| &mut p.expires))
            .chain(self.pacts.iter_mut().filter_map(|p| p.ends.as_mut()))
            .chain(self.deliveries.iter_mut().map(|d| &mut d.at))
            .chain(self.flights.iter_mut().map(|f| &mut f.lands))
    }

    pub fn deliver(&mut self, goods: Goods, at: u64) {
        if goods.values().any(|&n| n > 0) {
            self.deliveries.push(Delivery { at, goods, ..Delivery::default() });
        }
    }

    /// Goods put aside at the console go back into the stores; no pod brings them.
    pub fn give_back(&mut self, goods: Goods, at: u64) {
        if goods.values().any(|&n| n > 0) {
            self.deliveries.push(Delivery { at, goods, told: false, landed: true });
        }
    }
}

/// What a click or command asks of another settlement; the world tick checks and does it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Ask {
    Propose { to: u32, deal: Deal },
    Answer { from: u32, id: u32, accept: bool },
    Withdraw { id: u32 },
    BreakAlliance { with: u32 },
    BreakPact { with: u32 },
}

/// Another player's settlement as this one's console hears it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Peer {
    pub colony: u32,
    pub name: String,
    /// Its people are here and its console has power.
    pub listening: bool,
    pub allied: bool,
    pub pact: bool,
    /// Notice was given on the pact.
    pub ending: bool,
}

/// A proposal of another settlement that waits for this one's answer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Incoming {
    pub from: u32,
    pub name: String,
    pub id: u32,
    pub deal: Deal,
}

/// The load put together at the console, for a trade offer or a pod.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Desk {
    pub item: String,
    pub count: u32,
    pub give: Goods,
    pub want: Goods,
    /// The page of the list of settlements.
    pub page: usize,
}

impl Default for Desk {
    fn default() -> Self {
        Desk { item: traders::SILVER.to_owned(), count: 16, give: Goods::new(), want: Goods::new(), page: 0 }
    }
}

#[derive(Clone, Debug, Default)]
pub struct CommsRt {
    pub last: Option<u64>,
    pub asks: Vec<Ask>,
    pub peers: Vec<Peer>,
    pub inbox: Vec<Incoming>,
    /// Trades agreed to and not yet paid: settlement, proposal, goods.
    pub pay: Vec<(u32, u32, Goods)>,
    pub desk: Desk,
    /// What the settlement can send: plain, unreserved stock, counted only while someone has the tab open.
    pub stock: Counts,
    pub stock_at: Option<u64>,
    /// Someone has the Comms tab open.
    pub watched: bool,
    /// The open tabs show an older stock.
    pub redraw: bool,
    /// The world changed with the saved state: save at once, or a quit doubles or loses goods.
    pub save: bool,
    /// When each settlement was last hailed.
    pub hails: BTreeMap<u32, u64>,
    pub launch_tubes: Vec<Pos>,
    /// Launches asked for since the last pass.
    pub launches: Vec<super::pod_launcher::Launch>,
}

pub fn goods_line(goods: &Goods) -> Line {
    if goods.is_empty() {
        return line!("ui.foundry_settlements.comms_nothing", "nothing");
    }
    Line::joined(goods.iter().map(|(item, n)| Line { key: "", en: "%s %s".into(), args: vec![n.to_string().into(), Arg::item(item)] }).collect(), ", ")
}

impl Deal {
    pub fn title(&self) -> Line {
        match self {
            Deal::Alliance => line!("ui.foundry_settlements.comms_deal_alliance", "Alliance"),
            Deal::Pact => line!("ui.foundry_settlements.comms_deal_pact", "Non-aggression pact"),
            Deal::Trade { give, want } => line!("ui.foundry_settlements.comms_deal_trade", "Trade: %s for %s", goods_line(give), goods_line(want)),
        }
    }

    /// The right it takes to offer or accept it, besides the comms right.
    pub fn needs(&self) -> Action {
        match self {
            Deal::Alliance => Action::EditPermissions,
            Deal::Pact | Deal::Trade { .. } => Action::ManageHuts,
        }
    }

    fn sound(&self) -> bool {
        let fair = |g: &Goods| g.len() <= MAX_KINDS && g.values().all(|n| (1..=MAX_COUNT).contains(n));
        match self {
            Deal::Trade { give, want } => fair(give) && fair(want) && !(give.is_empty() && want.is_empty()),
            _ => true,
        }
    }
}

/// Adds `more` to `goods`.
pub fn add_goods(goods: &mut Goods, more: &Goods) {
    for (item, n) in more {
        let have = goods.entry(item.clone()).or_default();
        *have = have.saturating_add(*n);
    }
}

impl Camp {
    pub fn console_powered(&self) -> bool {
        !self.rt.powered_telegraphs.is_empty()
    }

    /// Why `player` cannot use the console now.
    pub fn console_refusal(&self, player: u128) -> Option<Line> {
        if !self.can(player, Action::UseComms) {
            return Some(line!("message.foundry_settlements.no_use_comms", "Your rank may not use the radio."));
        }
        (!self.console_powered()).then(|| line!("message.foundry_settlements.telegraph_unpowered", "The Signal Console has no power."))
    }

    /// Why `player` may not send goods out or spend goodwill at the console.
    pub fn spend_refusal(&self, player: u128) -> Option<Line> {
        self.console_refusal(player).or_else(|| (!self.can(player, Action::ManageHuts)).then(no_right))
    }

    /// Queues `ask` for the world tick after checking the player's rights.
    pub fn comms_ask(&mut self, player: u128, ask: Ask) -> Result<(), Line> {
        if let Some(why) = self.console_refusal(player) {
            return Err(why);
        }
        let need = match &ask {
            Ask::Propose { deal, .. } => deal.needs(),
            Ask::Answer { from, id, .. } => {
                let found = self.rt.comms.inbox.iter().find(|p| p.from == *from && p.id == *id);
                found.ok_or_else(gone)?.deal.needs()
            }
            Ask::BreakAlliance { .. } => Action::EditPermissions,
            Ask::BreakPact { .. } => Action::ManageHuts,
            Ask::Withdraw { id } => self.comms.proposals.iter().find(|p| p.id == *id).ok_or_else(gone)?.deal.needs(),
        };
        if !self.can(player, need) {
            return Err(no_right());
        }
        self.rt.comms.asks.push(ask);
        Ok(())
    }

    /// Why `faction` sends no fighters now.
    pub fn aid_refusal(&self, faction: u8, now: u64) -> Option<Line> {
        let Some(f) = self.factions.get(faction) else {
            return Some(line!("message.foundry_settlements.gift_nobody", "There is no such faction."));
        };
        if f.locked() || f.status != Status::Ally {
            return Some(line!("message.foundry_settlements.aid_not_ally", "Only an allied faction sends fighters."));
        }
        if self.raids.active.is_none() {
            return Some(line!("message.foundry_settlements.aid_no_raid", "No raid is going on."));
        }
        if self.comms.aid.is_some() {
            return Some(line!("message.foundry_settlements.aid_coming", "Fighters are already on their way."));
        }
        let asked = self.comms.aid_calls.get(&faction).is_some_and(|&t| now >= t && now < t + AID_COOLDOWN);
        asked.then(|| line!("message.foundry_settlements.aid_tired", "%s sent fighters not long ago.", f.name.clone()))
    }

    /// Asks an allied faction for fighters in a raid; a better talker gets more of them.
    pub fn call_aid(&mut self, player: u128, faction: u8, now: u64) -> Result<Line, Line> {
        if let Some(why) = self.spend_refusal(player).or_else(|| self.aid_refusal(faction, now)) {
            return Err(why);
        }
        let goodwill = |camp: &Camp| camp.factions.get(faction).map_or(0.0, |f| f.goodwill);
        let before = goodwill(self);
        self.move_goodwill(faction, Why::CallAid, now);
        let paid = before - goodwill(self);
        self.comms.aid_calls.insert(faction, now);
        let at = now + AID_TRAVEL + super::recreation::roll(self.seed() ^ now) % AID_TRAVEL;
        let count = 3 + (self.social_level() / 4).min(3);
        self.comms.aid = Some(Aid { faction, at, count, paid });
        let name = self.factions.get(faction).map(|f| f.name.clone()).unwrap_or_default();
        Ok(line!("message.foundry_settlements.aid_sent", "%s sends %s fighters.", name, count))
    }

    /// The caravan call of `goodwill.rs`, made at the console.
    pub fn hail_caravan(&mut self, player: u128, faction: u8, now: u64) -> Result<Line, Line> {
        if let Some(why) = self.spend_refusal(player) {
            return Err(why);
        }
        self.call_caravan(faction, now)?;
        let name = self.factions.get(faction).map(|f| f.name.clone()).unwrap_or_default();
        Ok(line!("message.foundry_settlements.call_sent", "%s will send a caravan within a day.", name))
    }

    /// The containers goods may be sent from and come into: no player's chest that is not shared, nothing on foreign land.
    fn sendable(&self, w: &dyn World) -> Vec<Pos> {
        let heart = super::claims::Claim::of(self).heart();
        self.supply_containers(w).into_iter().filter(|&p| !self.is_terminal(p) && !w.foreign_claim(p, heart)).collect()
    }

    pub(crate) fn sendable_stock(&self, w: &dyn World) -> Counts {
        let mut stock = Counts::new();
        for p in self.sendable(w) {
            let Some(all) = w.container(p) else { continue };
            for (item, plain) in w.plain_container(p).unwrap_or_default() {
                let have = all.get(&item).copied().unwrap_or(0);
                let n = plain.saturating_sub(have.saturating_sub(self.unreserved_at(p, &item, None, || have)));
                if n > 0 {
                    *stock.entry(item).or_default() += n;
                }
            }
        }
        stock
    }

    /// Takes `goods` from the stockpile, all of them or none.
    pub(crate) fn take_goods(&mut self, w: &mut dyn World, goods: &Goods, now: u64) -> bool {
        let stock = self.sendable_stock(w);
        if goods.iter().any(|(item, n)| stock.get(item).copied().unwrap_or(0) < *n) {
            return false;
        }
        let mut got = Goods::new();
        let stores = self.sendable(w);
        for (item, &n) in goods {
            for &p in &stores {
                let left = n - got.get(item).copied().unwrap_or(0);
                let free = self.available_plain(w, p, item).min(left);
                if free > 0 {
                    *got.entry(item.clone()).or_default() += w.stock_take_plain(p, item, free).min(free);
                }
            }
        }
        got.retain(|_, n| *n > 0);
        self.rt.comms.save |= !got.is_empty();
        if got == *goods {
            return true;
        }
        self.comms.give_back(got, now);
        false
    }

    /// Puts `goods` into the settlement's own stores; what finds no room stays in `goods`.
    pub(crate) fn store_goods(&mut self, w: &mut dyn World, goods: &mut Goods) {
        let stores = self.sendable(w);
        for (item, left) in goods.iter_mut() {
            for &p in &stores {
                if *left == 0 {
                    break;
                }
                let put = w.stock_give(p, item, *left).min(*left);
                *left -= put;
                self.rt.comms.save |= put > 0;
            }
        }
        goods.retain(|_, n| *n > 0);
    }

    /// Counts what can be sent, only while someone looks at it.
    fn count_stock(&mut self, w: &dyn World, now: u64) {
        if !self.rt.comms.watched {
            self.rt.comms.stock_at = None;
            self.rt.comms.stock.clear();
            return;
        }
        let fresh = self.rt.comms.stock_at.is_some_and(|t| now >= t && now < t + STOCK_EVERY);
        if fresh && !self.rt.comms.save {
            return;
        }
        self.rt.comms.stock_at = Some(super::scheduler::mark(now, STOCK_EVERY, self.rt.stagger, super::scheduler::Pass::Trade));
        let stock = self.sendable_stock(w);
        self.rt.comms.redraw |= stock != self.rt.comms.stock;
        self.rt.comms.stock = stock;
    }

    /// One pass of the console's own work in the world.
    pub fn comms_step(&mut self, w: &mut dyn World, now: u64) {
        if self.rt.comms.last.is_some_and(|t| now >= t && now < t + EVERY) {
            return;
        }
        self.rt.comms.last = Some(now);
        self.aid_step(w, now);
        self.hold_offers(w, now);
        for (to, id, goods) in std::mem::take(&mut self.rt.comms.pay) {
            if self.take_goods(w, &goods, now) {
                self.comms.payments.push(Payment { to, id, goods });
            } else {
                self.note(line!("message.foundry_settlements.comms_cant_pay", "The stockpile does not hold %s.", goods_line(&goods)));
            }
        }
        super::pod_launcher::step(self, w, now);
        super::orbital_trade::deliver_step(self, w, now);
        self.count_stock(w, now);
    }

    pub(crate) fn note(&mut self, line: Line) {
        self.rt.jail.notes.push(line);
    }

    /// Puts the goods of new trade offers aside; an offer the stockpile cannot cover is dropped.
    fn hold_offers(&mut self, w: &mut dyn World, now: u64) {
        let mut proposals = std::mem::take(&mut self.comms.proposals);
        proposals.retain_mut(|p| {
            let Deal::Trade { give, .. } = &p.deal else { return true };
            if p.held {
                return true;
            }
            p.held = self.take_goods(w, give, now);
            if !p.held {
                self.note(line!("message.foundry_settlements.comms_cant_pay", "The stockpile does not hold %s.", goods_line(give)));
            }
            p.held
        });
        self.comms.proposals = proposals;
    }

    fn aid_step(&mut self, w: &mut dyn World, now: u64) {
        let Some(aid) = self.comms.aid.filter(|a| now >= a.at) else { return };
        let (name, colour) = self.factions.get(aid.faction).map(|f| (f.name.clone(), f.kind.colour())).unwrap_or_default();
        if self.raids.active.is_none() {
            self.comms.aid = None;
            self.note(line!("message.foundry_settlements.aid_turned_back", "The raid is over; the fighters of %s turned back.", name));
            return;
        }
        let edge = self.edge_spot(w, 0xA1D0 ^ now);
        let mut came = 0;
        for (k, edge) in edge.into_iter().flat_map(|e| (0..aid.count).map(move |k| (k, e))) {
            let who = pick_name(self, super::recreation::roll(self.seed() ^ now ^ u64::from(k)));
            if let Ok(uuid) = w.guest_spawn(&who, centre(edge)) {
                w.guest_arm(uuid, colour);
                self.trade.guests.push(Guest { uuid, name: who, role: Role::Fighter, arrived: now, leaves: now + AID_STAY, edge, faction: Some(aid.faction), ..Guest::default() });
                came += 1;
            }
        }
        if came > 0 {
            self.comms.aid = None;
            self.rt.comms.save = true;
            self.note(line!("message.foundry_settlements.aid_came", "%s fighters of %s have come to help.", came, name));
        } else if now >= aid.at + AID_WAIT {
            self.comms.aid = None;
            self.comms.aid_calls.remove(&aid.faction);
            let paid = if aid.paid > 0.0 { aid.paid } else { -Why::CallAid.fixed().unwrap_or(0.0) };
            self.factions.change_goodwill(aid.faction, paid, Why::CallAid, now);
            self.rt.comms.save = true;
            self.note(line!("message.foundry_settlements.aid_lost", "The fighters of %s found no way in: the goodwill is returned.", name));
        }
    }

    /// A fighter goes for the nearest raider; whether it is done here.
    pub(super) fn fighter_step(&mut self, w: &mut dyn World, uuid: u128, pos: Vec3) -> bool {
        let Some(raid) = self.raids.active.as_ref() else { return true };
        let foe = raid
            .points
            .iter()
            .flat_map(|p| &p.members)
            .filter_map(|m| w.raider_pos(m.uuid).map(|at| (m.uuid, at)))
            .min_by(|a, b| dist2(pos, block_of(a.1)).total_cmp(&dist2(pos, block_of(b.1))));
        match foe {
            Some((foe, at)) if dist2(pos, block_of(at)) <= AID_REACH * AID_REACH => {
                w.raider_hurt(foe, AID_DAMAGE);
                w.guest_swing(uuid);
            }
            Some((_, at)) => w.guest_walk(uuid, block_of(at), 1.1),
            None => w.guest_walk(uuid, self.hall.unwrap_or(self.center), 1.0),
        }
        false
    }
}

fn no_right() -> Line {
    line!("message.foundry_settlements.comms_rank", "Your rank may not settle this.")
}

pub(crate) fn gone() -> Line {
    line!("message.foundry_settlements.comms_gone", "That offer is gone.")
}

fn index(camps: &[Camp], colony: u32) -> Option<usize> {
    camps.iter().position(|c| c.colony_id == colony)
}

fn listening(camp: &Camp, online: &dyn Fn(&[u128]) -> bool) -> bool {
    !camp.clock.paused() && camp.console_powered() && online(&camp.permissions.managers(camp.owner))
}

/// Both settlements count the other's owner as one of their own.
pub fn allied(a: &Camp, b: &Camp) -> bool {
    a.permissions.is_member(b.owner, a.owner) && b.permissions.is_member(a.owner, b.owner)
}

/// Whether a pact keeps the two from fighting now.
pub fn pact(a: &Camp, b: &Camp, now: u64) -> bool {
    // A paused settlement's notice stands still.
    let still = a.clock.paused() || b.clock.paused();
    let holds = |from: &Camp, to: &Camp| from.comms.pacts.iter().any(|p| p.with == to.colony_id && p.ends.is_none_or(|t| now < t || still));
    holds(a, b) || holds(b, a)
}

fn pact_with(camp: &Camp, with: u32) -> Option<&Pact> {
    camp.comms.pacts.iter().find(|p| p.with == with)
}

/// Keeps both sides' copies of each pact alike and ends them together: the later end of a notice counts, so a side
/// that was away gets its whole day too.
fn sync_pacts(camps: &mut [Camp], now: u64) -> bool {
    let mut changed = false;
    let ids: Vec<u32> = camps.iter().map(|c| c.colony_id).collect();
    for camp in camps.iter_mut() {
        let before = camp.comms.pacts.len();
        camp.comms.pacts.retain(|p| ids.contains(&p.with));
        changed |= camp.comms.pacts.len() != before;
    }
    for a in 0..camps.len() {
        for b in a + 1..camps.len() {
            let sides = [pact_with(&camps[a], ids[b]).map(|p| p.ends), pact_with(&camps[b], ids[a]).map(|p| p.ends)];
            if sides == [None, None] {
                continue;
            }
            let ends = sides.into_iter().flatten().flatten().max();
            let over = ends.is_some_and(|t| now >= t) && !camps[a].clock.paused() && !camps[b].clock.paused();
            for (side, (i, j)) in sides.into_iter().zip([(a, b), (b, a)]) {
                if !over && side == Some(ends) {
                    continue;
                }
                changed = true;
                let name = camps[j].name.clone();
                let pacts = &mut camps[i].comms.pacts;
                pacts.retain(|p| p.with != ids[j]);
                if !over {
                    pacts.push(Pact { with: ids[j], name, ends });
                }
            }
        }
    }
    changed
}

fn befriend(camp: &mut Camp, other: u128) {
    if !camp.permissions.is_member(other, camp.owner) {
        camp.permissions.set_rank(other, Rank::Friend);
    }
}

fn unfriend(camp: &mut Camp, other: u128) {
    if camp.permissions.rank_of(other, camp.owner) == Rank::Friend {
        camp.permissions.set_rank(other, Rank::Neutral);
    }
}

fn refund(camp: &mut Camp, p: Proposal, now: u64) {
    if let Deal::Trade { give, .. } = p.deal {
        if p.held {
            camp.comms.give_back(give, now);
        }
    }
}

fn answer(camps: &mut [Camp], a: usize, ask: Ask, online: &dyn Fn(&[u128]) -> bool, now: u64) -> Result<Line, Line> {
    let nobody = || line!("message.foundry_settlements.comms_nobody", "There is no such settlement.");
    let deaf = |name: &str| line!("message.foundry_settlements.comms_silent", "%s does not answer: nobody is at a powered console.", name.to_owned());
    let me = camps[a].colony_id;
    match ask {
        Ask::Propose { to, deal } => {
            let b = index(camps, to).filter(|&b| camps[b].owner != camps[a].owner).ok_or_else(nobody)?;
            if !deal.sound() {
                return Err(line!("message.foundry_settlements.comms_bad_trade", "Name what you give and what you want, up to %s kinds of goods.", MAX_KINDS as u32));
            }
            if !listening(&camps[b], online) {
                return Err(deaf(&camps[b].name));
            }
            let theirs = camps[b].name.clone();
            if camps[a].rt.comms.hails.get(&to).is_some_and(|&t| now >= t && now < t + HAIL_COOLDOWN) {
                return Err(line!("message.foundry_settlements.comms_hail_wait", "Wait a moment before you hail %s again.", theirs));
            }
            let known = match deal {
                Deal::Alliance => allied(&camps[a], &camps[b]),
                Deal::Pact => camps[a].comms.pacts.iter().any(|p| p.with == to && p.ends.is_none()),
                Deal::Trade { .. } => false,
            };
            if known {
                return Err(line!("message.foundry_settlements.comms_already", "You already have that with %s.", camps[b].name.clone()));
            }
            let open = &camps[a].comms.proposals;
            let twice = !matches!(deal, Deal::Trade { .. }) && open.iter().any(|p| p.to == to && p.deal == deal);
            if twice || open.len() >= MAX_PROPOSALS {
                return Err(line!("message.foundry_settlements.comms_too_many", "Wait for an answer to your open offers first."));
            }
            let title = deal.title();
            camps[a].rt.comms.hails.insert(to, now);
            let comms = &mut camps[a].comms;
            comms.next_id += 1;
            comms.proposals.push(Proposal { id: comms.next_id, to, deal, expires: now + PROPOSAL_TICKS, held: false });
            let (from, name) = (camps[a].name.clone(), camps[b].name.clone());
            camps[b].note(line!("message.foundry_settlements.comms_offered", "%s hails you: %s. Answer at the Signal Console.", from, title));
            Ok(line!("message.foundry_settlements.comms_sent", "Your offer went out to %s.", name))
        }
        Ask::Answer { from, id, accept } => {
            let b = index(camps, from).ok_or_else(nobody)?;
            let at = camps[b].comms.proposals.iter().position(|p| p.id == id && p.to == me && now < p.expires).ok_or_else(gone)?;
            let (mine, theirs) = (camps[a].name.clone(), camps[b].name.clone());
            if !accept {
                let p = camps[b].comms.proposals.remove(at);
                refund(&mut camps[b], p, now);
                camps[b].note(line!("message.foundry_settlements.comms_declined", "%s declined your offer.", mine));
                return Ok(line!("message.foundry_settlements.comms_you_declined", "You declined the offer of %s.", theirs));
            }
            if let Deal::Trade { want, .. } = &camps[b].comms.proposals[at].deal {
                if !camps[b].comms.proposals[at].held {
                    return Err(gone());
                }
                let want = want.clone();
                let paid = camps[a].comms.payments.iter().any(|p| p.to == from && p.id == id) || camps[a].rt.comms.pay.iter().any(|p| (p.0, p.1) == (from, id));
                if !paid {
                    camps[a].rt.comms.pay.push((from, id, want));
                }
                return Ok(line!("message.foundry_settlements.comms_paying", "The goods for %s are being loaded.", theirs));
            }
            let p = camps[b].comms.proposals.remove(at);
            let (owner_a, owner_b) = (camps[a].owner, camps[b].owner);
            let title = p.deal.title();
            if p.deal == Deal::Alliance {
                befriend(&mut camps[a], owner_b);
                befriend(&mut camps[b], owner_a);
            } else {
                for (i, with, name) in [(a, from, theirs.clone()), (b, me, mine.clone())] {
                    camps[i].comms.pacts.retain(|p| p.with != with);
                    camps[i].comms.pacts.push(Pact { with, name, ends: None });
                }
            }
            camps[b].note(line!("message.foundry_settlements.comms_agreed", "Agreed with %s: %s.", mine, title.clone()));
            Ok(line!("message.foundry_settlements.comms_agreed", "Agreed with %s: %s.", theirs, title))
        }
        Ask::Withdraw { id } => {
            let at = camps[a].comms.proposals.iter().position(|p| p.id == id).ok_or_else(gone)?;
            let p = camps[a].comms.proposals.remove(at);
            refund(&mut camps[a], p, now);
            Ok(line!("message.foundry_settlements.comms_withdrawn", "You took the offer back."))
        }
        Ask::BreakAlliance { with } => {
            let b = index(camps, with).filter(|&b| allied(&camps[a], &camps[b])).ok_or_else(nobody)?;
            let (owner_a, owner_b) = (camps[a].owner, camps[b].owner);
            let plain = |i: usize, other: u128| camps[i].permissions.rank_of(other, camps[i].owner) == Rank::Friend;
            if !plain(a, owner_b) && !plain(b, owner_a) {
                return Err(line!("message.foundry_settlements.comms_rank_higher", "The leader of %s holds a higher rank here: change it under Permissions first.", camps[b].name.clone()));
            }
            unfriend(&mut camps[a], owner_b);
            unfriend(&mut camps[b], owner_a);
            let (mine, theirs) = (camps[a].name.clone(), camps[b].name.clone());
            camps[b].note(line!("message.foundry_settlements.comms_alliance_over", "The alliance with %s is over.", mine));
            Ok(line!("message.foundry_settlements.comms_alliance_over", "The alliance with %s is over.", theirs))
        }
        Ask::BreakPact { with } => {
            let pact = camps[a].comms.pacts.iter().find(|p| p.with == with && p.ends.is_none()).ok_or_else(nobody)?;
            let theirs = pact.name.clone();
            let mine = camps[a].name.clone();
            let notice = |camp: &mut Camp, with: u32| camp.comms.pacts.iter_mut().filter(|p| p.with == with).for_each(|p| p.ends = Some(now + PACT_NOTICE));
            notice(&mut camps[a], with);
            if let Some(b) = index(camps, with) {
                notice(&mut camps[b], me);
                camps[b].note(line!("message.foundry_settlements.comms_pact_ending", "The pact with %s ends in one day.", mine));
            }
            Ok(line!("message.foundry_settlements.comms_pact_ending", "The pact with %s ends in one day.", theirs))
        }
    }
}

/// Swaps the goods of paid trades; a payment whose offer is gone goes back.
fn settle(camps: &mut [Camp], now: u64) -> bool {
    let mut changed = false;
    for a in 0..camps.len() {
        for pay in std::mem::take(&mut camps[a].comms.payments) {
            changed = true;
            let me = camps[a].colony_id;
            let b = index(camps, pay.to);
            let at = b.and_then(|b| camps[b].comms.proposals.iter().position(|p| p.id == pay.id && p.to == me && p.held).map(|at| (b, at)));
            let Some((b, at)) = at else {
                camps[a].comms.give_back(pay.goods, now);
                camps[a].note(gone());
                continue;
            };
            let Deal::Trade { give, .. } = camps[b].comms.proposals.remove(at).deal else { continue };
            camps[a].comms.deliver(give, now);
            camps[b].comms.deliver(pay.goods, now);
            for (i, other) in [(a, b), (b, a)] {
                let name = camps[other].name.clone();
                camps[i].note(line!("message.foundry_settlements.comms_traded", "The trade with %s is done: a cargo pod brings the goods.", name));
            }
        }
    }
    changed
}

/// The part that spans settlements; true when saved state or what the consoles show changed.
pub fn tick(camps: &mut [Camp], online: &dyn Fn(&[u128]) -> bool, now: u64) -> bool {
    let mut changed = sync_pacts(camps, now) | settle(camps, now) | super::pod_launcher::arrivals(camps, now);
    for a in 0..camps.len() {
        if camps[a].clock.paused() {
            continue;
        }
        for ask in std::mem::take(&mut camps[a].rt.comms.asks) {
            let said = match answer(camps, a, ask, online, now) {
                Ok(line) => {
                    changed = true;
                    line
                }
                Err(line) => line,
            };
            camps[a].note(said);
        }
        let ids: Vec<u32> = camps.iter().map(|c| c.colony_id).collect();
        let (old, open): (Vec<_>, Vec<_>) = std::mem::take(&mut camps[a].comms.proposals).into_iter().partition(|p| now >= p.expires || !ids.contains(&p.to));
        camps[a].comms.proposals = open;
        for p in old {
            changed = true;
            refund(&mut camps[a], p, now);
            camps[a].note(line!("message.foundry_settlements.comms_expired", "An offer went unanswered."));
        }
    }
    let views: Vec<(Vec<Peer>, Vec<Incoming>)> = (0..camps.len()).map(|a| (peers(camps, a, online, now), inbox(camps, a, now))).collect();
    for (camp, (peers, inbox)) in camps.iter_mut().zip(views) {
        changed |= camp.rt.comms.peers != peers || camp.rt.comms.inbox != inbox;
        camp.rt.comms.peers = peers;
        camp.rt.comms.inbox = inbox;
    }
    changed
}

fn peers(camps: &[Camp], a: usize, online: &dyn Fn(&[u128]) -> bool, now: u64) -> Vec<Peer> {
    let me = &camps[a];
    if !me.console_powered() {
        return Vec::new();
    }
    let mut list: Vec<Peer> = camps
        .iter()
        .filter(|c| c.owner != me.owner && !c.fully_abandoned)
        .map(|c| Peer {
            colony: c.colony_id,
            name: c.name.clone(),
            listening: listening(c, online),
            allied: allied(me, c),
            pact: pact(me, c, now),
            ending: me.comms.pacts.iter().any(|p| p.with == c.colony_id && p.ends.is_some()),
        })
        .collect();
    list.sort_by_cached_key(|p| (!p.listening, p.name.to_lowercase(), p.colony));
    list
}

fn inbox(camps: &[Camp], a: usize, now: u64) -> Vec<Incoming> {
    let me = camps[a].colony_id;
    let of = |c: &Camp| -> Vec<Incoming> {
        c.comms
            .proposals
            .iter()
            .filter(|p| p.to == me && now < p.expires && (p.held || !matches!(p.deal, Deal::Trade { .. })))
            .map(|p| Incoming { from: c.colony_id, name: c.name.clone(), id: p.id, deal: p.deal.clone() })
            .collect()
    };
    camps.iter().flat_map(of).collect()
}
