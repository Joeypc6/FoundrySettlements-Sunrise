use super::build::Targets;
use super::paper::{MAX_PAPER_ROWS, PaperView, Row, Rows, Tone, targets};
use super::registry::{TabDef, Window};
use super::view::{Body, BuildMaterial, BuildPalette, BuildTile, BuildTileKind, Txt, View};
use crate::core::build_menu::{self, Category};
use crate::core::build_orders;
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

fn palette_entries(camp: &Camp) -> Vec<build_menu::Entry> {
    build_menu::catalogue_for(camp).into_iter().filter(build_menu::Entry::palette_pickable).collect()
}

fn hidden_categories(entries: &[build_menu::Entry]) -> u32 {
    let mut populated = 0u32;
    for entry in entries {
        populated |= 1 << entry.category as u8;
    }
    ((1u32 << Category::ALL.len()) - 1) & !populated
}

fn rows_allowed(camp: &Camp, viewer: u128, click: &Click) -> bool {
    crate::core::screens::click_needs(click).is_none_or(|need| camp.can(viewer, need))
}

fn visible_category(slot: u8, hidden: u32) -> Option<Category> {
    Category::from_u8(slot).filter(|category| hidden & (1 << *category as u8) == 0)
        .or_else(|| Category::ALL.into_iter().find(|category| hidden & (1 << *category as u8) == 0))
}

fn palette_from_entries(camp: &Camp, category: Category, viewer: u128, live: &Live, entries: Vec<build_menu::Entry>, hidden: u32) -> (BuildPalette, Targets) {
    let mut rows = Rows::new(camp, viewer);
    let mut tiles = Vec::new();
    let mut push = |tile: BuildTile, click: Click| {
        tiles.push(tile);
        rows.clicks.push(click);
    };
    let manage = camp.can(viewer, Action::ManageHuts);
    push(BuildTile {
        kind: BuildTileKind::Cancel, icon: "minecraft:barrier".into(),
        title: Txt::key("screen.foundry_settlements.reactivate_cancel"), cost: Txt::lit(""),
        lock: None, tip: None, purpose: None, materials: Vec::new(), size: None, work_spot: false, has_materials: true, enabled: true,
    }, Click::Close);
    push(BuildTile {
        kind: BuildTileKind::Deconstruct, icon: "minecraft:iron_pickaxe".into(),
        title: Txt::key("ui.foundry_settlements.build_deconstruct_btn"), cost: Txt::lit(""),
        lock: None, tip: Some(Txt::key("ui.foundry_settlements.build_deconstruct_tip")),
        purpose: None, materials: Vec::new(), size: None, work_spot: false, has_materials: true, enabled: manage,
    }, if manage { Click::BuildDeconstruct } else { Click::Nothing });
    if category == Category::StorageZones {
        push(BuildTile {
            kind: BuildTileKind::RemoveZone, icon: String::new(),
            title: Txt::key("ui.foundry_settlements.build_zone_remove"),
            cost: Txt::key("ui.foundry_settlements.build_zone_remove_hint"),
            lock: None, tip: None, purpose: None, materials: Vec::new(), size: None, work_spot: false, has_materials: true, enabled: rows_allowed(camp, viewer, &Click::ZoneRemoveMode),
        }, if rows_allowed(camp, viewer, &Click::ZoneRemoveMode) { Click::ZoneRemoveMode } else { Click::Nothing });
        push(BuildTile {
            kind: BuildTileKind::Entry, icon: "minecraft:name_tag".into(),
            title: Txt::from(line!("ui.foundry_settlements.build_stockpile_rename", "Rename stockpile")), cost: Txt::from(line!("ui.foundry_settlements.build_stockpile_rename_hint", "Select a stockpile to rename")),
            lock: None, tip: None, purpose: None, materials: Vec::new(), size: None, work_spot: false, has_materials: true, enabled: manage,
        }, if manage { Click::ZoneRenameStockpile } else { Click::Nothing });
    }
    for entry in entries.into_iter().filter(|entry| entry.category == category) {
        let click = Click::BuildSelect { entry_id: entry.id.clone() };
        let enabled = entry.locked.is_none() && rows_allowed(camp, viewer, &click);
        let (purpose, size, work_spot) = entry.hover_details();
        let materials: Vec<BuildMaterial> = entry.cost.iter().map(|(item, need)| {
            let in_stock = live.stock.get(item).copied().unwrap_or(0);
            let task_reserved = camp.rt.reserved.iter().filter(|((_, reserved_item), _)| reserved_item == item).fold(0u32, |total, (_, count)| total.saturating_add(*count));
            let have = in_stock.saturating_sub(camp.rt.build_supply.reserved_total(item).saturating_add(task_reserved));
            BuildMaterial { item: item.clone(), name: Txt::lit(crate::core::modules::item_name(item)), have, need: *need }
        }).collect();
        let has_materials = materials.iter().all(|material| material.have >= material.need);
        let secondary_lock = match (&entry.target, &entry.locked) {
            (build_menu::EntryTarget::Block { block, .. }, Some(build_menu::LockReason::Research(_))) => {
                crate::core::blueprint::MOD_BLOCKS.iter().find(|m| m.block == block).and_then(|m| build_menu::mod_block_tier_lock(camp, m))
            }
            _ => None,
        };
        let tile = BuildTile {
            kind: BuildTileKind::Entry,
            icon: entry.icon,
            title: if matches!(&entry.target, build_menu::EntryTarget::Block { block, .. } if block == crate::core::prison::WARDEN_DESK) {
                Txt::key("ui.foundry_settlements.build_warden_hut")
            } else {
                Txt::from(entry.name)
            },
            cost: Txt::from(build_menu::format_cost(&entry.cost)),
            lock: entry.locked.as_ref().map(|reason| Txt::from(reason.line())),
            tip: secondary_lock.map(|reason| Txt::from(reason.line())).or_else(|| (entry.locked.is_none() && entry.cost.len() > 2).then(|| Txt::lit(build_menu::format_cost_full(&entry.cost)))),
            purpose: purpose.map(Txt::from), materials,
            size, work_spot,
            has_materials,
            enabled,
        };
        push(tile, if enabled { click } else { Click::Nothing });
    }
    let mut target = targets(Screen::Build(category as u8), rows.clicks);
    target.ext.hidden_tabs = hidden;
    (BuildPalette { category: category as u8, tiles }, target)
}

pub fn view(camp: &Camp, screen: Screen, viewer: u128, live: &Live, scroll: u16) -> Option<(View, Targets)> {
    let Screen::Build(slot) = screen else { return None };
    let entries = palette_entries(camp);
    let hidden = hidden_categories(&entries);
    if slot == PLACED_SLOT {
        let (mut view, mut targets) = placed_view(camp, viewer, live, scroll);
        view.hidden_tabs = hidden;
        targets.ext.hidden_tabs = hidden;
        return Some((view, targets));
    }
    let category = visible_category(slot, hidden)?;
    let (palette, targets) = palette_from_entries(camp, category, viewer, live, entries, hidden);
    let title = Txt::from(line!("ui.foundry_settlements.build_title", "Build - %s", category.title_line()));
    let view = View {
        title,
        scroll,
        manage: camp.can(viewer, Action::ManageHuts),
        edit_perms: camp.can(viewer, Action::EditPermissions),
        hidden_tabs: hidden,
        body: Body::BuildPalette(palette),
    };
    Some((view, targets))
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
        let calculated = build_orders::missing_materials(camp, o, &live.stock);
        let missing = if camp.order_missing(o.id).is_empty() { calculated.as_slice() } else { camp.order_missing(o.id) };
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
            Some(Txt::lit(format!("Needs: {}", build_menu::format_cost_full(missing))))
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
    let paper = PaperView { offer_base: 0,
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
    use crate::core::ui::view::{MAX_BUILD_PALETTE_BYTES, MAX_BUILD_PALETTE_TILES};
    use crate::core::ui::wire::Writer;

    fn measure(s: &str) -> f32 {
        s.chars().count() as f32 * 6.0
    }

    fn test_palette(camp: &Camp, category: Category, viewer: u128, live: &Live) -> (BuildPalette, Targets) {
        let entries = palette_entries(camp);
        let hidden = hidden_categories(&entries);
        palette_from_entries(camp, category, viewer, live, entries, hidden)
    }

    #[test]
    fn empty_category_is_absent_from_the_strip_and_clicks() {
        let camp = Camp::new(1, "Ashford", [0, 64, 0]);
        let mut entries = palette_entries(&camp);
        entries.retain(|entry| entry.category != Category::Structure);
        let hidden = hidden_categories(&entries);
        assert_eq!(visible_category(Category::Structure as u8, hidden), Some(Category::Production));
        assert!(super::super::registry::shown(Window::Build, hidden).all(|(slot, _)| slot != Category::Structure as u8));
        let (_, targets) = palette_from_entries(&camp, Category::Production, camp.owner, &Live::default(), entries, hidden);
        assert_eq!(build::resolve(&targets, Id::new(Act::PaperTab, Category::Structure as u16)), None);
        assert_eq!(build::resolve(&targets, Id::new(Act::PaperTab, PLACED_SLOT as u16)), Some(Click::Open(Screen::Build(PLACED_SLOT))));
    }

    #[test]
    fn category_visibility_and_fallback_follow_pickable_entries() {
        let camp = Camp::new(1, "Ashford", [0, 64, 0]);
        let live = Live::default();
        let hidden = hidden_categories(&palette_entries(&camp));
        let first = Category::ALL.into_iter().find(|category| hidden & (1 << *category as u8) == 0).unwrap();
        for category in Category::ALL {
            let entries: Vec<_> = build_menu::by_category(&camp, category, |_| false).into_iter().filter(|e| e.palette_pickable()).collect();
            assert_eq!(hidden & (1 << category as u8) != 0, entries.is_empty());
            let (view, target) = build::view(&camp, Screen::Build(category as u8), camp.owner, &live, 0).unwrap();
            assert_eq!(view.hidden_tabs, target.ext.hidden_tabs);
            let Body::BuildPalette(palette) = view.body else { panic!("expected palette") };
            assert_eq!(palette.category, if entries.is_empty() { first as u8 } else { category as u8 });
            for candidate in Category::ALL {
                let pressed = build::resolve(&target, Id::new(Act::PaperTab, candidate as u16));
                assert_eq!(pressed.is_some(), hidden & (1 << candidate as u8) == 0);
            }
        }
        let (placed, target) = build::view(&camp, Screen::Build(PLACED_SLOT), camp.owner, &live, 0).unwrap();
        assert_eq!(placed.hidden_tabs, hidden);
        assert_eq!(target.ext.hidden_tabs, hidden);
    }

    #[test]
    fn modded_tiles_keep_vanilla_materials_and_zones_keep_vanilla_icons() {
        let camp = Camp::new(1, "Ashford", [0, 64, 0]);
        let live = Live::default();
        let entry = build_menu::catalogue_for(&camp).into_iter().find(|e| matches!(&e.target, build_menu::EntryTarget::Block { block, .. } if !block.starts_with("minecraft:")) && e.cost.iter().any(|(item, _)| item.starts_with("minecraft:"))).expect("modded block using vanilla materials");
        let (palette, _) = test_palette(&camp, entry.category, camp.owner, &live);
        let tile = palette.tiles.iter().find(|tile| tile.icon == entry.icon).unwrap();
        assert!(tile.materials.iter().any(|material| material.item.starts_with("minecraft:")));
        let (zones, _) = test_palette(&camp, Category::StorageZones, camp.owner, &live);
        assert!(zones.tiles.iter().any(|tile| tile.kind == BuildTileKind::Entry && tile.icon == "minecraft:wheat"));
    }

    #[test]
    fn palette_round_trips_and_rejects_malformed_data() {
        use crate::core::ui::wire::Reader;
        let camp = Camp::new(1, "Ashford", [0, 64, 0]);
        for category in Category::ALL {
            let (palette, _) = test_palette(&camp, category, camp.owner, &Live::default());
            let mut writer = Writer::default();
            palette.write(&mut writer);
            assert!(writer.buf.len() <= MAX_BUILD_PALETTE_BYTES);
            let mut reader = Reader::new(&writer.buf);
            assert_eq!(BuildPalette::read(&mut reader), Some(palette));
            assert!(reader.done());
            for end in 0..writer.buf.len() {
                assert!(BuildPalette::read(&mut Reader::new(&writer.buf[..end])).is_none());
            }
            let mut bad = writer.buf.clone();
            bad[0] = 255;
            assert!(BuildPalette::read(&mut Reader::new(&bad)).is_none());
            bad = writer.buf.clone();
            bad[1..3].copy_from_slice(&u16::MAX.to_le_bytes());
            assert!(BuildPalette::read(&mut Reader::new(&bad)).is_none());
            bad = writer.buf.clone();
            bad[3..5].copy_from_slice(&u16::MAX.to_le_bytes());
            assert!(BuildPalette::read(&mut Reader::new(&bad)).is_none());
        }
    }

    #[test]
    fn shipped_palettes_fit_budget_with_all_mods_and_full_stock() {
        let mut camp = Camp::new(1, "Ashford", [0, 64, 0]);
        camp.rt.mods = crate::core::blueprint::MOD_BLOCKS.iter().map(|m| m.block.to_owned()).collect();
        let mut live = Live::default();
        for entry in build_menu::catalogue(&camp, |_| true) {
            for (item, _) in entry.cost { live.stock.insert(item, u32::MAX); }
        }
        for category in Category::ALL {
            let entries: Vec<_> = build_menu::by_category(&camp, category, |id| camp.rt.mods.iter().any(|m| m == id)).into_iter().filter(|e| e.palette_pickable()).collect();
            let (palette, targets) = test_palette(&camp, category, camp.owner, &live);
            let offset = if category == Category::StorageZones { 4 } else { 2 };
            assert_eq!(palette.tiles.len(), entries.len() + offset, "{category:?} lost entries");
            assert!(palette.tiles.len() <= MAX_BUILD_PALETTE_TILES);
            for (i, entry) in entries.iter().enumerate() {
                let expected = entry.locked.is_none().then(|| Click::BuildSelect { entry_id: entry.id.clone() });
                assert_eq!(build::resolve(&targets, Id::new(Act::PaperRow, (i + offset) as u16)), expected);
                assert_eq!(palette.tiles[i + offset].materials.len(), entry.cost.len());
            }
            let mut writer = Writer::default();
            palette.write(&mut writer);
            assert!(writer.buf.len() <= MAX_BUILD_PALETTE_BYTES, "{category:?}: {} bytes", writer.buf.len());
            let view = super::view(&camp, Screen::Build(category as u8), camp.owner, &live, 0).unwrap().0;
            assert_eq!(View::decode(&view.encode()), Some(view));
        }
    }

    #[test]
    fn palette_preserves_server_targets_locks_and_material_state() {
        let camp = Camp::new(1, "Ashford", [0, 64, 0]);
        let live = Live::default();
        for category in Category::ALL {
            let entries: Vec<_> = build_menu::by_category(&camp, category, |id| camp.rt.mods.iter().any(|m| m == id)).into_iter().filter(|e| e.palette_pickable()).collect();
            let (palette, targets) = test_palette(&camp, category, camp.owner, &live);
            assert_eq!(palette.category, category as u8);
            let offset = if category == Category::StorageZones { 4 } else { 2 };
            assert_eq!(palette.tiles.len(), entries.len() + offset, "{category:?} lost entries");
            assert_eq!(palette.tiles[0].kind, BuildTileKind::Cancel);
            assert_eq!(palette.tiles[1].kind, BuildTileKind::Deconstruct);
            assert_eq!(build::resolve(&targets, Id::new(Act::PaperRow, 0)), Some(Click::Close));
            assert_eq!(build::resolve(&targets, Id::new(Act::PaperRow, 1)), Some(Click::BuildDeconstruct));
            for (i, entry) in entries.iter().enumerate() {
                let tile = &palette.tiles[i + offset];
                assert_eq!(tile.lock.is_some(), entry.locked.is_some());
                assert_eq!(tile.has_materials, crate::core::placement::missing_materials(&entry.cost, &live.stock).is_empty());
                assert_eq!(tile.materials.len(), entry.cost.len());
                for (material, (item, need)) in tile.materials.iter().zip(&entry.cost) {
                    assert_eq!((&material.item, material.need), (item, *need));
                    assert_eq!(material.have, 0);
                }
                assert_eq!(tile.size.is_some(), !matches!(&entry.target, build_menu::EntryTarget::Zone(_)));
                let expected = entry.locked.is_none().then(|| Click::BuildSelect { entry_id: entry.id.clone() });
                assert_eq!(build::resolve(&targets, Id::new(Act::PaperRow, (i + offset) as u16)), expected);
            }
            if category == Category::StorageZones {
                let i = 2;
                assert_eq!(palette.tiles[i].kind, BuildTileKind::RemoveZone);
                assert_eq!(build::resolve(&targets, Id::new(Act::PaperRow, i as u16)), Some(Click::ZoneRemoveMode));
                assert_eq!(build::resolve(&targets, Id::new(Act::PaperRow, 3)), Some(Click::ZoneRenameStockpile));
            }
        }
        let entries: Vec<_> = build_menu::by_category(&camp, Category::Furniture, |_| false).into_iter().filter(|e| e.palette_pickable()).collect();
        let entry = entries.iter().find(|e| !e.cost.is_empty()).unwrap();
        let mut stocked = Live::default();
        for (item, count) in &entry.cost { stocked.stock.insert(item.clone(), *count); }
        let (palette, _) = test_palette(&camp, Category::Furniture, camp.owner, &stocked);
        let i = entries.iter().position(|e| e.id == entry.id).unwrap();
        assert!(palette.tiles[i + 2].has_materials);
        assert!(palette.tiles[i + 2].materials.iter().all(|m| m.have == m.need));
    }

    #[test]
    fn tile_have_count_excludes_build_supply_and_task_reservations() {
        let camp = Camp::new(1, "Ashford", [0, 64, 0]);
        let entry = build_menu::by_category(&camp, Category::Furniture, |_| true).into_iter().find(|e| e.palette_pickable() && !e.cost.is_empty()).unwrap();
        let (item, need) = &entry.cost[0];
        let mut live = Live::default();
        for (material, count) in &entry.cost { live.stock.insert(material.clone(), *count); }
        live.stock.insert(item.clone(), need + 5);
        let pos = [0, 64, 0];
        let mut camp = camp;
        camp.rt.build_supply.set_order(1, vec![(pos, item.clone(), 2)], vec![]);
        camp.rt.reserved.insert((pos, item.clone()), 1);
        let (palette, targets) = test_palette(&camp, Category::Furniture, camp.owner, &live);
        let index = (0..palette.tiles.len()).find(|&i| build::resolve(&targets, Id::new(Act::PaperRow, i as u16)) == Some(Click::BuildSelect { entry_id: entry.id.clone() })).unwrap();
        let tile = &palette.tiles[index];
        assert_eq!(tile.materials[0].have, need + 2);
        assert!(tile.has_materials);
    }

    #[test]
    fn build_window_sends_every_palette_and_survives_wire() {
        let camp = Camp::new(1, "Ashford", [0, 64, 0]);
        let live = Live::default();
        let tr = english();
        for cat in Category::ALL {
            let screen = Screen::Build(cat as u8);
            let (view, targets) = build::view(&camp, screen, camp.owner, &live, 0).unwrap();
            assert_eq!(View::decode(&view.encode()), Some(view.clone()), "{cat:?} wire round trip");
            let Body::BuildPalette(palette) = &view.body else { panic!("expected palette") };
            let expected = if view.hidden_tabs & (1 << cat as u8) == 0 { cat } else { Category::ALL.into_iter().find(|c| view.hidden_tabs & (1 << *c as u8) == 0).unwrap() };
            assert_eq!(palette.category, expected as u8);
            assert_eq!(view.body.strip(), Some(Window::Build));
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
            for category in Category::ALL {
                let actual = build::resolve(&targets, Id::new(Act::PaperTab, category as u16));
                let expected = (view.hidden_tabs & (1 << category as u8) == 0).then_some(Click::Open(Screen::Build(category as u8)));
                assert_eq!(actual, expected);
            }
            assert_eq!(build::resolve(&targets, Id::new(Act::PaperTab, PLACED_SLOT as u16)), Some(Click::Open(Screen::Build(PLACED_SLOT))));
        }
    }

    #[test]
    fn clicking_unlocked_entry_resolves_and_locked_entry_does_not() {
        let camp = Camp::new(1, "Ashford", [0, 64, 0]);
        let live = Live::default();
        let (view, targets) = build::view(&camp, Screen::Build(Category::Huts as u8), camp.owner, &live, 0).unwrap();
        let Body::BuildPalette(palette) = view.body else { panic!("expected palette") };
        let unlocked_idx = palette.tiles.iter().position(|t| t.kind == BuildTileKind::Entry && t.lock.is_none() && t.enabled).unwrap();
        let locked_idx = palette.tiles.iter().position(|t| t.lock.is_some() && !t.enabled).unwrap();
        assert!(matches!(build::resolve(&targets, Id::new(Act::PaperRow, unlocked_idx as u16)), Some(Click::BuildSelect { .. })));
        assert_eq!(build::resolve(&targets, Id::new(Act::PaperRow, locked_idx as u16)), None);
        assert_eq!(build::resolve(&targets, Id::new(Act::PaperRow, palette.tiles.len() as u16)), None);
        let (view, targets) = build::view(&camp, Screen::Build(Category::Huts as u8), camp.owner + 1, &live, 0).unwrap();
        let Body::BuildPalette(palette) = view.body else { panic!("expected palette") };
        assert!(palette.tiles.iter().filter(|t| t.kind == BuildTileKind::Entry).all(|t| !t.enabled));
        assert_eq!(build::resolve(&targets, Id::new(Act::PaperRow, unlocked_idx as u16)), None);
    }

    #[test]
    fn placed_tab_renders_orders_resolves_priority_cancel_and_deconstruct() {
        let mut camp = Camp::new(1, "Ashford", [0, 64, 0]);
        let bp = crate::core::placement::block_blueprint("minecraft:oak_planks", "minecraft:oak_planks");
        let o1 = camp.place_order(bp.clone(), [4, 64, 0], 0, None, &[], None).unwrap();
        let o2 = camp.place_order(bp, [8, 64, 0], 0, None, &[], None).unwrap();
        camp.rt.build_supply.set_order(o1, vec![], vec![("minecraft:oak_planks".into(), 42)]);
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
        let Row::PlacedOrder { sub, .. } = &paper.rows[1] else { panic!("expected order") };
        assert!(sub.render(&tr).contains("42"));
        assert!(matches!(paper.rows[2], Row::PlacedOrder { can_cancel: false, .. }));
    }

    #[test]
    fn storage_tab_exposes_remove_zone_row_for_managers() {
        let camp = Camp::new(1, "Ashford", [0, 64, 0]);
        let live = Live::default();
        let (view, targets) = build::view(&camp, Screen::Build(Category::StorageZones as u8), camp.owner, &live, 0).unwrap();
        let Body::BuildPalette(palette) = view.body else { panic!("expected palette") };
        let index = palette.tiles.iter().position(|t| t.kind == BuildTileKind::RemoveZone).unwrap() as u16;
        assert_eq!(build::resolve(&targets, Id::new(Act::PaperRow, index)), Some(Click::ZoneRemoveMode));
        assert_eq!(build::resolve(&targets, Id::new(Act::PaperRow, 3)), Some(Click::ZoneRenameStockpile));
        let (palette, targets) = test_palette(&camp, Category::StorageZones, 2, &live);
        assert!(!palette.tiles[3].enabled);
        assert_eq!(build::resolve(&targets, Id::new(Act::PaperRow, 3)), None);
    }

    #[test]
    fn warden_block_tile_uses_the_localized_hut_name() {
        let camp = Camp::new(1, "Ashford", [0, 64, 0]);
        let (palette, _) = test_palette(&camp, Category::Defence, camp.owner, &Live::default());
        let tile = palette.tiles.iter().find(|tile| tile.icon == crate::core::prison::WARDEN_DESK).unwrap();
        for (json, expected) in [
            (include_str!("../../../assets/foundry_settlements/lang/en_us.json"), "Warden hut"),
            (include_str!("../../../assets/foundry_settlements/lang/de_de.json"), "Wärterhütte"),
        ] {
            let lang: serde_json::Value = serde_json::from_str(json).unwrap();
            assert_eq!(tile.title.render(&|key| lang[key].as_str().map(str::to_owned)), expected);
        }
    }
}
