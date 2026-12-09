use super::build::Targets;
use super::paper::{MAX_PAPER_ROWS, PaperView, Row, Rows, Tone, targets};
use super::registry::{TabDef, Window};
use super::view::{Body, Txt, View};
use crate::core::build_menu::{self, Category};
use crate::core::build_orders;
use crate::core::build_supply;
use crate::core::camp::Camp;
use crate::core::permissions::Action;
use crate::core::screens::{Click, Live, Screen};
use crate::core::work_orders_ui as wo;
use crate::line;

pub const PLACED_SLOT: u8 = 7;

pub const STRUCTURE: TabDef = TabDef::opens(Window::Build, "foundry:build/structure", "main", "ui.foundry_settlements.build_tab_structure", 100, Screen::Build(0));
pub const PRODUCTION: TabDef = TabDef::opens(Window::Build, "foundry:build/production", "settings", "ui.foundry_settlements.build_tab_production", 200, Screen::Build(1));
pub const FURNITURE: TabDef = TabDef::opens(Window::Build, "foundry:build/furniture", "happiness", "ui.foundry_settlements.build_tab_furniture", 300, Screen::Build(2));
pub const STORAGE: TabDef = TabDef::opens(Window::Build, "foundry:build/storage", "inventory", "ui.foundry_settlements.build_tab_storage", 400, Screen::Build(3));
pub const DEFENCE: TabDef = TabDef::opens(Window::Build, "foundry:build/defence", "workers", "ui.foundry_settlements.build_tab_defence", 500, Screen::Build(4));
pub const DECOR: TabDef = TabDef::opens(Window::Build, "foundry:build/decor", "requests", "ui.foundry_settlements.build_tab_decor", 600, Screen::Build(5));
pub const HUTS: TabDef = TabDef::opens(Window::Build, "foundry:build/huts", "stats", "ui.foundry_settlements.build_tab_huts", 700, Screen::Build(6));
pub const PLACED: TabDef = TabDef::opens(Window::Build, "foundry:build/placed", "requests", "ui.foundry_settlements.build_tab_placed", 800, Screen::Build(PLACED_SLOT));

pub fn view(camp: &Camp, screen: Screen, viewer: u128, live: &Live, scroll: u16) -> Option<(View, Targets)> {
    let Screen::Build(slot) = screen else { return None };
    if slot == PLACED_SLOT {
        return Some(placed_view(camp, viewer, live, scroll));
    }
    let category = Category::from_u8(slot).unwrap_or(Category::Structure);
    let tab = category as u8;
    let entries = build_menu::by_category(camp, category, |id| camp.rt.mods.iter().any(|m| m == id));
    let mut b = Rows::new(camp, viewer);
    let waiting: Vec<_> = wo::sorted(camp)
        .into_iter()
        .filter_map(|o| build_supply::needs_line(camp.order_missing(o.id)).map(|needs| (wo::title(o), needs)))
        .collect();
    if !waiting.is_empty() {
        b.push(Row::Header(Txt::key("ui.foundry_settlements.build_waiting_header")));
        for (order_title, needs) in waiting.into_iter().take(6) {
            b.push(Row::Item {
                title: Txt::from(order_title),
                sub: Txt::from(needs),
                tone: Tone::Bad,
                act: false,
            });
        }
    }
    let mut any_locked = false;
    let room = MAX_PAPER_ROWS.saturating_sub(b.rows.len());
    for entry in entries.into_iter().take(room) {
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

fn placed_view(camp: &Camp, viewer: u128, live: &Live, scroll: u16) -> (View, Targets) {
    let manage = camp.can(viewer, Action::ManageHuts);
    let mut b = Rows::new(camp, viewer);
    let mut order_ids: Vec<u32> = Vec::new();
    b.button(
        Some(Txt::key("ui.foundry_settlements.build_deconstruct_lead")),
        Txt::key("ui.foundry_settlements.build_deconstruct_btn"),
        Some(Txt::key("ui.foundry_settlements.build_deconstruct_tip")),
        Click::BuildDeconstruct,
        manage,
        false,
    );
    order_ids.push(0);
    let open = wo::sorted(camp);
    let open_count = open.len();
    for o in open.into_iter().take(MAX_PAPER_ROWS.saturating_sub(1)) {
        let (placed, total) = live.orders.iter().find(|x| x.0 == o.id).map_or((0, o.blueprint.parts.len() as u32), |x| (x.1, x.2));
        let missing = build_orders::missing_materials(camp, o, &live.stock);
        let sub = if let Some((item, n)) = missing.first() {
            let short = crate::core::modules::item_name(item);
            if missing.len() > 1 {
                Txt::from(line!("ui.foundry_settlements.build_placed_missing_more", "%s/%s · Needs %s %s +%s", placed, total, *n, short, missing.len() - 1))
            } else {
                Txt::from(line!("ui.foundry_settlements.build_placed_missing", "%s/%s · Needs %s %s", placed, total, *n, short))
            }
        } else {
            Txt::from(line!("ui.foundry_settlements.build_placed_progress", "%s/%s · %s", placed, total, o.stage.title()))
        };
        let tip = if !missing.is_empty() {
            Some(Txt::lit(format!("Needs: {}", build_menu::format_cost_full(&missing))))
        } else {
            None
        };
        b.push(Row::PlacedOrder {
            title: Txt::from(wo::title(o)),
            sub,
            priority: o.priority,
            can_cancel: build_orders::can_cancel_in_build_window(o),
            manage,
            tip,
        });
        order_ids.push(o.id);
    }
    if open_count == 0 {
        b.push(Row::text(Txt::key("ui.foundry_settlements.build_placed_empty"), Tone::Muted));
        order_ids.push(0);
    }
    let title = Txt::from(line!(
        "ui.foundry_settlements.build_title",
        "Build - %s",
        line!("ui.foundry_settlements.build_tab_placed", "Placed")
    ));
    let sub = Txt::from(line!("ui.foundry_settlements.build_placed_sub", "%s (%s orders)", &camp.name, open_count));
    let paper = PaperView {
        tab: PLACED_SLOT,
        title: title.clone(),
        sub,
        row_h: 24,
        rows: std::mem::take(&mut b.rows),
        back: false,
    };
    let view = View {
        title,
        scroll,
        manage,
        edit_perms: camp.can(viewer, Action::EditPermissions),
        hidden_tabs: 0,
        body: Body::Build(paper),
    };
    let mut t = targets(Screen::Build(PLACED_SLOT), std::mem::take(&mut b.clicks));
    t.ext.orders = order_ids;
    (view, t)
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
    fn placed_tab_renders_orders_resolves_priority_cancel_and_deconstruct() {
        let mut camp = Camp::new(1, "Ashford", [0, 64, 0]);
        let bp = crate::core::placement::block_blueprint("minecraft:oak_planks", "minecraft:oak_planks");
        let o1 = camp.place_order(bp.clone(), [4, 64, 0], 0, None, &[], None).unwrap();
        let o2 = camp.place_order(bp, [8, 64, 0], 0, None, &[], None).unwrap();
        camp.orders.iter_mut().find(|o| o.id == o2).unwrap().kind = crate::core::construction::Kind::Repair;
        let live = Live { orders: vec![(o1, 0, 1), (o2, 0, 1)], ..Default::default() };
        let (view, targets) = build::view(&camp, Screen::Build(PLACED_SLOT), camp.owner, &live, 0).unwrap();
        assert_eq!(View::decode(&view.encode()), Some(view.clone()));
        let tr = english();
        let frame = compose(&view, 0, &Env { measure: &measure, tr: &tr, pointer: [-1.0, -1.0], pressed: None });
        for cmd in &frame.cmds {
            if let Cmd::Text { text, .. } = cmd {
                assert!(!text.ends_with("...") && !text.ends_with('…'), "Placed tab truncated: {text}");
            }
        }
        assert_eq!(build::resolve(&targets, Id::new(Act::PaperRow, 0)), Some(Click::BuildDeconstruct));
        assert_eq!(build::resolve(&targets, Id::new(Act::OrderStep, 2 + 1)), Some(Click::OrderStep { id: o1, up: true }));
        assert_eq!(build::resolve(&targets, Id::new(Act::OrderStep, 2)), Some(Click::OrderStep { id: o1, up: false }));
        assert_eq!(build::resolve(&targets, Id::new(Act::OrderCancel, 1)), Some(Click::BuildOrderCancel { id: o1 }));
        let Body::Build(paper) = view.body else { panic!("expected Body::Build") };
        assert!(matches!(paper.rows[1], Row::PlacedOrder { can_cancel: true, .. }));
        assert!(matches!(paper.rows[2], Row::PlacedOrder { can_cancel: false, .. }));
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
