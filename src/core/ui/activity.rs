use super::paper::{Row, Rows, Tile, Tone};
use super::sheet::{Sheet, tab_of};
use super::view::{Body, Txt};
use crate::core::building;
use crate::core::camp::{Camp, Colonist, DirectOrder, TaskKind};
use crate::core::jobs::{Action, JobKey};
use crate::core::screens::{Click, Live, Screen};
use crate::core::Pos;
use crate::line;

pub const STUCK_SHOW_TICKS: u64 = 60;

pub(super) fn page<'a>(mut b: Rows<'a>, live: &Live) -> Sheet<'a> {
    let camp = b.camp;
    let origin = live.viewer_pos.or(camp.hall).unwrap_or(camp.center);
    let mut free: Vec<&Colonist> = camp.colonists.iter().filter(|c| c.prisoner.is_none()).collect();
    free.sort_by(|a, c| a.name.to_ascii_lowercase().cmp(&c.name.to_ascii_lowercase()).then(a.id.0.cmp(&c.id.0)));
    let mut active = 0usize;
    let mut stuck_count = 0usize;
    let mut cards = Vec::new();
    for c in &free {
        let phrase = activity_phrase(camp, c);
        if is_active(camp, c) {
            active += 1;
        }
        let pos = colonist_pos(c, live);
        let stuck = stuck_secs(camp, c);
        if stuck.is_some() {
            stuck_count += 1;
        }
        let location = where_text(camp, pos, origin);
        let sub = match stuck {
            Some(secs) => Txt::Key {
                key: "ui.foundry_settlements.activity_where_stuck".into(),
                args: vec![location, Txt::lit(secs.to_string())],
            },
            None => location,
        };
        let tone = row_tone(camp, c, pos, stuck.is_some());
        let about = Txt::Template { en: "%s\n%s".into(), args: vec![phrase.clone(), sub] };
        let tone = if tone == Tone::Muted && is_active(camp, c) { Tone::Ink } else { tone };
        cards.push((Tile::new(super::state::face(c.mood), Txt::lit(&c.name), phrase).tone(tone).tip(about), Click::Open(Screen::Colonist(c.id))));
    }
    b.tiles(2, cards);
    if free.is_empty() {
        b.empty("workers", "ui.foundry_settlements.activity_empty", "ui.foundry_settlements.activity_empty_hint");
    }
    recent_rows(&mut b, origin);
    let sub = if stuck_count > 0 {
        Txt::from(line!("ui.foundry_settlements.activity_sum_stuck", "%s colonists, %s active, %s stuck", free.len(), active, stuck_count))
    } else {
        Txt::from(line!("ui.foundry_settlements.activity_sum", "%s colonists, %s active", free.len(), active))
    };
    Sheet {
        rows: b,
        title: Txt::from(line!("ui.foundry_settlements.activity_title", "%s - Activity", &camp.name)),
        sub,
        tab: tab_of(Screen::Activity),
        row_h: 24,
        back: Screen::Camp,
        body: Body::Activity,
    }
}

fn recent_rows(b: &mut Rows, origin: Pos) {
    let camp = b.camp;
    if camp.recent.is_empty() {
        return;
    }
    let name = |s: &str| Txt::lit(s.chars().take(64).collect::<String>());
    let item = |s: &str| Txt::item(&s.chars().take(128).collect::<String>());
    b.push(Row::Header(Txt::key("ui.foundry_settlements.activity_recent")));
    let icon = |s: &str| s.chars().take(128).collect::<String>();
    let mut done = |icon: &str, title: Txt, sub: Txt| b.entry(icon, title, sub, Tone::Muted, None, Vec::new());
    if let Some(m) = &camp.recent.made {
        let title = Txt::Key { key: "ui.foundry_settlements.activity_made".into(), args: vec![name(&m.by), item(&m.item)] };
        let place = where_text(camp, Some(m.pos), origin);
        let sub = match &m.station {
            Some(block) => Txt::Template { en: "%s, %s".into(), args: vec![item(block), place] },
            None => place,
        };
        done(&icon(&m.item), title, sub);
    }
    if let Some(v) = &camp.recent.visit {
        let title = Txt::Key { key: "ui.foundry_settlements.activity_treated".into(), args: vec![name(&v.doctor), name(&v.patient)] };
        done("minecraft:golden_apple", title, where_text(camp, Some(v.pos), origin));
    }
    if let Some(s) = &camp.recent.switched {
        let title = Txt::Key { key: "ui.foundry_settlements.activity_switched".into(), args: vec![name(&s.by), Txt::from(&s.work.title_line()), item(&s.item)] };
        done(&icon(&s.item), title, where_text(camp, Some(s.pos), origin));
    }
    if let Some(a) = &camp.recent.collected {
        let title = Txt::Key { key: "ui.foundry_settlements.activity_collected".into(), args: vec![name(&a.by), item(&a.item)] };
        done(&icon(&a.item), title, where_text(camp, Some(a.pos), origin));
    }
    if let Some(h) = &camp.recent.haul {
        let title = Txt::Key { key: "ui.foundry_settlements.activity_hauled".into(), args: vec![name(&h.by), item(&h.item)] };
        let place = where_text(camp, Some(h.pos), origin);
        let sub = match &h.storage {
            Some(block) => Txt::Template { en: "%s, %s".into(), args: vec![item(block), place] },
            None => place,
        };
        done(&icon(&h.item), title, sub);
    }
}

pub fn activity_phrase(camp: &Camp, c: &Colonist) -> Txt {
    if matches!(c.order, Some(DirectOrder::MoveTo(_))) && (c.status.is_empty() || crate::core::idle_work::is_idle_status(&c.status.key)) {
        return Txt::key("ui.foundry_settlements.activity_drafted");
    }
    if !c.status.is_empty() {
        return Txt::from(&c.status);
    }
    if c.asleep {
        return Txt::key("status.foundry_settlements.sleeping");
    }
    if camp.rt.downed.contains(&c.id) {
        return Txt::key("status.foundry_settlements.downed");
    }
    if let Some(task) = &c.task {
        return match &task.kind {
            TaskKind::Sleep => Txt::key("status.foundry_settlements.going_to_bed"),
            TaskKind::Eat => Txt::key("status.foundry_settlements.eating"),
            TaskKind::Flee => Txt::key("ui.foundry_settlements.activity_fleeing"),
            TaskKind::Deposit => Txt::key("status.foundry_settlements.storing_cargo"),
            TaskKind::Gear => Txt::key("status.foundry_settlements.gearing_up"),
            TaskKind::Order | TaskKind::Draft => Txt::key("ui.foundry_settlements.activity_drafted"),
            TaskKind::Loiter => Txt::key("status.foundry_settlements.idle"),
            TaskKind::TendGuest { .. } => Txt::key("ui.foundry_settlements.activity_tending_guest"),
            TaskKind::Post => Txt::key("status.foundry_settlements.holding_post"),
            TaskKind::Recreate { activity, .. } => Txt::from(activity.label(0)),
            TaskKind::Job(JobKey::Clear { .. }) => Txt::key("order.stage.clear"),
            TaskKind::Job(JobKey::Fill { .. }) => Txt::key("order.stage.fill"),
            TaskKind::Job(_) => Txt::key("status.foundry_settlements.idle"),
        };
    }
    Txt::key("status.foundry_settlements.idle")
}

pub fn compass_key(from: Pos, to: Pos) -> Option<&'static str> {
    let dx = f64::from(to[0] - from[0]);
    let dz = f64::from(to[2] - from[2]);
    if dx == 0.0 && dz == 0.0 {
        return None;
    }
    let angle = dx.atan2(-dz).to_degrees().rem_euclid(360.0);
    let idx = ((angle + 22.5) / 45.0).floor() as usize % 8;
    const KEYS: [&str; 8] = [
        "ui.foundry_settlements.dir_n",
        "ui.foundry_settlements.dir_ne",
        "ui.foundry_settlements.dir_e",
        "ui.foundry_settlements.dir_se",
        "ui.foundry_settlements.dir_s",
        "ui.foundry_settlements.dir_sw",
        "ui.foundry_settlements.dir_w",
        "ui.foundry_settlements.dir_nw",
    ];
    Some(KEYS[idx])
}

pub fn hut_at(camp: &Camp, pos: Pos) -> Option<Txt> {
    if let Some(room) = camp.rt.rooms.rooms.iter().find(|r| r.contains(pos)) {
        if room.building == 0 {
            return Some(Txt::key("ui.foundry_settlements.activity_town_hall"));
        }
        if let Some(w) = camp.workplaces.iter().find(|w| w.id == room.building) {
            return Some(Txt::lit(building::title(w.building_id())));
        }
    }
    for w in &camp.workplaces {
        let in_order = camp.orders.iter().any(|o| {
            o.done && o.origin == w.origin && {
                let (lo, hi) = o.bounds();
                (lo[0]..=hi[0]).contains(&pos[0]) && (lo[1]..=hi[1]).contains(&pos[1]) && (lo[2]..=hi[2]).contains(&pos[2])
            }
        });
        let near_station = (pos[0] - w.station[0]).abs() <= 5 && (pos[2] - w.station[2]).abs() <= 5 && (-2..=5).contains(&(pos[1] - w.station[1]));
        if in_order || near_station {
            return Some(Txt::lit(building::title(w.building_id())));
        }
    }
    if let Some(hall) = camp.hall {
        if (pos[0] - hall[0]).abs() <= 5 && (pos[2] - hall[2]).abs() <= 5 && (-2..=5).contains(&(pos[1] - hall[1])) {
            return Some(Txt::key("ui.foundry_settlements.activity_town_hall"));
        }
    }
    None
}

pub fn stuck_secs(camp: &Camp, c: &Colonist) -> Option<u64> {
    if c.asleep {
        return None;
    }
    let task = c.task.as_ref()?;
    if task.worked > 0 {
        return None;
    }
    if matches!(task.stages.front().map(|s| &s.action), Some(Action::Hold | Action::Watch | Action::Sleep { .. } | Action::Recreate { .. })) {
        return None;
    }
    let now = camp.rt.last_tick.unwrap_or(0);
    let elapsed = now.saturating_sub(task.since);
    (elapsed >= STUCK_SHOW_TICKS).then_some(elapsed / 20)
}

fn colonist_pos(c: &Colonist, live: &Live) -> Option<Pos> {
    live.positions
        .iter()
        .find(|(id, _)| *id == c.id)
        .map(|(_, p)| *p)
        .or_else(|| c.asleep.then(|| c.sickbed.or_else(|| crate::core::bed_convert::sleep_bed(c)).or(c.bed)).flatten())
}

fn where_text(camp: &Camp, pos: Option<Pos>, origin: Pos) -> Txt {
    let Some(p) = pos else {
        return Txt::key("ui.foundry_settlements.activity_unloaded");
    };
    if let Some(hut) = hut_at(camp, p) {
        return Txt::Key {
            key: "ui.foundry_settlements.activity_in_hut".into(),
            args: vec![hut],
        };
    }
    match compass_key(origin, p) {
        Some(dir) => Txt::Key {
            key: "ui.foundry_settlements.activity_at_dir".into(),
            args: vec![Txt::lit(p[0].to_string()), Txt::lit(p[1].to_string()), Txt::lit(p[2].to_string()), Txt::key(dir)],
        },
        None => Txt::Key {
            key: "ui.foundry_settlements.activity_at".into(),
            args: vec![Txt::lit(p[0].to_string()), Txt::lit(p[1].to_string()), Txt::lit(p[2].to_string())],
        },
    }
}

pub(super) fn is_active(camp: &Camp, c: &Colonist) -> bool {
    if c.asleep || camp.rt.downed.contains(&c.id) {
        return false;
    }
    c.task.is_some() || matches!(c.order, Some(DirectOrder::MoveTo(_))) || (!c.status.is_empty() && !crate::core::idle_work::is_idle_status(&c.status.key))
}

fn row_tone(camp: &Camp, c: &Colonist, pos: Option<Pos>, stuck: bool) -> Tone {
    if stuck
        || camp.rt.downed.contains(&c.id)
        || c.burning.is_some()
        || matches!(c.task.as_ref().map(|t| &t.kind), Some(TaskKind::Flee))
        || c.status.key == "status.foundry_settlements.fleeing"
        || c.status.key == "status.foundry_settlements.downed"
    {
        Tone::Bad
    } else if pos.is_none() {
        Tone::Off
    } else {
        Tone::Muted
    }
}
