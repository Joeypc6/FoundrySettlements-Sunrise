//! #859: the town hall's Quests tab.

use super::event_log;
use super::paper::{Row, Rows, Tone};
use super::registry::{self, Press, TabDef, TabId, Window};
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

pub const TAB: TabDef = TabDef::rows(Window::Colony, ID, "requests", "ui.foundry_settlements.quests_tab", 992, 17, |b, _| {
    let camp = b.camp;
    let Some(owner) = registry::tab_id(ID) else { return };
    let captives = captive_quests::quest_lines(camp);
    let owed = quests::owed_line(camp);
    if camp.quest_board.list.is_empty() && captives.is_empty() && owed.is_none() {
        b.push(Row::text(Txt::key("ui.foundry_settlements.quests_empty"), Tone::Muted));
        return;
    }
    if let Some(l) = owed {
        b.push(Row::text(Txt::from(l), Tone::Bad));
    }
    for q in &camp.quest_board.list {
        quest(b, owner, q);
    }
    for l in captives {
        b.push(Row::text(Txt::from(l), Tone::Ink));
    }
})
.on_click(press);

fn courier_code(quest: u32) -> u16 {
    COURIER | (quest & 0x7FFF) as u16
}

fn quest(b: &mut Rows<'_>, owner: TabId, q: &Quest) {
    let camp = b.camp;
    let now = camp.rt.last_tick.unwrap_or(0);
    let manager = quests::may_manage(camp, b.viewer);
    b.push(Row::Header(Txt::from(q.kind.title())));
    if let Some(f) = q.asker {
        b.push(Row::text(Txt::from(line!("ui.foundry_settlements.quest_asker", "Asked by %s", crate::core::kidnap::faction_title(camp, f))), Tone::Muted));
    }
    b.push(Row::text(Txt::from(q.kind.task()), Tone::Ink));
    if let Some(site) = q.site.as_ref().filter(|_| matches!(q.state, State::Offered | State::Active)) {
        let from = camp.hall.unwrap_or(camp.center);
        b.push(Row::text(Txt::from(line!("ui.foundry_settlements.quest_place", "At %s %s (%s blocks %s)", site.pos[0], site.pos[2], markers::distance_blocks(from, site.pos), raid_run::direction(from, site.pos))), Tone::Ink));
    }
    let hours = q.until.saturating_sub(now).div_ceil(DAY / 24);
    let (state, tone) = match q.state {
        State::Offered => (line!("ui.foundry_settlements.quest_state_offered", "%s hours to answer", hours), Tone::Muted),
        State::Active => (line!("ui.foundry_settlements.quest_state_active", "Under way, %s hours left", hours), Tone::Ink),
        State::GivenUp => (line!("ui.foundry_settlements.quest_state_given_up", "Given up"), Tone::Bad),
        State::Won { choice: None } => (line!("ui.foundry_settlements.quest_state_won", "Done: choose the reward"), Tone::Good),
        State::Won { choice: Some(_) } => (line!("ui.foundry_settlements.quest_state_paid", "The reward is on its way"), Tone::Good),
    };
    b.push(Row::text(Txt::from(state), tone));
    let button = |b: &mut Rows<'_>, label: crate::core::Line, code: u16, arg: u32| b.button(None, Txt::from(label), None, Click::Custom { owner, code, arg }, manager, false);
    for k in 0..q.rewards.len() {
        b.push(Row::text(Txt::from(line!("ui.foundry_settlements.quest_reward", "Reward %s: %s", k + 1, quests::reward_line(camp, q, k))), Tone::Good));
        if q.state == (State::Won { choice: None }) {
            button(b, line!("ui.foundry_settlements.quest_choose", "Choose reward %s", k + 1), CLAIM + k as u16, q.id);
        }
    }
    if q.state == State::Offered {
        button(b, line!("ui.foundry_settlements.quest_accept", "Accept"), ACCEPT, q.id);
        button(b, line!("ui.foundry_settlements.quest_decline", "Decline"), DECLINE, q.id);
    }
    if q.state != State::Active {
        return;
    }
    match q.kind {
        Kind::Trade { .. } if quests::courier_out(camp, q.id) => b.push(Row::text(Txt::key("ui.foundry_settlements.quest_courier_out"), Tone::Muted)),
        Kind::Trade { .. } => {
            for c in camp.colonists.iter().filter(|c| eligible_colonist(camp, c, now)) {
                button(b, line!("ui.foundry_settlements.quest_send", "Send %s", c.name.clone()), courier_code(q.id), c.id.0);
            }
        }
        Kind::PeaceTalks => event_log::peace_talks(b),
        _ => {}
    }
    if quests::can_give_up(camp, q) {
        button(b, line!("ui.foundry_settlements.quest_give_up", "Give up"), DECLINE, q.id);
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
