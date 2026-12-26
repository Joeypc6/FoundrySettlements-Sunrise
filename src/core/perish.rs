//! TS2-rot-ledger: food and body-part rot through a camp-side ledger (D5): one list of lots (ages per
//! stack bucket) per container. Pure over [`Ledger`]; the camp pass is [`Camp::step_ledger`].
//!
//! Numbers: rot lives are the colony-sim wiki Food rows (D9: one the colony sim day = 24000 ticks); the rate
//! curve between 0 and 10 C is an **unverified shape** (linear); the mapping of wiki rows to vanilla
//! ids is a speccer choice. Spoiled food disappears. The corpse clock of the spec is superseded by
//! `B-corpses.md` and is not here.
//!
//! TS4 (part blocks + held spoilage): food in a hauler's hands rots by the time it is carried
//! ([`carry_time`], `part_spoil::Camp::step_carry`), and body parts are not tracked here at all: no container
//! holds one (`part_spoil` keeps their clock).

use super::camp::Camp;
use super::deteriorate::{self, Site};
use super::line::Line;
use super::{short, Counts, Pos, World};
use crate::line;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Ticks between passes.
pub const PASS: u64 = 120;
/// Containers advanced per pass.
pub const BOXES_PER_PASS: usize = 8;
/// A container not seen for this long leaves the ledger.
pub const ABSENT_TICKS: u64 = 12_000;
/// Most lots per item per container.
pub const MAX_LOTS: usize = 8;
/// Lots merge when their rot (and hp) differ by less than this.
pub const MERGE_WITHIN: f32 = 0.02;
/// Ticks in a day.
pub const DAY: f32 = 24_000.0;
/// Body parts rot in this many days (= `body::ROT_DAYS`).
pub const PART_ROT_DAYS: f32 = super::body::ROT_DAYS;
/// Food keeps in an ice box (is worth the haul) when it rots within this many days.
pub const CHILL_DAYS: f32 = 15.0;

/// Fraction of rot life used per day at `t_c` degrees, relative to the rate-1 days of the item.
/// 0 at or below 0 C, linear to 1 at 10 C **(shape unverified)**.
pub fn rate(t_c: f32) -> f32 {
    if t_c <= 0.0 {
        0.0
    } else if t_c >= 10.0 {
        1.0
    } else {
        t_c / 10.0
    }
}

/// Days a stack of `item` takes to rot at rate 1; None = never rots.
pub fn rot_days(item: &str) -> Option<f32> {
    if super::infest::jelly::never_rots(item) {
        return None;
    }
    let s = short(item);
    if super::body::natural_part_items().contains(&item) {
        return Some(PART_ROT_DAYS);
    }
    Some(match s {
        "bread" | "baked_potato" | "mushroom_stew" | "beetroot_soup" | "rabbit_stew" | "pumpkin_pie" | "rice_bowl" | "soybean_stew" => 4.0,
        "roasted_corn" => 5.0,
        _ if s.starts_with("cooked_") => 4.0,
        "beef" | "porkchop" | "chicken" | "mutton" | "rabbit" => 2.0,
        "cod" | "salmon" | "tropical_fish" | "pufferfish" => 2.0,
        "strawberry" => 10.0,
        "egg" => 15.0,
        "potato" | "poisonous_potato" | "carrot" | "beetroot" => 30.0,
        "wheat" | "rice" => 40.0,
        "soybean" => 50.0,
        "apple" | "sweet_berries" | "glow_berries" | "melon_slice" | "chorus_fruit" => 14.0,
        "hay_block" | "corn" => 60.0,
        "dried_kelp" | "cookie" => 70.0,
        "herbal_medicine" => 150.0,
        _ => return None,
    })
}

/// Whether the item is food (it vanishes when it rots); a body part stays, rotten.
pub fn is_food(item: &str) -> bool {
    (rot_days(item).is_some() || super::infest::jelly::is_jelly(item)) && !needs_freezer(item)
}

/// Items only a freezer keeps: natural body parts and corpses.
pub fn needs_freezer(item: &str) -> bool {
    item == "foundry_settlements:corpse" || super::body::natural_part_items().contains(&item)
}

/// Whether the ledger keeps lots of `item` (it rots or deteriorates).
pub fn tracked_item(item: &str) -> bool {
    !super::part_spoil::is_loose_part(item) && (rot_days(item).is_some() || deteriorate::base_rate(item) > 0.0)
}

/// Order for moving food into an ice box: shortest rot life first, raw fish before the rest of a tie.
/// None for anything that does not rot within [`CHILL_DAYS`] or is not food.
pub fn chill_rank(item: &str) -> Option<u8> {
    let days = rot_days(item).filter(|d| *d <= CHILL_DAYS && is_food(item))?;
    let fish = matches!(short(item), "cod" | "salmon" | "tropical_fish" | "pufferfish");
    Some((days * 4.0) as u8 * 2 + u8::from(!fish))
}

/// The time a haul adds to the lots in the hauler's hands: all of it (TS4: held food rots at the rate of the
/// cell its holder stands in, no extra factor).
pub fn carry_time(hauled_ticks: u64) -> u64 {
    hauled_ticks
}

/// A bucket of items of one id that share an age.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Lot {
    pub n: u32,
    /// Fraction of the rot life used, 0..1.
    pub rot: f32,
    /// Poisoned items among `n`.
    #[serde(default)]
    pub bad: u32,
    /// Condition left, 1 = new (TS2-deterioration).
    #[serde(default = "full")]
    pub hp: f32,
    /// Quality index when known.
    #[serde(default)]
    pub q: Option<u8>,
    pub born: u64,
}

fn full() -> f32 {
    1.0
}

fn room_c() -> f32 {
    15.0
}

impl Lot {
    pub fn fresh(n: u32, now: u64, bad: u32) -> Lot {
        Lot { n, rot: 0.0, bad: bad.min(n), hp: 1.0, q: None, born: now }
    }

    /// Whether `other` may merge into this lot (same quality, same poisoned status, ages within 2 %).
    pub fn mergeable(&self, other: &Lot) -> bool {
        (self.rot - other.rot).abs() < MERGE_WITHIN
            && (self.hp - other.hp).abs() < MERGE_WITHIN
            && self.q == other.q
            && ((self.bad == 0 && other.bad == 0) || (self.bad == self.n && other.bad == other.n))
    }

    fn absorb(&mut self, o: &Lot) {
        let total = (self.n + o.n).max(1) as f32;
        self.rot = (self.rot * self.n as f32 + o.rot * o.n as f32) / total;
        self.hp = (self.hp * self.n as f32 + o.hp * o.n as f32) / total;
        self.n += o.n;
        self.bad += o.bad;
        self.born = self.born.min(o.born);
    }

    /// The days of age: `rot * days`.
    pub fn age_days(&self, item: &str) -> f32 {
        self.rot * rot_days(item).unwrap_or(PART_ROT_DAYS)
    }
}

/// Merges `add` into `lots`: lots within 2 % join; at most [`MAX_LOTS`] stay (extras join the nearest by rot).
pub fn merge_into(lots: &mut Vec<Lot>, add: Vec<Lot>) {
    for l in add.into_iter().filter(|l| l.n > 0) {
        match lots.iter_mut().find(|m| m.mergeable(&l)) {
            Some(m) => m.absorb(&l),
            None => lots.push(l),
        }
    }
    while lots.len() > MAX_LOTS {
        lots.sort_by(|a, b| a.rot.total_cmp(&b.rot));
        let k = (0..lots.len() - 1).min_by(|&a, &b| (lots[a + 1].rot - lots[a].rot).total_cmp(&(lots[b + 1].rot - lots[b].rot))).unwrap_or(0);
        let l = lots.remove(k + 1);
        // A mixed poisoned/clean lot keeps its poisoned count (the chance is spread over the stack).
        lots[k].absorb(&l);
    }
}

/// Moves `n` items of quality `from` to quality `to` (None = Normal), freshest lots first, splitting a
/// lot where it must.
fn retag(lots: &mut Vec<Lot>, from: Option<u8>, to: Option<u8>, n: u32) {
    lots.sort_by(|a, b| a.rot.total_cmp(&b.rot));
    let (mut left, mut moved) = (n, Vec::new());
    for l in lots.iter_mut().filter(|l| l.q == from) {
        let k = l.n.min(left);
        if k == 0 {
            break;
        }
        let bad = (l.bad as u64 * k as u64 / l.n as u64) as u32;
        moved.push(Lot { n: k, bad, q: to, ..l.clone() });
        l.n -= k;
        l.bad -= bad.min(l.bad);
        left -= k;
    }
    lots.retain(|l| l.n > 0);
    merge_into(lots, moved);
}

/// Takes `n` items, the most rotten lots first.
pub fn take_oldest(lots: &mut Vec<Lot>, n: u32) -> Vec<Lot> {
    lots.sort_by(|a, b| b.rot.total_cmp(&a.rot));
    let mut left = n;
    let mut out = Vec::new();
    for l in lots.iter_mut() {
        if left == 0 {
            break;
        }
        let k = l.n.min(left);
        let bad = if l.n == 0 { 0 } else { (l.bad as u64 * k as u64 / l.n as u64) as u32 };
        out.push(Lot { n: k, bad, ..l.clone() });
        l.bad -= bad.min(l.bad);
        l.n -= k;
        left -= k;
    }
    lots.retain(|l| l.n > 0);
    out
}

/// Removes `n` items, the freshest lots first (unknown who took what).
pub fn remove_freshest(lots: &mut Vec<Lot>, n: u32) {
    lots.sort_by(|a, b| a.rot.total_cmp(&b.rot));
    let mut left = n;
    for l in lots.iter_mut() {
        let k = l.n.min(left);
        l.n -= k;
        l.bad = l.bad.min(l.n);
        left -= k;
    }
    lots.retain(|l| l.n > 0);
}

/// The result of eating one item.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Meal {
    pub poisoned: bool,
}

/// Eats one item out of the oldest lot; poisoned with probability `bad / n` (the chance is spread over
/// the stack, wiki); `bad` drops when it was.
pub fn eat_lot(lots: &mut Vec<Lot>, rng: &mut super::body::Rng) -> Option<Meal> {
    lots.sort_by(|a, b| b.rot.total_cmp(&a.rot));
    let l = lots.first_mut()?;
    let poisoned = l.bad > 0 && rng.f32() < l.bad as f32 / l.n as f32;
    if poisoned {
        l.bad -= 1;
    }
    l.n -= 1;
    l.bad = l.bad.min(l.n);
    lots.retain(|l| l.n > 0);
    Some(Meal { poisoned })
}

/// Food that rotted away in a container.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Spoiled {
    pub item: String,
    pub n: u32,
}

/// One container's lots.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct BoxLedger {
    pub pos: Pos,
    pub lots: BTreeMap<String, Vec<Lot>>,
    /// When it was last advanced.
    pub last: u64,
    /// When the camp last listed it as a container.
    #[serde(default)]
    pub seen: u64,
    /// The temperature rot saw at the last pass (Jade).
    #[serde(default = "room_c")]
    pub temp: f32,
    /// The roof / shelf / rain cache (TS2-deterioration).
    #[serde(default)]
    pub site: Site,
    /// When the roof was last probed (0 = never).
    #[serde(default)]
    pub roof_checked: u64,
    /// When the exposure complaint was last raised (once a day).
    #[serde(default)]
    pub complained: Option<u64>,
}

impl BoxLedger {
    /// Sets `Lot::q` from the stacks' quality component: `wanted` is what the container really holds,
    /// `(item, quality index, count)` for the stacks that are not Normal. Lots take the quality from
    /// the freshest items first; a quality the container no longer holds returns to Normal.
    pub fn apply_qualities(&mut self, wanted: &[(String, u8, u32)]) {
        for (item, lots) in self.lots.iter_mut() {
            let want = |q: u8| wanted.iter().filter(|w| w.0 == *item && w.1 == q).map(|w| w.2).sum::<u32>();
            let mut qs: std::collections::BTreeSet<u8> = wanted.iter().filter(|w| w.0 == *item).map(|w| w.1).collect();
            qs.extend(lots.iter().filter_map(|l| l.q));
            for q in qs {
                let (need, have) = (want(q), lots.iter().filter(|l| l.q == Some(q)).map(|l| l.n).sum::<u32>());
                if have < need {
                    retag(lots, None, Some(q), need - have);
                } else if have > need {
                    retag(lots, Some(q), None, have - need);
                }
            }
        }
    }

    pub fn new(pos: Pos, now: u64) -> BoxLedger {
        BoxLedger { pos, lots: BTreeMap::new(), last: now, seen: now, temp: 15.0, site: Site::default(), roof_checked: 0, complained: None }
    }

    /// The ledger meets the real counts: a surplus becomes a fresh lot, a deficit leaves the freshest.
    pub fn reconcile(&mut self, counts: &Counts, now: u64) {
        let items: Vec<String> = counts.keys().filter(|i| tracked_item(i)).cloned().chain(self.lots.keys().cloned()).collect::<std::collections::BTreeSet<_>>().into_iter().collect();
        for item in items {
            let real = counts.get(&item).copied().unwrap_or(0);
            let lots = self.lots.entry(item.clone()).or_default();
            let have: u32 = lots.iter().map(|l| l.n).sum();
            if real > have {
                merge_into(lots, vec![Lot::fresh(real - have, now, 0)]);
            } else if real < have {
                remove_freshest(lots, have - real);
            }
            if lots.is_empty() {
                self.lots.remove(&item);
            }
        }
    }

    /// Advances every lot by `dt` ticks at `temp_c` (rot) and the site (deterioration). Spoiled food and
    /// destroyed lots leave; parts stay rotten. Returns `(spoiled by rot, destroyed by weather)`.
    pub fn advance(&mut self, temp_c: f32, site: Site, dt: u64) -> (Vec<Spoiled>, Vec<Spoiled>) {
        let (mut spoiled, mut weathered) = (Vec::new(), Vec::new());
        let r = rate(temp_c);
        for (item, lots) in self.lots.iter_mut() {
            if let Some(days) = rot_days(item) {
                for l in lots.iter_mut() {
                    l.rot = (l.rot + r * dt as f32 / (days * DAY)).min(1.0);
                }
                if is_food(item) {
                    let n: u32 = lots.iter().filter(|l| l.rot >= 1.0).map(|l| l.n).sum();
                    if n > 0 {
                        lots.retain(|l| l.rot < 1.0);
                        spoiled.push(Spoiled { item: item.clone(), n });
                    }
                }
            }
            let gone = deteriorate::advance(lots, item, site, dt);
            let n: u32 = gone.iter().map(|l| l.n).sum();
            if n > 0 {
                weathered.push(Spoiled { item: item.clone(), n });
            }
        }
        self.lots.retain(|_, l| !l.is_empty());
        (spoiled, weathered)
    }
}

/// The camp's ledger (saved as Vecs; an older save loads empty).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Ledger {
    #[serde(default)]
    pub boxes: Vec<BoxLedger>,
    #[serde(default)]
    pub cursor: usize,
}

impl Ledger {
    pub fn at(&self, pos: Pos) -> Option<&BoxLedger> {
        self.boxes.iter().find(|b| b.pos == pos)
    }

    pub fn at_mut(&mut self, pos: Pos, now: u64) -> &mut BoxLedger {
        if let Some(k) = self.boxes.iter().position(|b| b.pos == pos) {
            return &mut self.boxes[k];
        }
        self.boxes.push(BoxLedger::new(pos, now));
        self.boxes.last_mut().expect("just pushed")
    }

    /// A cook, crop or butcher output enters a container: a new lot, rot 0.
    pub fn put_new(&mut self, pos: Pos, item: &str, n: u32, now: u64, bad: u32) {
        if tracked_item(item) {
            merge_into(self.at_mut(pos, now).lots.entry(item.to_owned()).or_default(), vec![Lot::fresh(n, now, bad)]);
        }
    }

    /// Removes `n` of `item`, oldest first; the lots travel with the hauler.
    pub fn take(&mut self, pos: Pos, item: &str, n: u32) -> Vec<Lot> {
        let Some(b) = self.boxes.iter_mut().find(|b| b.pos == pos) else { return Vec::new() };
        let Some(lots) = b.lots.get_mut(item) else { return Vec::new() };
        let out = take_oldest(lots, n);
        if lots.is_empty() {
            b.lots.remove(item);
        }
        out
    }

    /// Puts hauled lots into a container, merging by age.
    pub fn put(&mut self, pos: Pos, item: &str, lots: Vec<Lot>, now: u64) {
        if tracked_item(item) && !lots.is_empty() {
            merge_into(self.at_mut(pos, now).lots.entry(item.to_owned()).or_default(), lots);
        }
    }

    /// The ledger meets the real counts of a container.
    pub fn reconcile(&mut self, pos: Pos, counts: &Counts, now: u64) {
        self.at_mut(pos, now).reconcile(counts, now);
    }

    /// Eats one `item` out of the container's oldest lot.
    pub fn eat(&mut self, pos: Pos, item: &str, rng: &mut super::body::Rng) -> Option<Meal> {
        let b = self.boxes.iter_mut().find(|b| b.pos == pos)?;
        let lots = b.lots.get_mut(item)?;
        let m = eat_lot(lots, rng);
        if lots.is_empty() {
            b.lots.remove(item);
        }
        m
    }

    /// Advances one container: rot at `temp_c`, deterioration at its site.
    pub fn advance(&mut self, pos: Pos, temp_c: f32, site: Site, dt: u64) -> (Vec<Spoiled>, Vec<Spoiled>) {
        self.boxes.iter_mut().find(|b| b.pos == pos).map_or((Vec::new(), Vec::new()), |b| b.advance(temp_c, site, dt))
    }

    /// Condition lines for Jade: `(item, n, days left or None when frozen/never)` of the lots, soonest first.
    pub fn rot_view(&self, pos: Pos) -> Vec<(String, u32, Option<f32>)> {
        let Some(b) = self.at(pos) else { return Vec::new() };
        let r = rate(b.temp);
        let mut out: Vec<(String, u32, Option<f32>)> = Vec::new();
        for (item, lots) in &b.lots {
            let Some(days) = rot_days(item).filter(|_| is_food(item)) else { continue };
            let n: u32 = lots.iter().map(|l| l.n).sum();
            let worst = lots.iter().map(|l| l.rot).fold(0.0f32, f32::max);
            out.push((item.clone(), n, if r > 0.0 { Some((1.0 - worst) * days / r) } else { None }));
        }
        out.sort_by(|a, b| a.2.unwrap_or(f32::MAX).total_cmp(&b.2.unwrap_or(f32::MAX)));
        out
    }
}

// ---------------------------------------------------------------------------------------- the camp

impl Camp {
    /// Containers the ledger follows: the stockpiles and the ice boxes.
    pub(crate) fn ledger_containers(&self) -> Vec<Pos> {
        let mut v: Vec<Pos> = self.rt.stockpiles.iter().copied().chain(self.freezer.boxes.iter().map(|b| b.pos)).collect();
        v.sort();
        v.dedup();
        v
    }

    /// The lots of a hauler's hands for `item`, topped up to `n` with fresh ones (items the ledger did
    /// not know are reborn).
    pub(crate) fn carried_lots(&mut self, who: super::ColonistId, item: &str, n: u32, now: u64) -> Vec<Lot> {
        let have = self.rt.carry.entry(who).or_default().entry(item.to_owned()).or_default();
        let mut out = take_oldest(have, n);
        let got: u32 = out.iter().map(|l| l.n).sum();
        if got < n {
            out.push(Lot::fresh(n - got, now, 0));
        }
        out
    }

    /// Food that left the pack another way (planted, fed, dropped, taken) takes its rot records along.
    pub(crate) fn trim_carry(&mut self, who: super::ColonistId, held: &super::Counts) {
        let Some(items) = self.rt.carry.get_mut(&who) else { return };
        for (item, lots) in items.iter_mut() {
            let known: u32 = lots.iter().map(|l| l.n).sum();
            take_oldest(lots, known.saturating_sub(held.get(item).copied().unwrap_or(0)));
        }
        items.retain(|_, lots| !lots.is_empty());
    }

    /// What a colonist just picked into its pack starts to rot there, not only once it is stored.
    pub(crate) fn picked_lots(&mut self, who: super::ColonistId, before: &super::Counts, after: &super::Counts, now: u64) {
        self.trim_carry(who, before);
        for (item, n) in after {
            let got = n.saturating_sub(before.get(item).copied().unwrap_or(0));
            if got > 0 && tracked_item(item) {
                merge_into(self.rt.carry.entry(who).or_default().entry(item.clone()).or_default(), vec![Lot::fresh(got, now, 0)]);
            }
        }
    }

    /// A hauler took `n` of `item` out of the container at `from`: the lots go into its hands.
    pub(crate) fn ledger_took(&mut self, who: super::ColonistId, from: Pos, item: &str, n: u32, now: u64, cargo: u32, bad: u32) {
        if !tracked_item(item) || n == 0 {
            return;
        }
        let mut lots = self.ledger.take(from, item, n);
        let got: u32 = lots.iter().map(|l| l.n).sum();
        if got < n {
            lots.push(Lot::fresh(n - got, now, bad));
        }
        let hands = self.rt.carry.entry(who).or_default().entry(item.to_owned()).or_default();
        merge_into(hands, lots);
        // Whatever the world says the hand holds is the truth (dropped or eaten items leave).
        let held: u32 = hands.iter().map(|l| l.n).sum();
        if held > cargo {
            remove_freshest(hands, held - cargo);
        }
    }

    /// A hauler put `n` of `item` into the container at `to`.
    pub(crate) fn ledger_put(&mut self, who: super::ColonistId, to: Pos, item: &str, n: u32, now: u64) {
        if !tracked_item(item) || n == 0 {
            return;
        }
        let lots = self.carried_lots(who, item, n, now);
        if self.rt.stockpiles.contains(&to) || self.is_icebox(to) {
            self.ledger.put(to, item, lots, now);
        }
    }

    /// The temperature rot sees in a container: an ice box's inside, else the room's, else 15 C.
    fn rot_temp(&self, w: &dyn World, pos: Pos) -> f32 {
        self.container_temp(w, pos).unwrap_or(15.0)
    }

    /// The ledger pass (every [`PASS`] ticks): up to [`BOXES_PER_PASS`] containers, round robin, each
    /// advanced by its own elapsed time. Spoiled and weathered stock leaves the container with a notice.
    pub(crate) fn step_ledger(&mut self, w: &mut dyn World) {
        let now = w.time();
        if self.rt.last_ledger.is_some_and(|t| now >= t && now < t + PASS) {
            return;
        }
        self.rt.last_ledger = Some(now);
        self.step_corpses(w);
        let tracked = self.ledger_containers();
        for b in &mut self.ledger.boxes {
            if tracked.contains(&b.pos) {
                b.seen = now;
            }
        }
        self.ledger.boxes.retain(|b| now < b.seen || now - b.seen < ABSENT_TICKS);
        if tracked.is_empty() {
            return;
        }
        let scale = if self.rt.rot_scale > 0.0 { self.rt.rot_scale as f64 } else { 1.0 };
        let start = self.ledger.cursor % tracked.len();
        for k in 0..tracked.len().min(BOXES_PER_PASS) {
            let pos = tracked[(start + k) % tracked.len()];
            let Some(held) = w.container(pos) else { continue };
            self.ledger.at_mut(pos, now).seen = now;
            self.ledger.reconcile(pos, &held, now);
            let qualities = w.container_quality(pos);
            self.ledger.at_mut(pos, now).apply_qualities(&qualities);
            let temp = self.rot_temp(w, pos);
            self.ledger.at_mut(pos, now).temp = temp;
            let site = self.refresh_site(w, pos, now);
            let b = self.ledger.at_mut(pos, now);
            let dt = ((now.saturating_sub(b.last)) as f64 * scale) as u64;
            b.last = now;
            let (spoiled, weathered) = self.ledger.advance(pos, temp, site, dt);
            // FILTH-FL2: rotted food leaves trash beside its container, once a pass.
            if !spoiled.is_empty() {
                self.add_filth(w, pos, super::filth::Kind::Trash, 1);
            }
            for s in spoiled {
                let taken = w.stock_take(pos, &s.item, s.n);
                self.rt.spoiled += taken;
                self.rt.jail.notes.push(line!("message.foundry_settlements.rot_spoiled", "%s %s spoiled at (%s %s %s).", s.n, super::modules::item_name(&s.item), pos[0], pos[1], pos[2]));
            }
            for s in weathered {
                let taken = w.stock_take(pos, &s.item, s.n);
                self.rt.spoiled += taken;
                self.rt.jail.notes.push(line!("message.foundry_settlements.rotted_in_rain", "%s %s rotted away in the rain at (%s %s %s).", s.n, super::modules::item_name(&s.item), pos[0], pos[1], pos[2]));
            }
        }
        self.ledger.cursor = (start + BOXES_PER_PASS) % tracked.len();
        self.exposure_requests(w, now);
        self.poison_pass(w, now);
    }

    /// Jade lines of a container: up to 3 rot lines, the exposure line and up to 2 condition lines.
    pub fn rot_lines(&self, pos: Pos) -> Vec<Line> {
        let mut lines = Vec::new();
        let frozen = self.ledger.at(pos).is_some_and(|b| rate(b.temp) == 0.0);
        for (item, n, days) in self.ledger.rot_view(pos).into_iter().take(3) {
            let name = super::modules::item_name(&item);
            lines.push(match days {
                Some(d) => line!("message.foundry_settlements.jade_rot", "%s x%s: spoils in %s days", name, n, format!("{d:.1}")),
                None if self.is_icebox(pos) => line!("message.foundry_settlements.jade_rot_frozen", "%s x%s: %s", name, n, "preserved (ice box)"),
                None => line!("message.foundry_settlements.jade_rot_frozen", "%s x%s: %s", name, n, if frozen { "frozen" } else { "kept" }),
            });
        }
        lines.extend(deteriorate::jade_lines(self, pos));
        lines
    }

    /// `/foundry rot`: each container's lots (item, count, rot %).
    pub fn rot_report(&self) -> Vec<String> {
        let mut out = Vec::new();
        for b in &self.ledger.boxes {
            let kind = if self.is_icebox(b.pos) { "ice box: " } else { "" };
            for (item, lots) in &b.lots {
                for l in lots {
                    out.push(format!("({} {} {}) {kind}{} x{} rot {:.0}% hp {:.0}%", b.pos[0], b.pos[1], b.pos[2], short(item), l.n, l.rot * 100.0, l.hp * 100.0));
                }
            }
        }
        if out.is_empty() {
            out.push("the ledger is empty".to_owned());
        }
        out
    }
}

#[cfg(test)]
#[path = "tests/perish_tests.rs"]
mod tests;
