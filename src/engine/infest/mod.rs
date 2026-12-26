//! The INFESTATION adapter (specs/INFESTATION.md). I0 owns this file and fans hooks out per slice.

pub mod clear;
pub mod event;
pub mod hive;
pub mod insects;
pub mod sites;
pub mod spot;
pub mod view;

use crate::core::infest::{Hive, Note};
use crate::engine::commands::{Answer, int, player_of};
use crate::engine::state::{State, with_state};
use crate::tr;
use mod_api::*;

pub struct HivePart;

#[mod_api::sunrise_part]
impl BlockPart for HivePart {}

#[mod_api::sunrise_part]
impl BlockEntityPart for HivePart {
    fn block_entity(&self, _level: LevelSide, _event: &mut BlockEntityEvent<'_>) -> Option<Compound> {
        Some(hive_to_nbt(&Hive::default()))
    }

    fn block_entity_tick(&self, event: &mut BlockEntityTickEvent<'_>) {
        hive::block_entity_tick(event);
    }
}

pub fn hive_to_nbt(h: &Hive) -> Compound {
    let mut data = Compound::from([
        (JavaString::from("born"), Tag::Long(h.born as i64)),
        (JavaString::from("next_insect"), Tag::Long(h.next_insect as i64)),
        (JavaString::from("next_spread"), Tag::Long(h.next_spread as i64)),
        (JavaString::from("next_jelly"), Tag::Long(h.next_jelly as i64)),
        (JavaString::from("outbreak"), Tag::Int(h.outbreak as i32)),
    ]);
    if let Some((colony, frozen)) = h.held {
        data.insert(JavaString::from("held_by"), Tag::Int(colony as i32));
        data.insert(JavaString::from("held_seen"), Tag::Long(frozen as i64));
    }
    data
}

pub fn hive_of_nbt(data: &Compound) -> Hive {
    let long = |k: &str| match data.get(&JavaString::from(k)) {
        Some(Tag::Long(v)) if *v >= 0 => *v as u64,
        _ => 0,
    };
    let outbreak = match data.get(&JavaString::from("outbreak")) {
        Some(Tag::Int(v)) if *v >= 0 => *v as u32,
        _ => 0,
    };
    let held = match data.get(&JavaString::from("held_by")) {
        Some(Tag::Int(v)) if *v >= 0 => Some((*v as u32, long("held_seen"))),
        _ => None,
    };
    Hive {
        held,
        born: long("born"),
        next_insect: long("next_insect"),
        next_spread: long("next_spread"),
        next_jelly: long("next_jelly"),
        outbreak,
    }
}

// P0 writer: MOBS P0 replaces this body with its single tag+flag writer.
pub fn set_tag(_host: &mut dyn ServerHost, _entity: EntityRef, _tag: &str, _on: bool) {}

pub fn register(r: &mut dyn Registrar) {
    let kind = r.block_entity_type("hive").blocks(&["hive"]).build();
    if let Err(e) = r.block_entity_part(&kind, HivePart) {
        log::warn!("foundry: hive block entity: {e:?}");
    }
}

pub fn level_tick(host: &mut dyn ServerHost, level: LevelRef, state: &mut State, now: u64) {
    event::level_tick(host, level, state, now);
    hive::level_tick(host, level, state, now);
    insects::level_tick(host, level, state, now);
    sites::level_tick(host, level, state, now);
    clear::level_tick(host, level, state, now);
    view::level_tick(host, level, state, now);
}

pub fn apply(host: &mut dyn ServerHost, note: &Note) {
    with_state(|state| {
        hive::note(host, state, note);
        sites::note(host, state, note);
    });
}

pub fn joined(host: &mut dyn ServerHost, entity: EntityRef, kind: &str) {
    insects::joined(host, entity, kind);
}

pub fn change_target(host: &dyn Host, event: &mut LivingChangeTargetEvent<'_>) -> Flow {
    insects::change_target(host, event)
}

pub fn griefing(event: &mut EntityMobGriefingEvent) {
    insects::griefing(event);
}

pub fn entity_change_block_pre(host: &mut dyn ServerHost, event: &mut EntityChangeBlockPreEvent<'_>) -> Flow {
    insects::change_block_pre(host, event)
}

pub fn entity_place(host: &mut dyn ServerHost, event: &mut EntityPlaceEvent) {
    hive::entity_place(host, event);
}

pub fn break_block(host: &mut dyn ServerHost, event: &mut BreakBlockEvent<'_>) {
    hive::break_block(host, event);
    sites::break_block(host, event);
}

pub fn item_expire(host: &mut dyn ServerHost, event: &mut ItemExpireEvent) {
    hive::item_expire(host, event);
}

pub fn block_drops(level: &dyn LevelHost, event: &mut BlockDropsEvent<'_>) -> Flow {
    hive::block_drops(level, event)
}

pub fn block_burn(level: &dyn LevelHost, event: &mut BlockBurnEvent) {
    hive::block_burn(level, event);
}

pub fn reset() {
    hive::reset();
    insects::reset();
    sites::reset();
    clear::reset();
    view::reset();
}

pub fn cmd_event(host: &mut dyn ServerHost, source: &CommandSource) -> Answer {
    event::cmd_event(host, source)
}

pub fn commands() -> Vec<CommandRegistration> {
    vec![
        Command::op("foundry infest", 2).executes(|host, source, _| {
            let player = player_of(source)?;
            let lines = hive::cmd_list(host, player);
            if lines.is_empty() {
                let _ = host.commands().feedback(tr!("message.foundry_settlements.infest_none", "No hive sites."), false);
                return Ok(0);
            }
            let count = lines.len() as i32;
            for line in lines {
                let _ = host.commands().feedback(line, false);
            }
            Ok(count)
        }),
        Command::op("foundry infest here", 2).executes(|host, source, _| {
            let player = player_of(source)?;
            spot::cmd_here(host, player)
        }),
        Command::op("foundry infest age <ticks:integer(1,1000000)>", 2).executes(|host, source, cmd| {
            let player = player_of(source)?;
            let ticks = int(cmd, "ticks").unwrap_or(1).max(1) as u64;
            hive::cmd_age(host, player, ticks)
        }),
        Command::op("foundry infest clear", 2).executes(|host, source, _| {
            let player = player_of(source)?;
            hive::cmd_clear(host, player)
        }),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hive_data_round_trips_and_old_or_bad_data_loads_unscheduled() {
        for held in [None, Some((0, 0)), Some((7, 90_000))] {
            let h = Hive { born: 5, next_insect: 6_000, next_spread: 48_000, next_jelly: 11_000, outbreak: 3, held };
            assert_eq!(hive_of_nbt(&hive_to_nbt(&h)), h);
        }
        assert_eq!(hive_of_nbt(&Compound::new()), Hive::default());
        let bad = Compound::from([(JavaString::from("born"), Tag::Long(-4)), (JavaString::from("outbreak"), Tag::Long(2))]);
        assert_eq!(hive_of_nbt(&bad), Hive::default());
    }
}
