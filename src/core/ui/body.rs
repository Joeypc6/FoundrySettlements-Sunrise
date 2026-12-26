//! The body sheet, the colonist's window (MineColonies' `citizen/main.xml`, `job.xml`, `happiness.xml`
//! and the citizen tabs): what the server shows for one colonist on each tab, and the click every row
//! of it stands for. Drawing is `compose::paper`.
//!
//! Tabs: overview (needs, health, the actions), the body (capacities and every part, fingers and
//! toes under their hand or foot, from `body_sheet::rows`), the operation bills with their reasons,
//! mood with its thoughts and memories, skills and work priorities, clothes, gear and rooms,
//! social (`social.rs`). Banish asks to be confirmed on a page the strip doesn't show.

use super::build::Targets;
use super::paper::{PartState, PaperView, Row, RowButton, Rows, Tone};
use super::registry::{self, Subject, TabCtx, TabDef, Window};
use super::view::{Body, Txt, View};
use crate::core::body::Flow;
use crate::core::camp::{Camp, Colonist, FULL, HUNGRY, STARVING};
use crate::core::garments::Preset;
use crate::core::hall::shown_priority;
use crate::core::operations::{chance_line, op_line, part_line};
use crate::core::permissions::Action;
use crate::core::screens::{Click, Live, Screen};
use crate::core::{ColonistId, Line, Reason, Slot, Work, body_sheet, people, short, titles};
use crate::line;

pub(super) fn member(x: &TabCtx) -> bool {
    x.camp.admits(x.viewer)
}

pub const OVERVIEW: TabDef = TabDef::rows(Window::Body, "foundry:body/overview", "main", "ui.foundry_settlements.body_tab_overview", 100, 17, |b, x| {
    if let Some(c) = x.colonist() {
        overview(b, c, x.live)
    }
})
.visible(member);
pub const BODY: TabDef = TabDef::rows(Window::Body, "foundry:body/body", "stats", "ui.foundry_settlements.body_tab_body", 200, 12, |b, x| {
    if let Some(c) = x.colonist() {
        body(b, c)
    }
})
.visible(member);
pub const ISSUES: TabDef = TabDef::rows(Window::Body, "foundry:body/issues", "info", "ui.foundry_settlements.body_tab_issues", 250, 13, |b, x| {
    if let Some(c) = x.colonist() {
        issues(b, c)
    }
})
.visible(member);
pub const OPERATIONS: TabDef = TabDef::rows(Window::Body, "foundry:body/operations", "requests", "ui.foundry_settlements.body_tab_operations", 300, 24, |b, x| {
    if let Some(c) = x.colonist() {
        operations(b, c, x.live)
    }
})
.visible(member);
pub const MOOD: TabDef = TabDef::rows(Window::Body, "foundry:body/mood", "happiness", "ui.foundry_settlements.body_tab_mood", 400, 13, |b, x| {
    if let Some(c) = x.colonist() {
        mood(b, c)
    }
})
.visible(member);
pub const SKILLS: TabDef = TabDef::rows(Window::Body, "foundry:body/skills", "workers", "ui.foundry_settlements.body_tab_skills", 500, 13, |b, x| {
    if let Some(c) = x.colonist() {
        skills(b, c)
    }
})
.visible(member);
pub const GEAR: TabDef = TabDef::rows(Window::Body, "foundry:body/gear", "inventory", "ui.foundry_settlements.body_tab_gear", 600, 17, |b, x| {
    if let Some(c) = x.colonist() {
        gear(b, c, x.live)
    }
})
.visible(member);
pub const INVENTORY: TabDef = TabDef::rows(Window::Body, "foundry:body/inventory", "inventory", "ui.foundry_settlements.body_tab_inventory", 650, 20, |b, x| {
    if let Some(c) = x.colonist() {
        inventory(b, c, x.live)
    }
})
.visible(member);
pub const CONFIRM: TabDef = TabDef::rows(Window::Body, "foundry:body/banish_confirm", "main", "ui.foundry_settlements.body_banish", u16::MAX, 17, |b, x| {
    if let Some(c) = x.colonist() {
        confirm(b, c)
    }
})
.hidden();

/// The screen of the body sheet at `tab`.
pub fn open(id: ColonistId, tab: &TabDef) -> Screen {
    Screen::ColonistTab(id, registry::slot(tab))
}

/// The window for `screen` if it is a body sheet (`None` for another screen or a colonist who is gone).
pub fn view(camp: &Camp, screen: Screen, viewer: u128, live: &Live, scroll: u16) -> Option<(View, Targets)> {
    let (id, slot) = match screen {
        Screen::Colonist(id) => (id, 0),
        Screen::ColonistTab(id, slot) => (id, slot),
        Screen::Tab { window: Window::Body, target, tab_id } => (ColonistId(target), registry::slot_of_id(Window::Body, tab_id)?),
        _ => return None,
    };
    let c = camp.colonists.iter().find(|c| c.id == id)?;
    if !camp.admits(viewer) {
        return Some(readonly_card(camp, c, screen, scroll));
    }
    let (tab, row_h, mut b) = registry::page(Window::Body, slot, &TabCtx { camp, viewer, live, subject: Subject::Colonist(c) })?;
    let mut heading = crate::core::hall::Txt::from(line!("screen.foundry_settlements.colonist_title", "%s - level %s", "", c.level()));
    heading.args[0] = camp.shown_name(c);
    let title = Txt::from(&heading);
    let role: Line = c.hired.map_or_else(|| line!("message.foundry_settlements.colonist_cap", "Colonist"), |w| w.title_line());
    let sub = Txt::from(line!("screen.foundry_settlements.sheet_role_mood", "%s - %s", role, people::mood_line(c.mood)));
    let rows = std::mem::take(&mut b.rows);
    let clicks = std::mem::take(&mut b.clicks);
    let paper = PaperView { offer_base: 0, tab, title: title.clone(), sub, row_h, rows, back: true };
    let view = View { title, scroll, manage: camp.can(viewer, Action::ManageHuts), edit_perms: camp.can(viewer, Action::EditPermissions), hidden_tabs: 0, extra_tabs: Vec::new(), body: Body::Colonist(paper) };
    Some((view, super::paper::targets(screen, clicks)))
}

fn lit(s: impl Into<String>) -> Txt {
    Txt::lit(s)
}

fn inventory(b: &mut Rows, c: &Colonist, live: &Live) {
    b.push(Row::Header(Txt::key("ui.foundry_settlements.body_gear")));
    let equipped = live.gear.iter().find(|(id, _)| *id == c.id).map(|(_, gear)| gear.as_slice()).unwrap_or_default();
    for slot in [Slot::MainHand, Slot::OffHand, Slot::Head, Slot::Chest, Slot::Legs, Slot::Feet] {
        let label = Txt::from(crate::core::screens::slot_line(slot));
        if let Some((_, item)) = equipped.iter().find(|(s, _)| *s == slot) {
            b.push(Row::Goods { icon: item.clone(), title: lit(item), sub: lit(""), value: label, tone: Tone::Ink, buttons: vec![], tip: None });
        } else {
            b.push(Row::Pair { left: label, right: Txt::key("ui.foundry_settlements.inventory_empty"), tone: Tone::Muted });
        }
    }
    let stacks = live.inventory.iter().find(|(id, _)| *id == c.id).map(|(_, stacks)| stacks.as_slice()).unwrap_or_default();
    let snapshots = live.cargo_snapshots.iter().find(|(id, _)| *id == c.id).map(|(_, snapshots)| snapshots.as_slice()).unwrap_or_default();
    for slot in 0..15 {
        if let Some((item, count)) = stacks.get(slot) {
            let snapshot = snapshots.get(slot).and_then(|s| s.clone());
            let may_take = b.camp.admits(b.viewer) && b.camp.can(b.viewer, Action::TossItem);
            let buttons = if may_take {
                let button = |key: &str, right| RowButton { label: Txt::key(key), tip: None, right, enabled: snapshot.is_some(), marked: false };
                vec![button("perm.action.toss_item", false), button("ui.foundry_settlements.inventory_hand_over", true)]
            } else {
                vec![]
            };
            let row = Row::Goods { icon: item.clone(), title: lit(item), sub: lit(""), value: lit(format!("{}: x{}", slot + 1, count)), tone: Tone::Ink, buttons, tip: None };
            if let Some(snapshot) = snapshot.filter(|_| may_take) {
                b.act(row, Click::CargoDrop { id: c.id, slot, snapshot, hand_over: false });
            } else { b.push(row); }
        } else {
            b.push(Row::Pair { left: lit(format!("{}", slot + 1)), right: Txt::key("ui.foundry_settlements.inventory_empty"), tone: Tone::Muted });
        }
    }
    if stacks.len() > 15 {
        b.push(Row::Header(Txt::key("ui.foundry_settlements.inventory_overflow")));
        for (item, count) in &stacks[15..] {
            b.push(Row::Goods { icon: item.clone(), title: lit(item), sub: lit(""), value: lit(format!("x{count}")), tone: Tone::Ink, buttons: vec![], tip: None });
        }
    }
}

#[cfg(test)]
mod inventory_tests {
    use super::*;
    use crate::core::ui::paper_tests::{built, camp, en};

    #[test]
    fn inventory_is_ordered_read_only_and_separates_overflow() {
        let (camp, _, id) = camp();
        let screen = open(id, &INVENTORY);
        let (empty, targets) = built(&camp, screen, &Live::default());
        assert_eq!(empty.rows.len(), 22);
        assert!(matches!(empty.rows[0], Row::Header(_)));
        assert!(empty.rows[1..].iter().all(|row| matches!(row, Row::Pair { .. })));
        for (row, slot) in empty.rows[1..7].iter().zip([Slot::MainHand, Slot::OffHand, Slot::Head, Slot::Chest, Slot::Legs, Slot::Feet]) {
            assert!(matches!(row, Row::Pair { left, right, .. } if *left == Txt::from(crate::core::screens::slot_line(slot)) && *right == Txt::key("ui.foundry_settlements.inventory_empty")));
        }
        assert!(targets.rows.iter().all(|click| *click == Click::Nothing));

        let mut stacks = vec![("minecraft:stone".to_owned(), 64); 15];
        stacks[1] = ("example:widget".to_owned(), 7);
        stacks.push(("minecraft:diamond".to_owned(), 3));
        let live = Live { inventory: vec![(id, stacks)], ..Default::default() };
        let (paper, targets) = built(&camp, screen, &live);
        assert!(matches!(&paper.rows[8], Row::Goods { icon, value, .. } if icon == "example:widget" && en(value) == "2: x7"));
        assert!(matches!(&paper.rows[8], Row::Goods { buttons, .. } if buttons.len() == 2 && buttons.iter().all(|b| !b.enabled)));
        assert!(matches!(&paper.rows[22], Row::Header(text) if en(text) == "Retained legacy overflow"));
        assert!(matches!(&paper.rows[23], Row::Goods { icon, value, buttons, .. } if icon == "minecraft:diamond" && en(value) == "x3" && buttons.is_empty()));
        assert!(targets.rows.iter().all(|click| *click == Click::Nothing));
        let (outside, _) = view(&camp, screen, 999, &live, 0).unwrap();
        assert!(matches!(outside.body, Body::Colonist(ref page) if page.tab == super::super::sheet::NO_TAB));
    }

    #[test]
    fn inventory_drop_targets_the_exact_offered_stack() {
        let (camp, _, id) = camp();
        let screen = open(id, &INVENTORY);
        let live = Live {
            inventory: vec![(id, vec![("minecraft:stone".into(), 4)])],
            cargo_snapshots: vec![(id, vec![Some(vec![1, 2, 3])])],
            ..Default::default()
        };
        let (paper, targets) = built(&camp, screen, &live);
        assert!(matches!(&paper.rows[7], Row::Goods { buttons, .. } if buttons.len() == 2 && !buttons[0].right && buttons[1].right && buttons.iter().all(|b| b.enabled)));
        assert_eq!(targets.rows[7], Click::CargoDrop { id, slot: 0, snapshot: vec![1, 2, 3], hand_over: false });
        let (mut sent, _) = view(&camp, screen, camp.owner, &live, 0).unwrap();
        let Body::Colonist(ref mut page) = sent.body else { panic!("colonist page") };
        page.offer_base = 5000;
        let received = super::super::view::View::decode(&sent.encode()).unwrap();
        let env = super::super::compose::Env { measure: &|s| s.len() as f32 * 6.0, tr: &|_| None, pointer: [0.0, 0.0], pressed: None };
        let frame = super::super::compose::compose_at(&received, 7, 0, &env);
        for right in [false, true] {
            assert!(frame.hits.iter().any(|hit| matches!(hit.target, super::super::compose::Target::Send(button) if button.act == super::super::ids::Act::CargoOffer && button.right == right && ((u32::from(button.scroll) << 12) | u32::from(button.row)) == 5007)));
        }

        let mut invited = camp.clone();
        invited.permissions.set_rank(999, crate::core::permissions::Rank::Friend);
        let (_, targets) = view(&invited, screen, 999, &live, 0).unwrap();
        assert!(matches!(targets.rows[7], Click::CargoDrop { .. }));

        let (outside, targets) = view(&camp, screen, 999, &live, 0).unwrap();
        assert!(targets.rows.iter().all(|click| *click == Click::Nothing));
        assert!(matches!(outside.body, Body::Colonist(_)));
    }

    #[test]
    fn equipment_slots_are_ordered_and_separate_from_cargo() {
        let (camp, _, id) = camp();
        let gear = [
            (Slot::Feet, "minecraft:iron_boots"),
            (Slot::OffHand, "minecraft:shield"),
            (Slot::Chest, "minecraft:iron_chestplate"),
            (Slot::MainHand, "minecraft:iron_sword"),
            (Slot::Legs, "minecraft:iron_leggings"),
            (Slot::Head, "minecraft:iron_helmet"),
        ];
        let live = Live {
            gear: vec![(id, gear.into_iter().map(|(slot, item)| (slot, item.to_owned())).collect())],
            inventory: vec![(id, vec![("minecraft:stone".into(), 64); 15])],
            ..Default::default()
        };
        let (paper, targets) = built(&camp, open(id, &INVENTORY), &live);
        let expected = ["minecraft:iron_sword", "minecraft:shield", "minecraft:iron_helmet", "minecraft:iron_chestplate", "minecraft:iron_leggings", "minecraft:iron_boots"];
        for (row, item) in paper.rows[1..7].iter().zip(expected) {
            assert!(matches!(row, Row::Goods { icon, .. } if icon == item));
        }
        assert_eq!(paper.rows.len(), 22);
        assert!(paper.rows[7..].iter().all(|row| matches!(row, Row::Goods { icon, .. } if icon == "minecraft:stone")));
        assert!(targets.rows.iter().all(|click| *click == Click::Nothing));
    }
}

fn pct(v: f32) -> u8 {
    (v * 100.0).round().clamp(0.0, 100.0) as u8
}

fn meter(key: &str, value: Txt, share: f32) -> Row {
    let p = pct(share);
    Row::Meter { label: Txt::key(key), value, pct: p, tone: Tone::of_share(p) }
}

fn readonly_card(camp: &Camp, c: &Colonist, screen: Screen, scroll: u16) -> (View, Targets) {
    let role: Line = c.hired.map_or_else(|| line!("message.foundry_settlements.colonist_cap", "Colonist"), |w| w.title_line());
    let title = Txt::from(&camp.shown_name(c));
    let sub = Txt::from(line!("screen.foundry_settlements.colonist_card_sub", "%s - %s", &camp.name, role.clone()));
    let mut b = Rows::new(camp, 0);
    b.push(Row::pair(Txt::key("ui.foundry_settlements.card_colony"), lit(&camp.name)));
    b.push(Row::pair(Txt::key("ui.foundry_settlements.card_job"), Txt::from(role)));
    b.push(Row::pair(Txt::key("ui.foundry_settlements.body_mood"), Txt::from(people::mood_line(c.mood))));
    b.push(Row::text(Txt::from(crate::core::screens::doing(c)), Tone::Muted));
    b.push(Row::text(Txt::key("ui.foundry_settlements.card_readonly"), Tone::Muted));
    let paper = PaperView { offer_base: 0, tab: super::sheet::NO_TAB, title: title.clone(), sub, row_h: 17, rows: b.rows, back: false };
    let view = View { title, scroll, manage: false, edit_perms: false, hidden_tabs: 0, extra_tabs: Vec::new(), body: Body::Colonist(paper) };
    (view, super::paper::targets(screen, b.clicks))
}

fn push_mood_meter(b: &mut Rows, c: &Colonist) {
    let share = (c.mood as f32 + 100.0) / 200.0;
    let value = Txt::Template { en: "%s (%s)".into(), args: vec![Txt::from(people::mood_line(c.mood)), Txt::signed(&format!("{:+}", c.mood))] };
    b.push(meter("ui.foundry_settlements.body_mood", value, share));
    let now = b.camp.rt.last_tick.unwrap_or(0);
    if let Some(x) = c.inspiration.filter(|x| now < x.until) {
        let text = line!("ui.foundry_settlements.body_inspired", "Inspired: %s (%s hours left)", x.kind.line(), x.hours_left(now));
        b.push(Row::Hint { text: Txt::from(text), tip: Txt::from(x.kind.desc_line()) });
    }
}

fn push_titles(b: &mut Rows, c: &Colonist) {
    let data = titles::data();
    let day = b.camp.rt.last_tick.unwrap_or(0) / 24_000;
    let earned = titles::earned_titles(&data, &c.title_progress, day);
    if !earned.is_empty() {
        b.push(Row::Header(Txt::key("ui.foundry_settlements.body_titles")));
        for title in earned {
            b.push(Row::text(Txt::key(&title.lang_key), Tone::Good));
        }
    }
}

fn push_traits(b: &mut Rows, c: &Colonist) {
    if !c.traits.is_empty() || !c.perks.is_empty() {
        b.push(Row::Header(Txt::key("ui.foundry_settlements.body_traits")));
        for t in &c.traits {
            b.push(Row::Hint { text: Txt::from(t.name_line()), tip: Txt::from(t.desc_line()) });
        }
        for k in &c.perks {
            b.push(Row::text(Txt::from(people::perk_line(k)), Tone::Good));
        }
    }
}

fn overview(b: &mut Rows, c: &Colonist, live: &Live) {
    let camp = b.camp;
    b.push(Row::text(Txt::from(crate::core::screens::doing(c)), Tone::Ink));
    let health = live.health.iter().find(|h| h.0 == c.id).map(|h| (h.1, h.2)).or(c.health);
    if let Some((h, m)) = health {
        let share = h / m.max(1.0);
        b.push(meter("ui.foundry_settlements.body_health", Txt::ratio(format!("{h:.0}"), format!("{m:.0}")), share));
    }
    push_mood_meter(b, c);
    b.push(meter("ui.foundry_settlements.body_food", lit(format!("{:.0}%", c.hunger / FULL * 100.0)), c.hunger / FULL));
    b.push(meter("ui.foundry_settlements.body_rest", lit(format!("{:.0}%", c.rest / FULL * 100.0)), c.rest / FULL));
    b.push(Row::text(Txt::from(crate::core::recreation::need_line(c)), Tone::Muted));
    for l in crate::core::body_sheet::lines(camp, c).into_iter().chain(crate::core::exposure::lines(c)) {
        // The temperature (or comfort range) and "no untended wounds" are facts, not alarms.
        let calm = matches!(l.key, "screen.foundry_settlements.temp_line" | "screen.foundry_settlements.comfort_line") || (l.key == "screen.foundry_settlements.untended_line" && c.body.untended_wounds() == 0);
        b.push(Row::text(Txt::from(l), if calm { Tone::Muted } else { Tone::Bad }));
    }
    if let Some(stage) = c.poison.as_ref().and_then(|p| crate::core::poison::stage(p, camp.rt.last_tick.unwrap_or(0))) {
        b.push(Row::text(Txt::from(line!("screen.foundry_settlements.food_poisoning", "Food poisoning (%s)", stage.line())), Tone::Bad));
    }
    push_titles(b, c);
    b.push(Row::Pair { left: Txt::key("ui.foundry_settlements.person_age"), right: lit(c.age(camp.rt.last_tick.unwrap_or(0)).to_string()), tone: Tone::Muted });
    super::person::push_past(b, &c.backstory);
    push_traits(b, c);
    b.button(None, Txt::key("screen.foundry_settlements.operations_button"), Some(Txt::from(line!("screen.foundry_settlements.operations_lore", "Order surgery: remove, install or replace parts"))), Click::Open(Screen::Operations(c.id)), true, false);
    b.button(None, Txt::key("ui.foundry_settlements.body_banish"), Some(Txt::key("ui.foundry_settlements.body_banish_tip")), Click::Open(open(c.id, &CONFIRM)), c.prisoner.is_none() && b.allowed(&Click::Banish { id: c.id }), false);
}

fn body(b: &mut Rows, c: &Colonist) {
    super::medicine::colonist_rows(b, c);
    super::tonics::colonist_rows(b, c);
    let caps = c.body.capacities();
    b.push(Row::Header(Txt::key("ui.foundry_settlements.body_capacities")));
    for (key, v) in [
        ("ui.foundry_settlements.cap_consciousness", caps.consciousness),
        ("ui.foundry_settlements.cap_moving", caps.moving),
        ("ui.foundry_settlements.cap_manipulation", caps.manipulation),
        ("ui.foundry_settlements.cap_sight", caps.sight),
        ("ui.foundry_settlements.cap_hearing", caps.hearing),
        ("ui.foundry_settlements.cap_breathing", caps.breathing),
        ("ui.foundry_settlements.cap_blood_pumping", caps.blood_pumping),
        ("ui.foundry_settlements.cap_filtration", caps.filtration),
    ] {
        b.push(meter(key, lit(format!("{}%", pct(v))), v));
    }
    b.push(meter("ui.foundry_settlements.body_blood", lit(format!("{}%", pct(c.body.blood))), c.body.blood));
    let stage = c.body.blood_loss();
    let tone = if stage.is_some() { Tone::Bad } else { Tone::Muted };
    b.push(Row::Pair { left: Txt::key("ui.foundry_settlements.body_blood_loss"), right: Txt::from(body_sheet::stage_line(stage)), tone });
    let tone = if c.body.bleed_rate() > 0.0 { Tone::Bad } else { Tone::Muted };
    b.push(Row::Pair { left: Txt::key("ui.foundry_settlements.body_bleeding"), right: Txt::from(body_sheet::bleeding_line(&c.body)), tone });
    let tone = if c.body.pain() > 0.0 { Tone::Bad } else { Tone::Muted };
    b.push(Row::Pair { left: Txt::key("ui.foundry_settlements.body_pain"), right: Txt::from(body_sheet::pain_level_line(&c.body)), tone });
    if c.body.dosed_left > 0.0 {
        let left = line!("ui.foundry_settlements.dose_hours", "%s h left", format!("{:.0}", c.body.dosed_left.ceil()));
        b.push(Row::Pair { left: Txt::key("ui.foundry_settlements.dose_protected"), right: Txt::from(left), tone: Tone::Muted });
    }
    let illnesses = body_sheet::illnesses(b.camp, c);
    if !illnesses.is_empty() {
        b.push(Row::Header(Txt::key("ui.foundry_settlements.body_illnesses")));
        if let Some(d) = c.body.disease {
            let (severity, immunity) = (pct(d.severity), pct(d.immunity));
            let losing = d.severity > d.immunity;
            b.push(Row::Meter { label: Txt::key("ui.foundry_settlements.disease_severity"), value: lit(format!("{severity}%")), pct: severity, tone: if losing { Tone::Bad } else { Tone::Ink } });
            b.push(Row::Meter { label: Txt::key("ui.foundry_settlements.disease_immunity"), value: lit(format!("{immunity}%")), pct: immunity, tone: if losing { Tone::Ink } else { Tone::Good } });
        }
        for (name, affects) in illnesses {
            b.push(Row::Pair { left: Txt::from(name), right: Txt::from(affects), tone: Tone::Bad });
        }
    }
    let wounds = body_sheet::wounds_detailed(&c.body);
    if !wounds.is_empty() {
        b.push(Row::Header(Txt::key("ui.foundry_settlements.body_wounds")));
        for (name, flow, state, affects) in wounds {
            let tone = match flow {
                Flow::Bleeding => Tone::Bad,
                Flow::Clotting => Tone::Ink,
                _ => Tone::Muted,
            };
            b.push(Row::Pair { left: Txt::from(name), right: Txt::from(state), tone });
            if let Some(cap) = affects {
                b.push(Row::Pair { left: Txt::key("ui.foundry_settlements.body_affects"), right: Txt::from(cap), tone: Tone::Muted });
            }
        }
    }
    let rows = body_sheet::rows(&c.body);
    let altered: Vec<_> = rows.iter().filter(|r| r.missing || r.fitted.is_some()).collect();
    if !altered.is_empty() {
        b.push(Row::Header(Txt::key("ui.foundry_settlements.body_altered")));
        for r in altered {
            let detail = if r.missing {
                line!("ui.foundry_settlements.body_part_missing", "Missing")
            } else {
                let item = short(r.fitted.as_deref().unwrap_or("")).replace('_', " ");
                line!("ui.foundry_settlements.body_part_fitted", "Fitted: %s", item)
            };
            let right = match body_sheet::part_affects(r.part.kind) {
                Some(cap) => line!("screen.foundry_settlements.flow_affects", "%s (%s)", detail, cap),
                None => detail,
            };
            let tone = if r.missing { Tone::Bad } else { Tone::Ink };
            b.push(Row::Pair { left: Txt::from(r.label()), right: Txt::from(right), tone });
        }
    }
    b.push(Row::Header(Txt::key("ui.foundry_settlements.body_parts")));
    for r in rows {
        let state = if r.missing {
            PartState::Missing
        } else if r.fitted.is_some() {
            PartState::Fitted
        } else {
            PartState::Natural
        };
        let note = r
            .fitted
            .as_deref()
            .map(|i| lit(short(i).replace('_', " ")))
            .or_else(|| (r.scar > 0.005).then(|| Txt::from(line!("ui.foundry_settlements.body_part_scarred", "Scarred %s%%", format!("{:.0}", r.scar * 100.0)))));
        let row = Row::Part { label: Txt::from(r.label()), depth: r.depth, pct: pct(r.hp), state, note, act: true };
        b.act(row, Click::Open(Screen::OperationPart(c.id, r.part)));
    }
}

fn issues(b: &mut Rows, c: &Colonist) {
    let camp = b.camp;
    if c.hunger <= STARVING {
        b.push(Row::Pair { left: Txt::key("ui.foundry_settlements.issue_starving"), right: lit(format!("{:.0}%", c.hunger / FULL * 100.0)), tone: Tone::Bad });
    } else if c.hunger <= HUNGRY {
        b.push(Row::Pair { left: Txt::key("ui.foundry_settlements.issue_hungry"), right: lit(format!("{:.0}%", c.hunger / FULL * 100.0)), tone: Tone::Bad });
    }
    if c.rest <= STARVING {
        b.push(Row::Pair { left: Txt::key("ui.foundry_settlements.issue_exhausted"), right: lit(format!("{:.0}%", c.rest / FULL * 100.0)), tone: Tone::Bad });
    } else if c.rest <= HUNGRY {
        b.push(Row::Pair { left: Txt::key("ui.foundry_settlements.issue_tired"), right: lit(format!("{:.0}%", c.rest / FULL * 100.0)), tone: Tone::Bad });
    }
    if c.recreation.breakdown.is_some() {
        b.push(Row::text(Txt::key("ui.foundry_settlements.issue_recreation_breakdown"), Tone::Bad));
    } else if c.recreation.level < crate::core::recreation::SEEK {
        b.push(Row::Pair { left: Txt::key("ui.foundry_settlements.issue_low_recreation"), right: lit(format!("{:.0}%", c.recreation.level / FULL * 100.0)), tone: Tone::Ink });
    }
    if c.prisoner.is_none() && c.bed.is_none() {
        b.push(Row::text(Txt::key("ui.foundry_settlements.issue_no_bed"), Tone::Bad));
    }
    if c.burning.is_some() {
        b.push(Row::text(Txt::key("ui.foundry_settlements.issue_on_fire"), Tone::Bad));
    }
    if c.body.bleed_rate() > 0.0 {
        b.push(Row::Pair { left: Txt::key("ui.foundry_settlements.body_bleeding"), right: Txt::from(body_sheet::bleeding_line(&c.body)), tone: Tone::Bad });
    }
    if let Some(stage) = c.body.blood_loss() {
        b.push(Row::Pair { left: Txt::key("ui.foundry_settlements.body_blood_loss"), right: Txt::from(body_sheet::stage_line(Some(stage))), tone: Tone::Bad });
    }
    let untended = c.body.untended_wounds();
    if untended > 0 {
        b.push(Row::text(Txt::from(line!("screen.foundry_settlements.untended_line", "Untended wounds: %s", untended.to_string())), Tone::Bad));
    } else if !c.body.is_unhurt() {
        b.push(Row::text(Txt::key("ui.foundry_settlements.issue_injured"), Tone::Bad));
    }
    if c.body.pain() > 0.0 {
        b.push(Row::Pair { left: Txt::key("ui.foundry_settlements.body_pain"), right: Txt::from(body_sheet::pain_level_line(&c.body)), tone: Tone::Bad });
    }
    for (name, affects) in body_sheet::illnesses(camp, c) {
        b.push(Row::Pair { left: Txt::from(name), right: Txt::from(affects), tone: Tone::Bad });
    }
    let mut break_flagged = false;
    if let Some(active) = &c.mind.active {
        break_flagged = true;
        b.push(Row::Pair { left: Txt::key("ui.foundry_settlements.issue_mental_break"), right: Txt::from(active.kind.line()), tone: Tone::Bad });
    } else if let Some(tier) = crate::core::mind::tier_for(c.mood, crate::core::mind::thresholds(&c.traits)) {
        break_flagged = true;
        let level = match tier {
            crate::core::mind::Tier::Minor => "ui.foundry_settlements.issue_break_minor",
            crate::core::mind::Tier::Major => "ui.foundry_settlements.issue_break_major",
            crate::core::mind::Tier::Extreme => "ui.foundry_settlements.issue_break_extreme",
        };
        b.push(Row::Pair { left: Txt::key("ui.foundry_settlements.issue_break_risk"), right: Txt::key(level), tone: Tone::Bad });
    }
    let neg: Vec<_> = c.mood_lines(camp.rt.last_tick.unwrap_or(0)).into_iter().filter(|(_, v)| *v < 0).collect();
    if !neg.is_empty() {
        b.push(Row::Header(Txt::key("ui.foundry_settlements.issues_unhappy_because")));
        for (what, v) in neg {
            b.push(Row::Pair { left: Txt::from(what), right: Txt::signed(&format!("{v:+}")), tone: Tone::Bad });
        }
    } else if c.mood < 0 && !break_flagged {
        let value = Txt::Template { en: "%s (%s)".into(), args: vec![Txt::from(people::mood_line(c.mood)), Txt::signed(&format!("{:+}", c.mood))] };
        b.push(Row::Pair { left: Txt::key("ui.foundry_settlements.issue_unhappy"), right: value, tone: Tone::Bad });
    }
    if b.rows.is_empty() {
        b.push(Row::text(Txt::key("ui.foundry_settlements.issues_none"), Tone::Muted));
    }
}

fn operations(b: &mut Rows, c: &Colonist, live: &Live) {
    let camp = b.camp;
    b.push(Row::text(Txt::from(line!("operations.foundry_settlements.bills_count", "Operations ordered: %s/%s", c.ops.len().to_string(), crate::core::surgery::MAX_BILLS.to_string())), Tone::Ink));
    b.push(Row::text(Txt::key("ui.foundry_settlements.body_bill_hint"), Tone::Muted));
    for bill in &c.ops {
        let title = Txt::from(line!("operations.foundry_settlements.bill", "%s %s", op_line(bill.op), part_line(bill.part)));
        let chance = Txt::from(chance_line(camp.predicted_chance(c.id, bill.part, bill.op, bill.item.as_deref(), &live.stock)));
        // Why it waits: the part isn't to be had ("Missing part", "Part rotten") or no doctor is free.
        let gap = camp.rt.op_gaps.get(&(c.id.0, bill.id)).map(|g| Txt::from(g.line()));
        let with = bill.item.as_ref().map(|i| Txt::from(line!("operations.foundry_settlements.bill_item", "With: %s", Line::lit(short(i).replace('_', " ")))));
        let tone = if gap.is_some() { Tone::Bad } else { Tone::Muted };
        let mut parts = vec![chance];
        parts.extend(with);
        parts.extend(gap);
        let sub = Txt::Template { en: vec!["%s"; parts.len()].join(" - "), args: parts };
        let click = Click::Op(crate::core::operations::OpClick::Bill { id: c.id, bill: bill.id });
        let act = b.allowed(&click);
        b.act(Row::Item { title, sub, tone, act }, click);
    }
    if c.ops.is_empty() {
        b.push(Row::text(Txt::key("ui.foundry_settlements.body_no_bills"), Tone::Muted));
    }
    b.button(None, Txt::key("screen.foundry_settlements.operations_button"), Some(Txt::from(line!("screen.foundry_settlements.operations_lore", "Order surgery: remove, install or replace parts"))), Click::Open(Screen::Operations(c.id)), true, false);
}

fn mood(b: &mut Rows, c: &Colonist) {
    let camp = b.camp;
    push_mood_meter(b, c);
    b.push(Row::Header(Txt::key("ui.foundry_settlements.body_thoughts")));
    let thoughts = c.mood_lines(camp.rt.last_tick.unwrap_or(0));
    for (what, v) in &thoughts {
        b.push(Row::Pair { left: Txt::from(what), right: Txt::signed(&format!("{v:+}")), tone: if *v < 0 { Tone::Bad } else { Tone::Good } });
    }
    if thoughts.is_empty() {
        b.push(Row::text(Txt::key("ui.foundry_settlements.body_no_thoughts"), Tone::Muted));
    }
    push_traits(b, c);
    b.push(Row::Header(Txt::key("screen.foundry_settlements.memories")));
    let mem: Vec<Line> = c.memory.recent.iter().rev().take(8).map(|e| e.kind.describe()).collect();
    for l in &mem {
        b.push(Row::text(Txt::from(l), Tone::Ink));
    }
    if mem.is_empty() {
        b.push(Row::text(Txt::key("screen.foundry_settlements.no_memories"), Tone::Muted));
    }
    journal(b, c);
}

/// REL5: the milestones, newest first.
fn journal(b: &mut Rows, c: &Colonist) {
    if c.journal.entries.is_empty() {
        return;
    }
    b.push(Row::Header(Txt::key("screen.foundry_settlements.journal")));
    for e in c.journal.shown() {
        let what = Txt::from(e.what.line());
        b.push(Row::text(Txt::Key { key: "ui.foundry_settlements.event_line".into(), args: vec![Txt::lit(e.day().to_string()), what] }, Tone::Ink));
    }
}

fn skills(b: &mut Rows, c: &Colonist) {
    let hint = if b.camp.simple_work { "ui.foundry_settlements.body_skills_hint_simple" } else { "ui.foundry_settlements.body_skills_hint" };
    b.push(Row::text(Txt::key(hint), Tone::Muted));
    if c.child_until.is_some() {
        b.push(Row::text(Txt::key("ui.foundry_settlements.work_child"), Tone::Muted));
    } else if let Some(w) = c.hired {
        let job = Txt::from(w.title_line());
        b.push(Row::text(Txt::Key { key: "ui.foundry_settlements.work_hired_as".into(), args: vec![job] }, Tone::Muted));
    }
    if let Some(line) = c.backstory.incapable_line() {
        b.push(Row::text(Txt::from(line), Tone::Bad));
    }
    for w in Work::ALL {
        let click = Click::Priority { id: c.id, work: w };
        let why = if !b.allowed(&click) {
            Some(Txt::key("ui.foundry_settlements.no_rights"))
        } else {
            c.ruled_out_by(w).map(|title| Txt::Key { key: "ui.foundry_settlements.work_cant_story".into(), args: vec![Txt::from(title)] })
        };
        let row = Row::Skill { name: Txt::from(w.title_line()), level: c.skill(w).min(255) as u8, prio: shown_priority(c, w), xp: c.xp.0[w.index()], act: why.is_none(), passion: c.passions.get(w), why };
        b.act(row, click);
    }
}

/// The picker's policies: preset, name key, tooltip key.
const OUTFITS: [(Preset, &str, &str); 3] = [
    (Preset::Anything, "ui.foundry_settlements.outfit_anything", "ui.foundry_settlements.outfit_anything_tip"),
    (Preset::Worker, "ui.foundry_settlements.outfit_worker", "ui.foundry_settlements.outfit_worker_tip"),
    (Preset::Soldier, "ui.foundry_settlements.outfit_soldier", "ui.foundry_settlements.outfit_soldier_tip"),
];

fn gear(b: &mut Rows, c: &Colonist, live: &Live) {
    let camp = b.camp;
    // The outfit picker: one row per policy, the colonist's own one marked.
    b.push(Row::Header(Txt::key("ui.foundry_settlements.body_outfit")));
    for (preset, name, tip) in OUTFITS {
        let chosen = c.outfit.preset == preset;
        let label = Txt::key(if chosen { "ui.foundry_settlements.outfit_chosen" } else { "ui.foundry_settlements.outfit_choose" });
        b.button(Some(Txt::key(name)), label, Some(Txt::key(tip)), Click::Outfit { id: c.id, preset }, !chosen, chosen);
    }
    b.push(Row::Header(Txt::key("ui.foundry_settlements.body_worn")));
    for g in c.apparel.worn() {
        let state = line!("screen.foundry_settlements.garment_state", "Condition %s%%, %s", format!("{:.0}", g.health() * 100.0), g.quality.name());
        let tone = if g.worn_out() || g.tainted { Tone::Bad } else { Tone::Ink };
        b.push(Row::Pair { left: lit(g.name()), right: Txt::from(state), tone });
    }
    if c.apparel.worn().is_empty() {
        b.push(Row::text(Txt::key("ui.foundry_settlements.body_no_clothes"), Tone::Muted));
    }
    b.push(Row::Header(Txt::key("ui.foundry_settlements.body_gear")));
    let equipped = live.gear.iter().find(|g| g.0 == c.id).map(|g| g.1.as_slice()).unwrap_or(&[]);
    for slot in [Slot::Head, Slot::Chest, Slot::Legs, Slot::Feet, Slot::MainHand] {
        let slot_label = if slot == Slot::MainHand {
            Txt::key("ui.foundry_settlements.gear_weapon")
        } else {
            Txt::from(crate::core::screens::slot_line(slot))
        };
        let (item_txt, label, tip) = match equipped.iter().find(|(s, _)| *s == slot).map(|(_, id)| id.as_str()) {
            Some(id) => (
                lit(short(id).replace('_', " ")),
                Txt::key("ui.foundry_settlements.gear_take"),
                Txt::key("ui.foundry_settlements.gear_take_tip"),
            ),
            None => (
                Txt::key("ui.foundry_settlements.gear_empty"),
                Txt::key("ui.foundry_settlements.gear_give"),
                Txt::key("ui.foundry_settlements.gear_give_tip"),
            ),
        };
        let lead = Txt::Template { en: "%s: %s".into(), args: vec![slot_label, item_txt] };
        b.button(Some(lead), label, Some(tip), Click::GearSlot { id: c.id, slot }, true, false);
    }
    b.push(Row::Header(Txt::key("ui.foundry_settlements.body_rooms")));
    let rooms = [
        (camp.bedroom_of(c.id), line!("room.foundry_settlements.c_bedroom", "Bedroom"), line!("room.foundry_settlements.no_bedroom", "No bedroom")),
        (camp.dining_room_of(c.id), line!("room.foundry_settlements.c_dining", "Dining room"), line!("room.foundry_settlements.no_dining", "No dining room")),
        (camp.rec_room_of(c.id), line!("room.foundry_settlements.c_rec", "Rec room"), line!("room.foundry_settlements.no_rec", "No rec room")),
    ];
    for (room, label, none) in rooms {
        match room {
            Some(r) => b.button(Some(Txt::from(label)), Txt::key("ui.foundry_settlements.body_open"), Some(Txt::from(line!("room.foundry_settlements.click_room", "Click: open the room"))), Click::Open(Screen::Room(crate::core::room_info::key_of(r))), true, false),
            None => b.push(Row::text(Txt::from(none), Tone::Muted)),
        }
    }
}

fn confirm(b: &mut Rows, c: &Colonist) {
    b.push(Row::text(Txt::from(line!("ui.foundry_settlements.body_banish_ask", "Banish %s from the camp?", &c.name)), Tone::Bad));
    b.push(Row::text(Txt::key("ui.foundry_settlements.body_banish_lore"), Tone::Muted));
    b.button(None, Txt::key("ui.foundry_settlements.body_banish"), None, Click::Banish { id: c.id }, true, false);
    b.button(None, Txt::key("ui.foundry_settlements.body_cancel"), None, Click::Open(Screen::Colonist(c.id)), true, false);
}
