//! `/foundry expedition ...` and the game side of caravans: hand loading and the stall window.

use super::commands::{Answer, id, int, player_of, with_camp, word};
use super::screens::{CampKey, open_in};
use super::state::{logical_item_id, try_with_state, with_state};
use super::{DIMENSION, camp_of};
use crate::core::camp::Camp;
use crate::core::caravan::{AnimalId, CaravanDraft, CaravanId, ExpeditionKind, TravelMode, eligible_pack_animal};
use crate::core::caravan_rescue;
use crate::core::caravan_route::{self, TargetName};
use crate::core::caravan_trade::{self, MAX_ORDERS};
use crate::core::permissions::Action;
use crate::core::screens::Screen;
use crate::core::traders::SILVER;
use crate::core::ui::caravan::default_draft;
use crate::core::{Arg, Line};
use crate::line;
use crate::tr;
use mod_api::*;
use std::sync::Mutex;

/// Stall windows the camp tick asked for; opened once the state is released.
static OPENINGS: Mutex<Vec<(u128, CampKey)>> = Mutex::new(Vec::new());

pub fn note_openings(camp: &mut Camp) {
    let key = (camp.owner, camp.name.clone());
    if let Ok(mut queue) = OPENINGS.lock() {
        queue.extend(camp.rt.caravan.open.drain(..).map(|player| (player, key.clone())));
    }
}

pub fn open_windows(host: &mut dyn ServerHost) {
    let queued = OPENINGS.lock().map(|mut q| std::mem::take(&mut *q)).unwrap_or_default();
    for (uuid, key) in queued {
        if let Some(player) = host.player(uuid) {
            let _ = open_in(host, player, key, Screen::Caravans);
        }
    }
}

/// The camp, the caravan and how many of `item` fit, when `player` leads the party `animal` walks with.
pub(super) fn load_room(
    player: u128,
    animal: AnimalId,
    item: &str,
    count: u32,
) -> Option<(usize, CaravanId, u32)> {
    try_with_state(|s| {
        s.camps.iter().enumerate().find_map(|(n, camp)| {
            let id = camp.led_pack_animal(player, animal)?;
            Some((n, id, camp.caravan_room(id, item, count)))
        })
    })
    .flatten()
}

/// Takes `n` items from the stack in `hand`; a creative player keeps theirs.
fn take_from_hand(host: &mut dyn ServerHost, player: PlayerRef, hand: Hand, n: u32) -> bool {
    if player.game_mode(&*host) == Some(GameMode::Creative) {
        return true;
    }
    let slot = match hand {
        Hand::Main => match player.selected_slot(&*host) {
            Some(s) => s as u32,
            None => return false,
        },
        Hand::Off => 40,
    };
    let Some(mut stack) = player
        .with_inventory(&*host, |inv| inv.get(slot).and_then(|v| v.project()))
        .flatten()
    else {
        return false;
    };
    let have = stack.count();
    if have < n {
        false
    } else if have == n {
        player.set_inventory_slot(host, slot, None).is_ok()
    } else if stack.set_count(have - n).is_ok() {
        player.set_inventory_slot(host, slot, Some(stack)).is_ok()
    } else {
        false
    }
}

/// #412: a sneaking leader puts the stack in hand on a pack animal of their party.
pub fn entity_interact(
    host: &mut HostSide<'_>,
    event: &mut EntityInteractEvent<'_>,
) -> Option<InteractionResult> {
    let HostSide::Server(host) = host else { return None };
    let host: &mut dyn ServerHost = &mut **host;
    let player = host.players().acting_player()?;
    let body = player.body(&*host)?.entity();
    if body.is_shift_key_down(&*host) != Some(true) && body.is_crouching(&*host) != Some(true) {
        return None;
    }
    let stack = event.stack?;
    let count = stack.count();
    if count == 0 {
        return None;
    }
    let animal = host.entity(u32::try_from(event.entity).ok()?)?.uuid(host)?;
    let item = logical_item_id(host, &ItemResource::of(stack))?;
    let plain = super::loom::is_plain(stack);
    let (n, caravan, fits) = load_room(player.uuid(), animal, &item, count)?;
    let message = if !plain {
        line!("message.foundry_settlements.caravan_load_plain", "Pack animals only take plain goods.")
    } else if fits == 0 {
        line!("message.foundry_settlements.caravan_load_full", "The party cannot carry any more.")
    } else {
        if !take_from_hand(host, player, event.hand, fits) {
            return Some(InteractionResult::Fail);
        }
        try_with_state(|s| {
            let camp = s.camps.get_mut(n)?;
            let now = camp.rt.last_tick.unwrap_or(0);
            camp.load_caravan(caravan, &item, fits, now);
            s.dirty = true;
            Some(())
        });
        line!(
            "message.foundry_settlements.caravan_loaded",
            "Loaded %s %s on the pack animals.",
            fits,
            Arg::item(item.clone())
        )
    };
    let _ = player.tell(host, super::lang::text(&message));
    Some(InteractionResult::Consume)
}

fn say(host: &mut dyn ServerHost, line: &Line) {
    let _ = host.commands().feedback(super::lang::text(line), false);
}

/// Runs a draft change for a player whose rank may manage the colony.
fn change(
    host: &mut dyn ServerHost,
    source: &CommandSource,
    f: impl FnOnce(&mut Camp, &mut CaravanDraft) -> Result<Line, Line>,
) -> Answer {
    let uuid = player_of(source)?.uuid();
    with_camp(host, source, |host, camp| {
        if !camp.can(uuid, Action::ManageHuts) {
            return Err(Box::new(tr!(
                "message.foundry_settlements.no_manage_huts",
                "Your rank may not manage huts."
            )));
        }
        let mut draft = camp
            .caravan_draft
            .clone()
            .unwrap_or_else(|| default_draft(camp));
        let done = f(camp, &mut draft);
        match done {
            Ok(line) => {
                say(host, &line);
                Ok(1)
            }
            Err(line) => Err(Box::new(super::lang::text(&line))),
        }
    })
}

fn keep(camp: &mut Camp, draft: &CaravanDraft) {
    camp.caravan_draft = Some(draft.clone());
}

fn view(
    host: &mut dyn ServerHost,
    source: &CommandSource,
    f: impl FnOnce(&Camp, u64) -> Vec<Line>,
) -> Answer {
    let player = player_of(source)?;
    let at = player
        .body(&*host)
        .and_then(|b| b.entity().position(&*host));
    let now = host
        .level(DIMENSION)
        .and_then(|l| l.game_time(&*host))
        .unwrap_or(0)
        .max(0) as u64;
    let lines = with_state(|s| camp_of(s, player.uuid(), at).map(|i| f(&s.camps[i], now)));
    let Some(lines) = lines else {
        return Err(Box::new(tr!(
            "message.foundry_settlements.no_camp_found",
            "You have no camp. Found one with /foundry found <name>."
        )));
    };
    for line in &lines {
        say(host, line);
    }
    Ok(1)
}

fn game_time(host: &dyn ServerHost) -> u64 {
    host.level(DIMENSION).and_then(|l| l.game_time(host)).unwrap_or(0).max(0) as u64
}

fn refused(e: crate::core::caravan::CaravanError) -> Line {
    e.line()
}

fn target_name(name: &TargetName) -> Line {
    match name {
        TargetName::Marker { fallback, .. } => Line::lit(fallback.clone()),
        TargetName::Infest(kind) => kind.line(),
        TargetName::Site(name) => Line::lit(name.clone()),
    }
}

fn targets(camp: &Camp, now: u64) -> Vec<Line> {
    let list = caravan_route::targets(camp, now);
    if list.is_empty() {
        return vec![line!(
            "message.foundry_settlements.expedition_no_targets",
            "There is no event or ruin to go to."
        )];
    }
    list.iter()
        .enumerate()
        .map(|(n, t)| {
            line!(
                "message.foundry_settlements.expedition_target",
                "%s: %s at %s, %s",
                n + 1,
                target_name(&t.name),
                t.pos[0],
                t.pos[1]
            )
        })
        .collect()
}

fn captives(camp: &Camp, _now: u64) -> Vec<Line> {
    let list = caravan_rescue::captives(camp);
    if list.is_empty() {
        return vec![line!(
            "message.foundry_settlements.expedition_no_captives",
            "No captor camp is known."
        )];
    }
    list.iter()
        .enumerate()
        .map(|(n, c)| {
            line!(
                "message.foundry_settlements.expedition_captive",
                "%s: %s at %s, %s",
                n + 1,
                c.name.clone(),
                c.pos[0],
                c.pos[1]
            )
        })
        .collect()
}

fn pack_animals(camp: &Camp, _now: u64) -> Vec<Line> {
    let list: Vec<Line> = camp
        .herd
        .iter()
        .filter(|a| eligible_pack_animal(camp, a, None))
        .enumerate()
        .map(|(n, a)| {
            let name: crate::core::Arg = if a.name.is_empty() { crate::core::Arg::entity(&a.kind) } else { a.name.clone().into() };
            line!("message.foundry_settlements.expedition_animal", "%s: %s", n + 1, name)
        })
        .collect();
    if list.is_empty() {
        return vec![line!(
            "message.foundry_settlements.expedition_no_animals",
            "No tamed pack animal is free."
        )];
    }
    list
}

/// Coordinates are read in the overworld, where the colonies are.
fn in_overworld(host: &dyn ServerHost, source: &CommandSource) -> Result<(), Box<Text>> {
    if player_of(source)?.level(host) == host.level(DIMENSION) {
        return Ok(());
    }
    Err(Box::new(tr!(
        "message.foundry_settlements.expedition_overworld",
        "Caravans travel in the overworld only."
    )))
}

fn parse_kind(word: &str) -> Option<ExpeditionKind> {
    match word {
        "scout" => Some(ExpeditionKind::Scout),
        "resource" => Some(ExpeditionKind::Resource),
        "event" => Some(ExpeditionKind::Event),
        "ruins" => Some(ExpeditionKind::Ruins),
        _ => None,
    }
}

fn expedition_commands() -> Vec<CommandRegistration> {
    vec![
        Command::new("foundry expedition targets").executes(|host, source, _| view(host, source, targets)),
        Command::new("foundry expedition target <n:integer(1,64)>").executes(|host, source, cmd| {
            let n = int(cmd, "n").unwrap_or(0).max(0) as usize;
            let now = game_time(&*host);
            change(host, source, |camp, draft| {
                keep(camp, draft);
                let Some(t) = caravan_route::pick_target(camp, n.wrapping_sub(1), now) else {
                    return Err(line!(
                        "message.foundry_settlements.expedition_bad_target",
                        "No such target. See /foundry expedition targets."
                    ));
                };
                Ok(line!(
                    "message.foundry_settlements.expedition_heading",
                    "The next party heads for %s, %s.",
                    t.pos[0],
                    t.pos[1]
                ))
            })
        }),
        Command::new("foundry expedition captives").executes(|host, source, _| view(host, source, captives)),
        Command::new("foundry expedition rescue <n:integer(1,64)>").executes(|host, source, cmd| {
            let n = int(cmd, "n").unwrap_or(0).max(0) as usize;
            change(host, source, |camp, draft| {
                keep(camp, draft);
                let record = caravan_rescue::captives(camp).get(n.wrapping_sub(1)).map(|c| c.record);
                let Some(c) = record.and_then(|r| caravan_rescue::pick(camp, r)) else {
                    return Err(line!(
                        "message.foundry_settlements.expedition_bad_captive",
                        "No such captive. See /foundry expedition captives."
                    ));
                };
                Ok(line!(
                    "message.foundry_settlements.expedition_rescuing",
                    "The next party goes to bring %s home.",
                    c.name
                ))
            })
        }),
        Command::new("foundry expedition to <x:integer> <z:integer>").executes(|host, source, cmd| {
            in_overworld(&*host, source)?;
            let (x, z) = (int(cmd, "x").unwrap_or(0), int(cmd, "z").unwrap_or(0));
            change(host, source, |camp, draft| {
                keep(camp, draft);
                caravan_route::set_destination(camp, x, z).map_err(refused)?;
                Ok(line!(
                    "message.foundry_settlements.expedition_heading",
                    "The next party heads for %s, %s.",
                    x,
                    z
                ))
            })
        }),
        Command::new("foundry expedition kind <kind:word>").executes(|host, source, cmd| {
            let kind = parse_kind(word(cmd, "kind").unwrap_or_default());
            let now = game_time(&*host);
            change(host, source, |camp, draft| {
                let Some(kind) = kind else {
                    return Err(line!(
                        "message.foundry_settlements.expedition_bad_kind",
                        "Kinds are scout, resource, event and ruins."
                    ));
                };
                keep(camp, draft);
                caravan_route::set_kind(camp, kind, now).map_err(refused)?;
                Ok(line!("message.foundry_settlements.expedition_kind_set", "Trip kind set."))
            })
        }),
        Command::new("foundry expedition animals").executes(|host, source, _| view(host, source, pack_animals)),
        Command::new("foundry expedition animal <n:integer(1,64)>").executes(|host, source, cmd| {
            let n = int(cmd, "n").unwrap_or(0).max(0) as usize;
            change(host, source, |camp, draft| {
                let picked = camp.herd.iter().filter(|a| eligible_pack_animal(camp, a, None)).nth(n.wrapping_sub(1)).map(|a| a.uuid);
                let Some(uuid) = picked else {
                    return Err(line!(
                        "message.foundry_settlements.expedition_no_animals",
                        "No tamed pack animal is free."
                    ));
                };
                let joined = match draft.animals.iter().position(|&a| a == uuid) {
                    Some(at) => {
                        draft.animals.remove(at);
                        line!("message.foundry_settlements.expedition_animal_left", "The animal stays home.")
                    }
                    None => {
                        draft.animals.push(uuid);
                        line!("message.foundry_settlements.expedition_animal_joined", "The animal joins the caravan.")
                    }
                };
                keep(camp, draft);
                Ok(joined)
            })
        }),
        Command::new("foundry expedition follow").executes(|host, source, _| {
            let player = player_of(source)?.uuid();
            change(host, source, |camp, draft| {
                draft.mode = TravelMode::PlayerLed { player_uuid: player };
                keep(camp, draft);
                Ok(line!("message.foundry_settlements.expedition_follow", "You lead the next party."))
            })
        }),
        Command::new("foundry expedition alone").executes(|host, source, _| {
            change(host, source, |camp, draft| {
                draft.mode = TravelMode::Autonomous;
                keep(camp, draft);
                Ok(line!("message.foundry_settlements.expedition_alone", "The next party goes alone."))
            })
        }),
        Command::new("foundry expedition form <x:integer> <z:integer> <who:text>").executes(|host, source, cmd| {
            in_overworld(&*host, source)?;
            let (x, z) = (int(cmd, "x").unwrap_or(0), int(cmd, "z").unwrap_or(0));
            let who = word(cmd, "who").unwrap_or_default().to_owned();
            let now = game_time(&*host);
            change(host, source, |camp, draft| {
                let mut members = Vec::new();
                for name in who.split_whitespace() {
                    let Some(found) = camp.by_name(name) else {
                        return Err(line!(
                            "message.foundry_settlements.expedition_no_colonist",
                            "No colonist named %s.",
                            name
                        ));
                    };
                    members.push(found);
                }
                // A refused party leaves the draft as it was.
                let before = camp.caravan_draft.clone();
                keep(camp, draft);
                let formed = caravan_route::set_destination(camp, x, z).and_then(|()| {
                    let mut party = camp.caravan_draft.clone().unwrap_or_else(|| draft.clone());
                    party.members = members;
                    camp.dispatch_caravan(party, now)
                });
                match formed {
                    Ok(number) => {
                        camp.caravan_draft = None;
                        Ok(line!(
                            "message.foundry_settlements.expedition_formed",
                            "Caravan #%s is packing.",
                            number
                        ))
                    }
                    Err(e) => {
                        camp.caravan_draft = before;
                        Err(refused(e))
                    }
                }
            })
        }),
    ]
}

fn markets(camp: &Camp, _now: u64) -> Vec<Line> {
    let list = caravan_trade::markets(camp);
    if list.is_empty() {
        return vec![line!(
            "message.foundry_settlements.expedition_no_markets",
            "You know no settlement that will trade."
        )];
    }
    list.iter()
        .enumerate()
        .map(|(n, k)| {
            line!(
                "message.foundry_settlements.expedition_market",
                "%s: %s at %s, %s",
                n + 1,
                k.name.clone(),
                k.pos[0],
                k.pos[1]
            )
        })
        .collect()
}

fn offers(camp: &Camp, n: usize, now: u64) -> Vec<Line> {
    let Some(known) = caravan_trade::markets(camp).into_iter().nth(n.wrapping_sub(1)) else {
        return vec![line!(
            "message.foundry_settlements.expedition_bad_market",
            "No such settlement. See /foundry expedition markets."
        )];
    };
    let Some((kind, purse, offers)) = caravan_trade::wares(camp, &known, now) else {
        return Vec::new();
    };
    let level = camp.social_level();
    let mut out = vec![line!(
        "message.foundry_settlements.expedition_wares",
        "%s today (%s), %s silver to pay with:",
        known.name.clone(),
        kind.title(),
        purse
    )];
    out.extend(offers.iter().filter_map(|o| {
        let price = caravan_trade::price_to_buy(camp, known.faction, &o.item, o.lot, level)?;
        Some(line!(
            "message.foundry_settlements.expedition_ware",
            "  %s x%s: %s silver, %s lots",
            o.item.clone(),
            o.lot,
            price,
            o.left
        ))
    }));
    out
}

fn order(
    host: &mut dyn ServerHost,
    source: &CommandSource,
    cmd: &CommandInvocation,
    buy: bool,
) -> Answer {
    let item = id(cmd, "item").unwrap_or_default().to_owned();
    let count = int(cmd, "count").unwrap_or(0).max(0) as u32;
    change(host, source, |camp, draft| {
        if !caravan_trade::set_order(draft, &item, count, buy) {
            return Err(line!(
                "message.foundry_settlements.expedition_order_refused",
                "Orders are full (%s) or that item cannot be ordered.",
                MAX_ORDERS
            ));
        }
        keep(camp, draft);
        Ok(line!(
            "message.foundry_settlements.expedition_order_set",
            "Order set: %s x%s.",
            item.clone(),
            count
        ))
    })
}

pub fn all() -> Vec<CommandRegistration> {
    let mut all = expedition_commands();
    all.extend(vec![
        Command::new("foundry expedition markets")
            .executes(|host, source, _| view(host, source, markets)),
        Command::new("foundry expedition offers <market:integer(1,64)>").executes(
            |host, source, cmd| {
                let n = int(cmd, "market").unwrap_or(0).max(0) as usize;
                view(host, source, |camp, now| offers(camp, n, now))
            },
        ),
        Command::new("foundry expedition market <market:integer(1,64)>").executes(
            |host, source, cmd| {
                let n = int(cmd, "market").unwrap_or(0).max(0) as usize;
                change(host, source, |camp, draft| {
                    let Some(k) = caravan_trade::markets(camp).into_iter().nth(n.wrapping_sub(1))
                    else {
                        return Err(line!(
                            "message.foundry_settlements.expedition_bad_market",
                            "No such settlement. See /foundry expedition markets."
                        ));
                    };
                    draft.purpose = k.purpose;
                    draft.destination = [k.pos[0], camp.center[1], k.pos[1]];
                    keep(camp, draft);
                    Ok(line!(
                        "message.foundry_settlements.expedition_destination",
                        "The next caravan trades with %s.",
                        k.name
                    ))
                })
            },
        ),
        Command::new("foundry expedition buy <item:id> <count:integer(0,4096)>")
            .executes(|host, source, cmd| order(host, source, cmd, true)),
        Command::new("foundry expedition sell <item:id> <count:integer(0,4096)>")
            .executes(|host, source, cmd| order(host, source, cmd, false)),
        Command::new("foundry expedition silver <count:integer(0,100000)>").executes(
            |host, source, cmd| {
                let count = int(cmd, "count").unwrap_or(0).max(0) as u32;
                change(host, source, |camp, draft| {
                    draft.manifest.remove(SILVER);
                    if count > 0 {
                        draft.manifest.insert(SILVER.to_owned(), count);
                    }
                    keep(camp, draft);
                    Ok(line!(
                        "message.foundry_settlements.expedition_silver",
                        "The next caravan takes %s silver.",
                        count
                    ))
                })
            },
        ),
        Command::new("foundry expedition join <who:word>").executes(|host, source, cmd| {
            let who = word(cmd, "who").unwrap_or_default().to_owned();
            change(host, source, |camp, draft| {
                let Some(found) = camp.by_name(&who) else {
                    return Err(line!(
                        "message.foundry_settlements.expedition_no_colonist",
                        "No colonist named %s.",
                        who.clone()
                    ));
                };
                let joined = match draft.members.iter().position(|&m| m == found) {
                    Some(at) => {
                        draft.members.remove(at);
                        line!(
                            "message.foundry_settlements.expedition_left",
                            "%s stays home.",
                            who.clone()
                        )
                    }
                    None => {
                        draft.members.push(found);
                        line!(
                            "message.foundry_settlements.expedition_joined",
                            "%s joins the caravan.",
                            who.clone()
                        )
                    }
                };
                keep(camp, draft);
                Ok(joined)
            })
        }),
        Command::new("foundry expedition send").executes(|host, source, _| {
            let now = host
                .level(DIMENSION)
                .and_then(|l| l.game_time(&*host))
                .unwrap_or(0)
                .max(0) as u64;
            change(host, source, |camp, draft| {
                let number = camp
                    .dispatch_caravan(draft.clone(), now)
                    .map_err(refused)?;
                camp.caravan_draft = None;
                Ok(line!(
                    "message.foundry_settlements.expedition_formed",
                    "Caravan #%s is packing.",
                    number
                ))
            })
        }),
    ]);
    all
}
