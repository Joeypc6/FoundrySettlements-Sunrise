//! The body sheet, the colonist's window (MineColonies' `citizen/main.xml`, `job.xml`, `happiness.xml`
//! and the citizen tabs): what the server shows for one colonist on each tab, and the click every row
//! of it stands for. Drawing is `compose::paper`.
//!
//! Tabs: overview (needs, health, the actions), the body (capacities and every part, fingers and
//! toes under their hand or foot, from `body_sheet::rows`), the operation bills with their reasons,
//! mood with its thoughts and memories, skills and work priorities, clothes, gear and rooms,
//! social (`social.rs`). Banish asks to be confirmed on a page the strip doesn't show.

use super::build::Targets;
use super::paper::{Opt, PaperView, Pill, Row, RowButton, Rows, Tile, Tone};
use super::registry::{self, Group, Subject, TabCtx, TabDef, Window};
use super::view::{Body, Txt, View};
use crate::core::body::Flow;
use crate::core::camp::{Camp, Colonist, FULL, HUNGRY, STARVING};
use crate::core::garments::Preset;
use crate::core::hall::shown_priority;
use crate::core::operations::{chance_line, op_line, part_line};
use crate::core::permissions::Action;
use crate::core::screens::{Click, Live, Screen};
use crate::core::{ColonistId, Line, Reason, Slot, Work, body_sheet, people, short, titles};
use super::state;
use crate::line;

pub(super) fn member(x: &TabCtx) -> bool {
    x.camp.admits(x.viewer)
}

pub const OVERVIEW: TabDef = TabDef::rows(Window::Body, "foundry:body/overview", "main", "ui.foundry_settlements.body_tab_overview", 100, 17, |b, x| {
    if let Some(c) = x.colonist() {
        overview(b, c, x.live)
    }
})
.group(Group::Summary)
.visible(member);
pub const BODY: TabDef = TabDef::rows(Window::Body, "foundry:body/body", "minecraft:golden_apple", "ui.foundry_settlements.body_tab_body", 200, 12, |b, x| {
    if let Some(c) = x.colonist() {
        body(b, c)
    }
})
.group(Group::Health)
.visible(member);
pub const ISSUES: TabDef = TabDef::rows(Window::Body, "foundry:body/issues", "minecraft:spider_eye", "ui.foundry_settlements.body_tab_issues", 250, 13, |b, x| {
    if let Some(c) = x.colonist() {
        issues(b, c)
    }
})
.group(Group::Health)
.visible(member);
pub const OPERATIONS: TabDef = TabDef::rows(Window::Body, "foundry:body/operations", "minecraft:shears", "ui.foundry_settlements.body_tab_operations", 300, 24, |b, x| {
    if let Some(c) = x.colonist() {
        operations(b, c, x.live)
    }
})
.group(Group::Health)
.visible(member);
pub const MOOD: TabDef = TabDef::rows(Window::Body, "foundry:body/mood", "happiness", "ui.foundry_settlements.body_tab_mood", 400, 13, |b, x| {
    if let Some(c) = x.colonist() {
        mood(b, c)
    }
})
.group(Group::Mind)
.visible(member);
pub const SKILLS: TabDef = TabDef::rows(Window::Body, "foundry:body/skills", "workers", "ui.foundry_settlements.body_tab_skills", 500, 13, |b, x| {
    if let Some(c) = x.colonist() {
        skills(b, c)
    }
})
.group(Group::Work)
.visible(member);
pub const GEAR: TabDef = TabDef::rows(Window::Body, "foundry:body/gear", "minecraft:iron_chestplate", "ui.foundry_settlements.body_tab_gear", 600, 17, |b, x| {
    if let Some(c) = x.colonist() {
        gear(b, c, x.live)
    }
})
.group(Group::Gear)
.visible(member);
pub const INVENTORY: TabDef = TabDef::rows(Window::Body, "foundry:body/inventory", "inventory", "ui.foundry_settlements.body_tab_inventory", 650, 20, |b, x| {
    if let Some(c) = x.colonist() {
        inventory(b, c, x.live)
    }
})
.group(Group::Gear)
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

/// The bag's slots; what an older save holds beyond them is listed on its own.
const BAG: usize = 15;

fn inventory(b: &mut Rows, c: &Colonist, live: &Live) {
    let equipped = live.gear.iter().find(|(id, _)| *id == c.id).map(|(_, gear)| gear.as_slice()).unwrap_or_default();
    b.push(Row::Header(Txt::key("ui.foundry_settlements.body_gear")));
    let slots = [Slot::MainHand, Slot::OffHand, Slot::Head, Slot::Chest, Slot::Legs, Slot::Feet].map(|slot| {
        let label = Txt::from(crate::core::screens::slot_line(slot));
        let tile = match equipped.iter().find(|(s, _)| *s == slot) {
            Some((_, item)) => Tile::new(item, label, Txt::item(item)),
            None => Tile::new("", label, Txt::key("ui.foundry_settlements.inventory_empty")).tone(Tone::Off),
        };
        (tile, Click::Nothing)
    });
    b.tiles(3, slots.into());
    let stacks = live.inventory.iter().find(|(id, _)| *id == c.id).map(|(_, stacks)| stacks.as_slice()).unwrap_or_default();
    let snapshots = live.cargo_snapshots.iter().find(|(id, _)| *id == c.id).map(|(_, snapshots)| snapshots.as_slice()).unwrap_or_default();
    let used = stacks.len().min(BAG);
    b.push(Row::Header(Txt::Key { key: "ui.foundry_settlements.inventory_bag".into(), args: vec![Txt::ratio(used.to_string(), BAG.to_string())] }));
    if stacks.is_empty() {
        b.empty("minecraft:bundle", "ui.foundry_settlements.inventory_bag_empty", "ui.foundry_settlements.inventory_bag_hint");
    }
    let may_take = b.camp.admits(b.viewer) && b.camp.can(b.viewer, Action::TossItem);
    for (slot, (item, count)) in stacks.iter().take(BAG).enumerate() {
        let snapshot = snapshots.get(slot).and_then(|s| s.clone());
        let buttons = if may_take {
            let button = |key: &str, right| RowButton { label: Txt::key(key), tip: None, right, enabled: snapshot.is_some(), marked: false };
            vec![button("perm.action.toss_item", false), button("ui.foundry_settlements.inventory_hand_over", true)]
        } else {
            vec![]
        };
        let row = Row::Goods { icon: item.clone(), title: Txt::item(item), sub: lit(""), value: lit(format!("x{count}")), tone: Tone::Ink, buttons, tip: None };
        match snapshot.filter(|_| may_take) {
            Some(snapshot) => b.act(row, Click::CargoDrop { id: c.id, slot, snapshot, hand_over: false }),
            None => b.push(row),
        }
    }
    if stacks.len() > BAG {
        b.push(Row::Header(Txt::key("ui.foundry_settlements.inventory_overflow")));
        for (item, count) in &stacks[BAG..] {
            b.push(Row::Goods { icon: item.clone(), title: Txt::item(item), sub: lit(""), value: lit(format!("x{count}")), tone: Tone::Ink, buttons: vec![], tip: None });
        }
    }
}

#[cfg(test)]
mod inventory_tests {
    use super::*;
    use crate::core::ui::paper_tests::{built, camp, en};

    fn tiles(p: &PaperView) -> impl Iterator<Item = &Tile> {
        p.rows.iter().filter_map(|r| if let Row::Tiles(tiles) = r { Some(tiles) } else { None }).flatten()
    }

    #[test]
    fn inventory_is_ordered_read_only_and_separates_overflow() {
        let (camp, _, id) = camp();
        let screen = open(id, &INVENTORY);
        let (empty, targets) = built(&camp, screen, &Live::default());
        // Six equipment slots on two rows of cards, then the empty bag.
        assert!(matches!(&empty.rows[..], [Row::Header(_), Row::Tiles(_), Row::Tiles(_), Row::Header(bag), Row::Empty { .. }] if en(bag) == "Bag 0 / 15"));
        let slots = [Slot::MainHand, Slot::OffHand, Slot::Head, Slot::Chest, Slot::Legs, Slot::Feet];
        let shown: Vec<_> = tiles(&empty).collect();
        assert_eq!(shown.len(), slots.len());
        for (tile, slot) in shown.iter().zip(slots) {
            assert!(tile.label == Txt::from(crate::core::screens::slot_line(slot)) && tile.value == Txt::key("ui.foundry_settlements.inventory_empty"));
        }
        assert!(targets.rows.iter().all(|click| *click == Click::Nothing));

        let mut stacks = vec![("minecraft:stone".to_owned(), 64); 15];
        stacks[1] = ("example:widget".to_owned(), 7);
        stacks.push(("minecraft:diamond".to_owned(), 3));
        let live = Live { inventory: vec![(id, stacks)], ..Default::default() };
        let (paper, targets) = built(&camp, screen, &live);
        assert!(matches!(&paper.rows[3], Row::Header(text) if en(text) == "Bag 15 / 15"));
        assert!(matches!(&paper.rows[5], Row::Goods { icon, value, .. } if icon == "example:widget" && en(value) == "x7"));
        assert!(matches!(&paper.rows[5], Row::Goods { buttons, .. } if buttons.len() == 2 && buttons.iter().all(|b| !b.enabled)));
        assert!(matches!(&paper.rows[19], Row::Header(text) if en(text) == "Retained legacy overflow"));
        assert!(matches!(&paper.rows[20], Row::Goods { icon, value, buttons, .. } if icon == "minecraft:diamond" && en(value) == "x3" && buttons.is_empty()));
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
        assert!(matches!(&paper.rows[4], Row::Goods { buttons, .. } if buttons.len() == 2 && !buttons[0].right && buttons[1].right && buttons.iter().all(|b| b.enabled)));
        assert_eq!(targets.rows[4], Click::CargoDrop { id, slot: 0, snapshot: vec![1, 2, 3], hand_over: false });
        let (mut sent, _) = view(&camp, screen, camp.owner, &live, 0).unwrap();
        let Body::Colonist(ref mut page) = sent.body else { panic!("colonist page") };
        page.offer_base = 5000;
        let received = super::super::view::View::decode(&sent.encode()).unwrap();
        let env = super::super::compose::Env { measure: &|s| s.len() as f32 * 6.0, tr: &|_| None, pointer: [0.0, 0.0], pressed: None };
        let frame = super::super::compose::compose_at(&received, 7, 0, &env);
        for right in [false, true] {
            assert!(frame.hits.iter().any(|hit| matches!(hit.target, super::super::compose::Target::Send(button) if button.act == super::super::ids::Act::CargoOffer && button.right == right && ((u32::from(button.scroll) << 12) | u32::from(button.row)) == 5004)));
        }

        let mut invited = camp.clone();
        invited.permissions.set_rank(999, crate::core::permissions::Rank::Friend);
        let (_, targets) = view(&invited, screen, 999, &live, 0).unwrap();
        assert!(matches!(targets.rows[4], Click::CargoDrop { .. }));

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
        assert_eq!(tiles(&paper).map(|t| t.icon.as_str()).collect::<Vec<_>>(), expected);
        assert_eq!(paper.rows.len(), 19);
        assert!(paper.rows[4..].iter().all(|row| matches!(row, Row::Goods { icon, .. } if icon == "minecraft:stone")));
        assert!(targets.rows.iter().all(|click| *click == Click::Nothing));
    }
}

fn pct(v: f32) -> u8 {
    (v * 100.0).round().clamp(0.0, 100.0) as u8
}

/// A share as a card with a bar, in the tone of how full it is.
pub(super) fn gauge(icon: &str, key: &str, value: Txt, share: f32) -> Tile {
    let p = pct(share);
    Tile::new(icon, Txt::key(key), value).tone(Tone::of_share(p)).bar(p)
}

fn readonly_card(camp: &Camp, c: &Colonist, screen: Screen, scroll: u16) -> (View, Targets) {
    let role: Line = c.hired.map_or_else(|| line!("message.foundry_settlements.colonist_cap", "Colonist"), |w| w.title_line());
    let title = Txt::from(&camp.shown_name(c));
    let sub = Txt::from(line!("screen.foundry_settlements.colonist_card_sub", "%s - %s", &camp.name, role.clone()));
    let mut b = Rows::new(camp, 0);
    b.tiles(2, vec![
        (Tile::new("main", Txt::key("ui.foundry_settlements.card_colony"), lit(&camp.name)), Click::Nothing),
        (Tile::new("workers", Txt::key("ui.foundry_settlements.card_job"), Txt::from(role)), Click::Nothing),
        (mood_tile(c), Click::Nothing),
        (Tile::new("minecraft:clock", Txt::key("ui.foundry_settlements.card_now"), super::activity::activity_phrase(camp, c)), Click::Nothing),
    ]);
    b.push(Row::text(Txt::key("ui.foundry_settlements.card_readonly"), Tone::Muted));
    let paper = PaperView { offer_base: 0, tab: super::sheet::NO_TAB, title: title.clone(), sub, row_h: 17, rows: b.rows, back: false };
    let view = View { title, scroll, manage: false, edit_perms: false, hidden_tabs: 0, extra_tabs: Vec::new(), body: Body::Colonist(paper) };
    (view, super::paper::targets(screen, b.clicks))
}

fn mood_tile(c: &Colonist) -> Tile {
    let value = Txt::Template { en: "%s (%s)".into(), args: vec![Txt::from(people::mood_line(c.mood)), Txt::signed(&format!("{:+}", c.mood))] };
    gauge(state::face(c.mood), "ui.foundry_settlements.body_mood", value, (c.mood as f32 + 100.0) / 200.0)
}

fn push_titles(b: &mut Rows, c: &Colonist) {
    let data = titles::data();
    let day = b.camp.rt.last_tick.unwrap_or(0) / 24_000;
    let earned = titles::earned_titles(&data, &c.title_progress, day);
    if !earned.is_empty() {
        b.push(Row::Header(Txt::key("ui.foundry_settlements.body_titles")));
        b.pills(earned.into_iter().map(|title| Pill::new(Txt::key(&title.lang_key), Tone::Title)).collect());
    }
}

fn push_traits(b: &mut Rows, c: &Colonist) {
    if !c.traits.is_empty() || !c.perks.is_empty() {
        b.push(Row::Header(Txt::key("ui.foundry_settlements.body_traits")));
        let traits = c.traits.iter().map(|t| Pill::new(Txt::from(t.name_line()), Tone::Ink).tip(Txt::from(t.desc_line())));
        let perks = c.perks.iter().map(|k| Pill::new(Txt::from(people::perk_line(k)), Tone::Good));
        b.pills(traits.chain(perks).collect());
    }
}

/// Health, mood and needs as cards.
fn vitals(c: &Colonist, live: &Live) -> Vec<(Tile, Click)> {
    let mut out = Vec::new();
    let health = live.health.iter().find(|h| h.0 == c.id).map(|h| (h.1, h.2)).or(c.health);
    if let Some((h, m)) = health {
        out.push(gauge("minecraft:golden_apple", "ui.foundry_settlements.body_health", Txt::ratio(format!("{h:.0}"), format!("{m:.0}")), h / m.max(1.0)));
    }
    out.push(mood_tile(c));
    let need = |icon: &str, key: &str, level: f32| gauge(icon, key, lit(format!("{:.0}%", level / FULL * 100.0)), level / FULL);
    out.push(need("minecraft:bread", "ui.foundry_settlements.body_food", c.hunger));
    out.push(need("minecraft:red_bed", "ui.foundry_settlements.body_rest", c.rest));
    let mut fun = need("minecraft:jukebox", "ui.foundry_settlements.body_recreation", c.recreation.level);
    if c.recreation.breakdown.is_some() {
        fun = fun.tone(Tone::Bad).tip(Txt::from(crate::core::recreation::need_line(c)));
    }
    out.push(fun);
    if let Some(t) = c.exposure.seen {
        let bad = c.exposure.hypo > 0.0 || c.exposure.heat > 0.0;
        let tile = Tile::new("minecraft:campfire", Txt::key("ui.foundry_settlements.body_temperature"), Txt::Template { en: "%s C".into(), args: vec![Txt::signed(&format!("{t:.0}"))] });
        let comfort = crate::core::exposure::lines(c).into_iter().next().map(Txt::from);
        out.push(Tile { tip: comfort, ..tile.tone(if bad { Tone::Bad } else { Tone::Ink }) });
    }
    out.into_iter().map(|t| (t, Click::Nothing)).collect()
}

/// What troubles the colonist's body, a badge each.
fn ailments(camp: &Camp, c: &Colonist) -> Vec<Pill> {
    let mut lines = crate::core::body_sheet::lines(camp, c);
    lines.extend(crate::core::exposure::lines(c));
    // The temperature (or comfort range) and "no untended wounds" are facts, not alarms.
    lines.retain(|l| !matches!(l.key, "screen.foundry_settlements.temp_line" | "screen.foundry_settlements.comfort_line") && (l.key != "screen.foundry_settlements.untended_line" || c.body.untended_wounds() > 0));
    if let Some(stage) = c.poison.as_ref().and_then(|p| crate::core::poison::stage(p, camp.rt.last_tick.unwrap_or(0))) {
        lines.push(line!("screen.foundry_settlements.food_poisoning", "Food poisoning (%s)", stage.line()));
    }
    lines.into_iter().map(|l| Pill::new(Txt::from(l), Tone::Bad)).collect()
}

fn operations_option(id: ColonistId) -> Opt {
    let tip = Txt::from(line!("screen.foundry_settlements.operations_lore", "Order surgery: remove, install or replace parts"));
    Opt::new(Txt::key("screen.foundry_settlements.operations_button"), Click::Open(Screen::Operations(id))).tip(tip)
}

fn overview(b: &mut Rows, c: &Colonist, live: &Live) {
    let camp = b.camp;
    // What they are doing, with the one order given most often beside it.
    let mut orders = Vec::new();
    if c.prisoner.is_none() {
        let label = Txt::key(if c.drafted { "ui.foundry_settlements.undraft" } else { "ui.foundry_settlements.draft" });
        orders.push(Opt::new(label, Click::Draft { id: c.id, on: !c.drafted }).tip(Txt::key("ui.foundry_settlements.draft_tip")).marked(c.drafted));
    }
    b.entry("minecraft:clock", super::activity::activity_phrase(camp, c), lit(""), Tone::Muted, None, orders);
    let mut pills = state::conditions(camp, c);
    pills.extend(ailments(camp, c));
    b.pills(pills);
    let vitals = vitals(c, live);
    // Four cards stand two and two.
    b.tiles(if vitals.len() == 4 { 2 } else { 3 }, vitals);
    let banish = Click::Banish { id: c.id };
    let why = if c.prisoner.is_some() { Some(Txt::key("ui.foundry_settlements.body_banish_prisoner")) } else { b.refusal(&banish) };
    let (ok, tip) = (why.is_none(), why.unwrap_or_else(|| Txt::key("ui.foundry_settlements.body_banish_tip")));
    b.choice(Txt::key("ui.foundry_settlements.body_orders"), None, vec![
        operations_option(c.id),
        Opt::new(Txt::key("ui.foundry_settlements.body_banish"), Click::Open(open(c.id, &CONFIRM))).tip(tip.clone()).ok_or(ok, tip),
    ]);
    push_traits(b, c);
    push_titles(b, c);
    let age = Txt::Template { en: "%s: %s".into(), args: vec![Txt::key("ui.foundry_settlements.person_age"), lit(c.age(camp.rt.last_tick.unwrap_or(0)).to_string())] };
    super::person::push_past_after(b, vec![Pill::new(age, Tone::Muted)], &c.backstory);
}

/// The body, a row per limb or region: every part is a button that opens what can be done to it, the
/// altered and hurt ones marked.
pub(super) fn part_rows(b: &mut Rows, c: &Colonist) {
    let rows = body_sheet::rows(&c.body);
    let mut rest = rows.as_slice();
    while let Some((region, below)) = rest.split_first() {
        let n = below.iter().take_while(|r| r.depth > region.depth).count();
        let parts = &rest[..=n];
        rest = &rest[n + 1..];
        let touched = |r: &body_sheet::SheetRow| r.missing || r.fitted.is_some() || r.hp < 0.995;
        let bad = parts.iter().filter(|r| r.missing || r.hp < 0.995).count();
        let sub = if bad == 0 { Txt::key("ui.foundry_settlements.parts_fine") } else { Txt::Key { key: "ui.foundry_settlements.parts_hurt".into(), args: vec![lit(bad.to_string())] } };
        let options = parts.iter().map(|r| {
            let digit = matches!(r.part.kind, crate::core::body::Kind::Finger | crate::core::body::Kind::Toe);
            let label = if digit { lit((r.part.index + 1).to_string()) } else { Txt::from(r.label()) };
            let mut about = vec![Txt::from(r.label()), part_state(r)];
            if r.scar > 0.005 {
                about.push(Txt::from(line!("ui.foundry_settlements.body_part_scarred", "Scarred %s%%", format!("{:.0}", r.scar * 100.0))));
            }
            let tip = Txt::Template { en: "%s: ".to_owned() + &vec!["%s"; about.len() - 1].join(", ") + "\n%s", args: about.into_iter().chain([Txt::key("ui.foundry_settlements.body_part_tip")]).collect() };
            Opt::new(label, Click::Open(Screen::OperationPart(c.id, r.part))).tip(tip).marked(touched(r))
        });
        b.entry("", Txt::from(region.label()), sub, if bad == 0 { Tone::Good } else { Tone::Bad }, None, options.collect());
    }
}

/// "Missing", "Fitted: wooden arm" or "80%".
fn part_state(r: &body_sheet::SheetRow) -> Txt {
    if r.missing {
        Txt::from(line!("ui.foundry_settlements.body_part_missing", "Missing"))
    } else if let Some(item) = &r.fitted {
        Txt::from(line!("ui.foundry_settlements.body_part_fitted", "Fitted: %s", short(item).replace('_', " ")))
    } else {
        lit(format!("{}%", pct(r.hp)))
    }
}

/// A line of an entry list: what, and what about it.
fn note(b: &mut Rows, icon: &str, what: Txt, about: Txt, tone: Tone, options: Vec<Opt>) {
    b.entry(icon, what, about, tone, None, options);
}

fn affects(cap: Line) -> Txt {
    Txt::Key { key: "ui.foundry_settlements.body_affects_what".into(), args: vec![Txt::from(cap)] }
}

fn body(b: &mut Rows, c: &Colonist) {
    super::medicine::colonist_rows(b, c);
    super::tonics::colonist_rows(b, c);
    if c.body.dosed_left > 0.0 {
        let left = line!("ui.foundry_settlements.dose_hours", "%s h left", format!("{:.0}", c.body.dosed_left.ceil()));
        let dose = Txt::Template { en: "%s: %s".into(), args: vec![Txt::key("ui.foundry_settlements.dose_protected"), Txt::from(left)] };
        b.pills(vec![Pill::new(dose, Tone::Good)]);
    }
    let stage = c.body.blood_loss();
    let calm = |bad: bool| if bad { Tone::Bad } else { Tone::Muted };
    b.tiles(2, [
        gauge("minecraft:redstone", "ui.foundry_settlements.body_blood", lit(format!("{}%", pct(c.body.blood))), c.body.blood),
        Tile::new("minecraft:beetroot_soup", Txt::key("ui.foundry_settlements.body_blood_loss"), Txt::from(body_sheet::stage_line(stage))).tone(calm(stage.is_some())),
        Tile::new("minecraft:red_dye", Txt::key("ui.foundry_settlements.body_bleeding"), Txt::from(body_sheet::bleeding_line(&c.body))).tone(calm(c.body.bleed_rate() > 0.0)),
        Tile::new("minecraft:cactus", Txt::key("ui.foundry_settlements.body_pain"), Txt::from(body_sheet::pain_level_line(&c.body))).tone(calm(c.body.pain() > 0.0)),
    ].map(|t| (t, Click::Nothing)).into());
    let illnesses = body_sheet::illnesses(b.camp, c);
    if !illnesses.is_empty() {
        b.push(Row::Header(Txt::key("ui.foundry_settlements.body_illnesses")));
        if let Some(d) = c.body.disease {
            // The race between the two decides who wins.
            let losing = d.severity > d.immunity;
            let card = |icon: &str, key: &str, share: f32, tone: Tone| (gauge(icon, key, lit(format!("{}%", pct(share))), share).tone(tone), Click::Nothing);
            b.tiles(2, vec![
                card("minecraft:fermented_spider_eye", "ui.foundry_settlements.disease_severity", d.severity, if losing { Tone::Bad } else { Tone::Ink }),
                card("minecraft:golden_apple", "ui.foundry_settlements.disease_immunity", d.immunity, if losing { Tone::Ink } else { Tone::Good }),
            ]);
        }
        for (name, what) in illnesses {
            note(b, "minecraft:fermented_spider_eye", Txt::from(name), affects(what), Tone::Bad, Vec::new());
        }
    }
    let wounds = body_sheet::wounds_detailed(&c.body);
    if !wounds.is_empty() {
        b.push(Row::Header(Txt::key("ui.foundry_settlements.body_wounds")));
        let cards = wounds.into_iter().map(|(name, flow, state, cap)| {
            let tone = match flow {
                Flow::Bleeding => Tone::Bad,
                Flow::Clotting => Tone::Ink,
                _ => Tone::Muted,
            };
            (Tile { tip: cap.map(affects), ..Tile::new("", Txt::from(name), Txt::from(state)).tone(tone) }, Click::Nothing)
        });
        b.tiles(2, cards.collect());
    }
    let rows = body_sheet::rows(&c.body);
    let altered = rows.iter().filter(|r| r.missing || r.fitted.is_some()).map(|r| {
        let tile = Tile::new("", Txt::from(r.label()), part_state(r)).tone(if r.missing { Tone::Bad } else { Tone::Good });
        (Tile { tip: body_sheet::part_affects(r.part.kind).map(affects), ..tile }, Click::Open(Screen::OperationPart(c.id, r.part)))
    });
    let altered: Vec<_> = altered.collect();
    if !altered.is_empty() {
        b.push(Row::Header(Txt::key("ui.foundry_settlements.body_altered")));
        b.tiles(2, altered);
    }
    let caps = c.body.capacities();
    b.push(Row::Header(Txt::key("ui.foundry_settlements.body_capacities")));
    b.tiles(4, [
        ("ui.foundry_settlements.cap_consciousness", caps.consciousness),
        ("ui.foundry_settlements.cap_moving", caps.moving),
        ("ui.foundry_settlements.cap_manipulation", caps.manipulation),
        ("ui.foundry_settlements.cap_sight", caps.sight),
        ("ui.foundry_settlements.cap_hearing", caps.hearing),
        ("ui.foundry_settlements.cap_breathing", caps.breathing),
        ("ui.foundry_settlements.cap_blood_pumping", caps.blood_pumping),
        ("ui.foundry_settlements.cap_filtration", caps.filtration),
    ].map(|(key, v)| (gauge("", key, lit(format!("{}%", pct(v))), v), Click::Nothing)).into());
    b.push(Row::Header(Txt::key("ui.foundry_settlements.body_parts")));
    part_rows(b, c);
}

fn issues(b: &mut Rows, c: &Colonist) {
    let camp = b.camp;
    let key = |k: &str| Txt::key(&format!("ui.foundry_settlements.{k}"));
    let go = |tab: &TabDef| vec![Opt::new(Txt::key(tab.title), Click::Open(open(c.id, tab)))];
    let share = |level: f32| lit(format!("{:.0}%", level / FULL * 100.0));
    if c.burning.is_some() {
        note(b, "minecraft:flint_and_steel", key("issue_on_fire"), lit(""), Tone::Bad, Vec::new());
    }
    if c.body.bleed_rate() > 0.0 {
        note(b, "minecraft:red_dye", key("body_bleeding"), Txt::from(body_sheet::bleeding_line(&c.body)), Tone::Bad, go(&BODY));
    }
    if let Some(stage) = c.body.blood_loss() {
        note(b, "minecraft:redstone", key("body_blood_loss"), Txt::from(body_sheet::stage_line(Some(stage))), Tone::Bad, go(&BODY));
    }
    let untended = c.body.untended_wounds();
    if untended > 0 {
        let wounds = Txt::from(line!("screen.foundry_settlements.untended_line", "Untended wounds: %s", untended.to_string()));
        note(b, "minecraft:paper", wounds, key("issue_untended_hint"), Tone::Muted, go(&BODY));
    } else if !c.body.is_unhurt() {
        note(b, "minecraft:paper", key("issue_injured"), key("issue_injured_hint"), Tone::Muted, go(&BODY));
    }
    if c.body.pain() > 0.0 {
        note(b, "minecraft:cactus", key("body_pain"), Txt::from(body_sheet::pain_level_line(&c.body)), Tone::Bad, go(&BODY));
    }
    for (name, what) in body_sheet::illnesses(camp, c) {
        note(b, "minecraft:fermented_spider_eye", Txt::from(name), affects(what), Tone::Bad, go(&BODY));
    }
    if c.hunger <= HUNGRY {
        note(b, "minecraft:bread", key(if c.hunger <= STARVING { "issue_starving" } else { "issue_hungry" }), share(c.hunger), Tone::Bad, Vec::new());
    }
    if c.rest <= HUNGRY {
        note(b, "minecraft:red_bed", key(if c.rest <= STARVING { "issue_exhausted" } else { "issue_tired" }), share(c.rest), Tone::Bad, Vec::new());
    }
    if c.prisoner.is_none() && c.bed.is_none() {
        note(b, "minecraft:red_bed", key("issue_no_bed"), key("issue_no_bed_hint"), Tone::Muted, go(&GEAR));
    }
    if c.recreation.breakdown.is_some() {
        note(b, "minecraft:jukebox", key("issue_recreation_breakdown"), share(c.recreation.level), Tone::Bad, Vec::new());
    } else if c.recreation.level < crate::core::recreation::SEEK {
        note(b, "minecraft:jukebox", key("issue_low_recreation"), share(c.recreation.level), Tone::Ink, Vec::new());
    }
    let mut break_flagged = true;
    if let Some(active) = &c.mind.active {
        note(b, "unhappy_icon", key("issue_mental_break"), Txt::from(active.kind.line()), Tone::Bad, go(&MOOD));
    } else if let Some(tier) = crate::core::mind::tier_for(c.mood, crate::core::mind::thresholds(&c.traits)) {
        let level = match tier {
            crate::core::mind::Tier::Minor => "issue_break_minor",
            crate::core::mind::Tier::Major => "issue_break_major",
            crate::core::mind::Tier::Extreme => "issue_break_extreme",
        };
        note(b, "unsatisfied_icon", key("issue_break_risk"), key(level), Tone::Bad, go(&MOOD));
    } else {
        break_flagged = false;
    }
    let neg: Vec<_> = c.mood_lines(camp.rt.last_tick.unwrap_or(0)).into_iter().filter(|(_, v)| *v < 0).collect();
    if neg.is_empty() && c.mood < 0 && !break_flagged {
        let mood = mood_tile(c);
        note(b, &mood.icon, key("issue_unhappy"), mood.value, Tone::Bad, go(&MOOD));
    }
    if !neg.is_empty() {
        b.push(Row::Header(key("issues_unhappy_because")));
        for (what, v) in neg {
            b.push(Row::Pair { left: Txt::from(what), right: Txt::signed(&format!("{v:+}")), tone: Tone::Bad });
        }
    }
    if b.rows.is_empty() {
        b.empty("happy_icon", "ui.foundry_settlements.issues_none", "ui.foundry_settlements.issues_none_hint");
    }
}

fn operations(b: &mut Rows, c: &Colonist, live: &Live) {
    let ordered = Txt::from(line!("operations.foundry_settlements.bills_count", "Operations ordered: %s/%s", c.ops.len().to_string(), crate::core::surgery::MAX_BILLS.to_string()));
    let order = Opt { label: Txt::key("ui.foundry_settlements.ops_order_new"), ..operations_option(c.id) };
    b.choice(ordered, None, vec![order]);
    op_bills(b, c, live);
}

/// The ordered operations: what, why it waits, and Cancel.
pub(super) fn op_bills(b: &mut Rows, c: &Colonist, live: &Live) {
    let camp = b.camp;
    for bill in &c.ops {
        let title = Txt::from(line!("operations.foundry_settlements.bill", "%s %s", op_line(bill.op), part_line(bill.part)));
        let chance = Txt::from(chance_line(camp.predicted_chance(c.id, bill.part, bill.op, bill.item.as_deref(), &live.stock)));
        // Why it waits: the part isn't to be had ("Missing part", "Part rotten") or no doctor is free.
        let gap = camp.rt.op_gaps.get(&(c.id.0, bill.id)).map(|g| Txt::from(g.line()));
        let with = bill.item.as_ref().map(|i| Txt::from(line!("operations.foundry_settlements.bill_item", "With: %s", Line::lit(short(i).replace('_', " ")))));
        let tone = if gap.is_some() { Tone::Bad } else { Tone::Muted };
        // The reason it waits comes first: it is what the player can fix.
        let parts: Vec<Txt> = gap.into_iter().chain([chance]).chain(with).collect();
        let sub = Txt::Template { en: vec!["%s"; parts.len()].join(" - "), args: parts };
        // Only a right press cancels a bill, so the button sends one.
        let cancel = Opt::new(Txt::key("ui.foundry_settlements.ops_cancel"), Click::Op(crate::core::operations::OpClick::Bill { id: c.id, bill: bill.id })).right();
        let skill = Txt::from(line!("operations.foundry_settlements.bill_skill", "Needs Medicine skill %s", crate::core::surgery::required_skill(bill.op, bill.item.as_deref()).to_string()));
        note(b, bill.item.as_deref().unwrap_or("minecraft:shears"), title, sub, tone, vec![cancel.tip(skill)]);
    }
    if c.ops.is_empty() {
        b.empty("minecraft:shears", "ui.foundry_settlements.body_no_bills", "ui.foundry_settlements.body_no_bills_hint");
    }
}

fn mood(b: &mut Rows, c: &Colonist) {
    let camp = b.camp;
    let now = camp.rt.last_tick.unwrap_or(0);
    let risk = match crate::core::mind::tier_for(c.mood, crate::core::mind::thresholds(&c.traits)) {
        None => ("issue_break_none", Tone::Good),
        Some(crate::core::mind::Tier::Minor) => ("issue_break_minor", Tone::Bad),
        Some(crate::core::mind::Tier::Major) => ("issue_break_major", Tone::Bad),
        Some(crate::core::mind::Tier::Extreme) => ("issue_break_extreme", Tone::Bad),
    };
    let risk = Tile::new("minecraft:tnt", Txt::key("ui.foundry_settlements.issue_break_risk"), Txt::key(&format!("ui.foundry_settlements.{}", risk.0))).tone(risk.1);
    b.tiles(2, vec![(mood_tile(c), Click::Nothing), (risk.tip(Txt::key("ui.foundry_settlements.issue_break_tip")), Click::Nothing)]);
    b.pills(state::inspiration(c, now).into_iter().collect());
    b.push(Row::Header(Txt::key("ui.foundry_settlements.body_thoughts")));
    let mut thoughts = c.mood_lines(now);
    if thoughts.is_empty() {
        b.empty("satisfied_icon", "ui.foundry_settlements.body_no_thoughts", "ui.foundry_settlements.body_no_thoughts_hint");
    }
    // The worst first: that is what can be fixed.
    thoughts.sort_by_key(|(_, v)| *v);
    for (what, v) in &thoughts {
        b.push(Row::Pair { left: Txt::from(what), right: Txt::signed(&format!("{v:+}")), tone: if *v < 0 { Tone::Bad } else { Tone::Good } });
    }
    push_traits(b, c);
    let mem: Vec<Line> = c.memory.recent.iter().rev().take(8).map(|e| e.kind.describe()).collect();
    if !mem.is_empty() {
        b.push(Row::Header(Txt::key("screen.foundry_settlements.memories")));
        for l in &mem {
            b.push(Row::text(Txt::from(l), Tone::Ink));
        }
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
    let mut notes = Vec::new();
    if c.child_until.is_some() {
        notes.push(Pill::new(Txt::key("ui.foundry_settlements.work_child"), Tone::Bad));
    } else if let Some(w) = c.hired {
        notes.push(Pill::new(Txt::Key { key: "ui.foundry_settlements.work_hired_as".into(), args: vec![Txt::from(w.title_line())] }, Tone::Ink));
    }
    notes.extend(c.backstory.incapable_line().map(|line| Pill::new(Txt::from(line), Tone::Bad)));
    b.pills(notes);
    let hint = if b.camp.simple_work { "ui.foundry_settlements.body_skills_hint_simple" } else { "ui.foundry_settlements.body_skills_hint" };
    b.push(Row::text(Txt::key(hint), Tone::Muted));
    for w in Work::ALL {
        let click = Click::Priority { id: c.id, work: w };
        let cant = |title| Txt::Key { key: "ui.foundry_settlements.work_cant_story".into(), args: vec![Txt::from(title)] };
        let why = b.refusal(&click).or_else(|| c.ruled_out_by(w).map(cant));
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
    let policies = OUTFITS.map(|(preset, name, tip)| Opt::new(Txt::key(name), Click::Outfit { id: c.id, preset }).tip(Txt::key(tip)).marked(c.outfit.preset == preset));
    b.choice(Txt::key("ui.foundry_settlements.body_outfit"), Some(Txt::key("ui.foundry_settlements.body_outfit_tip")), policies.into());
    b.push(Row::Header(Txt::key("ui.foundry_settlements.body_gear")));
    let equipped = live.gear.iter().find(|g| g.0 == c.id).map(|g| g.1.as_slice()).unwrap_or(&[]);
    for slot in [Slot::Head, Slot::Chest, Slot::Legs, Slot::Feet, Slot::MainHand] {
        let label = if slot == Slot::MainHand {
            Txt::key("ui.foundry_settlements.gear_weapon")
        } else {
            Txt::from(crate::core::screens::slot_line(slot))
        };
        let click = Click::GearSlot { id: c.id, slot };
        match equipped.iter().find(|(s, _)| *s == slot).map(|(_, id)| id.as_str()) {
            Some(id) => {
                let take = Opt::new(Txt::key("ui.foundry_settlements.gear_take"), click).tip(Txt::key("ui.foundry_settlements.gear_take_tip"));
                note(b, id, Txt::item(id), label, Tone::Muted, vec![take]);
            }
            None => {
                let give = Opt::new(Txt::key("ui.foundry_settlements.gear_give"), click).tip(Txt::key("ui.foundry_settlements.gear_give_tip"));
                note(b, "minecraft:item_frame", label, Txt::key("ui.foundry_settlements.gear_empty"), Tone::Off, vec![give]);
            }
        }
    }
    b.push(Row::Header(Txt::key("ui.foundry_settlements.body_worn")));
    let worn = c.apparel.worn().iter().map(|g| {
        let state = line!("screen.foundry_settlements.garment_state", "Condition %s%%, %s", format!("{:.0}", g.health() * 100.0), g.quality.name());
        let tile = Tile::new("", lit(g.name()), Txt::from(state)).bar(pct(g.health()));
        (tile.tone(if g.worn_out() || g.tainted { Tone::Bad } else { Tone::Good }), Click::Nothing)
    });
    b.tiles(2, worn.collect());
    if c.apparel.worn().is_empty() {
        b.empty("minecraft:leather_chestplate", "ui.foundry_settlements.body_no_clothes", "ui.foundry_settlements.body_no_clothes_hint");
    }
    b.push(Row::Header(Txt::key("ui.foundry_settlements.body_rooms")));
    let rooms = [
        ("minecraft:red_bed", camp.bedroom_of(c.id), line!("room.foundry_settlements.c_bedroom", "Bedroom"), line!("room.foundry_settlements.no_bedroom", "No bedroom")),
        ("minecraft:bowl", camp.dining_room_of(c.id), line!("room.foundry_settlements.c_dining", "Dining room"), line!("room.foundry_settlements.no_dining", "No dining room")),
        ("minecraft:jukebox", camp.rec_room_of(c.id), line!("room.foundry_settlements.c_rec", "Rec room"), line!("room.foundry_settlements.no_rec", "No rec room")),
    ];
    b.tiles(3, rooms.map(|(icon, room, label, none)| match room {
        Some(r) => {
            let tip = Txt::from(line!("room.foundry_settlements.click_room", "Click: open the room"));
            let look = Txt::from(crate::core::room_info::impressiveness_line(r.stats.impressiveness));
            (Tile::new(icon, Txt::from(label), look).tip(tip), Click::Open(Screen::Room(crate::core::room_info::key_of(r))))
        }
        None => (Tile::new(icon, Txt::from(none), lit("")).tone(Tone::Off), Click::Nothing),
    }).into());
}

fn confirm(b: &mut Rows, c: &Colonist) {
    let ask = Txt::from(line!("ui.foundry_settlements.body_banish_ask", "Banish %s from the camp?", &c.name));
    b.push(Row::Empty { icon: "unhappy_icon".into(), title: ask, hint: Txt::key("ui.foundry_settlements.body_banish_lore") });
    b.button(None, Txt::key("ui.foundry_settlements.body_cancel"), None, Click::Open(Screen::Colonist(c.id)), true, false);
    b.button(None, Txt::key("ui.foundry_settlements.body_banish"), None, Click::Banish { id: c.id }, true, false);
}
