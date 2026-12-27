use crate::core::mobs::MobEventKind;
use crate::engine::commands::{Answer, int, player_of, word};
use crate::engine::state::with_state;
use crate::trx;
use mod_api::*;

fn say(host: &mut dyn ServerHost, line: Text) {
    let _ = host.commands().feedback(line, false);
}

fn lit(s: impl Into<String>) -> Text {
    Text::literal(s.into())
}

pub fn force_event(host: &mut dyn ServerHost, source: &CommandSource, kind: MobEventKind) -> Answer {
    super::events::force_event(host, source, kind)
}

pub fn all() -> Vec<CommandRegistration> {
    vec![
        Command::op("foundry mobs", 2).executes(|host, source, _| super::events::status_cmd(host, source)),
        Command::op("foundry colonist awake <colonist:word> <days:integer(0,365)>", 2).executes(|host, source, cmd| {
            let name = word(cmd, "colonist").unwrap_or_default().to_owned();
            let days = int(cmd, "days").unwrap_or(0).max(0) as u64;
            let now = host.level(crate::engine::DIMENSION).and_then(|l| l.game_time(&*host)).unwrap_or(0).max(0) as u64;
            let ticks = days.saturating_mul(crate::core::thoughts::DAY);
            // A last sleep at tick 0 reads as "never set", so it would be lost.
            if days > 0 && ticks >= now {
                return Err(Box::new(trx!("message.foundry_settlements.mobs_awake_young", "The world is not %s days old yet, so nobody can have been awake that long.", lit(days.to_string()))));
            }
            let sender = player_of(source).ok();
            let player = sender.map(|p| p.uuid()).unwrap_or(0);
            let at = sender.and_then(|p| p.body(&*host)).and_then(|b| b.entity().position(&*host));
            let ok = with_state(|state| {
                let idx = crate::engine::camp_of(state, player, at).or_else(|| (!state.camps.is_empty()).then_some(0))?;
                let camp = &mut state.camps[idx];
                let id = camp.by_name(&name)?;
                let c = camp.colonists.iter_mut().find(|c| c.id == id)?;
                c.last_slept = now.saturating_sub(ticks);
                state.dirty = true;
                Some(())
            });
            if ok.is_none() {
                return Err(Box::new(trx!("message.foundry_settlements.mobs_no_colonist", "No colonist named %s.", lit(name))));
            }
            say(host, trx!("message.foundry_settlements.mobs_awake_set", "%s has now been awake for %s days.", lit(name), lit(days.to_string())));
            Ok(1)
        }),
        Command::op("foundry debug mobs <action:word>", 2).executes(|host, source, cmd| {
            let action = word(cmd, "action").unwrap_or_default();
            dispatch_debug(host, source, action, None)
        }),
        Command::op("foundry debug mobs <action:word> <value:word>", 2).executes(|host, source, cmd| {
            let action = word(cmd, "action").unwrap_or_default();
            let value = word(cmd, "value");
            dispatch_debug(host, source, action, value)
        }),
    ]
}

fn dispatch_debug(host: &mut dyn ServerHost, source: &CommandSource, action: &str, value: Option<&str>) -> Answer {
    match action {
        "tick" => super::events::debug_tick(host, source, value.and_then(|v| v.parse::<u64>().ok()).unwrap_or(1200)),
        "due" => super::events::debug_due(host, source),
        "patrol" => super::illagers::debug_patrol(host, source),
        "danger" => {
            super::illagers::debug_locate(host);
            super::dangers::debug_scan(host, source)
        }
        "fish" => super::water::debug_fish(host, source),
        "pack" => crate::engine::commands::with_view(host, source, |camp, w| crate::core::mobs::pack::report(camp, &*w).into_iter().map(lit).collect()),
        "raid" => super::illagers::debug_raid(host, source, value),
        other => Err(Box::new(trx!("message.foundry_settlements.animal_bad_value", "Unknown value: %s", lit(other)))),
    }
}
