//! #511 / #686: ask before opening a mining site for a material the colony needs.

use super::camp::{Camp, ZoneKind};
use super::work::is_ore;
use super::{Pos, Work};
use serde::{Deserialize, Serialize};

pub const ASK_COOLDOWN: u64 = super::wood_permission::ASK_COOLDOWN;
pub const UNDERGROUND_DEPTH: i32 = 16;
const MIN_GROUND_Y: i32 = -64;
const FULL_GROUND_SCAN_LIMIT: i64 = 512;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StaffingEvent {
    Hired { workplace: u32, colonist: String },
    NeedsWorker { workplace: u32 },
}

pub fn is_mining_site(building_id: &str) -> bool {
    matches!(building_id, "mine" | "quarry")
}

pub fn has_mining_site(camp: &Camp) -> bool {
    camp.zones.iter().any(|zone| zone.kind == ZoneKind::Mine)
        || camp.workplaces.iter().any(|w| is_mining_site(w.building_id()))
        || camp.orders.iter().any(|o| !o.done && !o.ghosts && o.blueprint.building_id().is_some_and(|b| is_mining_site(&b)))
}

pub fn site_plot(plot: (Pos, Pos)) -> (Pos, Pos) {
    let min_y = (plot.0[1] - UNDERGROUND_DEPTH).max(MIN_GROUND_Y);
    ([plot.0[0], min_y, plot.0[2]], plot.1)
}

pub fn underground_box(plot: (Pos, Pos), surface_y: i32) -> Option<(Pos, Pos)> {
    let top_y = surface_y - 1;
    let bottom_y = plot.0[1].min(top_y);
    (bottom_y <= top_y).then_some(([plot.0[0], bottom_y, plot.0[2]], [plot.1[0], top_y, plot.1[2]]))
}

fn axis_samples(lo: i32, hi: i32, step: i32) -> Vec<i32> {
    let mut out = Vec::new();
    let mut v = lo;
    while v <= hi {
        out.push(v);
        v += step;
    }
    if out.last() != Some(&hi) {
        out.push(hi);
    }
    let mid = lo + (hi - lo) / 2;
    if !out.contains(&mid) {
        out.push(mid);
    }
    out
}

pub fn ground_sample_cells(ground: (Pos, Pos)) -> Vec<Pos> {
    let (a, b) = ground;
    let volume = i64::from(b[0] - a[0] + 1) * i64::from(b[1] - a[1] + 1) * i64::from(b[2] - a[2] + 1);
    let step = if volume <= FULL_GROUND_SCAN_LIMIT { 1 } else { 2 };
    let xs = axis_samples(a[0], b[0], step);
    let ys = axis_samples(a[1], b[1], step);
    let zs = axis_samples(a[2], b[2], step);
    let mut cells = Vec::with_capacity(xs.len() * ys.len() * zs.len());
    for &x in &xs {
        for &y in &ys {
            for &z in &zs {
                cells.push([x, y, z]);
            }
        }
    }
    cells
}

pub fn staff_new_site(camp: &mut Camp, workplace: u32) -> StaffingEvent {
    let candidate = camp
        .colonists
        .iter()
        .filter(|c| c.prisoner.is_none() && c.child_until.is_none() && c.hired.is_none() && !c.sick)
        .max_by_key(|c| (c.skill(Work::Mine), std::cmp::Reverse(c.id.0)))
        .map(|c| (c.id, c.name.clone()));
    let event = match candidate {
        Some((id, colonist)) if camp.hire_at(id, workplace).is_ok() => StaffingEvent::Hired { workplace, colonist },
        _ => StaffingEvent::NeedsWorker { workplace },
    };
    camp.rt.mine_staffing.push(event.clone());
    event
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Answer {
    #[default]
    Unasked,
    NotNow,
    Never,
}

impl Answer {
    pub fn key(self) -> &'static str {
        match self {
            Self::Unasked => "ask",
            Self::NotNow => "later",
            Self::Never => "never",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        [Self::Unasked, Self::NotNow, Self::Never]
            .into_iter()
            .find(|answer| answer.key().eq_ignore_ascii_case(value.trim()))
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Rules {
    #[serde(default)]
    pub answer: Answer,
    #[serde(default)]
    pub asked_at: Option<u64>,
}

impl Rules {
    pub fn set(&mut self, answer: Answer, now: u64) {
        self.answer = answer;
        self.asked_at = (answer == Answer::NotNow).then_some(now);
    }

    pub fn should_ask(&self, shortage: Option<&'static str>, has_mine_zone: bool, now: u64) -> Option<&'static str> {
        let shortage = shortage?;
        if has_mine_zone || self.answer == Answer::Never {
            return None;
        }
        let cooled = self.asked_at.is_none_or(|asked| now.saturating_sub(asked) >= ASK_COOLDOWN);
        cooled.then_some(shortage)
    }
}

pub fn shortage<'a>(missing: impl IntoIterator<Item = (&'a str, u32)>) -> Option<&'static str> {
    let (mut cobblestone, mut stone, mut ore) = (false, false, false);
    for (item, count) in missing.into_iter().filter(|(_, count)| *count > 0) {
        cobblestone |= item == "minecraft:cobblestone";
        stone |= item == "minecraft:stone";
        ore |= is_ore(item);
    }
    if cobblestone {
        Some("cobblestone")
    } else if stone {
        Some("stone")
    } else if ore {
        Some("ore")
    } else {
        None
    }
}

pub fn plan(camp: &mut Camp) {
    let missing = camp
        .rt
        .build_supply
        .missing_items()
        .chain(camp.rt.needs.iter().map(|(item, count)| (item.as_str(), *count)));
    let shortage = shortage(missing);
    let has_site = has_mining_site(camp);
    let now = camp.rt.planned_at;
    let Some(material) = camp.mining.should_ask(shortage, has_site, now) else { return };
    let detail = format!("message.foundry_settlements.mine_{material}");
    super::colonist_requests::run::raise_signal(camp, "mine", None, &detail, now);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn asks_only_for_missing_mineable_material_without_a_mine_zone() {
        let missing = [("minecraft:cobblestone", 1), ("minecraft:dirt", 3)];
        assert_eq!(shortage(missing), Some("cobblestone"));
        assert_eq!(shortage([("minecraft:stone", 2)]), Some("stone"));
        assert_eq!(shortage([("minecraft:iron_ore", 1)]), Some("ore"));
        assert_eq!(shortage([("minecraft:iron_ore", 0)]), None);
        assert_eq!(shortage([("minecraft:dirt", 4)]), None);

        let rules = Rules::default();
        assert_eq!(rules.should_ask(Some("cobblestone"), false, 0), Some("cobblestone"));
        assert_eq!(rules.should_ask(Some("cobblestone"), true, 0), None);
        assert_eq!(rules.should_ask(None, false, 0), None);

        let mut supply = super::super::build_supply::BuildSupply::default();
        supply.set_order(1, Vec::new(), vec![("minecraft:iron_ore".into(), 2)]);
        assert_eq!(shortage(supply.missing_items()), Some("ore"));
    }

    #[test]
    fn not_now_repeats_only_after_cooldown_and_never_suppresses() {
        let mut rules = Rules::default();
        rules.set(Answer::NotNow, 100);
        assert_eq!(rules.should_ask(Some("stone"), false, 100 + ASK_COOLDOWN - 1), None);
        assert_eq!(rules.should_ask(Some("stone"), false, 100 + ASK_COOLDOWN), Some("stone"));
        rules.asked_at = Some(100 + ASK_COOLDOWN);
        assert_eq!(rules.should_ask(Some("stone"), false, 100 + ASK_COOLDOWN), None);
        rules.set(Answer::Never, 200);
        assert_eq!(rules.should_ask(Some("ore"), false, 200 + ASK_COOLDOWN * 2), None);
    }

    #[test]
    fn answer_keys_round_trip() {
        for answer in [Answer::Unasked, Answer::NotNow, Answer::Never] {
            assert_eq!(Answer::parse(answer.key()), Some(answer));
        }
        assert_eq!(Answer::parse("invalid"), None);
    }

    #[test]
    fn standing_mine_or_open_mine_order_suppresses_ask() {
        let mut camp = Camp::new(1, "Ashford", [0, 64, 0]);
        camp.rt.build_supply.set_order(1, Vec::new(), vec![("minecraft:cobblestone".into(), 4)]);
        camp.rt.planned_at = 10;
        plan(&mut camp);
        assert!(camp.rt.asks.signals.iter().any(|s| s.name == "mine"));

        camp.rt.asks.signals.clear();
        let bp = super::super::blueprint::hut(Work::Mine, 1);
        let order_id = camp.place_order(bp, [12, 64, 12], 0, None, &[], None).unwrap();
        assert!(has_mining_site(&camp));
        plan(&mut camp);
        assert!(camp.rt.asks.signals.is_empty());

        camp.finish_order(order_id, 20);
        assert!(has_mining_site(&camp));
        plan(&mut camp);
        assert!(camp.rt.asks.signals.is_empty());
    }

    #[test]
    fn old_save_with_mine_zone_loads_and_keeps_working() {
        let mut old = Camp::new(1, "Oldtown", [0, 64, 0]);
        old.add_zone(ZoneKind::Mine, [2, 60, 2], [4, 62, 4]).unwrap();
        let json = serde_json::to_string(&old).unwrap();
        let mut loaded: Camp = serde_json::from_str(&json).unwrap();
        assert!(loaded.zones.iter().any(|z| z.kind == ZoneKind::Mine));
        assert!(has_mining_site(&loaded));
        loaded.rt.build_supply.set_order(1, Vec::new(), vec![("minecraft:cobblestone".into(), 8)]);
        loaded.rt.planned_at = 50;
        plan(&mut loaded);
        assert!(loaded.rt.asks.signals.is_empty());
    }

    #[test]
    fn finishing_a_mine_hires_best_free_adult_or_asks_player() {
        let mut camp = Camp::new(1, "Ashford", [0, 64, 0]);
        camp.recruit(101, "Avery", 0);
        camp.recruit(102, "Bram", 0);
        camp.colonists[0].set_skill(Work::Mine, 1);
        camp.colonists[1].set_skill(Work::Mine, 5);
        let bp = super::super::blueprint::hut(Work::Mine, 1);
        let order_id = camp.place_order(bp.clone(), [12, 64, 12], 0, None, &[], None).unwrap();
        assert!(camp.finish_order(order_id, 10));
        let wp_id = camp.workplaces.iter().find(|w| w.work == Work::Mine).unwrap().id;
        assert_eq!(camp.colonists[1].hired, Some(Work::Mine));
        assert_eq!(camp.colonists[1].workplace, Some(wp_id));
        assert_eq!(camp.rt.mine_staffing, vec![StaffingEvent::Hired { workplace: wp_id, colonist: "Bram".into() }]);

        // When nobody is free, finishing a second mine asks the player who should work it.
        camp.colonists[0].hired = Some(Work::Farm);
        camp.rt.mine_staffing.clear();
        let second_id = camp.place_order(bp, [28, 64, 12], 0, None, &[], None).unwrap();
        assert!(camp.finish_order(second_id, 20));
        let second_wp = camp.workplaces.iter().filter(|w| w.work == Work::Mine).last().unwrap().id;
        assert_eq!(camp.rt.mine_staffing, vec![StaffingEvent::NeedsWorker { workplace: second_wp }]);
    }

    #[test]
    fn site_plot_and_underground_box_cover_ground_below() {
        let surface = ([10, 64, 10], [14, 68, 14]);
        let full = site_plot(surface);
        assert_eq!(full, ([10, 64 - UNDERGROUND_DEPTH, 10], [14, 68, 14]));
        let ground = underground_box(full, 64).unwrap();
        assert_eq!(ground, ([10, 64 - UNDERGROUND_DEPTH, 10], [14, 63, 14]));
        let cells = ground_sample_cells(ground);
        assert!(cells.contains(&[10, 63, 10]));
        assert!(cells.contains(&[12, 64 - UNDERGROUND_DEPTH, 12]));
        assert!(cells.contains(&[14, 64 - UNDERGROUND_DEPTH, 14]));
    }
}
