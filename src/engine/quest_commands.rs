//! `/foundry quest`: the quest board (#859) in the chat.

use super::commands::{Answer, fail, player_of, with_view};
use super::lang::text;
use crate::core::camp::Camp;
use crate::core::quests::{self, Type};
use crate::core::{Line, World, captive_quests};
use crate::line;
use mod_api::*;

#[derive(Clone, Copy)]
pub(super) enum Order<'a> {
    List,
    /// A quest's number, or the name of a captive whose rescue was offered.
    Accept(&'a str),
    Decline(u32),
    Send { id: u32, who: &'a str },
    Claim { id: u32, choice: u32 },
    /// Operators: put a quest of this kind on the board now.
    Offer(&'a str),
}

pub(super) fn run(host: &mut dyn ServerHost, source: &CommandSource, order: Order) -> Answer {
    let who = player_of(source)?.uuid();
    let mut refused = None;
    let answer = with_view(host, source, |camp, w| match answer(camp, w, who, order) {
        Ok(lines) => lines.iter().map(text).collect(),
        Err(l) => {
            refused = Some(l);
            Vec::new()
        }
    });
    match refused {
        Some(l) => fail(text(&l)),
        None => answer,
    }
}

fn answer(camp: &mut Camp, w: &dyn World, who: u128, order: Order) -> Result<Vec<Line>, Line> {
    let one = |l: Line| vec![l];
    match order {
        Order::List => list(camp, who),
        Order::Accept(name) => match name.parse() {
            Ok(id) => quests::accept(camp, id, who),
            Err(_) => captive_quests::queue_accept(camp, name, who),
        }
        .map(one),
        Order::Decline(id) => quests::decline(camp, id, who).map(one),
        Order::Send { id, who: name } => {
            let spaced = name.replace('_', " ");
            let Some(c) = camp.colonists.iter().find(|c| c.name.eq_ignore_ascii_case(name) || c.name.eq_ignore_ascii_case(&spaced)).map(|c| c.id) else {
                return Err(line!("error.foundry_settlements.quest_courier", "They cannot leave now."));
            };
            quests::send_courier(camp, id, c, who).map(one)
        }
        Order::Claim { id, choice } => quests::claim(camp, id, (choice as usize).wrapping_sub(1), who).map(one),
        Order::Offer(kind) => {
            let kind = Type::parse(kind).ok_or_else(|| line!("error.foundry_settlements.quest_kind", "The kinds are stash, outpost, peace_talks, trade, refugee, mast and vein."))?;
            let now = w.time();
            quests::offer(camp, w, kind, now, camp.seed() ^ now).map(|id| one(line!("message.foundry_settlements.quest_put_up", "Quest #%s is on the board.", id))).ok_or_else(|| line!("error.foundry_settlements.quest_no_offer", "That quest cannot be offered now."))
        }
    }
}

fn list(camp: &Camp, who: u128) -> Result<Vec<Line>, Line> {
    if !camp.admits(who) {
        return Err(line!("error.foundry_settlements.quest_hidden", "You cannot see this settlement's quests."));
    }
    let mut out = Vec::new();
    for q in &camp.quest_board.list {
        out.push(line!("message.foundry_settlements.quest_row", "#%s %s: %s", q.id, q.kind.title(), q.kind.task()));
        out.extend((0..q.rewards.len()).map(|k| line!("ui.foundry_settlements.quest_reward", "Reward %s: %s", k + 1, quests::reward_line(camp, q, k))));
    }
    out.extend(captive_quests::quest_lines(camp));
    out.extend(quests::owed_line(camp));
    if out.is_empty() {
        out.push(line!("ui.foundry_settlements.quests_empty", "Nobody has asked for help."));
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::permissions::Rank;
    use crate::core::tests::captive_quests_tests::QuestWorld;

    #[test]
    fn commands_ask_for_the_rank_and_name_the_quest() {
        let (mut camp, ..) = crate::core::ui::paper_tests::camp();
        camp.permissions.set_rank(8, Rank::Member);
        camp.permissions.set_rank(9, Rank::Officer);
        camp.factions = crate::core::factions::FactionBook::new(3);
        let w = QuestWorld::default();
        let id = quests::offer(&mut camp, &w, Type::Trade, 100, 1).unwrap();
        camp.rt.last_tick = Some(100);
        let name = id.to_string();
        for order in [Order::Accept(&name), Order::Decline(id), Order::Claim { id, choice: 1 }] {
            assert_eq!(answer(&mut camp, &w, 8, order).unwrap_err().key, "error.foundry_settlements.quest_denied");
        }
        assert_eq!(list(&camp, 8).unwrap()[0].key, "message.foundry_settlements.quest_row");
        assert!(list(&camp, 77).is_err());
        assert!(answer(&mut camp, &w, 9, Order::Accept(&name)).is_ok());
        assert_eq!(answer(&mut camp, &w, 9, Order::Claim { id, choice: 0 }).unwrap_err().key, "error.foundry_settlements.quest_gone");
    }
}
