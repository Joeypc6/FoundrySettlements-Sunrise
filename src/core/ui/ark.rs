//! ENDGAME (#863): the settlement window's Ark tab: the parts, the reactor, who boards, the Victory Chronicle.

use super::paper::{Opt, Pill, Row, Rows, Tile, Tone};
use super::registry::{self, Group, Press, TabCtx, TabDef, Window};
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
pub(super) const START: u16 = 1;
pub(super) const STOP: u16 = 2;
pub(super) const LAUNCH: u16 = 3;
pub(super) const PASSENGER: u16 = 4;

pub const TAB: TabDef = TabDef::rows(Window::Colony, ID, "foundry_settlements:helm_console", "ui.foundry_settlements.ark_tab", 1005, 17, build)
    .group(Group::World)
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
    } else if camp.endgame.victories.is_empty() {
        b.empty(Part::Helm.block(), "ui.foundry_settlements.ark_empty", "ui.foundry_settlements.ark_empty_hint");
    }
    chronicle(b);
}

fn ark(b: &mut Rows) {
    let camp = b.camp;
    let now = camp.rt.last_tick.unwrap_or(0);
    let Some(owner) = registry::tab_id(ID) else { return };
    // Whoever may not lead reads so on every button.
    let denied = (!camp.can(b.viewer, Action::StartReactor)).then(|| Txt::key("message.foundry_settlements.ark_owner_only"));
    let button = |label: &str, code| Opt::new(Txt::key(&format!("ui.foundry_settlements.{label}")), Click::Custom { owner, code, arg: 0 });

    b.push(Row::Header(Txt::key("ui.foundry_settlements.ark_parts")));
    let survey = camp.rt.endgame.survey.as_ref().filter(|_| camp.endgame.helm.is_some());
    b.tiles(3, Part::ALL.map(|part| {
        let (have, need) = (survey.map_or(0, |s| s.of(part).len()), part.needed());
        let card = Tile::new(part.block(), Txt::from(part.title()), Txt::ratio(have, need));
        (card.tone(if have >= need { Tone::Good } else { Tone::Ink }).bar((have * 100 / need.max(1)).min(100) as u8), Click::Nothing)
    }).into());
    // What is still in the way, the first of it on the buttons too.
    let problems = match survey {
        None => vec![Txt::key("message.foundry_settlements.ark_no_helm")],
        Some(s) => endgame::problems(camp, s).iter().map(Txt::from).collect(),
    };
    let missing = problems.first().cloned();
    if problems.is_empty() {
        b.pills(vec![Pill::new(Txt::key("ui.foundry_settlements.ark_complete"), Tone::Good)]);
    }
    b.pills(problems.into_iter().map(|p| Pill::new(p, Tone::Bad)).collect());

    b.push(Row::Header(Txt::key("ui.foundry_settlements.ark_reactor")));
    let reactor = Part::Reactor.block();
    match camp.endgame.startup {
        None => {
            let start = button("ark_start", START).marked(denied.is_none() && missing.is_none()).unless(missing).denied(denied.as_ref());
            b.entry(reactor, Txt::key("ui.foundry_settlements.ark_off"), Txt::key("ui.foundry_settlements.ark_warning"), Tone::Muted, None, vec![start]);
        }
        Some(s) => {
            let hours = (s.ready.saturating_sub(now)).div_ceil(MC_HOUR);
            let stable = s.stable(now);
            let (state, tone) = if stable {
                (Txt::key("ui.foundry_settlements.ark_ready"), Tone::Good)
            } else {
                (Txt::from(line!("ui.foundry_settlements.ark_running", "Hours until stable: %s; waves so far: %s", hours, s.wave)), Tone::Ink)
            };
            let early = (!stable).then(|| Txt::from(line!("message.foundry_settlements.ark_not_ready", "Hours the Aether Reactor still needs: %s.", hours)));
            let why = early.or(missing);
            let launch = button("ark_launch", LAUNCH).marked(denied.is_none() && why.is_none()).unless(why).denied(denied.as_ref());
            b.entry(reactor, state, Txt::lit(""), tone, None, vec![launch, button("ark_stop", STOP).denied(denied.as_ref())]);
        }
    }

    let berths = survey.map_or(0, |s| s.of(Part::Berth).len());
    b.push(Row::Header(Txt::from(line!("ui.foundry_settlements.ark_passengers", "Passengers (%s of %s berths)", camp.endgame.passengers.len() as u32, berths as u32))));
    // Everyone by name: a press puts them on the list or takes them off it.
    let people = camp.colonists.iter().filter(|c| c.prisoner.is_none()).map(|c| {
        let aboard = camp.endgame.passengers.contains(&c.id);
        let busy = (!aboard && !endgame::can_board(camp, c.id)).then(|| Txt::key("message.foundry_settlements.ark_cannot_board"));
        let state = Txt::key(if aboard { "ui.foundry_settlements.ark_boards" } else { "ui.foundry_settlements.ark_stays" });
        Opt::new(Txt::lit(c.name.clone()), Click::Custom { owner, code: PASSENGER, arg: c.id.0 }).tip(state).marked(aboard).unless(busy).denied(denied.as_ref())
    });
    b.choice(Txt::lit(""), None, people.collect());
    if let Some(at) = camp.endgame.vessel {
        let dormant = line!("ui.foundry_settlements.ark_dormant", "A dormant ark lies at %s, %s. The owner can send a caravan to it.", at[0], at[2]);
        let send = Opt::new(Txt::key("ui.foundry_settlements.tab_caravans"), Click::Open(Screen::Caravans));
        b.entry("foundry_settlements:helm_console", Txt::from(dormant), Txt::lit(""), Tone::Ink, None, vec![send]);
    }
}

fn chronicle(b: &mut Rows) {
    let camp = b.camp;
    if camp.endgame.victories.is_empty() {
        return;
    }
    b.push(Row::Header(Txt::key("ui.foundry_settlements.chronicle_title")));
    for v in camp.endgame.victories.iter().rev() {
        let mut page = lines(v).into_iter().map(Txt::from);
        let (Some(left), Some(launched), Some(days)) = (page.next(), page.next(), page.next()) else { continue };
        b.entry(endgame::PLAQUE, left, days, Tone::Good, None, Vec::new());
        b.push(Row::text(launched, Tone::Ink));
        page.for_each(|text| b.push(Row::text(text, Tone::Ink)));
    }
}

/// A page of the Victory Chronicle, line by line.
pub fn lines(v: &Victory) -> Vec<crate::core::Line> {
    let names = |list: &[String]| if list.is_empty() { "-".to_owned() } else { list.join(", ") };
    let leader = if v.leader.is_empty() { names(&[]) } else { v.leader.clone() };
    vec![
        match v.means {
            Means::Ark => line!("ui.foundry_settlements.chronicle_ark", "%s, led by %s, left on day %s with its own Aether Ark.", v.settlement.clone(), leader, v.at / MC_DAY + 1),
            Means::Dormant => line!("ui.foundry_settlements.chronicle_dormant", "%s, led by %s, left on day %s with the dormant ark.", v.settlement.clone(), leader, v.at / MC_DAY + 1),
        },
        line!("ui.foundry_settlements.chronicle_launched", "Launched (%s): %s", v.launched.len() as u32, names(&v.launched)),
        line!("ui.foundry_settlements.chronicle_days", "Days survived: %s. Peak wealth: %s", v.days, v.peak_wealth),
        line!("ui.foundry_settlements.chronicle_fallen", "Fallen (%s): %s", v.fallen.len() as u32, names(&v.fallen)),
    ]
}
