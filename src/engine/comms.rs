//! #858 adapter: the Signal Console opens the trade window of a sky-merchant overhead, or the Comms tab; `/foundry comms`
//! and `/foundry pod` do the same from chat.

use mod_api::*;

use super::commands::{Answer, fail, id, int, overworld_time, player_of, say, with_camp, word};
use super::lang::text;
use super::state::{State, try_with_state};
use super::{camp_of, screens};
use crate::core::Line;
use crate::core::airship_trader::RADIO_TELEGRAPH;
use crate::core::camp::Camp;
use crate::core::comms::{Ask, Deal, MAX_COUNT};
use crate::core::pod_launcher::{Dest, Launch};
use crate::core::screens::Screen;
use crate::tr;

/// The console a player used: what to open, or why not. `None`: the state is held.
pub(super) fn console_core(player: u128, at: Option<[f64; 3]>, pos: [i32; 3]) -> Option<Result<Screen, Line>> {
    try_with_state(|s| {
        let Some(i) = camp_of(s, player, at) else {
            return Err(crate::line!("message.foundry_settlements.no_camp", "You have no camp."));
        };
        let camp = &s.camps[i];
        if let Some(why) = camp.console_refusal(player) {
            return Err(why);
        }
        if !camp.rt.powered_telegraphs.contains(&pos) {
            return Err(crate::line!("message.foundry_settlements.telegraph_unpowered", "The Signal Console has no power."));
        }
        Ok(if camp.airship_overhead() && camp.airship_reachable() { Screen::Trade } else { crate::core::ui::comms::screen() })
    })
}

/// A plain main-hand click on `block`: the player and where they stand.
pub(super) fn clicked(host: &dyn ServerHost, event: &RightClickBlockEvent<'_>, block: &str) -> Option<(PlayerRef, Option<[f64; 3]>)> {
    if event.click.dimension != LevelDimension::Overworld || event.click.hand != Hand::Main {
        return None;
    }
    let player = host.player(event.click.player)?;
    let level = player.level(host)?;
    if level.block_state(host, event.click.pos).and_then(|s| s.block().id(host)) != Some(block) {
        return None;
    }
    let body = player.body(host);
    let crouching = body.and_then(|b| b.entity().is_crouching(host)).unwrap_or(false);
    if event.click.stack.is_some() && crouching {
        return None;
    }
    Some((player, body.and_then(|b| b.entity().position(host))))
}

pub fn right_click_block(host: &mut dyn ServerHost, event: &mut RightClickBlockEvent<'_>) -> Flow {
    let Some((player, at)) = clicked(&*host, event, RADIO_TELEGRAPH) else { return Flow::Continue };
    let pos = event.click.pos;
    let Some(answer) = console_core(player.uuid(), at, [pos[0], pos[1], pos[2]]) else { return Flow::Continue };
    show(host, player, answer);
    *event.cancellation_result = InteractionResult::SuccessServer;
    Flow::Cancel
}

pub(super) fn show(host: &mut dyn ServerHost, player: PlayerRef, answer: Result<Screen, Line>) {
    let refusal = match answer {
        Ok(screen) => screens::open(host, player, screen).err(),
        Err(why) => Some(text(&why)),
    };
    if let Some(why) = refusal {
        let _ = player.tell(host, why);
    }
}

/// Notes which settlements have their Comms tab open: only those count their stock.
pub(super) fn watch(state: &mut State) {
    let tab = crate::core::ui::comms::screen();
    for camp in &mut state.camps {
        camp.rt.comms.watched = state.screens.values().any(|open| open.screen == tab && open.camp.0 == camp.owner && open.camp.1 == camp.name);
    }
}

/// Shows the Comms tab again to everyone who has it open.
pub(super) fn redraw(state: &mut State) {
    let tab = crate::core::ui::comms::screen();
    let shown = state.screens.iter().filter(|(_, open)| open.screen == tab);
    state.redraw.extend(shown.map(|(&uuid, open)| (uuid, open.camp.clone(), open.screen, 0)));
}

fn run(host: &mut dyn ServerHost, source: &CommandSource, act: impl FnOnce(&mut Camp, u128, u64) -> Result<Line, Line>) -> Answer {
    let player = player_of(source)?.uuid();
    let now = overworld_time(host);
    with_camp(host, source, |host, camp| match act(camp, player, now) {
        Ok(line) => {
            say(host, text(&line));
            Ok(1)
        }
        Err(why) => fail(text(&why)),
    })
}

fn faction(camp: &Camp, name: &str) -> Result<u8, Line> {
    camp.factions.find(name).map(|f| f.id).ok_or_else(|| crate::line!("message.foundry_settlements.faction_unknown", "No faction named %s.", name.to_owned()))
}

/// A settlement by its number or by its name with `_` for spaces.
fn settlement<'a>(mut list: impl Iterator<Item = (u32, &'a str)>, wanted: &str) -> Result<u32, Line> {
    let name = wanted.replace('_', " ");
    list.find(|(colony, n)| wanted.parse() == Ok(*colony) || n.eq_ignore_ascii_case(&name) || n.eq_ignore_ascii_case(wanted))
        .map(|(colony, _)| colony)
        .ok_or_else(|| crate::line!("message.foundry_settlements.comms_nobody", "There is no such settlement."))
}

fn peer(camp: &Camp, wanted: &str) -> Result<u32, Line> {
    settlement(camp.rt.comms.peers.iter().map(|p| (p.colony, p.name.as_str())), wanted)
}

fn arg(cmd: &CommandInvocation, name: &str) -> String {
    word(cmd, name).unwrap_or_default().to_owned()
}

fn load(host: &mut dyn ServerHost, source: &CommandSource, cmd: &CommandInvocation, want: bool) -> Answer {
    let item = id(cmd, "item").unwrap_or_default().to_owned();
    if !Identifier::parse(&item).ok().is_some_and(|key| host.item_key(&key).is_some()) {
        return fail(tr!("message.foundry_settlements.order_unknown_item", "%s is not an item.", item));
    }
    let count = int(cmd, "count").unwrap_or(1).clamp(1, MAX_COUNT as i32) as u32;
    run(host, source, move |camp, player, _| {
        if let Some(why) = camp.console_refusal(player) {
            return Err(why);
        }
        let desk = &mut camp.rt.comms.desk;
        if !desk.add(&item, count, want) {
            return Err(crate::line!("message.foundry_settlements.comms_desk_full", "The load holds no more kinds of goods."));
        }
        let (give, asked) = (crate::core::comms::goods_line(&desk.give), crate::core::comms::goods_line(&desk.want));
        Ok(crate::line!("message.foundry_settlements.comms_desk", "To send: %s. To ask for: %s.", give, asked))
    })
}

/// Every command that only asks the settlement for something; `<item:id>` ones and the window have their own.
const ACTS: [&str; 17] = [
    "foundry comms call <faction:word>",
    "foundry comms aid <faction:word>",
    "foundry comms clear",
    "foundry comms alliance <settlement:word>",
    "foundry comms pact <settlement:word>",
    "foundry comms offer <settlement:word>",
    "foundry comms break alliance <settlement:word>",
    "foundry comms break pact <settlement:word>",
    "foundry comms accept <settlement:word>",
    "foundry comms decline <settlement:word>",
    "foundry comms withdraw <settlement:word>",
    "foundry pod gift <faction:word>",
    "foundry pod send <settlement:word>",
    "foundry pod coords <x:integer> <z:integer>",
    "foundry pod caravan <id:integer(0,2147483647)>",
    "foundry pod wait <id:integer(0,2147483647)>",
    "foundry pod walk <id:integer(0,2147483647)>",
];

/// Does the command `usage` for `player`.
fn act(usage: &str, camp: &mut Camp, player: u128, now: u64, cmd: &CommandInvocation) -> Result<Line, Line> {
    let verb = usage.split(" <").next().unwrap_or(usage).trim_start_matches("foundry ");
    let to = |camp: &Camp| peer(camp, &arg(cmd, "settlement"));
    let id = || int(cmd, "id").unwrap_or(0).max(0) as u32;
    let desk = (camp.rt.comms.desk.give.clone(), camp.rt.comms.desk.want.clone());
    let send = |camp: &mut Camp, dest: Dest| camp.ask_launch(player, Launch::Goods { dest, goods: desk.0.clone() });
    let ask = match verb {
        "comms call" => return camp.hail_caravan(player, faction(camp, &arg(cmd, "faction"))?, now),
        "comms aid" => return camp.call_aid(player, faction(camp, &arg(cmd, "faction"))?, now),
        "comms clear" => {
            if let Some(why) = camp.console_refusal(player) {
                return Err(why);
            }
            camp.rt.comms.desk.give.clear();
            camp.rt.comms.desk.want.clear();
            return Ok(crate::line!("message.foundry_settlements.comms_desk_clear", "The load is empty."));
        }
        "pod gift" => {
            let dest = Dest::Faction(faction(camp, &arg(cmd, "faction"))?);
            return send(camp, dest);
        }
        "pod send" => {
            let dest = settlement(camp.rt.caravan.friends.iter().map(|f| (f.colony, f.name.as_str())), &arg(cmd, "settlement")).map(Dest::Colony)?;
            return send(camp, dest);
        }
        "pod coords" => return send(camp, Dest::Land([int(cmd, "x").unwrap_or(0), int(cmd, "z").unwrap_or(0)])),
        "pod caravan" => return camp.ask_launch(player, Launch::Caravan(id())),
        "pod wait" => return camp.hold_for_pods(player, id(), true),
        "pod walk" => return camp.hold_for_pods(player, id(), false),
        "comms alliance" => Ask::Propose { to: to(camp)?, deal: Deal::Alliance },
        "comms pact" => Ask::Propose { to: to(camp)?, deal: Deal::Pact },
        "comms offer" => Ask::Propose { to: to(camp)?, deal: Deal::Trade { give: desk.0, want: desk.1 } },
        "comms break alliance" => Ask::BreakAlliance { with: to(camp)? },
        "comms break pact" => Ask::BreakPact { with: to(camp)? },
        "comms accept" => answer(camp, cmd, true)?,
        "comms decline" => answer(camp, cmd, false)?,
        "comms withdraw" => {
            let to = to(camp)?;
            camp.comms.proposals.iter().find(|p| p.to == to).map(|p| Ask::Withdraw { id: p.id }).ok_or_else(crate::core::comms::gone)?
        }
        other => unreachable!("no command {other}"),
    };
    camp.comms_ask(player, ask).map(|()| crate::line!("message.foundry_settlements.comms_calling", "The Signal Console sends your message."))
}

pub fn commands() -> Vec<CommandRegistration> {
    let mut all = vec![
        Command::new("foundry comms").executes(|host, source, _| {
            let player = player_of(source)?;
            screens::open(host, player, crate::core::ui::comms::screen()).map_err(Box::new)?;
            Ok(1)
        }),
        Command::new("foundry comms load <item:id> <count:integer(1,4096)>").executes(|host, source, cmd| load(host, source, cmd, false)),
        Command::new("foundry comms want <item:id> <count:integer(1,4096)>").executes(|host, source, cmd| load(host, source, cmd, true)),
    ];
    all.extend(ACTS.map(|usage| Command::new(usage).executes(move |host, source, cmd| run(host, source, |camp, player, now| act(usage, camp, player, now, cmd)))));
    all
}

/// The oldest offer of the settlement named.
fn answer(camp: &Camp, cmd: &CommandInvocation, accept: bool) -> Result<Ask, Line> {
    let from = peer(camp, &arg(cmd, "settlement"))?;
    camp.rt.comms.inbox.iter().find(|p| p.from == from).map(|p| Ask::Answer { from, id: p.id, accept }).ok_or_else(crate::core::comms::gone)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::comms::{Incoming, Peer, Proposal};
    use crate::core::permissions::Rank;

    const OWNER: u128 = 7;
    const MEMBER: u128 = 50;

    fn camp() -> Camp {
        let mut camp = Camp::new(OWNER, "Ash", [0, 64, 0]);
        camp.permissions.set_rank(MEMBER, Rank::Member);
        camp.rt.powered_telegraphs = vec![[2, 64, 0]];
        camp.rt.comms.launch_tubes = vec![[0, 64, 8]];
        camp.rt.comms.peers = vec![Peer { colony: 2, name: "Brook Side".into(), listening: true, ..Peer::default() }];
        camp.rt.comms.inbox = vec![Incoming { from: 2, name: "Brook Side".into(), id: 5, deal: Deal::Pact }];
        camp.comms.proposals.push(Proposal { id: 9, to: 2, deal: Deal::Pact, expires: 9_000, held: false });
        camp.rt.comms.desk.add("minecraft:dirt", 4, false);
        camp.factions.ensure(7, 50);
        camp
    }

    fn cmd(camp: &Camp) -> CommandInvocation {
        let text = |name: &str, v: &str| CommandArgument::new(name.into(), CommandArgumentValue::String(v.into()));
        let number = |name: &str, v: i32| CommandArgument::new(name.into(), CommandArgumentValue::Integer(v));
        let faction = camp.factions.list.iter().find(|f| !f.locked() && !f.kind.trader_kinds().is_empty() && f.status != crate::core::factions::Status::Hostile).unwrap().name.replace(' ', "_");
        CommandInvocation::new(Vec::new(), vec![text("settlement", "brook_side"), text("faction", &faction), number("x", 500), number("z", 0), number("id", 1)], DimensionKey::OVERWORLD, [0.0; 3], [0.0; 2])
    }

    fn does(verb: &str, player: u128) -> (Camp, Result<Line, Line>) {
        let mut camp = camp();
        let cmd = cmd(&camp);
        let usage = ACTS.into_iter().find(|u| u.split(" <").next() == Some(verb)).unwrap();
        let said = act(usage, &mut camp, player, 1_000, &cmd);
        (camp, said)
    }

    #[test]
    fn comms_commands_reach_their_own_action() {
        let asks = [
            ("foundry comms alliance", Ask::Propose { to: 2, deal: Deal::Alliance }),
            ("foundry comms pact", Ask::Propose { to: 2, deal: Deal::Pact }),
            ("foundry comms offer", Ask::Propose { to: 2, deal: Deal::Trade { give: [("minecraft:dirt".to_owned(), 4)].into(), want: Default::default() } }),
            ("foundry comms break alliance", Ask::BreakAlliance { with: 2 }),
            ("foundry comms break pact", Ask::BreakPact { with: 2 }),
            ("foundry comms accept", Ask::Answer { from: 2, id: 5, accept: true }),
            ("foundry comms decline", Ask::Answer { from: 2, id: 5, accept: false }),
            ("foundry comms withdraw", Ask::Withdraw { id: 9 }),
        ];
        for (verb, want) in asks {
            let (camp, said) = does(verb, OWNER);
            assert!(said.is_ok(), "{verb}: {said:?}");
            assert_eq!(camp.rt.comms.asks, [want], "{verb}");
        }
        assert!(does("foundry comms call", OWNER).0.trade.called.is_some());
        assert!(does("foundry comms clear", OWNER).0.rt.comms.desk.give.is_empty());
        assert_eq!(does("foundry pod coords", OWNER).0.rt.comms.launches.len(), 1);
        for (verb, key) in [("comms aid", "aid_not_ally"), ("pod gift", "pod_no_base"), ("pod send", "comms_nobody"), ("pod caravan", ""), ("pod wait", ""), ("pod walk", "")] {
            let (_, said) = does(&format!("foundry {verb}"), OWNER);
            let why = said.unwrap_err().key;
            assert!(why.ends_with(key), "{verb}: {why}");
        }
    }

    #[test]
    fn comms_commands_refuse_a_member_what_spends_goods_or_goodwill() {
        for usage in ACTS {
            let verb = usage.split(" <").next().unwrap();
            let (camp, said) = does(verb, MEMBER);
            if verb == "foundry comms clear" {
                assert!(said.is_ok());
                continue;
            }
            if verb == "foundry pod send" {
                assert!(said.is_err());
                continue;
            }
            assert_eq!(said.unwrap_err().key, "message.foundry_settlements.comms_rank", "{verb}");
            assert!(camp.rt.comms.asks.is_empty() && camp.rt.comms.launches.is_empty() && camp.trade.called.is_none(), "{verb}");
        }
    }

    #[test]
    fn comms_commands_are_all_registered() {
        let names = super::super::commands::all().len();
        assert!(names > ACTS.len());
        assert_eq!(commands().len(), ACTS.len() + 3);
    }
}
