//! #910 COMMS2: sky-merchants trade over a powered Signal Console, with what powered Trade Beacons reach; what they
//! sell comes down by cargo pod under the open sky.

use std::collections::{BTreeMap, BTreeSet};

use super::camp::{Camp, VillageAdvancement};
use super::comms::Goods;
use super::recreation::roll;
use super::traders::{Act, Caravan, DAY, Kind, ground};
use super::{Counts, Line, Pos, World};
use crate::line;

pub const TRADE_BEACON: &str = "foundry_settlements:trade_beacon";
/// Blocks around a beacon whose containers it lists, sideways and up or down.
pub const BEACON_RADIUS: i32 = 8;
pub const BEACON_HEIGHT: i32 = 4;
/// Ticks from a deal to the pod.
pub const DROP_TICKS: u64 = 200;
/// A landing with no open sky is tried again after this long.
const RETRY: u64 = 200;
/// Pods look for open ground within this many blocks.
const DROP_REACH: i32 = 8;

/// How long a sky-merchant stays: one to two Minecraft days.
pub fn pass_ticks(seed: u64) -> u64 {
    DAY + roll(seed ^ 0x5C1) % (DAY + 1)
}

/// Bulk and combat merchants pass most often, a sky pirate rarely.
pub fn ship_kind(r: u64) -> Kind {
    match r % 10 {
        0..=3 => Kind::Bulk,
        4..=6 => Kind::Combat,
        7..=8 => Kind::Exotic,
        _ => Kind::Slaver,
    }
}

/// A click at the trade window that waits for the stockpile's next pass.
#[derive(Clone, Debug, PartialEq)]
pub struct SkyDeal {
    pub act: Act,
    pub all: bool,
}

impl Caravan {
    /// It passes overhead: nobody walks in, and nobody can be handed over.
    pub fn airborne(&self) -> bool {
        self.sky || self.kind == Kind::Airship
    }

    pub fn title(&self) -> Line {
        if !self.airborne() {
            return self.kind.title();
        }
        match self.kind {
            Kind::Bulk => line!("trader.foundry_settlements.sky_bulk", "Bulk sky-merchant"),
            Kind::Combat => line!("trader.foundry_settlements.sky_combat", "Arms sky-merchant"),
            Kind::Slaver => line!("trader.foundry_settlements.sky_pirate", "Sky pirate"),
            _ => line!("trader.foundry_settlements.sky_exotic", "Exotic sky-merchant"),
        }
    }

    pub fn accepts_prisoners(&self) -> bool {
        !self.airborne() && self.kind.accepts_prisoners()
    }

    pub fn accepts_animals(&self) -> bool {
        !self.airborne() && self.kind.accepts_animals()
    }
}

pub fn in_reach(beacon: Pos, p: Pos) -> bool {
    let (dx, dz) = (p[0] - beacon[0], p[2] - beacon[2]);
    dx * dx + dz * dz <= BEACON_RADIUS * BEACON_RADIUS && (p[1] - beacon[1]).abs() <= BEACON_HEIGHT
}

impl Camp {
    /// The settlement's own containers near a powered beacon, each double chest once.
    pub fn beacon_containers(&self, w: &dyn World) -> Vec<Pos> {
        let beacons = &self.rt.powered_beacons;
        let heart = super::claims::Claim::of(self).heart();
        let mut seen = BTreeSet::new();
        self.trade_containers()
            .into_iter()
            .filter(|&p| beacons.iter().any(|&b| in_reach(b, p)))
            .filter(|&p| {
                if w.container(p).is_none() || w.foreign_claim(p, heart) {
                    return false;
                }
                let storage = w.is_colony_storage(p);
                if storage && !self.may_use_colony_chest(w, p) {
                    return false;
                }
                let members = if storage { w.storage_members(p) } else { vec![p] };
                let fresh = !members.iter().any(|m| seen.contains(m));
                seen.extend(members);
                fresh
            })
            .collect()
    }

    /// Why nobody can trade with the ship overhead.
    pub fn sky_refusal(&self) -> Option<Line> {
        if !self.airship_overhead() {
            return None;
        }
        if !self.console_powered() {
            return Some(line!("message.foundry_settlements.airship_no_radio", "A sky-merchant can only be reached by a powered Signal Console."));
        }
        self.rt.powered_beacons.is_empty().then(|| line!("message.foundry_settlements.sky_no_beacon", "A sky-merchant needs a powered Trade Beacon near your stores."))
    }

    /// Queues a click on the ship's trade window; [`settle`] does the whole of it or nothing.
    pub(super) fn sky_ask(&mut self, act: &Act, all: bool) {
        match self.sky_refusal() {
            Some(why) => self.note(why),
            None => self.rt.trade.sky_deals.push(SkyDeal { act: act.clone(), all }),
        }
    }
}

/// Makes the queued deals against the stock just read: goods and silver change hands together or not at all.
pub(super) fn settle(camp: &mut Camp, w: &mut dyn World, containers: &[Pos], now: u64) {
    for deal in std::mem::take(&mut camp.rt.trade.sky_deals) {
        let before = (camp.trade.caravan.clone(), camp.factions.clone(), camp.rt.trade.clone());
        let inspired = camp.haggled(&deal.act).then(|| camp.inspired_trader().map(|i| camp.colonists[i].id)).flatten();
        let said = match trade(camp, w, containers, &deal, now) {
            Ok(line) => {
                camp.rt.advancements.push(VillageAdvancement::Trade);
                if let Some(i) = inspired.and_then(|id| camp.index(id)) {
                    camp.spend_inspiration(i);
                }
                line
            }
            Err(line) => {
                (camp.trade.caravan, camp.factions, camp.rt.trade) = before;
                line
            }
        };
        camp.note(said);
        camp.rt.trade.redraw = true;
    }
}

fn trade(camp: &mut Camp, w: &mut dyn World, containers: &[Pos], deal: &SkyDeal, now: u64) -> Result<Line, Line> {
    let said = camp.trade_act_inner(&deal.act, deal.all, now)?;
    let mut net: BTreeMap<String, i64> = BTreeMap::new();
    for (item, n) in std::mem::take(&mut camp.rt.trade.moves) {
        *net.entry(item).or_default() += n;
    }
    let mut take = Vec::new();
    let mut goods = Goods::new();
    for (item, n) in net {
        if n > 0 {
            goods.insert(item, n as u32);
            continue;
        }
        let mut left = n.unsigned_abs() as u32;
        for &p in containers {
            let got = camp.available(w, p, &item).min(left);
            if got > 0 {
                take.push((p, item.clone(), got));
                left -= got;
            }
        }
        if left > 0 {
            return Err(moved());
        }
    }
    if !take.is_empty() && !w.stock_exchange(&take, &[]) {
        return Err(moved());
    }
    camp.rt.comms.save = true;
    camp.comms.deliver(goods, now + DROP_TICKS);
    Ok(said)
}

fn moved() -> Line {
    line!("message.foundry_settlements.sky_moved", "The goods at the Trade Beacon changed: nothing was traded.")
}

/// Open ground for a pod: near an unroofed powered beacon, else near a roofed one, else near the settlement's middle.
pub fn drop_spot(camp: &Camp, w: &dyn World) -> Option<Pos> {
    let mut bases = camp.rt.powered_beacons.clone();
    bases.sort_by_key(|b| !w.open_sky([b[0], b[1] + 1, b[2]]));
    bases.extend([camp.meeting_spot(), camp.hall.unwrap_or(camp.center)]);
    bases.into_iter().filter(|&b| w.chunk_ticking(b)).find_map(|b| open_ground(camp, w, b))
}

/// The nearest spot under the open sky around `base` that is not on another settlement's land.
pub fn open_ground(camp: &Camp, w: &dyn World, base: Pos) -> Option<Pos> {
    open_ground_beside(camp, w, base, &[])
}

/// `open_ground` outside the columns in `used`.
pub(super) fn open_ground_beside(camp: &Camp, w: &dyn World, base: Pos, used: &[[i32; 2]]) -> Option<Pos> {
    let heart = super::claims::Claim::of(camp).heart();
    (1..=DROP_REACH).find_map(|r| {
        let ring = (-r..=r).flat_map(|dx| (-r..=r).map(move |dz| [dx, dz])).filter(|d| d[0].abs().max(d[1].abs()) == r);
        ring.filter_map(|d| ground(w, base[0] + d[0], base[2] + d[1], base[1])).find(|&p| !used.contains(&[p[0], p[2]]) && w.open_sky(p) && !w.foreign_claim(p, heart))
    })
}

/// Lands the deliveries that are due and stores them; what finds no room waits, it is never laid on the ground.
pub(super) fn deliver_step(camp: &mut Camp, w: &mut dyn World, now: u64) {
    if !camp.comms.deliveries.iter().any(|d| now >= d.at) {
        return;
    }
    let spot = drop_spot(camp, w);
    let (due, later) = std::mem::take(&mut camp.comms.deliveries).into_iter().partition::<Vec<_>, _>(|d| now >= d.at);
    camp.comms.deliveries = later;
    for mut d in due {
        if let (false, Some(at)) = (d.landed, spot) {
            w.pod_land(at);
            camp.note(line!("message.foundry_settlements.pod_landed", "A cargo pod landed at %s: %s.", super::line::coords(at), super::comms::goods_line(&d.goods)));
            (d.landed, d.told) = (true, false);
            camp.rt.comms.save = true;
        }
        if d.landed {
            camp.store_goods(w, &mut d.goods);
            if d.goods.is_empty() {
                continue;
            }
        }
        if !std::mem::replace(&mut d.told, true) {
            camp.note(if d.landed {
                line!("message.foundry_settlements.pod_no_room", "Goods wait for room in your stores: %s.", super::comms::goods_line(&d.goods))
            } else {
                line!("message.foundry_settlements.pod_no_sky", "A cargo pod is waiting: it needs open ground near a Trade Beacon.")
            });
        }
        d.at = now + RETRY;
        camp.comms.deliveries.push(d);
    }
}

/// What the beacons list, unreserved.
pub(super) fn beacon_stock(camp: &Camp, w: &dyn World, containers: &[Pos]) -> Counts {
    let mut stock = Counts::new();
    for &p in containers {
        for (item, have) in w.container(p).unwrap_or_default() {
            let n = camp.unreserved_at(p, &item, None, || have);
            if n > 0 {
                *stock.entry(item).or_default() += n;
            }
        }
    }
    stock
}
