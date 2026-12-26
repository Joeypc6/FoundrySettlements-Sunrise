//! EV28 (#461): a distant cursed stone puts one lasting bad effect on the colony until it is broken.

use super::camp::{Camp, TIRE_PER_TICK};
use super::event_registry::MobDisposition;
use super::event_structures::candidate;
use super::events::EventMarker;
use super::recreation::roll;
use super::traders::{DAY, ground};
use super::{BlockView, Line, Pos, World, thoughts};
use crate::line;
use serde::{Deserialize, Serialize};

pub const STONE: &str = "minecraft:crying_obsidian";
pub const BASE: &str = "minecraft:polished_blackstone";
/// Outside the colony claim, within 10 chunks.
pub const MIN_DISTANCE: u32 = 96;
pub const MAX_DISTANCE: u32 = 160;
pub const MARKER_ID: &str = "event-curse_stone";
pub const WEATHER_EVERY: u64 = 6_000;
pub const SICKNESS_EVERY: u64 = 2 * DAY;
pub const ANIMALS_EVERY: u64 = DAY;
pub const ANIMAL: &str = "minecraft:wolf";
/// Ticks of drain counted at most per step, so time away is not charged at once.
const MAX_STEP: u64 = 1_200;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CurseKind {
    Weather,
    Sickness,
    Sleeplessness,
    Animals,
}

impl CurseKind {
    pub const ALL: [CurseKind; 4] = [
        CurseKind::Weather,
        CurseKind::Sickness,
        CurseKind::Sleeplessness,
        CurseKind::Animals,
    ];

    fn line(self) -> Line {
        match self {
            CurseKind::Weather => line!(
                "message.foundry_settlements.curse_weather",
                "The curse stone calls down endless storms."
            ),
            CurseKind::Sickness => line!(
                "message.foundry_settlements.curse_sickness",
                "The curse stone spreads sickness."
            ),
            CurseKind::Sleeplessness => line!(
                "message.foundry_settlements.curse_sleeplessness",
                "The curse stone robs your people of sleep."
            ),
            CurseKind::Animals => line!(
                "message.foundry_settlements.curse_animals",
                "The curse stone turns beasts against you."
            ),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CurseStone {
    pub kind: CurseKind,
    /// The ground column; `y` is exact once placed.
    pub at: Pos,
    pub placed: bool,
    pub seed: u64,
    pub attempt: u64,
    pub next_effect: u64,
    pub last: u64,
}

impl CurseStone {
    pub fn core(&self) -> Pos {
        [self.at[0], self.at[1] + 1, self.at[2]]
    }
}

impl Camp {
    pub(super) fn open_curse_stone(
        &mut self,
        w: &mut dyn World,
        now: u64,
        at: Option<Pos>,
        seed: u64,
    ) -> bool {
        if self.trade.events.curse.is_some() {
            return false;
        }
        let center = at.unwrap_or_else(|| self.hall.unwrap_or(self.center));
        let kind = CurseKind::ALL[(roll(seed ^ 0xC0E5) % 4) as usize];
        let spot = candidate(center, MIN_DISTANCE, MAX_DISTANCE, seed, 0);
        self.trade.events.curse = Some(CurseStone {
            kind,
            at: spot,
            placed: false,
            seed,
            attempt: 0,
            next_effect: now,
            last: now,
        });
        self.mark_curse_stone(spot);
        self.rt.jail.notes.push(kind.line());
        self.place_curse_stone(w);
        true
    }

    fn mark_curse_stone(&mut self, pos: Pos) {
        self.trade.events.markers.retain(|m| m.id != MARKER_ID);
        self.trade.events.markers.push(EventMarker {
            id: MARKER_ID.to_owned(),
            pos,
            dimension: "minecraft:overworld".to_owned(),
            label_key: "marker.foundry_settlements.curse_stone".to_owned(),
            label_fallback: "Curse stone".to_owned(),
            colour: 0x8E44AD,
            expires_at: u64::MAX,
        });
    }

    /// Builds the stone once its chunk is loaded; a column with no free ground is traded for another.
    fn place_curse_stone(&mut self, w: &mut dyn World) {
        let center = self.hall.unwrap_or(self.center);
        let Some(curse) = self.trade.events.curse.as_ref().filter(|c| !c.placed) else {
            return;
        };
        let (x, z, seed, attempt) = (curse.at[0], curse.at[2], curse.seed, curse.attempt);
        if w.block([x, center[1], z]) == BlockView::Unloaded {
            return;
        }
        let spot = [40, 16, -8, -32]
            .into_iter()
            .find_map(|dy| ground(w, x, z, center[1] + dy));
        let built = spot.filter(|&p| {
            w.event_set_block(p, BASE) && w.event_set_block([p[0], p[1] + 1, p[2]], STONE)
        });
        let Some(curse) = self.trade.events.curse.as_mut() else {
            return;
        };
        match built {
            Some(p) => {
                curse.at = p;
                curse.placed = true;
            }
            None => {
                curse.attempt = attempt + 1;
                curse.at = candidate(center, MIN_DISTANCE, MAX_DISTANCE, seed, attempt + 1);
            }
        }
        let at = curse.at;
        self.mark_curse_stone(at);
    }

    pub(super) fn curse_stone_step(&mut self, w: &mut dyn World, now: u64) {
        self.place_curse_stone(w);
        let Some(curse) = self.trade.events.curse.as_mut() else {
            return;
        };
        let broken = curse.placed && {
            let core = curse.core();
            w.block(core) != BlockView::Unloaded && w.block_id(core).as_deref() != Some(STONE)
        };
        if broken {
            self.trade.events.curse = None;
            self.trade.events.markers.retain(|m| m.id != MARKER_ID);
            self.rt.jail.notes.push(line!(
                "message.foundry_settlements.curse_lifted",
                "The curse stone is broken. The curse is lifted."
            ));
            return;
        }
        let (kind, seed) = (curse.kind, curse.seed ^ now);
        let ticks = now
            .saturating_sub(std::mem::replace(&mut curse.last, now))
            .min(MAX_STEP);
        let due = now >= curse.next_effect;
        if due {
            let every = match kind {
                CurseKind::Weather => WEATHER_EVERY,
                CurseKind::Sickness => SICKNESS_EVERY,
                CurseKind::Sleeplessness => thoughts::DAY / 4,
                CurseKind::Animals => ANIMALS_EVERY,
            };
            curse.next_effect = now.saturating_add(every);
            for c in &mut self.colonists {
                c.thoughts.add(&thoughts::CURSED, now, &c.traits);
            }
        }
        match kind {
            CurseKind::Sleeplessness => {
                for c in &mut self.colonists {
                    c.rest = (c.rest - TIRE_PER_TICK * c.tire_mult() * ticks as f32).max(0.0);
                }
            }
            CurseKind::Weather if due => {
                w.event_set_weather(0, (WEATHER_EVERY * 2) as i32, true, true);
            }
            CurseKind::Sickness if due => {
                self.disease_outbreak(w, now, 1, seed);
            }
            CurseKind::Animals if due => {
                let at = self.hall.unwrap_or(self.center);
                w.spawn_event_mobs(ANIMAL, at, 2, MobDisposition::Frenzied);
            }
            _ => {}
        }
    }
}

#[cfg(test)]
#[path = "tests/curse_stone_tests.rs"]
mod curse_stone_tests;
