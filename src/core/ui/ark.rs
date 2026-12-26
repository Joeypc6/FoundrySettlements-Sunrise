//! ENDGAME (#863): the settlement window's Ark tab: the parts, the reactor, who boards, the Victory Chronicle.

use super::paper::{Row, Rows, Tone};
use super::registry::{self, Press, TabCtx, TabDef, Window};
use super::view::Txt;
use crate::core::camp::Camp;
use crate::core::chronicle::{Means, Victory};
use crate::core::endgame::{self, Ask, Part};
use crate::core::permissions::Action;
use crate::core::screens::{Click, Screen};
use crate::core::timing::{MC_DAY, MC_HOUR};
use crate::core::ColonistId;
use crate::line;

const ID: &str = "foundry:colony/ark";
const START: u16 = 1;
const STOP: u16 = 2;
const LAUNCH: u16 = 3;
const PASSENGER: u16 = 4;

pub const TAB: TabDef = TabDef::rows(Window::Colony, ID, "stats", "ui.foundry_settlements.ark_tab", 1005, 17, build)
    .visible(|ctx| endgame::discovered(ctx.camp))
    .on_click(press);

/// The page a helm or a plaque opens.
pub fn screen() -> Option<Screen> {
    registry::tab_id(ID).map(|tab_id| Screen::Tab { window: Window::Colony, target: 0, tab_id })
}

fn press(camp: &mut Camp, p: &Press) -> Option<Screen> {
    let ask = match p.code {
        START => Ask::Start,
        STOP => Ask::Stop,
        LAUNCH => Ask::Launch,
        _ => {
            if let Err(why) = endgame::toggle_passenger(camp, p.player, ColonistId(p.arg)) {
                camp.rt.asks.failed.push((p.player, why));
            }
            return Some(p.screen);
        }
    };
    camp.rt.endgame.asks.push((p.player, ask));
    Some(p.screen)
}

fn build(b: &mut Rows, _: &TabCtx) {
    let camp = b.camp;
    if Part::ALL.iter().any(|p| camp.research.has(p.research())) {
        ark(b);
    }
    chronicle(b);
}

fn ark(b: &mut Rows) {
    let camp = b.camp;
    let now = camp.rt.last_tick.unwrap_or(0);
    let Some(owner) = registry::tab_id(ID) else { return };
    let click = |code, arg| Click::Custom { owner, code, arg };
    let leads = camp.can(b.viewer, Action::StartReactor);
    let tip = (!leads).then(|| Txt::key("message.foundry_settlements.ark_owner_only"));

    b.push(Row::Header(Txt::key("ui.foundry_settlements.ark_parts")));
    let survey = camp.rt.endgame.survey.as_ref().filter(|_| camp.endgame.helm.is_some());
    for part in Part::ALL {
        let have = survey.map_or(0, |s| s.of(part).len());
        b.push(Row::pair(Txt::from(part.title()), Txt::lit(format!("{have}/{}", part.needed()))));
    }
    let problems = survey.map(|s| endgame::problems(camp, s));
    match &problems {
        None => b.push(Row::text(Txt::key("message.foundry_settlements.ark_no_helm"), Tone::Muted)),
        Some(list) if list.is_empty() => b.push(Row::text(Txt::key("ui.foundry_settlements.ark_complete"), Tone::Good)),
        Some(list) => list.iter().for_each(|p| b.push(Row::text(Txt::from(p), Tone::Bad))),
    }
    let whole = problems.is_some_and(|p| p.is_empty());

    b.push(Row::Header(Txt::key("ui.foundry_settlements.ark_reactor")));
    match camp.endgame.startup {
        None => {
            b.push(Row::text(Txt::key("ui.foundry_settlements.ark_warning"), Tone::Muted));
            b.button(None, Txt::key("ui.foundry_settlements.ark_start"), tip, click(START, 0), leads && whole, false);
        }
        Some(s) => {
            let stable = s.stable(now);
            if stable {
                b.push(Row::text(Txt::key("ui.foundry_settlements.ark_ready"), Tone::Good));
            } else {
                b.push(Row::text(Txt::from(line!("ui.foundry_settlements.ark_running", "Stable in %s hours; waves so far: %s", (s.ready - now).div_ceil(MC_HOUR), s.wave)), Tone::Ink));
            }
            b.button(None, Txt::key("ui.foundry_settlements.ark_launch"), tip.clone(), click(LAUNCH, 0), leads && stable && whole, true);
            b.button(None, Txt::key("ui.foundry_settlements.ark_stop"), tip, click(STOP, 0), leads, false);
        }
    }

    let berths = survey.map_or(0, |s| s.of(Part::Berth).len());
    b.push(Row::Header(Txt::from(line!("ui.foundry_settlements.ark_passengers", "Passengers (%s of %s berths)", camp.endgame.passengers.len() as u32, berths as u32))));
    for c in camp.colonists.iter().filter(|c| c.prisoner.is_none()) {
        let aboard = camp.endgame.passengers.contains(&c.id);
        let label = Txt::key(if aboard { "ui.foundry_settlements.ark_boards" } else { "ui.foundry_settlements.ark_stays" });
        b.button(Some(Txt::lit(c.name.clone())), label, None, click(PASSENGER, c.id.0), leads && (aboard || endgame::can_board(camp, c.id)), aboard);
    }
    if let Some(at) = camp.endgame.vessel {
        b.push(Row::text(Txt::from(line!("ui.foundry_settlements.ark_dormant", "A dormant ark lies at %s, %s. The owner can send a caravan to it.", at[0], at[2])), Tone::Ink));
    }
}

fn chronicle(b: &mut Rows) {
    let camp = b.camp;
    if camp.endgame.victories.is_empty() {
        return;
    }
    b.push(Row::Header(Txt::key("ui.foundry_settlements.chronicle_title")));
    for v in camp.endgame.victories.iter().rev() {
        for text in lines(v) {
            b.push(Row::text(Txt::from(text), Tone::Ink));
        }
    }
}

/// A page of the Victory Chronicle, line by line.
pub fn lines(v: &Victory) -> Vec<crate::core::Line> {
    let names = |list: &[String]| if list.is_empty() { "-".to_owned() } else { list.join(", ") };
    vec![
        match v.means {
            Means::Ark => line!("ui.foundry_settlements.chronicle_ark", "%s, led by %s, left on day %s with its own Aether Ark.", v.settlement.clone(), names(std::slice::from_ref(&v.leader)), v.at / MC_DAY + 1),
            Means::Dormant => line!("ui.foundry_settlements.chronicle_dormant", "%s, led by %s, left on day %s with the dormant ark.", v.settlement.clone(), names(std::slice::from_ref(&v.leader)), v.at / MC_DAY + 1),
        },
        line!("ui.foundry_settlements.chronicle_launched", "Launched (%s): %s", v.launched.len() as u32, names(&v.launched)),
        line!("ui.foundry_settlements.chronicle_days", "Days survived: %s. Peak wealth: %s", v.days, v.peak_wealth),
        line!("ui.foundry_settlements.chronicle_fallen", "Fallen (%s): %s", v.fallen.len() as u32, names(&v.fallen)),
    ]
}
