//! #480 to #482: what the AE2 cells hold, the frozen clocks of the stacks in them, and bagged bodies. The AE2 calls are `engine::ae2`.

use super::camp::{Camp, TaskKind, idle};
use super::corpses::{self, Corpse, MAX_CORPSES};
use super::jobs::JobKey;
use super::{Pos, food, part_items, part_spoil, perish};
use serde::{Deserialize, Serialize};

pub const BODY_BAG: &str = "foundry_settlements:body_bag";
pub const BAGGED_BODY: &str = "foundry_settlements:bagged_body";
/// The data component of a bagged body: `token`, `name`, `rot`, `stamp`, `rate`.
pub const BAGGED_COMPONENT: &str = "foundry_settlements:bagged";
/// Bodies one camp keeps in bags.
pub const MAX_BAGGED: usize = 64;
/// A bag nobody has seen this long may give up its place when the camp's list is full.
pub const ORPHAN_TICKS: u64 = 400 * 24_000;
/// Item types one cell holds, as an AE2 item cell.
pub const TYPES: i32 = 63;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Group {
    Food,
    Organ,
    Corpse,
}

pub const GROUPS: [Group; 3] = [Group::Food, Group::Organ, Group::Corpse];

impl Group {
    pub fn name(self) -> &'static str {
        match self {
            Group::Food => "food",
            Group::Organ => "organ",
            Group::Corpse => "corpse",
        }
    }
}

/// A cell size: AE2's bytes and idle drain, and the ice boxes its recipe takes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Size {
    pub name: &'static str,
    pub bytes: i64,
    pub drain: f64,
    pub ice_boxes: u32,
}

pub const SIZES: [Size; 4] = [
    Size {
        name: "1k",
        bytes: 1024,
        drain: 0.5,
        ice_boxes: 1,
    },
    Size {
        name: "4k",
        bytes: 4096,
        drain: 1.0,
        ice_boxes: 4,
    },
    Size {
        name: "16k",
        bytes: 16384,
        drain: 1.5,
        ice_boxes: 16,
    },
    Size {
        name: "64k",
        bytes: 65536,
        drain: 2.0,
        ice_boxes: 64,
    },
];

const DRIVE_SPRITES: [[&str; 4]; 3] = [
    [
        "foundry_settlements:block/drive/cells/food_1k",
        "foundry_settlements:block/drive/cells/food_4k",
        "foundry_settlements:block/drive/cells/food_16k",
        "foundry_settlements:block/drive/cells/food_64k",
    ],
    [
        "foundry_settlements:block/drive/cells/organ_1k",
        "foundry_settlements:block/drive/cells/organ_4k",
        "foundry_settlements:block/drive/cells/organ_16k",
        "foundry_settlements:block/drive/cells/organ_64k",
    ],
    [
        "foundry_settlements:block/drive/cells/corpse_1k",
        "foundry_settlements:block/drive/cells/corpse_4k",
        "foundry_settlements:block/drive/cells/corpse_16k",
        "foundry_settlements:block/drive/cells/corpse_64k",
    ],
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cell {
    pub group: Group,
    pub size: usize,
}

impl Cell {
    pub fn id(self) -> String {
        format!(
            "foundry_settlements:{}_storage_cell_{}",
            self.group.name(),
            SIZES[self.size].name
        )
    }

    pub fn size(self) -> Size {
        SIZES[self.size]
    }

    pub fn drive_sprite(self) -> &'static str {
        DRIVE_SPRITES[self.group as usize][self.size]
    }
}

/// The twelve cells, group by group, smallest first.
pub fn cells() -> impl Iterator<Item = Cell> {
    GROUPS
        .into_iter()
        .flat_map(|group| (0..SIZES.len()).map(move |size| Cell { group, size }))
}

pub fn cell_of(item: &str) -> Option<Cell> {
    cells().find(|c| c.id() == item)
}

/// Every item this adds that is only of use with AE2, in creative tab order.
pub fn items() -> Vec<String> {
    let mut out = vec![
        "foundry_settlements:freezer_bank".to_owned(),
        "foundry_settlements:freezer_array".to_owned(),
        BODY_BAG.to_owned(),
    ];
    out.extend(cells().map(Cell::id));
    out
}

/// Food as Foundry knows it: what spoils away (medicine apart) and what has a food row.
fn is_food(item: &str) -> bool {
    super::short(item) != "herbal_medicine" && (perish::is_food(item) || food::def(item).is_some())
}

/// The group of `item`; None for what a normal cell may hold.
pub fn group_of(item: &str) -> Option<Group> {
    if part_spoil::is_loose_part(item) {
        Some(Group::Organ)
    } else if [
        BAGGED_BODY,
        corpses::BLOCK,
        part_items::COLONIST_BODY,
        part_items::STRANGER_BODY,
    ]
    .contains(&item)
    {
        Some(Group::Corpse)
    } else if is_food(item) {
        Some(Group::Food)
    } else {
        None
    }
}

// ----------------------------------------------------------------------------------- frozen clocks

/// A stack's rot clock. Frozen: no stamp and rate 0, so no reader adds time to it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Clock {
    pub rot: f32,
    pub stamp: Option<u64>,
    pub rate: Option<f32>,
}

impl Clock {
    pub fn frozen(rot: f32) -> Clock {
        Clock {
            rot,
            stamp: None,
            rate: Some(0.0),
        }
    }

    pub fn is_frozen(&self) -> bool {
        self.stamp.is_none() && self.rate == Some(0.0)
    }

    /// The clock runs again from `now`.
    pub fn thawed(self, now: u64) -> Clock {
        Clock {
            rot: self.rot,
            stamp: Some(now),
            rate: None,
        }
    }
}

/// What a cell stores for a stack put into it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Stored {
    /// Fresh: the plain item, so it merges with every other fresh one.
    Plain,
    Frozen(Clock),
    /// It has rotted away: the cell does not take it.
    Spoiled,
}

/// Food going into a cell: settled up to `now` at the rate it last had, then frozen.
pub fn freeze_food(c: Clock, days: f32, now: u64) -> Stored {
    let ran = c
        .rate
        .unwrap_or(perish::rate(20.0) * part_spoil::PLAYER_FOOD_MULT);
    let dt = c
        .stamp
        .map_or(0, |s| part_spoil::lazy_dt_food(now, s, false));
    let rot = part_spoil::round_rot(part_spoil::food_advance(c.rot, days, ran, dt));
    if rot >= 1.0 {
        Stored::Spoiled
    } else if rot <= 0.0 {
        Stored::Plain
    } else {
        Stored::Frozen(Clock::frozen(rot))
    }
}

/// A body part going into a cell; `hp` is its health share. A rotten part is still a part.
pub fn freeze_part(c: Clock, hp: f32, now: u64) -> Stored {
    let dt = c
        .stamp
        .filter(|s| *s > 0)
        .map_or(0, |s| part_spoil::lazy_dt(now, s));
    let rot = part_spoil::settle_held(c.rot, c.rate.unwrap_or(part_spoil::HELD_PART_MULT), dt);
    if rot <= 0.0 && hp >= 1.0 {
        Stored::Plain
    } else {
        Stored::Frozen(Clock::frozen(rot))
    }
}

/// A bagged body's clock settled to `now` at the rate it had, running on at `rate`.
pub fn settle_body(c: Clock, rate: f32, now: u64) -> Clock {
    let mut rot = c.rot;
    if let Some(stamp) = c.stamp {
        corpses::advance(
            &mut rot,
            c.rate.unwrap_or(perish::rate(20.0)),
            now.saturating_sub(stamp),
        );
    }
    Clock {
        rot,
        stamp: Some(now),
        rate: Some(rate),
    }
}

pub fn freeze_body(c: Clock, now: u64) -> Clock {
    Clock::frozen(settle_body(c, 0.0, now).rot)
}

// ----------------------------------------------------------------------------------- bagged bodies

/// A body in a bag: out of the colony, not buried. The item holds only `token`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Bagged {
    pub token: u128,
    pub corpse: Corpse,
    /// The last tick its item was seen.
    pub seen: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BagError {
    NoCorpse,
    NotYours,
    Carried,
    Full,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Unbagged {
    /// It lies there again with the next corpse pass.
    Laid(String),
    /// It rotted away in the bag: only its things are left.
    Remains(String),
}

impl Camp {
    /// The body lying at `pos` goes into the bag `token`; its name and rot. `rate`: the rot rate where it lies.
    pub fn bag_corpse(
        &mut self,
        player: u128,
        pos: Pos,
        token: u128,
        rate: f32,
        now: u64,
    ) -> Result<(String, f32), BagError> {
        let k = self
            .corpses
            .iter()
            .position(|c| c.placed && c.pos == pos)
            .ok_or(BagError::NoCorpse)?;
        if !self.admits(player) {
            return Err(BagError::NotYours);
        }
        if self.corpse_aloft(&self.corpses[k]) {
            return Err(BagError::Carried);
        }
        if self.bagged.len() >= MAX_BAGGED && !self.drop_orphan(now) {
            return Err(BagError::Full);
        }
        let mut corpse = self.corpses.remove(k);
        let dt = now.saturating_sub(corpse.last);
        corpse.advance(rate, dt);
        corpse.last = now;
        corpse.placed = false;
        self.drop_body_jobs(corpse.id);
        self.revival_marks.retain(|m| *m != corpse.id);
        let out = (corpse.name.clone(), corpse.rot);
        self.bagged.push(Bagged {
            token,
            corpse,
            seen: now,
        });
        Ok(out)
    }

    /// The body of bag `token` comes out at `at`, rotted to `rot`. A token already used finds nothing.
    pub fn unbag_corpse(
        &mut self,
        player: u128,
        token: u128,
        rot: f32,
        at: Pos,
        now: u64,
    ) -> Result<Unbagged, BagError> {
        let k = self
            .bagged
            .iter()
            .position(|b| b.token == token)
            .ok_or(BagError::NoCorpse)?;
        if !self.admits(player) {
            return Err(BagError::NotYours);
        }
        if self.corpses.len() >= MAX_CORPSES {
            return Err(BagError::Full);
        }
        let mut corpse = self.bagged.remove(k).corpse;
        corpse.rot = corpse.rot.max(rot);
        if corpse.rot >= 2.0 {
            corpse.snapshot = None;
        }
        corpse.pos = at;
        corpse.placed = false;
        corpse.held_by = None;
        corpse.last = now;
        let name = corpse.name.clone();
        if corpse.gone() {
            self.rt.removals.push(corpse);
            Ok(Unbagged::Remains(name))
        } else {
            self.corpses.push(corpse);
            Ok(Unbagged::Laid(name))
        }
    }

    /// The bag `token` is destroyed for good: the record goes, what the body wore and held falls at `at`.
    pub fn destroy_bagged(&mut self, token: u128, at: Pos) -> bool {
        let Some(k) = self.bagged.iter().position(|b| b.token == token) else {
            return false;
        };
        let mut corpse = self.bagged.remove(k).corpse;
        corpse.pos = at;
        self.rt.removals.push(corpse);
        true
    }

    /// The items of these bags are about; true when a record changed (once a minute at most).
    pub fn saw_bags(&mut self, tokens: &[u128], now: u64) -> bool {
        let mut changed = false;
        for b in self
            .bagged
            .iter_mut()
            .filter(|b| tokens.contains(&b.token) && now.saturating_sub(b.seen) >= 1200)
        {
            b.seen = now;
            changed = true;
        }
        changed
    }

    /// Nobody keeps working at a body that left in a bag.
    fn drop_body_jobs(&mut self, body: u32) {
        let of_body = |k: &JobKey| matches!(k, JobKey::Bury { corpse, .. } | JobKey::Undertake { corpse, .. } | JobKey::Strip { corpse } | JobKey::Revive { corpse } | JobKey::OperateCorpse { corpse, .. } if *corpse == body);
        for j in 0..self.colonists.len() {
            if matches!(self.colonists[j].task.as_ref().map(|t| &t.kind), Some(TaskKind::Job(k)) if of_body(k))
            {
                self.abort(j);
                self.colonists[j].status = idle();
            }
        }
        self.rt.board.retain(|j| !of_body(&j.key));
    }

    fn drop_orphan(&mut self, now: u64) -> bool {
        let oldest = self
            .bagged
            .iter()
            .filter(|b| now.saturating_sub(b.seen) > ORPHAN_TICKS)
            .min_by_key(|b| b.seen)
            .map(|b| (b.token, b.corpse.pos));
        oldest.is_some_and(|(token, pos)| self.destroy_bagged(token, pos))
    }
}
