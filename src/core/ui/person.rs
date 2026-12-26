use super::build::Targets;
use super::paper::{PaperView, Pill, Row, Rows, Tone, targets};
use super::sheet::NO_TAB;
use super::view::{Body, Txt, View};
use crate::core::Work;
use crate::core::backstories::{self, Backstory};
use crate::core::camp::{Camp, Colonist};
use crate::core::passions::{Passion, Passions};
use crate::core::people;
use crate::core::screens::Screen;

/// A person's past: a line per story that explains itself, and what they never do.
pub fn push_past(b: &mut Rows, past: &Backstory) {
    push_past_after(b, Vec::new(), past);
}

/// The past after `badges`, which show even without one.
pub(super) fn push_past_after(b: &mut Rows, mut badges: Vec<Pill>, past: &Backstory) {
    let registry = backstories::live();
    let stories = [(&past.childhood, "ui.foundry_settlements.story_childhood"), (&past.adulthood, "ui.foundry_settlements.story_adulthood")];
    let known = stories.into_iter().filter_map(|(id, key)| Some((registry.get(id.as_deref()?)?, key)));
    badges.extend(known.map(|(story, key)| Pill::new(Txt::Key { key: key.into(), args: vec![Txt::from(&story.title)] }, Tone::Muted).tip(Txt::from(story.tip()))));
    if badges.is_empty() {
        return;
    }
    b.push(Row::Header(Txt::key("ui.foundry_settlements.past_header")));
    b.pills(badges);
    if let Some(line) = past.incapable_line() {
        b.push(Row::text(Txt::from(line), Tone::Bad));
    }
}

/// What a player weighs before taking someone in: their past, and the skills they have or care about.
fn push_prospect(b: &mut Rows, past: &Backstory, passions: &Passions, xp: impl Fn(Work) -> u32) {
    push_past(b, past);
    let skills: Vec<_> = Work::ALL.into_iter().map(|w| (w, xp(w), passions.get(w))).filter(|(_, xp, passion)| *xp > 0 || *passion != Passion::None).collect();
    if !skills.is_empty() {
        b.push(Row::Header(Txt::key("ui.foundry_settlements.person_skills")));
    }
    for (work, xp, passion) in skills {
        b.push(Row::Skill { name: Txt::from(work.title_line()), level: people::level_for(xp).min(255) as u8, prio: 0, xp, act: false, passion, why: None });
    }
}

fn push_colonist(b: &mut Rows, c: &Colonist) {
    push_prospect(b, &c.backstory, &c.passions, |w| c.xp.0[w.index()]);
}

/// The same in short, for a hire button.
pub fn newcomer_tip(uuid: u128, skill: Work) -> Option<Txt> {
    let past = Backstory::of(uuid, Some(skill));
    let lines: Vec<_> = past.line().into_iter().chain(past.incapable_line()).chain(crate::core::jade_view::passion_line(&Passions::roll(uuid))).collect();
    (!lines.is_empty()).then(|| Txt::from(crate::core::Line::joined(lines, "\n")))
}

/// Someone who would join with `skill` at `level`, as [`Colonist::begin_offering`] makes them.
fn push_newcomer(b: &mut Rows, uuid: u128, skill: Work, level: u32) {
    let past = Backstory::of(uuid, Some(skill));
    let registry = backstories::live();
    push_prospect(b, &past, &Passions::roll(uuid), |w| people::xp_for(if w == skill { level } else { past.level(&registry, w) }));
}

pub fn view(camp: &Camp, uuid: u128, viewer: u128, scroll: u16) -> Option<(View, Targets)> {
    let (name, role) = if let Some(guest) = camp.trade.guests.iter().find(|guest| guest.uuid == uuid) {
        (guest.name.clone(), if guest.caravan { "ui.foundry_settlements.person_caravan_visitor" } else { "ui.foundry_settlements.person_colony_visitor" })
    } else if let Some(colonist) = camp.colonists.iter().find(|colonist| colonist.uuid == uuid) {
        (colonist.name.clone(), if colonist.prisoner.is_some() { "ui.foundry_settlements.person_prisoner" } else { "ui.foundry_settlements.person_colonist" })
    } else if let Some(visitor) = camp.visitor.as_ref().filter(|visitor| visitor.uuid == uuid) {
        (visitor.name.clone(), "ui.foundry_settlements.person_colony_visitor")
    } else if let Some(caravan) = camp.trade.caravan.as_ref().filter(|caravan| caravan.uuid == uuid) {
        (caravan.name.clone(), if caravan.departing { "ui.foundry_settlements.person_departing_trader" } else { "ui.foundry_settlements.person_caravan_trader" })
    } else {
        return None;
    };

    let mut rows = Rows::new(camp, viewer);
    rows.pills(vec![Pill::new(Txt::key(role), Tone::Title)]);
    let guest = camp.trade.guests.iter().find(|guest| guest.uuid == uuid);
    let offers = guest.and_then(|guest| guest.role.offers()).or_else(|| camp.visitor.as_ref().filter(|v| v.uuid == uuid).map(|v| (v.skill, v.level)));
    if let Some((skill, level)) = offers {
        push_newcomer(&mut rows, uuid, skill, level);
    } else if let Some(prisoner) = camp.colonists.iter().find(|c| c.uuid == uuid && c.prisoner.is_some()) {
        push_colonist(&mut rows, prisoner);
    } else if let Some(cured) = camp.infected.iter().find(|r| r.stage == crate::core::infected::Stage::Cured(uuid)) {
        push_colonist(&mut rows, &cured.colonist);
    }
    let title = Txt::lit(name);
    let paper = PaperView { offer_base: 0, tab: NO_TAB, title: title.clone(), sub: Txt::key("ui.foundry_settlements.person_subtitle"), row_h: 16, rows: rows.rows, back: false };
    let view = View { title, scroll, manage: camp.can(viewer, crate::core::permissions::Action::ManageHuts), edit_perms: camp.can(viewer, crate::core::permissions::Action::EditPermissions), hidden_tabs: 0, extra_tabs: Vec::new(), body: Body::Person(paper) };
    Some((view, targets(Screen::Person(uuid), rows.clicks)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::events::{Guest, Role};

    #[test]
    fn guest_card_is_read_only_and_round_trips() {
        let mut camp = super::super::tests::camp();
        camp.trade.guests.push(Guest { uuid: 0xBEEF, name: "Mira".into(), role: Role::Hireable { skill: crate::core::Work::Farm, level: 3, fee: 10, tavern: true }, ..Guest::default() });
        let (view, targets) = view(&camp, 0xBEEF, camp.owner, 0).unwrap();
        assert!(matches!(view.body, Body::Person(_)));
        assert_eq!(View::decode(&view.encode()), Some(view));
        assert!(targets.rows.iter().all(|click| *click == crate::core::screens::Click::Nothing));
    }

    #[test]
    fn stale_people_have_no_card() {
        let camp = super::super::tests::camp();
        assert!(view(&camp, 0xDEAD, camp.owner, 0).is_none());
    }

    /// #868, #869: the card shows a newcomer's passions, past and limits, and they join with exactly those.
    #[test]
    fn a_newcomers_card_is_the_colonist_who_joins() {
        let mut camp = super::super::tests::camp();
        for uuid in 0x5000..0x5020u128 {
            camp.trade.guests.push(Guest { uuid, name: "Mira".into(), role: Role::Wanderer { skill: Work::Farm, level: 4 }, ..Guest::default() });
            let card = |camp: &Camp| match view(camp, uuid, camp.owner, 0).unwrap().0.body {
                Body::Person(p) => p.rows[1..].to_vec(),
                other => panic!("{other:?}"),
            };
            let before = card(&camp);
            assert!(before.iter().any(|r| matches!(r, Row::Skill { passion, .. } if *passion != Passion::None)), "{before:?}");
            let id = camp.join_guest(uuid, 0).unwrap();
            let i = camp.index(id).unwrap();
            let mut joined = Rows::new(&camp, camp.owner);
            push_colonist(&mut joined, &camp.colonists[i]);
            assert_eq!(before, joined.rows);
            let limits = before.iter().any(|r| matches!(r, Row::Text { tone: Tone::Bad, .. }));
            assert_eq!(limits, camp.colonists[i].disabled_work != 0);
            camp.remove(id);
        }
    }

    #[test]
    fn a_prisoners_card_shows_their_past() {
        let camp = super::super::tests::camp();
        let prisoner = camp.colonists.iter().find(|c| c.prisoner.is_some()).unwrap();
        let Body::Person(card) = view(&camp, prisoner.uuid, camp.owner, 0).unwrap().0.body else { panic!("a card") };
        assert_eq!(card.rows[1..].iter().filter_map(|r| if let Row::Pills(pills) = r { Some(pills.iter().filter(|p| p.tip.is_some()).count()) } else { None }).sum::<usize>(), 2);
    }
}
