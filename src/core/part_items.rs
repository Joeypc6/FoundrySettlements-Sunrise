//! BP2 part items: what a body-part stack carries (D7) and a body item (D6).
//!
//! The component `foundry_settlements:part` holds `{ hp, age }`. No component means a fresh part
//! (`hp` 1.0, `age` 0.0). The camp keeps no ledger: the stack is the truth, and the camp ages it once
//! per game hour wherever it lies ([`Camp::part_aging`](super::camp::Camp::part_aging)). The data struct
//! is plain on purpose so TS4's part blocks and held spoilage can add fields beside `hp` and `age`.
//!
//! All code goes through [`part_component`] and [`part_from_component`], so how the engine stores the
//! numbers stays local to `engine::part_item`.

use super::body::{Body, Condition, Kind, PartItem, ROT_DAYS, Side, State, Storage};
use super::line::Line;
use crate::line;
use serde::{Deserialize, Serialize};

/// The data component's id.
pub const COMPONENT: &str = "foundry_settlements:part";
/// The body item's id (a colonist's body) and a stranger's.
pub const COLONIST_BODY: &str = "foundry_settlements:colonist_body";
pub const STRANGER_BODY: &str = "foundry_settlements:stranger_body";
/// The body item's data component.
pub const BODY_COMPONENT: &str = "foundry_settlements:body";

/// What a part stack's component holds.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct PartData {
    /// Health share it was taken with (0 to 1).
    pub hp: f32,
    /// Days it has lain about (natural parts only); TS4: derived from the rot clock, `age = rot * 4`.
    pub age: f32,
    /// TS4: the game tick of the last settlement of the clock (0 = never settled: the stack is fresh now).
    #[serde(default)]
    pub stamp: u64,
}

impl Default for PartData {
    fn default() -> Self {
        PartData { hp: 1.0, age: 0.0, stamp: 0 }
    }
}

/// The component to store on the stack of an item.
pub fn part_component(item: &PartItem) -> PartData {
    PartData { hp: item.hp.clamp(0.0, 1.0), age: item.age_days.max(0.0), stamp: 0 }
}

/// The part item a stack stands for; a missing component is a fresh part (hp 1.0, age 0).
pub fn part_from_component(id: &str, data: Option<PartData>) -> PartItem {
    let d = data.unwrap_or_default();
    PartItem { item: id.to_owned(), hp: d.hp.clamp(0.0, 1.0), age_days: d.age.max(0.0) }
}

/// Whether a stack with this item id carries part data (a natural part or a prosthetic).
pub fn is_part_item(id: &str) -> bool {
    Kind::of_item(id).is_some() || super::bionics::tier_of(id).is_some()
}

/// A stack in a container that holds a part item.
#[derive(Clone, Debug, PartialEq)]
pub struct StackPart {
    /// The container slot the stack sits in.
    pub slot: usize,
    pub item: String,
    pub count: u32,
    /// `None`: the stack has no component (fresh).
    pub data: Option<PartData>,
}

/// The data a stack of `item` has after `days` in `storage` (natural parts rot; a prosthetic never
/// changes). `None` when nothing changes.
pub fn aged(item: &str, data: Option<PartData>, days: f32, storage: Storage) -> Option<PartData> {
    if Kind::of_item(item).is_none() || days <= 0.0 {
        return None;
    }
    let mut part = part_from_component(item, data);
    let before = part.age_days;
    part.tick_days(days, storage);
    if (part.age_days - before).abs() < 1e-9 {
        return None;
    }
    Some(part_component(&part))
}

/// The tooltip colour of a condition as `#rrggbb`.
pub fn condition_colour(c: Condition) -> &'static str {
    match c {
        Condition::Fresh => "#55ff55",
        Condition::Stale => "#ffff55",
        Condition::Rotten => "#ff5555",
    }
}

fn condition_name(c: Condition) -> Line {
    match c {
        Condition::Fresh => line!("condition.foundry_settlements.fresh", "Fresh"),
        Condition::Stale => line!("condition.foundry_settlements.stale", "Stale"),
        Condition::Rotten => line!("condition.foundry_settlements.rotten", "Rotten"),
    }
}

/// The grey of the health and age lines.
pub const DETAIL_COLOUR: &str = "#aaaaaa";

/// The tooltip lines of a part stack, each with its `#rrggbb` colour: `Condition: Fresh|Stale|Rotten`,
/// `Health: N%` and, for natural parts, `Age: x.x days`. None for other items.
pub fn tooltip_lines(item: &str, data: Option<PartData>) -> Vec<(Line, &'static str)> {
    if !is_part_item(item) {
        return Vec::new();
    }
    let part = part_from_component(item, data);
    let mut out = Vec::new();
    if part.is_natural() {
        let c = part.condition();
        out.push((line!("tooltip.foundry_settlements.part_condition", "Condition: %s", condition_name(c)), condition_colour(c)));
    }
    out.push((line!("tooltip.foundry_settlements.part_health", "Health: %s%%", format!("{:.0}", part.hp * 100.0)), DETAIL_COLOUR));
    if part.is_natural() {
        out.push((line!("tooltip.foundry_settlements.part_age", "Age: %s days", format!("{:.1}", part.age_days)), DETAIL_COLOUR));
    }
    out
}

/// What a prosthetic, bionic or relic item says it does, on every stack (a fresh one carries no
/// component): `Efficiency: N%`, `Fits: <part>` and, for relic, that it can't be crafted. None for
/// other items, natural parts included.
pub fn bionic_lines(item: &str) -> Vec<Line> {
    let (Some(slot), Some(efficiency)) = (super::bionics::slot_of(item), super::bionics::efficiency_of(item)) else { return Vec::new() };
    let mut out = vec![
        line!("tooltip.foundry_settlements.efficiency", "Efficiency: %s%%", format!("{:.0}", efficiency * 100.0)),
        line!("tooltip.foundry_settlements.fits", "Fits: %s", super::operations::kind_line(slot)),
    ];
    if super::bionics::def(item).is_some_and(|d| !d.is_craftable()) {
        out.push(line!("tooltip.foundry_settlements.not_craftable", "Cannot be crafted"));
    }
    out
}

// ------------------------------------------------------------------------------------ body items

/// What a body item remembers of the person: the name, each part's health share (0 = gone) and the
/// day they died. A corpse patient is rebuilt from it; no living entity is kept.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct BodyData {
    pub name: String,
    pub parts: Vec<(Kind, Side, u8, f32)>,
    pub died_day: f32,
}

/// The data of a dead body.
pub fn body_data(body: &Body, name: &str, died_day: f32) -> BodyData {
    let parts = body
        .parts
        .iter()
        .enumerate()
        .map(|(i, p)| {
            let hp = if matches!(p.state, State::Missing) { 0.0 } else { body.eff_hp(i) };
            (p.kind, p.side, p.index, hp)
        })
        .collect();
    BodyData { name: name.to_owned(), parts, died_day }
}

/// A body rebuilt from its data: parts at 0 health are missing, the rest carry the wounds that leave
/// their share.
pub fn body_from_data(data: &BodyData) -> Body {
    let mut body = Body::new();
    for &(kind, side, index, hp) in &data.parts {
        let Some(i) = body.parts.iter().position(|p| p.kind == kind && p.side == side && p.index == index) else { continue };
        if hp <= 0.0 {
            if !matches!(body.parts[i].state, State::Missing) {
                body.parts[i].state = State::Missing;
            }
        } else if hp < 1.0 && matches!(body.parts[i].state, State::Natural) {
            let max = body.parts[i].max_hp;
            body.hurt(i, (1.0 - hp.clamp(0.0, 1.0)) * max, super::body::Damage::Blunt);
        }
    }
    body
}

/// How many days a body has lain (from the day it died).
pub fn body_age_days(data: &BodyData, today: f32) -> f32 {
    super::surgery::corpse_age_days(data.died_day, today)
}

/// Whether a body is past use (organs rot in [`ROT_DAYS`]).
pub fn body_rotten(data: &BodyData, today: f32) -> bool {
    body_age_days(data, today) >= ROT_DAYS
}
