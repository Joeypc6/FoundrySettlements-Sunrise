//! When to say "Leaving <name>" and when a plain biome title may show (Traveler's Titles, #194).

use super::map::{Area, TitleRegion};
use std::collections::BTreeMap;

/// Ticks outside before a departure counts, so standing on a border says nothing.
pub const LEAVE_TICKS: u32 = 40;
/// Ticks before the same colony says "Leaving" again.
pub const REPEAT_TICKS: u64 = 200;

#[derive(Clone, Debug, PartialEq)]
pub struct Departure {
    pub id: String,
    pub label: String,
    pub color: u32,
}

#[derive(Debug, Default)]
pub struct Walk {
    now: u64,
    at: Option<[i32; 2]>,
    colony: Option<Departure>,
    outside: u32,
    said: BTreeMap<String, u64>,
}

impl Walk {
    pub const fn new() -> Walk {
        Walk { now: 0, at: None, colony: None, outside: 0, said: BTreeMap::new() }
    }

    /// One client tick; `at` is the player's chunk, None while dead or out of the colonies' dimension.
    pub fn tick(&mut self, at: Option<[i32; 2]>, areas: &[Area]) -> Option<Departure> {
        self.now += 1;
        let now = self.now;
        self.said.retain(|_, when| now - *when < REPEAT_TICKS);
        let Some(chunk) = at else {
            self.at = None;
            self.colony = None;
            return None;
        };
        // More than a chunk in one tick is a teleport or a respawn, not walking out.
        if self.at.replace(chunk).is_some_and(|last| last[0].abs_diff(chunk[0]).max(last[1].abs_diff(chunk[1])) > 1) {
            self.colony = None;
        }
        // A discovered colony has no "Entering", so it gets no "Leaving" either.
        if let Some(area) = areas.iter().find(|a| !a.discovered && contains(a, chunk)) {
            self.colony = Some(Departure { id: area.id.clone(), label: area.label.clone(), color: area.color });
            self.outside = 0;
            return None;
        }
        let id = &self.colony.as_ref()?.id;
        if !areas.iter().any(|a| !a.discovered && a.id == *id) {
            self.colony = None;
            return None;
        }
        self.outside += 1;
        if self.outside < LEAVE_TICKS {
            return None;
        }
        self.outside = 0;
        let left = self.colony.take()?;
        if self.said.contains_key(&left.id) {
            return None;
        }
        self.said.insert(left.id.clone(), now);
        Some(left)
    }
}

fn contains(area: &Area, chunk: [i32; 2]) -> bool {
    area.runs.iter().any(|r| r[0] == chunk[1] && (r[1]..=r[2]).contains(&chunk[0]))
}

/// Whether a biome title may show. `areas` is None until the server's view arrived; `chunk` is None
/// outside the colonies' dimension.
pub fn biome_title_allowed(enabled: bool, areas: Option<&[Area]>, chunk: Option<[i32; 2]>) -> bool {
    enabled && areas.is_some_and(|areas| chunk.is_none_or(|chunk| !areas.iter().any(|a| contains(a, chunk))))
}

/// A short-lived region around the player that makes Traveler's Titles announce a departure.
pub fn leaving_region(left: &Departure, chunk: [i32; 2], n: u32, template: &str) -> TitleRegion {
    TitleRegion {
        id: format!("leaving-{n}"),
        chunks: (-1..=1).flat_map(|x| (-1..=1).map(move |z| [chunk[0].saturating_add(x), chunk[1].saturating_add(z)])).collect(),
        title: template.replacen("%s", &left.label, 1),
        subtitle: None,
        color: left.color,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn area(id: &str, from: i32, to: i32) -> Area {
        Area { id: id.into(), color: 7, label: id.to_uppercase(), runs: vec![[0, from, to]], faction: None, discovered: false }
    }

    fn stay(walk: &mut Walk, x: i32, areas: &[Area], ticks: u32) -> Vec<String> {
        (0..ticks).filter_map(|_| walk.tick(Some([x, 0]), areas)).map(|d| d.label).collect()
    }

    #[test]
    fn walking_out_says_leaving_once_after_a_moment() {
        let areas = [area("a", 0, 3)];
        let mut walk = Walk::new();
        assert!(stay(&mut walk, 3, &areas, 100).is_empty());
        assert!(stay(&mut walk, 4, &areas, LEAVE_TICKS - 1).is_empty());
        assert_eq!(stay(&mut walk, 4, &areas, 500), ["A"]);
    }

    #[test]
    fn border_jitter_and_quick_returns_do_not_spam() {
        let areas = [area("a", 0, 3)];
        let mut walk = Walk::new();
        stay(&mut walk, 3, &areas, 5);
        for _ in 0..20 {
            assert!(stay(&mut walk, 4, &areas, LEAVE_TICKS - 1).is_empty());
            assert!(stay(&mut walk, 3, &areas, 1).is_empty());
        }
        assert_eq!(stay(&mut walk, 4, &areas, LEAVE_TICKS), ["A"]);
        stay(&mut walk, 3, &areas, 1);
        assert!(stay(&mut walk, 4, &areas, LEAVE_TICKS).is_empty());
        stay(&mut walk, 3, &areas, REPEAT_TICKS as u32);
        assert_eq!(stay(&mut walk, 4, &areas, LEAVE_TICKS), ["A"]);
    }

    #[test]
    fn crossing_straight_into_another_colony_says_nothing() {
        let areas = [area("a", 0, 3), area("b", 4, 6)];
        let mut walk = Walk::new();
        stay(&mut walk, 3, &areas, 5);
        assert!(stay(&mut walk, 4, &areas, 500).is_empty());
        stay(&mut walk, 5, &areas, 1);
        stay(&mut walk, 6, &areas, 1);
        assert_eq!(stay(&mut walk, 7, &areas, LEAVE_TICKS), ["B"]);
    }

    #[test]
    fn teleport_death_dimension_change_login_and_a_vanished_colony_are_silent() {
        let areas = [area("a", 0, 3)];
        let mut walk = Walk::new();
        assert!(stay(&mut walk, 4, &areas, 100).is_empty());
        stay(&mut walk, 3, &areas, 5);
        assert!(stay(&mut walk, 40, &areas, 100).is_empty());
        stay(&mut walk, 3, &areas, 5);
        assert_eq!(walk.tick(None, &areas), None);
        assert!(stay(&mut walk, 4, &areas, 100).is_empty());
        stay(&mut walk, 3, &areas, 5);
        assert!(stay(&mut walk, 4, &[], 100).is_empty());
        assert!(stay(&mut walk, 4, &areas, 100).is_empty());
    }

    #[test]
    fn a_discovered_colony_is_not_left_but_leaving_into_one_is_said() {
        let areas = [area("a", 0, 3), Area { discovered: true, ..area("d", 4, 6) }];
        let mut walk = Walk::new();
        stay(&mut walk, 3, &areas, 5);
        assert_eq!(stay(&mut walk, 4, &areas, LEAVE_TICKS), ["A"]);
        stay(&mut walk, 5, &areas, 1);
        stay(&mut walk, 6, &areas, 1);
        assert!(stay(&mut walk, 7, &areas, 100).is_empty());
    }

    #[test]
    fn biome_titles_need_the_rule_and_never_show_inside_any_colony() {
        let areas = [area("a", 0, 3), Area { discovered: true, ..area("d", 5, 6) }];
        assert!(!biome_title_allowed(false, Some(&areas), Some([9, 0])));
        assert!(biome_title_allowed(true, Some(&areas), Some([9, 0])));
        assert!(!biome_title_allowed(true, Some(&areas), Some([2, 0])));
        assert!(!biome_title_allowed(true, Some(&areas), Some([5, 0])));
        assert!(biome_title_allowed(true, Some(&areas), None));
        assert!(!biome_title_allowed(true, None, Some([9, 0])));
    }

    #[test]
    fn the_leaving_region_surrounds_the_player_and_names_the_colony() {
        let left = Departure { id: "a".into(), label: "Ash".into(), color: 7 };
        let region = leaving_region(&left, [10, -2], 3, "Leaving %s");
        assert_eq!((region.id.as_str(), region.title.as_str(), region.color), ("leaving-3", "Leaving Ash", 7));
        assert_eq!(region.chunks.len(), 9);
        assert!(region.chunks.contains(&[9, -3]) && region.chunks.contains(&[11, -1]));
    }
}
