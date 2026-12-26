//! #859: the town hall's Quests tab.

use super::event_log;
use super::paper::{Opt, Pill, Row, Rows, Tone};
use super::registry::{self, Group, Press, TabDef, TabId, Window};
use super::view::Txt;
use crate::core::camp::Camp;
use crate::core::caravan::eligible_colonist;
use crate::core::quests::{self, Kind, Quest, State};
use crate::core::screens::{Click, Screen};
use crate::core::traders::DAY;
use crate::core::{ColonistId, captive_quests, markers, raid_run};
use crate::line;

const ID: &str = "foundry:colony/quests";
pub const ACCEPT: u16 = 1;
pub const DECLINE: u16 = 2;
/// Plus the number of the reward.
pub const CLAIM: u16 = 16;
/// Plus the low bits of the quest's id; the argument is the colonist.
pub const COURIER: u16 = 0x8000;

pub const TAB: TabDef = TabDef::rows(Window::Colony, ID, "minecraft:compass", "ui.foundry_settlements.quests_tab", 992, 17, |b, _| {
    let camp = b.camp;
    let Some(owner) = registry::tab_id(ID) else { return };
    let captives = captive_quests::quest_lines(camp);
    let owed = quests::owed_line(camp);
    if camp.quest_board.list.is_empty() && captives.is_empty() && owed.is_none() {
        b.empty("minecraft:compass", "ui.foundry_settlements.quests_empty", "ui.foundry_settlements.quests_empty_hint");
        return;
    }
    if let Some(l) = owed {
        b.pills(vec![Pill::new(Txt::from(l), Tone::Bad)]);
    }
    for q in &camp.quest_board.list {
        quest(b, owner, q);
    }
    for l in captives {
        b.entry("minecraft:iron_bars", Txt::from(l), Txt::lit(""), Tone::Ink, None, Vec::new());
    }
})
.group(Group::World)
.on_click(press);

fn courier_code(quest: u32) -> u16 {
    COURIER | (quest & 0x7FFF) as u16
}

fn icon(kind: &Kind) -> &str {
    match kind {
        Kind::Stash { .. } => "minecraft:chest",
        Kind::Outpost { .. } => "minecraft:iron_sword",
        Kind::PeaceTalks => "minecraft:white_banner",
        Kind::Trade { item, .. } => item,
        Kind::Refugee { .. } => "minecraft:leather_boots",
        Kind::Mast { .. } => "minecraft:lightning_rod",
        Kind::Vein { ore } => ore,
    }
}

/// What is asked and how it stands, with the answers beside it; then who asks, where, and for what.
fn quest(b: &mut Rows<'_>, owner: TabId, q: &Quest) {
    let camp = b.camp;
    let now = camp.rt.last_tick.unwrap_or(0);
    let manager = quests::may_manage(camp, b.viewer);
    let denied = (!manager).then(|| Txt::key("error.foundry_settlements.quest_denied"));
    let button = |label: Txt, code: u16, arg: u32| Opt::new(label, Click::Custom { owner, code, arg }).denied(denied.as_ref());
    let key = |k: &str| Txt::key(&format!("ui.foundry_settlements.{k}"));
    let hours = q.until.saturating_sub(now).div_ceil(DAY / 24);
    let (state, tone) = match q.state {
        State::Offered => (line!("ui.foundry_settlements.quest_state_offered", "%s hours to answer", hours), Tone::Muted),
        State::Active => (line!("ui.foundry_settlements.quest_state_active", "Under way, %s hours left", hours), Tone::Ink),
        State::GivenUp => (line!("ui.foundry_settlements.quest_state_given_up", "Given up"), Tone::Bad),
        State::Won { choice: None } => (line!("ui.foundry_settlements.quest_state_won", "Done: choose the reward"), Tone::Good),
        State::Won { choice: Some(_) } => (line!("ui.foundry_settlements.quest_state_paid", "The reward is on its way"), Tone::Good),
    };
    let answers = match q.state {
        State::Offered => vec![button(key("quest_accept"), ACCEPT, q.id).marked(manager), button(key("quest_decline"), DECLINE, q.id)],
        State::Active if quests::can_give_up(camp, q) => vec![button(key("quest_give_up"), DECLINE, q.id)],
        _ => Vec::new(),
    };
    b.push(Row::Header(Txt::from(q.kind.title())));
    b.entry(icon(&q.kind), Txt::from(q.kind.task()), Txt::from(state), tone, None, answers);

    let mut about = Vec::new();
    if let Some(f) = q.asker {
        about.push(Pill::new(Txt::from(line!("ui.foundry_settlements.quest_asker", "Asked by %s", crate::core::kidnap::faction_title(camp, f))), Tone::Muted));
    }
    if let Some(site) = q.site.as_ref().filter(|_| matches!(q.state, State::Offered | State::Active)) {
        let from = camp.hall.unwrap_or(camp.center);
        about.push(Pill::new(Txt::from(line!("ui.foundry_settlements.quest_place", "At %s %s (%s blocks %s)", site.pos[0], site.pos[2], markers::distance_blocks(from, site.pos), raid_run::direction(from, site.pos))), Tone::Ink));
    }
    let choosing = q.state == (State::Won { choice: None });
    if !choosing {
        about.extend((0..q.rewards.len()).map(|k| Pill::new(Txt::from(line!("ui.foundry_settlements.quest_reward", "Reward %s: %s", k + 1, quests::reward_line(camp, q, k))), Tone::Good)));
    }
    b.pills(about);
    if choosing {
        let rewards = (0..q.rewards.len()).map(|k| {
            let tip = Txt::from(line!("ui.foundry_settlements.quest_choose", "Choose reward %s", k + 1));
            Opt::new(Txt::from(quests::reward_line(camp, q, k)), Click::Custom { owner, code: CLAIM + k as u16, arg: q.id }).tip(tip).denied(denied.as_ref())
        });
        b.choice(key("quest_pick"), None, rewards.collect());
    }
    if q.state != State::Active {
        return;
    }
    match q.kind {
        Kind::Trade { .. } if quests::courier_out(camp, q.id) => b.pills(vec![Pill::new(key("quest_courier_out"), Tone::Ink)]),
        Kind::Trade { .. } => {
            let couriers: Vec<Opt> = camp
                .colonists
                .iter()
                .filter(|c| eligible_colonist(camp, c, now))
                .map(|c| {
                    let tip = Txt::from(line!("ui.foundry_settlements.quest_send", "Send %s", c.name.clone()));
                    Opt::new(Txt::lit(c.name.clone()), Click::Custom { owner, code: courier_code(q.id), arg: c.id.0 }).tip(tip).denied(denied.as_ref())
                })
                .collect();
            if couriers.is_empty() {
                b.push(Row::text(key("quest_no_courier"), Tone::Muted));
            } else {
                b.choice(key("quest_courier"), None, couriers);
            }
        }
        Kind::PeaceTalks => event_log::peace_talks(b),
        _ => {}
    }
}

fn press(camp: &mut Camp, p: &Press) -> Option<Screen> {
    let answer = match p.code {
        ACCEPT => quests::accept(camp, p.arg, p.player),
        DECLINE => quests::decline(camp, p.arg, p.player),
        code if code & COURIER != 0 => match camp.quest_board.list.iter().find(|q| courier_code(q.id) == code).map(|q| q.id) {
            Some(id) => quests::send_courier(camp, id, ColonistId(p.arg), p.player),
            None => return Some(p.screen),
        },
        code if code >= CLAIM => quests::claim(camp, p.arg, usize::from(code - CLAIM), p.player),
        _ => return Some(p.screen),
    };
    if quests::may_manage(camp, p.player) {
        let (Ok(l) | Err(l)) = answer;
        camp.rt.jail.notes.push(l);
    }
    Some(p.screen)
}
