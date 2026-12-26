//! KIDNAP K7b: the rumour letter window (`Screen::Letter(record_id)`), a drawn parchment window
//! with no side tabs and no chest menu (`specs/KIDNAP.md` §6.2).

use super::build::Targets;
use super::paper::{Opt, PaperView, Pill, Row, Rows, Tile, Tone, targets};
use super::sheet::NO_TAB;
use super::view::{Body, Txt, View};
use crate::core::camp::Camp;
use crate::core::kidnap;
use crate::core::markers;
use crate::core::permissions::Action;
use crate::core::raid_run;
use crate::core::rumour;
use crate::core::screens::{Click, Screen};
use crate::line;

/// Builds the rumour letter window for `record_id` if that captive currently has an open outpost.
pub fn view(camp: &Camp, record_id: u32, viewer: u128, scroll: u16) -> Option<(View, Targets)> {
    let rec = camp.kidnapped.iter().find(|r| r.info.record_id == record_id)?;
    let rev = rec.reveal.as_ref().filter(|rv| rec.hours < rv.until)?;
    let name = rec.info.name.clone();
    let who = kidnap::faction_title(camp, rec.info.faction);
    let origin = camp.hall.unwrap_or(camp.center);
    let dist = markers::distance_blocks(origin, rev.pos);
    let dir = raid_run::direction(origin, rev.pos);
    let days = rumour::days_left(rec.hours, rev.until);

    let mut b = Rows::new(camp, viewer);
    b.push(Row::text(
        Txt::from(line!(
            "ui.foundry_settlements.letter_alive",
            "A rumour says %s, taken from you, is alive.",
            name.clone()
        )),
        Tone::Ink,
    ));
    let held = Txt::from(line!("ui.foundry_settlements.letter_held", "The %s hold %s at an outpost.", who.clone(), name.clone()));
    let place = Txt::from(line!("ui.foundry_settlements.letter_location", "Location: %s %s (%s blocks %s).", rev.pos[0], rev.pos[2], dist, dir));
    let guards = Txt::from(line!("ui.foundry_settlements.letter_guards", "About %s of their people stand guard there.", rev.guards));
    let leave = Txt::Template {
        en: "%s\n%s".into(),
        args: vec![
            Txt::from(line!("ui.foundry_settlements.letter_deadline", "They move on in %s days.", days)),
            Txt::from(line!("ui.foundry_settlements.letter_warning", "Miss this and you may never hear of %s again.", name.clone())),
        ],
    };
    let left = Txt::from(line!("ui.foundry_settlements.letter_days_left", "%s days left", days));
    let card = |icon: &str, key: &str, value: Txt, tip: Txt| (Tile::new(icon, Txt::key(&format!("ui.foundry_settlements.{key}")), value).tip(tip), Click::Nothing);
    let mut cards = vec![
        card("minecraft:white_banner", "letter_by", Txt::from(who.clone()), held),
        card("minecraft:filled_map", "letter_place", Txt::lit(format!("{} {}", rev.pos[0], rev.pos[2])), place),
        card("minecraft:iron_sword", "letter_guard_count", Txt::lit(format!("~{}", rev.guards)), guards),
        card("minecraft:clock", "letter_time", left, leave),
    ];
    cards[3].0.tone = if days <= 2 { Tone::Bad } else { Tone::Ink };
    b.tiles(2, cards);

    // Spy offer section (`KIDNAP.md` §6.2): exact, immediate, charged once.
    b.push(Row::Header(Txt::key("ui.foundry_settlements.letter_spy_header")));
    if rev.spied {
        let tone = if rev.sleeper { Tone::Bad } else { Tone::Good };
        b.pills(vec![Pill::new(Txt::from(rumour::spy_verdict_line(&name, rev.sleeper)), tone)]);
    } else {
        let em_cost = camp.rt.rules.captive_spy_silver.max(0);
        let gw_cost = camp.rt.rules.captive_spy_goodwill.max(0);
        let spy = |label: Txt, use_goodwill: bool| Opt::new(label, Click::Spy { record: record_id, use_goodwill });
        let silver = spy(Txt::from(line!("ui.foundry_settlements.letter_spy_silver", "Pay %s silver", em_cost)), false);
        let goodwill = match rumour::best_spy_faction(camp, rec.info.faction, gw_cost) {
            Some((_, fname)) => spy(Txt::from(line!("ui.foundry_settlements.letter_spy_goodwill", "Ask %s (-%s goodwill)", fname, gw_cost)), true),
            None => spy(Txt::from(line!("ui.foundry_settlements.letter_spy_goodwill_none", "Ask a friendly faction (-%s goodwill)", gw_cost)), true)
                .ok_or(false, Txt::key("error.foundry_settlements.captive_spy_no_faction")),
        };
        b.entry("minecraft:spyglass", Txt::key("ui.foundry_settlements.letter_spy_hint"), Txt::lit(""), Tone::Muted, None, vec![silver, goodwill]);
    }

    let title = Txt::from(line!("screen.foundry_settlements.letter_title", "Rumour letter: %s", name));
    let sub = Txt::from(line!("ui.foundry_settlements.letter_days_left", "%s days left", days));
    let paper = PaperView { offer_base: 0,
        tab: NO_TAB,
        title: title.clone(),
        sub,
        row_h: 16,
        rows: b.rows,
        back: false,
    };
    let view = View {
        title,
        scroll,
        manage: camp.can(viewer, Action::ManageHuts),
        edit_perms: camp.can(viewer, Action::EditPermissions),
        hidden_tabs: 0, extra_tabs: Vec::new(),
        body: Body::Letter(paper),
    };
    let t = targets(Screen::Letter(record_id), b.clicks);
    Some((view, t))
}
