use super::build::Targets;
use super::paper::{MAX_PAPER_ROWS, PaperView, Row, Rows, Tone, targets};
use super::registry::{TabDef, Window};
use super::view::{Body, Txt, View};
use crate::core::build_menu::{self, Category};
use crate::core::camp::Camp;
use crate::core::permissions::Action;
use crate::core::screens::{Click, Screen};
use crate::line;

pub const STRUCTURE: TabDef = TabDef::opens(Window::Build, "foundry:build/structure", "main", "ui.foundry_settlements.build_tab_structure", 100, Screen::Build(0));
pub const PRODUCTION: TabDef = TabDef::opens(Window::Build, "foundry:build/production", "settings", "ui.foundry_settlements.build_tab_production", 200, Screen::Build(1));
pub const FURNITURE: TabDef = TabDef::opens(Window::Build, "foundry:build/furniture", "happiness", "ui.foundry_settlements.build_tab_furniture", 300, Screen::Build(2));
pub const STORAGE: TabDef = TabDef::opens(Window::Build, "foundry:build/storage", "inventory", "ui.foundry_settlements.build_tab_storage", 400, Screen::Build(3));
pub const DEFENCE: TabDef = TabDef::opens(Window::Build, "foundry:build/defence", "workers", "ui.foundry_settlements.build_tab_defence", 500, Screen::Build(4));
pub const DECOR: TabDef = TabDef::opens(Window::Build, "foundry:build/decor", "requests", "ui.foundry_settlements.build_tab_decor", 600, Screen::Build(5));
pub const HUTS: TabDef = TabDef::opens(Window::Build, "foundry:build/huts", "stats", "ui.foundry_settlements.build_tab_huts", 700, Screen::Build(6));

pub fn view(camp: &Camp, screen: Screen, viewer: u128, scroll: u16) -> Option<(View, Targets)> {
    let Screen::Build(slot) = screen else { return None };
    let category = Category::from_u8(slot).unwrap_or(Category::Structure);
    let tab = category as u8;
    let entries = build_menu::by_category(camp, category, |id| camp.rt.mods.iter().any(|m| m == id));
    let mut b = Rows::new(camp, viewer);
    let mut any_locked = false;
    for entry in entries.into_iter().take(MAX_PAPER_ROWS) {
        let click = Click::BuildSelect { entry_id: entry.id.clone() };
        let locked = entry.locked.as_ref().map(|r| Txt::from(r.line()));
        if locked.is_some() {
            any_locked = true;
        }
        let cost = Txt::from(build_menu::format_cost(&entry.cost));
        let tip = if entry.cost.len() > 2 {
            Some(Txt::lit(build_menu::format_cost_full(&entry.cost)))
        } else {
            None
        };
        let act = locked.is_none() && b.allowed(&click);
        let row = Row::Build {
            icon: entry.icon,
            title: Txt::from(entry.name),
            cost,
            lock: locked,
            tip,
            act,
        };
        if act {
            b.act(row, click);
        } else {
            b.push(row);
        }
    }
    if category == Category::StorageZones && b.rows.len() < MAX_PAPER_ROWS {
        let click = Click::ZoneRemoveMode;
        let act = b.allowed(&click);
        let row = Row::Build {
            icon: "minecraft:barrier".to_owned(),
            title: Txt::key("ui.foundry_settlements.build_zone_remove"),
            cost: Txt::key("ui.foundry_settlements.build_zone_remove_hint"),
            lock: None,
            tip: None,
            act,
        };
        if act {
            b.act(row, click);
        } else {
            b.push(row);
        }
    }
    if b.rows.is_empty() {
        b.push(Row::text(Txt::key("ui.foundry_settlements.build_empty"), Tone::Muted));
    }
    let title = Txt::from(line!("ui.foundry_settlements.build_title", "Build - %s", category.title_line()));
    let sub = Txt::from(line!("ui.foundry_settlements.build_sub", "%s (%s entries)", &camp.name, b.rows.len()));
    let paper = PaperView {
        tab,
        title: title.clone(),
        sub,
        row_h: if any_locked { 30 } else { 24 },
        rows: std::mem::take(&mut b.rows),
        back: false,
    };
    let view = View {
        title,
        scroll,
        manage: camp.can(viewer, Action::ManageHuts),
        edit_perms: camp.can(viewer, Action::EditPermissions),
        hidden_tabs: 0,
        body: Body::Build(paper),
    };
    Some((view, targets(Screen::Build(tab), std::mem::take(&mut b.clicks))))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::ui::build;
    use crate::core::ui::compose::{self, Cmd, Env, compose};
    use crate::core::ui::ids::{Act, Id};
    use crate::core::ui::paper_tests::english;
    use crate::core::screens::Live;

    fn measure(s: &str) -> f32 {
        s.chars().count() as f32 * 6.0
    }

    #[test]
    fn build_window_renders_every_tab_without_truncation_and_survives_wire() {
        let camp = Camp::new(1, "Ashford", [0, 64, 0]);
        let live = Live::default();
        let tr = english();
        for cat in Category::ALL {
            let screen = Screen::Build(cat as u8);
            let (view, targets) = build::view(&camp, screen, camp.owner, &live, 0).unwrap();
            assert_eq!(View::decode(&view.encode()), Some(view.clone()), "{cat:?} wire round trip");
            let max_scroll = compose::list_geom(&view).unwrap().max_scroll();
            for scroll in 0..=max_scroll {
                let frame = compose(&view, scroll, &Env { measure: &measure, tr: &tr, pointer: [-1.0, -1.0], pressed: None });
                for cmd in &frame.cmds {
                    if let Cmd::Text { text, .. } = cmd {
                        assert!(!text.ends_with("...") && !text.ends_with('…'), "{cat:?} scroll {scroll} truncated: {text}");
                    }
                }
            }
            assert_eq!(build::resolve(&targets, Id::new(Act::Close, 0)), Some(Click::Close));
            assert_eq!(build::resolve(&targets, Id::new(Act::PaperTab, 0)), Some(Click::Open(Screen::Build(0))));
        }
    }

    #[test]
    fn clicking_unlocked_entry_resolves_and_locked_entry_does_not() {
        let camp = Camp::new(1, "Ashford", [0, 64, 0]);
        let live = Live::default();
        let (view, targets) = build::view(&camp, Screen::Build(Category::Huts as u8), camp.owner, &live, 0).unwrap();
        let Body::Build(paper) = view.body else { panic!("expected Body::Build") };
        let unlocked_idx = paper.rows.iter().position(|r| matches!(r, Row::Build { lock: None, act: true, .. })).unwrap();
        let locked_idx = paper.rows.iter().position(|r| matches!(r, Row::Build { lock: Some(_), act: false, .. })).unwrap();
        assert!(matches!(build::resolve(&targets, Id::new(Act::PaperRow, unlocked_idx as u16)), Some(Click::BuildSelect { .. })));
        assert_eq!(build::resolve(&targets, Id::new(Act::PaperRow, locked_idx as u16)), None);
    }

    #[test]
    fn storage_tab_exposes_remove_zone_row_for_managers() {
        let camp = Camp::new(1, "Ashford", [0, 64, 0]);
        let live = Live::default();
        let (view, targets) = build::view(&camp, Screen::Build(Category::StorageZones as u8), camp.owner, &live, 0).unwrap();
        let Body::Build(paper) = view.body else { panic!("expected Body::Build") };
        let last = (paper.rows.len() - 1) as u16;
        assert_eq!(build::resolve(&targets, Id::new(Act::PaperRow, last)), Some(Click::ZoneRemoveMode));
    }
}
