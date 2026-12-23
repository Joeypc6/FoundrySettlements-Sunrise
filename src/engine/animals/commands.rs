//! `/foundry animal ...` and `/foundry config mob ...`, all op 2. S0; each answer is a slice's.

use crate::core::animals::mobrules::{Behaviour, Group, MobRule};
use crate::core::animals::{AnimalData, Marks, Trainable};
use crate::engine::commands::{Answer, id, int, player_of, word};
use crate::engine::state::with_state;
use crate::{tr, trx};
use mod_api::*;

fn say(host: &mut dyn ServerHost, line: Text) {
    let _ = host.commands().feedback(line, false);
}

fn lit(s: impl Into<String>) -> Text {
    Text::literal(s.into())
}

fn on_nearest(host: &mut dyn ServerHost, source: &CommandSource, act: impl FnOnce(&mut dyn ServerHost, EntityRef, PlayerRef) -> bool) -> Answer {
    let player = player_of(source)?;
    let Some(animal) = super::nearest(host, player) else {
        return Err(Box::new(tr!("message.foundry_settlements.animal_none", "No animal nearby.")));
    };
    if !act(host, animal, player) {
        return Err(Box::new(tr!("message.foundry_settlements.animal_failed", "That did not work.")));
    }
    say(host, tr!("message.foundry_settlements.animal_done", "Done."));
    Ok(1)
}

/// Whether the animal is with a caravan, which keeps it from being released or given to a player.
fn on_caravan(host: &mut dyn ServerHost, animal: EntityRef) -> bool {
    animal.uuid(host).is_some_and(|uuid| with_state(|s| s.camps.iter().any(|c| c.animal_on_caravan(uuid))))
}

fn info(host: &mut dyn ServerHost, animal: EntityRef) -> bool {
    let data: AnimalData = super::read(host, animal).unwrap_or_default();
    let now = host.level(crate::engine::DIMENSION).and_then(|l| l.game_time(&*host)).unwrap_or(0).max(0) as u64;
    let kind = crate::engine::kind_of(&*host, animal);
    let def = super::def(&*host, &kind);
    for line in crate::core::jade_view::lines(super::table::get(animal.id().get()), &data, def.as_ref(), None, None, false, false, now) {
        say(host, crate::engine::lang::text(&line));
    }
    let kind = crate::engine::kind_of(&*host, animal);
    if let Some(def) = super::def(&*host, &kind) {
        say(host, lit(crate::core::animals::data::info_summary(&kind, &def)));
        if def.pack_slots() > 0 {
            say(host, lit(format!("pack_slots {}", def.pack_slots())));
        }
    }
    true
}

fn bad(value: &str) -> Box<Text> {
    Box::new(trx!("message.foundry_settlements.animal_bad_value", "Unknown value: %s", lit(value)))
}

fn parsed<T: ::serde::de::DeserializeOwned>(value: &str) -> Result<T, Box<Text>> {
    ::serde_json::from_value(::serde_json::Value::String(value.to_owned())).map_err(|_| bad(value))
}

fn mob_of(cmd: &CommandInvocation) -> Result<String, Box<Text>> {
    id(cmd, "mob").map(str::to_owned).ok_or_else(|| bad("mob"))
}

/// Shows the resolved rule for a mob, after `change`.
fn mob_rule(host: &mut dyn ServerHost, mob: String, change: impl FnOnce(&mut MobRule) -> bool) -> Answer {
    if crate::core::animals::mobrules::is_refused(&mob) {
        return Err(Box::new(trx!(
            "message.foundry_settlements.animal_mob_refused",
            "%s cannot be changed with mob rules.",
            lit(mob)
        )));
    }
    let saved = with_state(|state| {
        let mut rule = state.rules.mobs.get(&mob).cloned().unwrap_or_default();
        if change(&mut rule) {
            state.dirty = true;
            if rule == MobRule::default() {
                state.rules.mobs.remove(&mob);
            } else {
                state.rules.mobs.insert(mob.clone(), rule.clone());
            }
            super::mobrules::publish(&state.rules.mobs);
        }
        state.rules.mobs.get(&mob).cloned()
    });
    let data = super::mob_rule(&*host, &mob);
    let shown = crate::core::animals::mobrules::resolve(data.as_ref(), saved.as_ref()).format();
    say(host, trx!("message.foundry_settlements.animal_mob_rule", "%s: %s", lit(mob), lit(shown)));
    Ok(1)
}

/// S0.
pub fn all() -> Vec<CommandRegistration> {
    vec![
        Command::op("foundry animals", 2).executes(|host, source, _| {
            let lines = super::herd::list(host, player_of(source)?);
            let count = lines.len() as i32;
            for line in lines {
                say(host, line);
            }
            Ok(count)
        }),
        Command::op("foundry animal info", 2).executes(|host, source, _| on_nearest(host, source, |h, a, _| info(h, a))),
        Command::op("foundry animal down", 2).executes(|host, source, _| on_nearest(host, source, |h, a, _| super::downed::knock_out(h, a))),
        Command::op("foundry animal wake", 2).executes(|host, source, _| on_nearest(host, source, |h, a, _| super::downed::wake(h, a))),
        Command::op("foundry animal tame", 2).executes(|host, source, _| on_nearest(host, source, |h, a, p| !on_caravan(h, a) && super::tame::force_tame(h, a, p))),
        Command::op("foundry animal release", 2).executes(|host, source, _| on_nearest(host, source, |h, a, _| !on_caravan(h, a) && super::tame::release(h, a))),
        Command::op("foundry animal bond", 2).executes(|host, source, _| on_nearest(host, source, super::bond::force)),
        Command::op("foundry animal product", 2).executes(|host, source, _| on_nearest(host, source, |h, a, _| super::gather::force_product(h, a))),
        Command::op("foundry animal rot <permille:integer(0,3000)>", 2).executes(|host, source, cmd| {
            let permille = int(cmd, "permille").unwrap_or(0).max(0) as u32;
            on_nearest(host, source, |h, a, _| super::corpse::set_rot(h, a, permille))
        }),
        Command::op("foundry animal food <permille:integer(0,1000)>", 2).executes(|host, source, cmd| {
            let permille = int(cmd, "permille").unwrap_or(0).max(0) as u32;
            on_nearest(host, source, |h, a, _| super::hunger::set_food(h, a, permille))
        }),
        Command::op("foundry animal train <trainable:word>", 2).executes(|host, source, cmd| {
            let value = word(cmd, "trainable").unwrap_or_default();
            let trainable = Trainable::parse(value).ok_or_else(|| bad(value))?;
            on_nearest(host, source, |h, a, _| super::train::force(h, a, trainable))
        }),
        Command::op("foundry animal mark <mark:word>", 2).executes(|host, source, cmd| {
            let value = word(cmd, "mark").unwrap_or_default();
            let marks = match value {
                "tame" => Marks { tame: true, ..Default::default() },
                "slaughter" => Marks { slaughter: true, ..Default::default() },
                "none" => Marks::default(),
                _ => return Err(bad(value)),
            };
            on_nearest(host, source, |h, a, _| super::herd::mark(h, a, marks))
        }),
        Command::op("foundry config mob <mob:id>", 2).executes(|host, _source, cmd| mob_rule(host, mob_of(cmd)?, |_| false)),
        Command::op("foundry config mob <mob:id> behaviour <value:word>", 2).executes(|host, _source, cmd| {
            let value = word(cmd, "value").unwrap_or_default();
            let behaviour = if value == "default" { None } else { Some(parsed::<Behaviour>(value)?) };
            mob_rule(host, mob_of(cmd)?, |rule| {
                rule.behaviour = behaviour;
                true
            })
        }),
        Command::op("foundry config mob <mob:id> spawn <group:word> <to:word>", 2).executes(|host, _source, cmd| {
            let group_word = word(cmd, "group").unwrap_or_default();
            let groups: Vec<Group> = if group_word == "all" {
                vec![Group::Natural, Group::Spawner, Group::Event]
            } else {
                vec![parsed(group_word)?]
            };
            let to = match word(cmd, "to").unwrap_or_default() {
                "on" => Some(true),
                "off" => Some(false),
                "default" => None,
                other => return Err(bad(other)),
            };
            mob_rule(host, mob_of(cmd)?, |rule| {
                for group in groups {
                    match to {
                        Some(on) => rule.spawn.insert(group, on),
                        None => rule.spawn.remove(&group),
                    };
                }
                true
            })
        }),
    ]
}
