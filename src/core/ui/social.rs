//! KIDNAP K5: the Social tab (7th side tab of the colonist's body sheet).
//!
//! Sections in order (empty sections omitted, 64 rows at most):
//! 1. Taken (open captives, then `past` ones, on every colonist's tab; status strictly from `news`).
//! 2. Partner and family (lover, parents, children, siblings).
//! 3. Friends, 4. Rivals, 5. Others (8 strongest).
//!
//! Present colonists are `Row::Item` rows that open their Social tab; captives and non-actionable
//! rows are `Row::Pair` rows so they never show a misleading "no rights" tooltip.

use super::body;
use super::hut;
use super::paper::{Row, Rows, Tone};
use super::registry::{TabDef, Window};
use super::view::Txt;
use crate::core::camp::Colonist;
use crate::core::kidnap::NewsKind;
use crate::core::kinship::{self, Relation};
use crate::core::people::{self, CauseKind, Standing};
use crate::core::screens::{Click, Screen};
use crate::core::{ColonistId, captive_quests, captivity, ransom, rumour};
use crate::line;
use std::cmp::Reverse;

pub const TAB: TabDef = TabDef::rows(Window::Body, "foundry:body/social", "family", "ui.foundry_settlements.body_tab_social", 700, 24, |b, x| {
    if let Some(c) = x.colonist() {
        build(b, c)
    }
})
.visible(body::member);

/// The screen of `id`'s Social tab.
pub fn screen(id: ColonistId) -> Screen {
    body::open(id, &TAB)
}

/// Maximum rows emitted on the Social tab (`specs/KIDNAP.md` 5.2).
pub const MAX_ROWS: usize = 64;

/// Maximum entries in the "Others" section (`specs/KIDNAP.md` 5.2).
pub const MAX_OTHERS: usize = 8;

fn signed(score: i32) -> String {
    if score > 0 { format!("+{score}") } else { score.to_string() }
}

fn opinion_tone(score: i32) -> Tone {
    if score > 0 {
        Tone::Good
    } else if score < 0 {
        Tone::Bad
    } else {
        Tone::Muted
    }
}

fn status_tone(status: NewsKind) -> Tone {
    match status {
        NewsKind::Dead | NewsKind::Joined => Tone::Bad,
        NewsKind::Unknown => Tone::Muted,
        NewsKind::Alive => Tone::Ink,
    }
}

fn relation_rank(r: Relation) -> u8 {
    match r {
        Relation::Lover => 0,
        Relation::Parent => 1,
        Relation::Child => 2,
        Relation::Sibling => 3,
    }
}

fn relation_txt(r: Relation) -> Txt {
    Txt::key(match r {
        Relation::Lover => "ui.foundry_settlements.social_tie_lover",
        Relation::Parent => "ui.foundry_settlements.social_tie_parent",
        Relation::Child => "ui.foundry_settlements.social_tie_child",
        Relation::Sibling => "ui.foundry_settlements.social_tie_sibling",
    })
}

/// How `other` is tied to `c`; a partner by how far the two have come.
fn tie_txt(camp: &crate::core::camp::Camp, c: ColonistId, other: ColonistId, tie: Relation) -> Txt {
    match tie {
        Relation::Lover if camp.social.married(c, other) => Txt::key("ui.foundry_settlements.social_tie_spouse"),
        Relation::Lover if camp.social.engaged(c, other) => Txt::key("ui.foundry_settlements.social_tie_betrothed"),
        _ => relation_txt(tie),
    }
}

fn opinion_of(c: &Colonist, other: ColonistId) -> i32 {
    c.bonds.colonists.get(&other.0).copied().unwrap_or(0)
}

fn captive_left(c: &Colonist, ties: &[kinship::Tie], name: &str, other: ColonistId) -> Txt {
    let score = opinion_of(c, other);
    let score_txt = Txt::signed(&signed(score));
    let tie = kinship::relation(ties, c.id, other).map(relation_txt).or_else(|| {
        match people::standing(score) {
            Standing::Friend | Standing::Friendly | Standing::Rival => Some(Txt::from(people::standing(score).line())),
            Standing::Cold | Standing::Neutral => None,
        }
    });
    match tie {
        Some(t) => Txt::Template { en: "%s (%s, %s)".into(), args: vec![Txt::lit(name), t, score_txt] },
        None => Txt::Template { en: "%s (%s)".into(), args: vec![Txt::lit(name), score_txt] },
    }
}

/// The two newest causes, newest first; without any, where the person is.
fn recent_txt(c: &Colonist, other: ColonistId) -> Txt {
    let mut newest = c.bonds.causes.get(&other.0).into_iter().flatten().rev().map(|cause| Txt::key(cause.kind.key()));
    match (newest.next(), newest.next()) {
        (Some(a), Some(b)) => Txt::Template { en: "%s, %s".into(), args: vec![a, b] },
        (Some(a), None) => a,
        _ => Txt::key("ui.foundry_settlements.social_at_home"),
    }
}

fn person_row(c: &Colonist, other: &Colonist, score: i32, role: Txt) -> Row {
    let title = Txt::lit(format!("{}  {}", other.name, signed(score)));
    let sub = Txt::Template { en: "%s - %s".into(), args: vec![role, recent_txt(c, other.id)] };
    Row::Item { title, sub, tone: opinion_tone(score), act: true }
}

fn player_pair(score: i32) -> Row {
    let left = Txt::Template { en: "%s (%s)".into(), args: vec![Txt::key("ui.foundry_settlements.body_you"), Txt::signed(&signed(score))] };
    Row::Pair { left, right: Txt::from(people::standing(score).line()), tone: opinion_tone(score) }
}

fn push_header(b: &mut Rows<'_>, key: &str) -> bool {
    if b.rows.len() + 2 > MAX_ROWS {
        return false;
    }
    b.push(Row::Header(Txt::key(key)));
    true
}

fn push_row(b: &mut Rows<'_>, row: Row) -> bool {
    if b.rows.len() >= MAX_ROWS {
        return false;
    }
    b.push(row);
    true
}

fn act_row(b: &mut Rows<'_>, row: Row, click: Click) -> bool {
    if b.rows.len() >= MAX_ROWS {
        return false;
    }
    b.act(row, click);
    true
}

fn button_row(b: &mut Rows<'_>, label: Txt, tip: Option<Txt>, click: Click) -> bool {
    if b.rows.len() >= MAX_ROWS {
        return false;
    }
    b.button(None, label, tip, click, true, false);
    true
}

/// The newest station dispute, with the work priorities and hut controls that end it; false when full.
fn shared_station(b: &mut Rows<'_>, c: &Colonist) -> bool {
    let camp = b.camp;
    let newest = camp
        .colonists
        .iter()
        .filter_map(|o| {
            let cause = c.bonds.causes.get(&o.id.0)?.iter().find(|x| x.kind == CauseKind::Station)?;
            Some((cause.day, o, cause.station?))
        })
        .max_by_key(|(day, o, _)| (*day, o.id.0));
    let Some((_, other, at)) = newest else { return true };
    if !push_header(b, "ui.foundry_settlements.social_station") {
        return false;
    }
    let text = Txt::from(line!("ui.foundry_settlements.social_station_wait", "With %s at %s %s %s", other.name.clone(), at[0], at[1], at[2]));
    let split = Click::Schedule(crate::core::schedule::Change::Split { day: c.id, night: other.id });
    let split_tip = Some(Txt::key("ui.foundry_settlements.schedule_split_tip"));
    if !push_row(b, Row::text(text, Tone::Bad))
        || !button_row(b, Txt::key("ui.foundry_settlements.schedule_split"), split_tip, split)
        || !button_row(b, Txt::key("screen.foundry_settlements.work_tab"), None, Click::Open(Screen::Work))
    {
        return false;
    }
    match camp.workplaces.iter().find(|w| w.station == at) {
        Some(w) => button_row(b, Txt::key("ui.foundry_settlements.hut_tab_workers"), None, Click::Open(hut::open(w.id, &hut::WORKERS))),
        None => true,
    }
}

/// Builds the Social tab rows for colonist `c`.
pub fn build(b: &mut Rows<'_>, c: &Colonist) {
    let camp = b.camp;
    let stranger_quest = captive_quests::stranger_quest_display(camp);

    // 1. Taken (open captives, active unknown-person quest, then past captives, on every colonist's tab).
    if !camp.kidnapped.is_empty() || !camp.past.is_empty() || stranger_quest.is_some() {
        if push_header(b, "ui.foundry_settlements.social_taken") {
            for rec in &camp.kidnapped {
                let status = captivity::known_status(rec);
                let left = captive_left(c, &camp.kin, &rec.info.name, rec.colonist.id);
                let right = Txt::from(captivity::known_status_line(camp, rec.info.faction, status));
                if !push_row(b, Row::Pair { left, right, tone: status_tone(status) }) {
                    return;
                }
                if let (Some(demand), Some(hours_left)) = (rec.demand, ransom::hours_left(rec)) {
                    let label = Txt::from(line!(
                        "ui.foundry_settlements.social_pay_ransom",
                        "Pay %s silver (%s h left)",
                        demand.amount,
                        hours_left
                    ));
                    if !button_row(b, label, None, Click::PayRansom { record: rec.info.record_id }) {
                        return;
                    }
                }
                if rumour::has_letter(rec) {
                    let rv = rec.reveal.as_ref().unwrap();
                    let days_left = rumour::days_left(rec.hours, rv.until);
                    let label = Txt::from(line!(
                        "ui.foundry_settlements.social_read_letter",
                        "Read the letter (%s days left)",
                        days_left
                    ));
                    if !button_row(b, label, None, Click::ReadLetter { record: rec.info.record_id }) {
                        return;
                    }
                }
                if let Some(sleeper) = rumour::spied_verdict(rec) {
                    let tone = if sleeper { Tone::Bad } else { Tone::Good };
                    if !push_row(b, Row::text(Txt::from(rumour::spy_verdict_line(&rec.info.name, sleeper)), tone)) {
                        return;
                    }
                }
                if let Some((hours_left, accepted)) = captive_quests::rescue_quest_hours(camp, rec.info.record_id) {
                    if accepted {
                        let left = Txt::key("ui.foundry_settlements.social_quest_scouts");
                        let right = Txt::from(line!(
                            "ui.foundry_settlements.social_hours_left",
                            "%s h left",
                            hours_left
                        ));
                        if !push_row(b, Row::Pair { left, right, tone: Tone::Muted }) {
                            return;
                        }
                    } else {
                        let label = Txt::from(line!(
                            "ui.foundry_settlements.social_accept_quest",
                            "Send scouts (%s h left)",
                            hours_left
                        ));
                        let tip = Some(Txt::from(line!(
                            "ui.foundry_settlements.social_accept_quest_tip",
                            "Find %s (%s silver, %s bread)",
                            rec.info.name.clone(),
                            captive_quests::RESCUE_SILVER,
                            captive_quests::RESCUE_BREAD
                        )));
                        if !button_row(b, label, tip, Click::AcceptRescueQuest { record: rec.info.record_id }) {
                            return;
                        }
                    }
                }
            }
            if let Some((name, pos, hours_left)) = stranger_quest {
                let tone = if name.is_some() { Tone::Ink } else { Tone::Muted };
                let left = match name {
                    Some(n) => Txt::lit(n),
                    None => Txt::key("ui.foundry_settlements.social_quest_unknown"),
                };
                let right = Txt::from(line!(
                    "ui.foundry_settlements.social_quest_at",
                    "%s %s (%s h left)",
                    pos[0],
                    pos[2],
                    hours_left
                ));
                if !push_row(b, Row::Pair { left, right, tone }) {
                    return;
                }
            }
            for p in &camp.past {
                let left = captive_left(c, &camp.kin, &p.name, ColonistId(p.id));
                let right = Txt::from(captivity::known_status_line(camp, p.faction, p.news));
                if !push_row(b, Row::Pair { left, right, tone: status_tone(p.news) }) {
                    return;
                }
            }
        }
    }

    if !shared_station(b, c) {
        return;
    }

    // Partition present non-prisoner colonists (excluding self) into Family, Friends, Rivals, Others.
    let mut family: Vec<(Relation, i32, &Colonist)> = Vec::new();
    let mut friends: Vec<(i32, &Colonist)> = Vec::new();
    let mut rivals: Vec<(i32, &Colonist)> = Vec::new();
    let mut others: Vec<(i32, &Colonist)> = Vec::new();

    for other in &camp.colonists {
        if other.id == c.id || other.prisoner.is_some() {
            continue;
        }
        let score = opinion_of(c, other.id);
        if let Some(rel) = kinship::relation(&camp.kin, c.id, other.id) {
            family.push((rel, score, other));
        } else {
            match people::standing(score) {
                Standing::Friend | Standing::Friendly => friends.push((score, other)),
                Standing::Rival => rivals.push((score, other)),
                Standing::Cold | Standing::Neutral => others.push((score, other)),
            }
        }
    }

    let owner_bond = c.bonds.players.get(&camp.owner).copied();
    let owner_friend = owner_bond.filter(|&s| matches!(people::standing(s), Standing::Friend | Standing::Friendly));
    let owner_rival = owner_bond.filter(|&s| matches!(people::standing(s), Standing::Rival));
    let owner_other = owner_bond.filter(|&s| matches!(people::standing(s), Standing::Cold | Standing::Neutral));

    // 2. Partner and family: lover, parents, children, siblings.
    family.sort_by_key(|(rel, score, other)| (relation_rank(*rel), Reverse(*score), other.id.0));
    if !family.is_empty() && push_header(b, "ui.foundry_settlements.social_family") {
        for (rel, score, other) in family {
            let row = person_row(c, other, score, tie_txt(camp, c.id, other.id, rel));
            if !act_row(b, row, Click::Open(screen(other.id))) {
                return;
            }
        }
    }

    // 3. Friends.
    friends.sort_by_key(|(score, other)| (Reverse(*score), other.id.0));
    if (!friends.is_empty() || owner_friend.is_some()) && push_header(b, "ui.foundry_settlements.social_friends") {
        for (score, other) in friends {
            let row = person_row(c, other, score, Txt::from(people::standing(score).line()));
            if !act_row(b, row, Click::Open(screen(other.id))) {
                return;
            }
        }
        if let Some(score) = owner_friend {
            if !push_row(b, player_pair(score)) {
                return;
            }
        }
    }

    // 4. Rivals.
    rivals.sort_by_key(|(score, other)| (*score, other.id.0));
    if (!rivals.is_empty() || owner_rival.is_some()) && push_header(b, "ui.foundry_settlements.social_rivals") {
        for (score, other) in rivals {
            let row = person_row(c, other, score, Txt::from(people::standing(score).line()));
            if !act_row(b, row, Click::Open(screen(other.id))) {
                return;
            }
        }
        if let Some(score) = owner_rival {
            if !push_row(b, player_pair(score)) {
                return;
            }
        }
    }

    // 5. Others (8 strongest).
    others.sort_by_key(|(score, other)| (Reverse(score.abs()), Reverse(*score), other.id.0));
    others.truncate(MAX_OTHERS);
    if (!others.is_empty() || owner_other.is_some()) && push_header(b, "ui.foundry_settlements.social_others") {
        for (score, other) in others {
            let row = person_row(c, other, score, Txt::from(people::standing(score).line()));
            if !act_row(b, row, Click::Open(screen(other.id))) {
                return;
            }
        }
        if let Some(score) = owner_other {
            if !push_row(b, player_pair(score)) {
                return;
            }
        }
    }

    if b.rows.is_empty() {
        b.push(Row::text(Txt::key("ui.foundry_settlements.social_none"), Tone::Muted));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::camp::Camp;
    use crate::core::captivity::{ALIVE_NEWS_HOURS, Past};
    use crate::core::downed_fate::Kidnapped;
    use crate::core::kidnap::{CaptiveState, DeathCause, Demand, KidnappedRecord, News, NewsKind, Reveal};
    use crate::core::kinship::{Tie, TieKind};
    use crate::core::permissions::Rank;
    use crate::core::screens::{self, Live};
    use crate::core::ui::build;
    use crate::core::ui::compose::{Cmd, Env, compose};
    use crate::core::ui::ids::{Act, Id};
    use crate::core::ui::layout;
    use crate::core::ui::paper::{PaperView, Row};
    use crate::core::ui::paper_tests::{built, en, english, row_of, texts_of};
    use crate::core::ui::view::Body;

    fn root() -> std::path::PathBuf {
        std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
    }

    fn german() -> impl Fn(&str) -> Option<String> {
        let de: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(root().join("assets/foundry_settlements/lang/de_de.json")).unwrap()).unwrap();
        move |k| de.get(k).and_then(|v| v.as_str()).map(str::to_owned)
    }

    fn measure(s: &str) -> f32 {
        s.chars().count() as f32 * 6.0
    }

    fn social_camp(names: &[&str]) -> (Camp, Vec<ColonistId>) {
        let mut camp = Camp::new(7, "Ironhold", [0, 64, 0]);
        let mut ids = Vec::new();
        for (i, name) in names.iter().enumerate() {
            let id = camp.enlist(100 + i as u128, name, 0);
            ids.push(id);
        }
        (camp, ids)
    }

    fn make_record(camp: &mut Camp, idx: usize, faction: u8) -> u32 {
        let c = camp.colonists.remove(idx);
        let id = c.id.0;
        let info = Kidnapped { record_id: id, name: c.name.clone(), faction, by_kind: "raider".into(), since: 0, ransom: 80, demanded: false };
        let look = c.look_id();
        camp.kidnapped.push(KidnappedRecord::new(info, c, look, 0));
        id
    }

    #[test]
    fn sections_and_order() {
        let (mut camp, ids) = social_camp(&[
            "Alda", "Bram", "Cora", "Dorn", "Elin", "Fenn", "Gwen", "Hale", "Iris",
        ]);
        let [alda, bram, cora, dorn, elin, fenn, gwen, hale, iris] = [
            ids[0], ids[1], ids[2], ids[3], ids[4], ids[5], ids[6], ids[7], ids[8],
        ];
        // Kin ties for Alda: Bram = lover, Cora = parent, Dorn = child, Elin = sibling.
        camp.kin.push(Tie { a: alda, b: bram, kind: TieKind::Lover });
        camp.kin.push(Tie { a: cora, b: alda, kind: TieKind::ParentOf });
        camp.kin.push(Tie { a: alda, b: dorn, kind: TieKind::ParentOf });
        camp.kin.push(Tie { a: alda, b: elin, kind: TieKind::Sibling });
        // Opinions: Fenn = friend (+45), Gwen = rival (-55), Hale = other (+10), Iris = taken (+30).
        let a = &mut camp.colonists[0];
        a.bonds.colonists.insert(bram.0, 60);
        a.bonds.colonists.insert(cora.0, 25);
        a.bonds.colonists.insert(dorn.0, 35);
        a.bonds.colonists.insert(elin.0, 20);
        a.bonds.colonists.insert(fenn.0, 45);
        a.bonds.colonists.insert(gwen.0, -55);
        a.bonds.colonists.insert(hale.0, 10);
        a.bonds.colonists.insert(iris.0, 30);
        // Take Iris and add a past captive.
        let iris_idx = camp.colonists.iter().position(|c| c.id == iris).unwrap();
        let _ = make_record(&mut camp, iris_idx, 3);
        camp.past.push(Past { id: 999, name: "Jory".into(), faction: 3, news: NewsKind::Dead, day: 2 });

        let (p, t) = built(&camp, screen(alda), &Live::default());
        assert_eq!(p.row_h, 24);
        let texts = texts_of(&p);
        let pos = |needle: &str| texts.iter().position(|s| s.contains(needle)).unwrap_or_else(|| panic!("missing {needle:?} in {texts:?}"));

        // Section order: Taken < Partner and family < Friends < Rivals < Others.
        assert!(pos("Taken") < pos("Partner and family"));
        assert!(pos("Partner and family") < pos("Friends"));
        assert!(pos("Friends") < pos("Rivals"));
        assert!(pos("Rivals") < pos("Others"));

        // Open captive before past captive.
        assert!(pos("Iris") < pos("Jory"));
        // Family order: lover < parent < child < sibling.
        assert!(pos("Bram  +60") < pos("Cora  +25"));
        assert!(pos("Cora  +25") < pos("Dorn  +35"));
        assert!(pos("Dorn  +35") < pos("Elin  +20"));
        assert!(texts.iter().any(|s| s == "Lover - at home"));
        // Friends, Rivals, Others entries present.
        assert!(pos("Fenn  +45") > pos("Friends") && pos("Fenn  +45") < pos("Rivals"));
        assert!(pos("Gwen  -55") > pos("Rivals") && pos("Gwen  -55") < pos("Others"));
        assert!(pos("Hale  +10") > pos("Others"));

        // Clicking a present colonist opens their Social tab; captives are Pair rows (non-clickable).
        let bram_row = row_of(&t, &Click::Open(screen(bram))).expect("Bram row");
        assert!(matches!(p.rows[bram_row], Row::Item { act: true, tone: Tone::Good, .. }));
        let gwen_row = row_of(&t, &Click::Open(screen(gwen))).expect("Gwen row");
        assert!(matches!(p.rows[gwen_row], Row::Item { act: true, tone: Tone::Bad, .. }));
        let iris_row = p.rows.iter().position(|r| matches!(r, Row::Pair { left, .. } if en(left).contains("Iris"))).expect("Iris Pair");
        assert_eq!(t.rows[iris_row], Click::Nothing);
    }

    #[test]
    fn friendship_and_cause_survive_reload_and_a_removed_partner_is_harmless() {
        let (mut camp, ids) = social_camp(&["Alda", "Bram"]);
        camp.colonists[0].bonds.adjust_colonist(ids[1].0, 30);
        camp.colonists[0].bonds.note(ids[1].0, CauseKind::Worked, 100);
        camp.colonists[0].bonds.note(999, CauseKind::Meal, 100);
        let saved = serde_json::to_string(&camp.colonists[0].bonds).unwrap();
        camp.colonists[0].bonds = serde_json::from_str(&saved).unwrap();
        let (p, _) = built(&camp, screen(ids[0]), &Live::default());
        let texts = texts_of(&p);
        assert!(texts.iter().any(|s| s.ends_with(" - worked together")), "{texts:?}");
        camp.colonists.remove(1);
        let (p, _) = built(&camp, screen(ids[0]), &Live::default());
        assert!(!texts_of(&p).iter().any(|s| s.contains("Bram")));
    }

    #[test]
    fn a_station_dispute_names_the_station_and_offers_work_priorities() {
        let (mut camp, ids) = social_camp(&["Alda", "Bram"]);
        camp.colonists[0].bonds.adjust_colonist(ids[1].0, -2);
        camp.colonists[0].bonds.note_station(ids[1].0, [3, 64, 3], 100);
        let (p, t) = built(&camp, screen(ids[0]), &Live::default());
        let texts = texts_of(&p);
        assert!(texts.iter().any(|s| s == "With Bram at 3 64 3"), "{texts:?}");
        assert!(texts.iter().any(|s| s.ends_with(" - wanted the same station")), "{texts:?}");
        assert!(row_of(&t, &Click::Open(Screen::Work)).is_some());
    }

    #[test]
    fn a_station_dispute_can_be_ended_with_separate_shifts() {
        use crate::core::schedule::{Change, Preset};
        let (mut camp, ids) = social_camp(&["Alda", "Bram"]);
        camp.colonists[0].bonds.note_station(ids[1].0, [3, 64, 3], 100);
        let (_, t) = built(&camp, screen(ids[0]), &Live::default());
        let click = Click::Schedule(Change::Split { day: ids[0], night: ids[1] });
        assert!(row_of(&t, &click).is_some());
        assert_eq!(crate::core::screens::apply(&mut camp, screen(ids[0]), &click, false), Some(screen(ids[0])));
        assert_eq!(camp.colonists[0].day_plan, Preset::DayShift.plan());
        assert_eq!(camp.colonists[1].day_plan, Preset::NightShift.plan());
    }

    #[test]
    fn status_follows_news() {
        let (mut camp, ids) = social_camp(&["Alda", "Bram", "Cora", "Dorn", "Elin"]);
        let alda = ids[0];
        // Take Bram, Cora, Dorn, Elin.
        for _ in 0..4 {
            let _ = make_record(&mut camp, 1, 3);
        }
        // Bram: actually Dead in truth, but news is still fresh Alive (< 72h) -> must show alive, never leak death!
        camp.kidnapped[0].state = CaptiveState::Dead { cause: DeathCause::Executed };
        camp.kidnapped[0].hours = 10;
        camp.kidnapped[0].news = News { what: NewsKind::Alive, hour: 0 };

        // Cora: actually Held, but no news for >= 72h -> must show unknown!
        camp.kidnapped[1].state = CaptiveState::Held;
        camp.kidnapped[1].hours = ALIVE_NEWS_HOURS;
        camp.kidnapped[1].news = News { what: NewsKind::Alive, hour: 0 };

        // Dorn: news is Dead -> must show Dead.
        camp.kidnapped[2].state = CaptiveState::Dead { cause: DeathCause::Wounds };
        camp.kidnapped[2].news = News { what: NewsKind::Dead, hour: 24 };

        // Elin: news is Joined -> must show Fighting for <faction>.
        camp.kidnapped[3].state = CaptiveState::Turned { raids: 1 };
        camp.kidnapped[3].news = News { what: NewsKind::Joined, hour: 50 };

        let (p, _) = built(&camp, screen(alda), &Live::default());
        let status_for = |name: &str| {
            p.rows
                .iter()
                .find_map(|r| match r {
                    Row::Pair { left, right, .. } if en(left).contains(name) => Some(en(right)),
                    _ => None,
                })
                .unwrap_or_else(|| panic!("no Pair row for {name}"))
        };
        assert!(status_for("Bram").contains("(alive)"), "{}", status_for("Bram"));
        assert!(status_for("Cora").contains("(unknown)"), "{}", status_for("Cora"));
        assert_eq!(status_for("Dorn"), "Dead");
        assert!(status_for("Elin").contains("Fighting for"), "{}", status_for("Elin"));
    }

    #[test]
    fn row_cap() {
        let names: Vec<String> = (0..90).map(|i| format!("Col{i:02}")).collect();
        let refs: Vec<&str> = names.iter().map(String::as_str).collect();
        let (mut camp, ids) = social_camp(&refs);
        let alda = ids[0];
        // Make 80 of them friends so the list would exceed 64 rows without the cap.
        for &id in &ids[1..81] {
            camp.colonists[0].bonds.colonists.insert(id.0, 50);
        }
        let (p, t) = built(&camp, screen(alda), &Live::default());
        assert!(p.rows.len() <= MAX_ROWS, "got {} rows", p.rows.len());
        assert_eq!(p.rows.len(), MAX_ROWS);
        assert_eq!(t.rows.len(), p.rows.len());

        // Also verify "Others" caps at 8 strongest when there are > 8 neutral colonists.
        let (mut camp2, ids2) = social_camp(&refs[..20]);
        for (i, &id) in ids2[1..].iter().enumerate() {
            camp2.colonists[0].bonds.colonists.insert(id.0, (i as i32) - 5);
        }
        let (p2, _) = built(&camp2, screen(ids2[0]), &Live::default());
        let others_items = p2.rows.iter().filter(|r| matches!(r, Row::Item { .. })).count();
        assert_eq!(others_items, MAX_OTHERS);
    }

    #[test]
    fn a_captured_colonists_pay_button_asks_for_silver() {
        let (mut camp, ids) = social_camp(&["Alda", "Bram"]);
        let rec_id = make_record(&mut camp, 1, 3);
        camp.kidnapped[0].state = CaptiveState::Captured { by: 9 };
        camp.kidnapped[0].demand = Some(Demand { amount: 100, until: 24 });
        camp.kidnapped[0].hours = 6;
        let (p, t) = built(&camp, screen(ids[0]), &Live::default());
        let pay = row_of(&t, &Click::PayRansom { record: rec_id }).expect("Pay button");
        let Row::Button { label, .. } = &p.rows[pay] else { panic!("expected a button") };
        assert_eq!(en(label), "Pay 100 silver (18 h left)");
    }

    #[test]
    fn pay_button_needs_demand_and_right() {
        let (mut camp, ids) = social_camp(&["Alda", "Bram"]);
        let alda = ids[0];
        let rec_id = make_record(&mut camp, 1, 3);
        let friend = 0xF41E7D;
        camp.permissions.set_rank(friend, Rank::Friend);

        // No demand yet: no Pay button.
        let (_, t) = built(&camp, screen(alda), &Live::default());
        assert!(row_of(&t, &Click::PayRansom { record: rec_id }).is_none());

        // Open demand: owner gets enabled Pay button; Friend (no ManageHuts) gets disabled button.
        camp.kidnapped[0].demand = Some(Demand { amount: 800, until: 24 });
        camp.kidnapped[0].hours = 6;

        let (p_owner, t_owner) = built(&camp, screen(alda), &Live::default());
        let pay_idx = row_of(&t_owner, &Click::PayRansom { record: rec_id }).expect("Pay button");
        match &p_owner.rows[pay_idx] {
            Row::Button { label, enabled, .. } => {
                assert!(*enabled);
                assert_eq!(en(label), "Pay 800 silver (18 h left)");
            }
            other => panic!("expected Button, got {other:?}"),
        }

        let (v_friend, t_friend) = build::view(&camp, screen(alda), friend, &Live::default(), 0).unwrap();
        let Body::Colonist(p_friend) = v_friend.body else { panic!("expected Colonist body") };
        let f_idx = row_of(&t_friend, &Click::PayRansom { record: rec_id }).expect("Pay button for friend");
        assert!(matches!(p_friend.rows[f_idx], Row::Button { enabled: false, .. }));

        // Clicking Pay as friend does NOT queue payment; clicking as owner queues it.
        let owner = camp.owner;
        screens::apply_by(&mut camp, friend, screen(alda), &Click::PayRansom { record: rec_id }, false, &|_, _, _| None);
        assert!(camp.rt.captivity.pay_queue.is_empty());
        screens::apply_by(&mut camp, owner, screen(alda), &Click::PayRansom { record: rec_id }, false, &|_, _, _| None);
        assert_eq!(camp.rt.captivity.pay_queue, vec![(rec_id, owner)]);
    }

    #[test]
    fn forged_id_refused() {
        let (mut camp, ids) = social_camp(&["Alda", "Bram"]);
        let alda = ids[0];
        let rec_id = make_record(&mut camp, 1, 3);
        let (_, t) = built(&camp, screen(alda), &Live::default());

        // Forged row index past the list or on a non-clickable Pair row resolves to None.
        assert_eq!(build::resolve(&t, Id::new(Act::PaperRow, 0)), None);
        assert_eq!(build::resolve(&t, Id::new(Act::PaperRow, 1)), None);
        assert_eq!(build::resolve(&t, Id::new(Act::PaperRow, 99)), None);

        // Forged Click::PayRansom with a bogus record id or with no open demand is refused.
        let owner = camp.owner;
        screens::apply_by(&mut camp, owner, screen(alda), &Click::PayRansom { record: 99999 }, false, &|_, _, _| None);
        screens::apply_by(&mut camp, owner, screen(alda), &Click::PayRansom { record: rec_id }, false, &|_, _, _| None);
        assert!(camp.rt.captivity.pay_queue.is_empty());
    }

    #[test]
    fn fits_the_page() {
        let (mut camp, ids) = social_camp(&["Alda", "Bram", "Cora", "Dorn", "Elin", "Fenn"]);
        let [alda, bram, cora, dorn, elin, fenn] = [ids[0], ids[1], ids[2], ids[3], ids[4], ids[5]];
        camp.kin.push(Tie { a: alda, b: bram, kind: TieKind::Lover });
        camp.colonists[0].bonds.colonists.insert(bram.0, 55);
        camp.colonists[0].bonds.colonists.insert(cora.0, 40);
        camp.colonists[0].bonds.colonists.insert(dorn.0, -50);
        camp.colonists[0].bonds.colonists.insert(elin.0, 5);
        camp.colonists[0].bonds.colonists.insert(fenn.0, 35);

        let fenn_idx = camp.colonists.iter().position(|c| c.id == fenn).unwrap();
        let fenn_rec = make_record(&mut camp, fenn_idx, 3);
        camp.kidnapped[0].demand = Some(Demand { amount: 120, until: 24 });
        camp.kidnapped[0].reveal = Some(Reveal { pos: [300, 64, 300], until: 216, named: true, guards: 3, built: false, sleeper: false, spied: false, read: false });
        camp.kidnapped[0].hours = 6;
        let elin_idx = camp.colonists.iter().position(|c| c.id == elin).unwrap();
        let elin_rec = make_record(&mut camp, elin_idx, 3);
        let _ = fenn_rec;
        camp.quests.push(captive_quests::CaptiveQuest {
            kind: captive_quests::QuestKind::Rescue,
            record: Some(elin_rec),
            stranger: None,
            reveal: None,
            until: 48_000,
        });
        camp.quests.push(captive_quests::CaptiveQuest {
            kind: captive_quests::QuestKind::Stranger,
            record: None,
            stranger: Some(captive_quests::StrangerCaptive { seed: 42, faction: 3 }),
            reveal: Some(Reveal { pos: [310, 64, -220], until: 48, named: false, guards: 2, built: false, sleeper: false, spied: false, read: false }),
            until: 48_000,
        });

        let view = build::view(&camp, screen(alda), camp.owner, &Live::default(), 0).unwrap().0;
        let Body::Colonist(PaperView { row_h, .. }) = &view.body else { panic!() };
        assert_eq!(*row_h, 24);
        let dir = root().join("assets/foundry_settlements/textures/gui/window");
        let en_tr = english();
        let de_tr = german();
        let max_scroll = crate::core::ui::compose::list_geom(&view).unwrap().max_scroll();
        for (lang_name, tr) in [("en", &en_tr as &dyn Fn(&str) -> Option<String>), ("de", &de_tr as &dyn Fn(&str) -> Option<String>)] {
            for scroll in 0..=max_scroll {
                let f = compose(&view, scroll, &Env { measure: &measure, tr, pointer: [10.0, 185.0], pressed: None });
                for c in &f.cmds {
                    if let Cmd::Sprite { tex, .. } = c {
                        assert!(layout::texture_size(tex).is_some() && dir.join(format!("{tex}.png")).is_file(), "{lang_name}: missing {tex}");
                    }
                    let r = match c {
                        Cmd::Sprite { dst, .. } => *dst,
                        Cmd::Fill { rect, .. } => *rect,
                        Cmd::Text { at, text, .. } => [at[0], at[1], measure(text), 8.0],
                        Cmd::Item { at, size, .. } => [at[0], at[1], *size, *size],
                        Cmd::Tooltip(_) | Cmd::Slanted { .. } => continue,
                    };
                    assert!(
                        r[0] >= -0.01 && r[1] >= -0.01 && r[0] + r[2] <= f.size[0] + 0.01 && r[1] + r[3] <= f.size[1] + 0.01,
                        "{lang_name} scroll {scroll}: {c:?} outside {:?}",
                        f.size
                    );
                }
            }
        }
    }

    #[test]
    fn read_letter_button_only_when_letter_exists() {
        let (mut camp, ids) = social_camp(&["Alda", "Bram"]);
        let alda = ids[0];
        let rec_id = make_record(&mut camp, 1, 3);

        // No letter yet (and even a waiting undelivered rumour): no Read letter button.
        let (_, t0) = built(&camp, screen(alda), &Live::default());
        assert!(row_of(&t0, &Click::ReadLetter { record: rec_id }).is_none());

        camp.kidnapped[0].rumour = Some(crate::core::kidnap::Rumour { due: 72 });
        let (_, t1) = built(&camp, screen(alda), &Live::default());
        assert!(row_of(&t1, &Click::ReadLetter { record: rec_id }).is_none());

        // Deliver the K7b letter (auto = true, so unread): Read letter button appears in en + de.
        camp.kidnapped[0].hours = 48;
        rumour::deliver_with_claim_check(&mut camp, rec_id, 91_2026, 49_000, true, |_| false).unwrap();
        assert!(!camp.kidnapped[0].reveal.as_ref().unwrap().read);

        let (p2, t2) = built(&camp, screen(alda), &Live::default());
        let btn_idx = row_of(&t2, &Click::ReadLetter { record: rec_id }).expect("Read letter button");
        let de_tr = german();
        match &p2.rows[btn_idx] {
            Row::Button { label, enabled, .. } => {
                assert!(*enabled);
                assert_eq!(en(label), "Read the letter (9 days left)");
                assert_eq!(label.render(&de_tr), "Brief lesen (noch 9 Tage)");
            }
            other => panic!("expected Button, got {other:?}"),
        }

        // Once expired (hours >= until), the button is gone again.
        let until = camp.kidnapped[0].reveal.as_ref().unwrap().until;
        camp.kidnapped[0].hours = until;
        let (_, t3) = built(&camp, screen(alda), &Live::default());
        assert!(row_of(&t3, &Click::ReadLetter { record: rec_id }).is_none());
    }

    #[test]
    fn read_letter_click_opens_k7b_letter_and_marks_read() {
        let (mut camp, ids) = social_camp(&["Alda", "Bram"]);
        let alda = ids[0];
        let rec_id = make_record(&mut camp, 1, 3);
        let friend = 0xF41E7D;
        camp.permissions.set_rank(friend, Rank::Friend);
        camp.kidnapped[0].hours = 48;
        rumour::deliver_with_claim_check(&mut camp, rec_id, 91_2026, 49_000, true, |_| false).unwrap();
        assert!(!camp.kidnapped[0].reveal.as_ref().unwrap().read);

        // Resolve the Social tab button id -> Click::ReadLetter { record }.
        let (_, t) = built(&camp, screen(alda), &Live::default());
        let btn_idx = row_of(&t, &Click::ReadLetter { record: rec_id }).expect("Read letter button");
        let click = build::resolve(&t, Id::new(Act::PaperRow, btn_idx as u16)).expect("resolved click");
        assert_eq!(click, Click::ReadLetter { record: rec_id });

        // Clicking opens K7b's drawn parchment letter window and marks the letter read.
        let next = screens::apply_by(&mut camp, friend, screen(alda), &click, false, &|_, _, _| None);
        assert_eq!(next, Some(Screen::Letter(rec_id)));
        assert!(camp.kidnapped[0].reveal.as_ref().unwrap().read);
        assert!(build::is_window(Screen::Letter(rec_id)));

        // The opened screen renders the exact K7b letter text in both English and German.
        let (opened, _) = build::view(&camp, Screen::Letter(rec_id), camp.owner, &Live::default(), 0).expect("opened letter");
        let (k7b, _) = crate::core::ui::letter::view(&camp, rec_id, camp.owner, 0).expect("k7b letter");
        assert_eq!(opened, k7b);
        let Body::Letter(paper) = &opened.body else { panic!("expected drawn Body::Letter") };
        let en_tr = english();
        let de_tr = german();
        for (lang_name, tr) in [("en", &en_tr as &dyn Fn(&str) -> Option<String>), ("de", &de_tr as &dyn Fn(&str) -> Option<String>)] {
            let lines: Vec<String> = paper
                .rows
                .iter()
                .filter_map(|r| match r {
                    Row::Text { text, .. } => Some(text.render(tr)),
                    _ => None,
                })
                .collect();
            assert!(!lines.is_empty());
            for line in &lines {
                assert!(!line.contains(".foundry_settlements."), "{lang_name} missing key: {line}");
            }
            assert!(lines.iter().any(|l| l.contains("Bram")), "{lang_name}: missing captive name in {lines:?}");
        }

        // Forged or expired record ids are refused (stay on Social tab).
        let owner = camp.owner;
        let forged = screens::apply_by(&mut camp, owner, screen(alda), &Click::ReadLetter { record: 99999 }, false, &|_, _, _| None);
        assert_eq!(forged, Some(screen(alda)));
        let until = camp.kidnapped[0].reveal.as_ref().unwrap().until;
        camp.kidnapped[0].hours = until;
        let expired = screens::apply_by(&mut camp, owner, screen(alda), &Click::ReadLetter { record: rec_id }, false, &|_, _, _| None);
        assert_eq!(expired, Some(screen(alda)));
    }

    #[test]
    fn spied_verdict_shown_on_social_tab_and_never_leaks_unspied() {
        let (mut camp, ids) = social_camp(&["Alda", "Bram"]);
        let alda = ids[0];
        let _rec_id = make_record(&mut camp, 1, 3);
        camp.kidnapped[0].hours = 48;
        camp.kidnapped[0].reveal = Some(Reveal {
            pos: [240, 64, 0],
            until: 48 + 9 * 24,
            named: true,
            guards: 2,
            built: false,
            sleeper: true,
            spied: false,
            read: false,
        });

        let (v0, _) = built(&camp, screen(alda), &Live::default());
        let t0 = texts_of(&v0);
        assert!(!t0.iter().any(|s| s.contains("turned") || s.contains("one of ours")), "unspied must not leak: {t0:?}");

        camp.kidnapped[0].reveal.as_mut().unwrap().spied = true;
        camp.kidnapped[0].reveal.as_mut().unwrap().sleeper = false;
        let (p1, _) = built(&camp, screen(alda), &Live::default());
        assert!(p1.rows.iter().any(|r| matches!(r, Row::Text { text, tone: Tone::Good } if en(text).contains("still one of ours"))));

        camp.kidnapped[0].reveal.as_mut().unwrap().sleeper = true;
        let (p2, _) = built(&camp, screen(alda), &Live::default());
        assert!(p2.rows.iter().any(|r| matches!(r, Row::Text { text, tone: Tone::Bad } if en(text).contains("has been turned"))));
        let v2 = build::view(&camp, screen(alda), camp.owner, &Live::default(), 0).unwrap().0;

        // Escorted/escaping home after rescue preserves spied verdict via flags.
        camp.kidnapped[0].reveal = None;
        camp.kidnapped[0].flags |= crate::core::kidnap::FLAG_SPIED | crate::core::kidnap::FLAG_SLEEPER;
        camp.kidnapped[0].state = CaptiveState::Escaping { arrives: 60, safe: true };
        let (p3, _) = built(&camp, screen(alda), &Live::default());
        assert!(p3.rows.iter().any(|r| matches!(r, Row::Text { text, tone: Tone::Bad } if en(text).contains("has been turned"))));

        // Both English and German verdict lines resolve and compose cleanly inside the Social tab.
        let en_tr = english();
        let de_tr = german();
        for (lang_name, tr) in [("en", &en_tr as &dyn Fn(&str) -> Option<String>), ("de", &de_tr as &dyn Fn(&str) -> Option<String>)] {
            for r in &p2.rows {
                if let Row::Text { text, .. } = r {
                    let s = text.render(tr);
                    assert!(!s.contains(".foundry_settlements."), "{lang_name} missing key: {s}");
                }
            }
            let f = compose(&v2, 0, &Env { measure: &measure, tr, pointer: [10.0, 185.0], pressed: None });
            assert!(!f.cmds.is_empty(), "{lang_name} composed empty");
        }
    }

    #[test]
    fn rescue_quest_button_needs_offer_and_right() {
        let (mut camp, ids) = social_camp(&["Alda", "Bram"]);
        let alda = ids[0];
        let rec_id = make_record(&mut camp, 1, 3);
        let friend = 0xF41E7D;
        camp.permissions.set_rank(friend, Rank::Friend);

        // No rescue quest yet: no AcceptRescueQuest button.
        let (_, t0) = built(&camp, screen(alda), &Live::default());
        assert!(row_of(&t0, &Click::AcceptRescueQuest { record: rec_id }).is_none());

        // Offered rescue quest: owner gets enabled button; Friend gets disabled button.
        camp.captive_clock = 10_000;
        camp.quests.push(captive_quests::CaptiveQuest {
            kind: captive_quests::QuestKind::Rescue,
            record: Some(rec_id),
            stranger: None,
            reveal: None,
            until: 58_000,
        });
        let (p_owner, t_owner) = built(&camp, screen(alda), &Live::default());
        let btn_idx = row_of(&t_owner, &Click::AcceptRescueQuest { record: rec_id }).expect("Accept button");
        let de_tr = german();
        match &p_owner.rows[btn_idx] {
            Row::Button { label, tip, enabled, .. } => {
                assert!(*enabled);
                assert_eq!(en(label), "Send scouts (48 h left)");
                assert_eq!(label.render(&de_tr), "Späher senden (48 Std.)");
                let tip = tip.as_ref().expect("tooltip");
                assert_eq!(en(tip), "Find Bram (80 silver, 8 bread)");
                assert_eq!(tip.render(&de_tr), "Bram suchen (80 Silber, 8 Brot)");
            }
            other => panic!("expected Button, got {other:?}"),
        }

        let (v_friend, t_friend) = build::view(&camp, screen(alda), friend, &Live::default(), 0).unwrap();
        let Body::Colonist(p_friend) = v_friend.body else { panic!("expected Colonist body") };
        let f_idx = row_of(&t_friend, &Click::AcceptRescueQuest { record: rec_id }).expect("Accept button for friend");
        assert!(matches!(p_friend.rows[f_idx], Row::Button { enabled: false, .. }));

        // Clicking as friend or with a forged id does not queue; clicking as owner queues once.
        let owner = camp.owner;
        screens::apply_by(&mut camp, friend, screen(alda), &Click::AcceptRescueQuest { record: rec_id }, false, &|_, _, _| None);
        screens::apply_by(&mut camp, owner, screen(alda), &Click::AcceptRescueQuest { record: 99999 }, false, &|_, _, _| None);
        assert!(camp.rt.captivity.quest_queue.is_empty());

        let click = build::resolve(&t_owner, Id::new(Act::PaperRow, btn_idx as u16)).expect("resolved click");
        assert_eq!(click, Click::AcceptRescueQuest { record: rec_id });
        screens::apply_by(&mut camp, owner, screen(alda), &click, false, &|_, _, _| None);
        assert_eq!(camp.rt.captivity.quest_queue, vec![("Bram".to_owned(), owner)]);

        // Once accepted, the button becomes a non-clickable scouts-searching row.
        camp.quest_state.rescue_accepted = true;
        camp.quests[0].until = 22_000;
        let (p_acc, t_acc) = built(&camp, screen(alda), &Live::default());
        assert!(row_of(&t_acc, &Click::AcceptRescueQuest { record: rec_id }).is_none());
        let scouts_row = p_acc
            .rows
            .iter()
            .position(|r| matches!(r, Row::Pair { left, right, .. } if en(left) == "Scouts searching" && en(right) == "12 h left"))
            .expect("scouts row");
        assert_eq!(t_acc.rows[scouts_row], Click::Nothing);

        // Once expired, no quest row or button is shown.
        camp.captive_clock = 22_000;
        let (p_exp, t_exp) = built(&camp, screen(alda), &Live::default());
        assert!(row_of(&t_exp, &Click::AcceptRescueQuest { record: rec_id }).is_none());
        assert!(!p_exp.rows.iter().any(|r| matches!(r, Row::Pair { left, .. } if en(left) == "Scouts searching")));
    }

    #[test]
    fn stranger_quest_row_hides_name_until_revealed() {
        let (mut camp, ids) = social_camp(&["Alda"]);
        let alda = ids[0];
        let stranger = captive_quests::StrangerCaptive { seed: 777, faction: 3 };
        let real_name = captive_quests::stranger_name(&camp, &stranger);
        camp.captive_clock = 2_000;
        camp.quests.push(captive_quests::CaptiveQuest {
            kind: captive_quests::QuestKind::Stranger,
            record: None,
            stranger: Some(stranger),
            reveal: Some(Reveal { pos: [240, 64, -180], until: 50, named: false, guards: 2, built: false, sleeper: false, spied: false, read: false }),
            until: 50_000,
        });

        // Unnamed: shows "Unknown captive" and coordinates, never leaking the stranger's real name.
        let (p0, t0) = built(&camp, screen(alda), &Live::default());
        let texts0 = texts_of(&p0);
        assert!(texts0.iter().any(|s| s == "Taken"), "{texts0:?}");
        assert!(!texts0.iter().any(|s| s.contains(&real_name)), "leaked {real_name} in {texts0:?}");
        let row0 = p0
            .rows
            .iter()
            .position(|r| matches!(r, Row::Pair { left, right, tone: Tone::Muted } if en(left) == "Unknown captive" && en(right) == "240 -180 (48 h left)"))
            .expect("unnamed stranger row");
        assert_eq!(t0.rows[row0], Click::Nothing);

        // Named (within 16 blocks): shows the real name and coordinates.
        camp.quests[0].reveal.as_mut().unwrap().named = true;
        let (p1, _) = built(&camp, screen(alda), &Live::default());
        assert!(p1.rows.iter().any(|r| matches!(r, Row::Pair { left, right, tone: Tone::Ink } if en(left) == real_name && en(right) == "240 -180 (48 h left)")));
    }
}
