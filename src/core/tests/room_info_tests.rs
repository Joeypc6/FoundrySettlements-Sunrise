//! RM3-room-screen: the rooms list, the room page, keys over rescans, colonist icons, Jade lines.

use super::*;
use crate::core::camp::Camp;
use crate::core::rooms::{Hint, Space, scan};
use crate::core::screens::{self, Click, Live, Screen};
use crate::core::{BlockView, Pos};
use std::collections::HashMap;

#[derive(Default)]
pub(crate) struct Grid {
    blocks: HashMap<Pos, String>,
}

impl Space for Grid {
    fn block(&self, p: Pos) -> BlockView {
        match self.blocks.get(&p) {
            Some(id) => BlockView::Block { id: id.clone(), mature: false },
            None if p[1] < 64 => BlockView::Block { id: "minecraft:stone".into(), mature: false },
            None => BlockView::Air,
        }
    }
}

impl Grid {
    fn set(&mut self, p: Pos, id: &str) {
        self.blocks.insert(p, id.to_owned());
    }
    /// A 5 x 5 x 3 hut with its west wall at x = `x0 - 1`; returns the scan bounds.
    pub(crate) fn hut(&mut self, x0: i32) -> (Pos, Pos) {
        for x in x0 - 1..=x0 + 5 {
            for z in -1..=5 {
                for y in 64..67 {
                    if x == x0 - 1 || x == x0 + 5 || z == -1 || z == 5 {
                        self.set([x, y, z], "minecraft:oak_planks");
                    }
                }
                self.set([x, 67, z], "minecraft:oak_planks");
            }
        }
        ([x0 - 1, 64, -1], [x0 + 5, 67, 5])
    }
}

pub(crate) fn camp_with_rooms(huts: &[(i32, u32)]) -> (Camp, Grid) {
    let mut g = Grid::default();
    let mut camp = Camp::new(7, "Test", [0, 64, 0]);
    for &(x0, id) in huts {
        let b = g.hut(x0);
        let s = scan(&g, b, Hint::default(), id).unwrap();
        camp.rt.rooms.rooms.extend(s.rooms);
    }
    (camp, g)
}

fn en(l: &Line) -> String {
    l.to_english()
}

fn window(camp: &Camp, screen: Screen) -> (crate::core::ui::rooms::Rooms, crate::core::ui::build::Targets) {
    let (view, targets) = crate::core::ui::build::view(camp, screen, camp.owner, &Live::default(), 0).unwrap();
    let crate::core::ui::view::Body::Rooms(r) = view.body else { panic!("the rooms window") };
    (r, targets)
}

fn text(t: &crate::core::ui::view::Txt) -> String {
    let en: serde_json::Value = serde_json::from_str(include_str!("../../../assets/foundry_settlements/lang/en_us.json")).unwrap();
    t.render(&|k| en.get(k).and_then(|v| v.as_str()).map(str::to_owned))
}

#[test]
fn rooms_window_lists_sorted_by_distance() {
    use crate::core::ui::ids::{Act, Id};
    let (camp, _) = camp_with_rooms(&[(100, 3), (40, 2), (10, 1)]);
    let (r, targets) = window(&camp, Screen::Rooms);
    assert_eq!((r.rows.len(), r.selected, r.detail.is_none()), (3, None, true));
    let order: Vec<u32> = (0..3)
        .map(|row| match crate::core::ui::build::resolve(&targets, Id::new(Act::RoomSelect, row)) {
            Some(Click::Open(Screen::Room(k))) => k.building,
            c => panic!("{c:?}"),
        })
        .collect();
    assert_eq!(order, [1, 2, 3]);
    assert_eq!(crate::core::ui::build::resolve(&targets, Id::new(Act::RoomSelect, 3)), None);
}

#[test]
fn the_selected_room_shows_its_numbers() {
    use crate::core::ui::ids::{Act, Id};
    let (mut camp, mut g) = camp_with_rooms(&[]);
    let b = g.hut(0);
    g.set([1, 64, 1], "minecraft:red_bed");
    g.set([1, 64, 2], "minecraft:red_bed");
    g.set([3, 64, 3], "minecraft:chest");
    camp.rt.rooms.rooms = scan(&g, b, Hint::default(), 1).unwrap().rooms;
    let ada = camp.recruit(1, "Ada", 0).unwrap();
    camp.colonists[0].bed = Some([1, 64, 1]);
    let r = camp.rt.rooms.rooms[0].clone();
    let (view, targets) = window(&camp, Screen::Room(key_of(&r)));
    let d = view.detail.expect("the selected room");
    let row = &view.rows[usize::from(view.selected.unwrap())];
    assert!(text(&d.imp_name).contains(impressiveness_name(r.stats.impressiveness)), "{}", text(&d.imp_name));
    assert_eq!(d.imp, (r.stats.impressiveness * 10.0).round() as i32);
    assert_eq!((row.wealth, row.space), (r.stats.wealth.round() as i32, r.stats.space.round() as i32));
    assert_eq!((row.beauty, row.clean), ((r.stats.beauty * 10.0).round() as i32, (r.stats.cleanliness * 100.0).round() as i32));
    assert_eq!(text(&d.clean_word), beauty::cleanliness_label(r.stats.cleanliness));
    // Furniture: one bed, one chest (beds .. storage).
    assert_eq!((d.counts[0], d.counts[6]), (1, 1));
    // The sleeper is a button that opens their screen; the title carries the name.
    assert_eq!(d.owners, ["Ada"]);
    assert_eq!(crate::core::ui::build::resolve(&targets, Id::new(Act::RoomOwner, 0)), Some(Click::Open(Screen::Colonist(ada))));
    assert!(text(&d.title).contains("Ada"), "{}", text(&d.title));
    assert!(d.temp.is_none(), "no temperature before the first thermal pass");
    // With a temperature: the window and the Jade line show it.
    camp.rt.rooms.rooms[0].t_c = Some(21.4);
    let d = window(&camp, Screen::Room(key_of(&r))).0.detail.unwrap();
    assert_eq!(d.temp.map(|t| (t.0, text(&t.1))), Some((214, "Comfortable".to_owned())));
    assert_eq!(room_lines(&camp, [1, 64, 1]).len(), 3);
    assert_eq!(en(&room_lines(&camp, [1, 64, 1])[2]), "21.4 C");
    camp.rt.rooms.rooms[0].t_c = Some(-5.0);
    let cold = room_lines(&camp, [1, 64, 1]);
    assert_eq!(en(&cold[2]), "-5.0 C");
    assert_eq!(crate::core::ui::rtl_tests::arabic(&cold[2]), "ناقص 5.0 °م");
    camp.rt.rooms.rooms[0].t_c = Some(10.0);
    assert_eq!(window(&camp, Screen::Room(key_of(&r))).0.detail.unwrap().temp.map(|t| t.0), Some(100));
}

#[test]
fn room_key_stable_over_rescan() {
    let mut g = Grid::default();
    let b = g.hut(0);
    // An inner wall at x = 2 with a door: two rooms.
    for z in 0..5 {
        for y in 64..67 {
            g.set([2, y, z], "minecraft:oak_planks");
        }
    }
    g.set([2, 64, 2], "minecraft:oak_door");
    g.set([2, 65, 2], "minecraft:oak_door");
    let mut book = RoomBook::default();
    book.rooms = scan(&g, b, Hint::default(), 1).unwrap().rooms;
    assert_eq!(book.rooms.len(), 2);
    let east = book.rooms.iter().find(|r| r.min[0] == 3).unwrap().clone();
    let key = key_of(&east);
    // A rescan of the same walls rebuilds equal rooms: the key still finds it.
    book.rooms = scan(&g, b, Hint::default(), 1).unwrap().rooms;
    assert_eq!(book.find(key).unwrap().min, east.min);
    // The inner wall goes: one merged room; the key falls back to the same building's nearest room.
    for z in 0..5 {
        for y in 64..67 {
            g.blocks.remove(&[2, y, z]);
        }
    }
    book.rooms = scan(&g, b, Hint::default(), 1).unwrap().rooms;
    assert_eq!(book.rooms.len(), 1);
    assert_eq!(book.find(key).unwrap().min, book.rooms[0].min);
    // Another building's rooms don't stand in for it.
    book.rooms = scan(&g, b, Hint::default(), 2).unwrap().rooms;
    assert!(book.find(key).is_none());
}

#[test]
fn body_sheet_room_buttons() {
    use crate::core::ui::paper_tests::{built, texts_of};
    let (mut camp, mut g) = camp_with_rooms(&[]);
    let b = g.hut(0);
    g.set([1, 64, 1], "minecraft:red_bed");
    g.set([1, 64, 2], "minecraft:red_bed");
    camp.rt.rooms.rooms = scan(&g, b, Hint::default(), 1).unwrap().rooms;
    let id = camp.recruit(1, "Ada", 0).unwrap();
    camp.colonists[0].bed = Some([1, 64, 1]);
    let key = key_of(&camp.rt.rooms.rooms[0]);
    let (tab, targets) = built(&camp, crate::core::ui::body::open(id, &crate::core::ui::body::GEAR), &Live::default());
    assert!(targets.rows.contains(&Click::Open(Screen::Room(key))));
    // No dining or rec room: plain lines that do nothing.
    assert_eq!(targets.rows.iter().filter(|c| matches!(c, Click::Open(Screen::Room(_)))).count(), 1);
    let t = texts_of(&tab);
    assert!(t.iter().any(|s| s == "No dining room") && t.iter().any(|s| s == "No rec room"), "{t:?}");
}

#[test]
fn jade_lines_floor_wall_door() {
    let (mut camp, mut g) = camp_with_rooms(&[]);
    let b = g.hut(0);
    g.set([-1, 64, 2], "minecraft:oak_door");
    g.set([-1, 65, 2], "minecraft:oak_door");
    g.set([2, 64, 2], "minecraft:crafting_table");
    camp.rt.rooms.rooms = scan(&g, b, Hint::default(), 1).unwrap().rooms;
    for pos in [[2, 63, 2], [-1, 66, 3], [-1, 64, 2], [2, 64, 2]] {
        let lines = room_lines(&camp, pos);
        assert_eq!(lines.len(), 2, "{pos:?}");
        assert!(en(&lines[0]).starts_with("Workshop: "), "{}", en(&lines[0]));
        assert!(en(&lines[1]).starts_with("Beauty "), "{}", en(&lines[1]));
    }
    assert!(room_lines(&camp, [20, 70, 20]).is_empty());
    assert!(room_lines(&camp, [2, 64, 8]).is_empty());
}

#[test]
fn space_label_thresholds() {
    assert_eq!(space_label(24.9), "cramped");
    assert_eq!(space_label(25.0), "ok");
    assert_eq!(space_label(99.9), "ok");
    assert_eq!(space_label(100.0), "roomy");
}

#[test]
fn a_room_opened_from_a_colonist_offers_the_way_back() {
    use crate::core::ui::ids::{Act, Id};
    let (mut camp, mut g) = camp_with_rooms(&[]);
    let b = g.hut(0);
    g.set([1, 64, 1], "minecraft:red_bed");
    g.set([1, 64, 2], "minecraft:red_bed");
    camp.rt.rooms.rooms = scan(&g, b, Hint::default(), 1).unwrap().rooms;
    let id = camp.recruit(1, "Ada", 0).unwrap();
    camp.colonists[0].bed = Some([1, 64, 1]);
    let key = key_of(&camp.rt.rooms.rooms[0]);
    let back = |camp: &Camp, screen| crate::core::ui::build::resolve(&window(camp, screen).1, Id::new(Act::Back, 0));
    // From the colonist page: Back is the colonist page.
    let to = screens::apply(&mut camp, Screen::Colonist(id), &Click::Open(Screen::Room(key)), false).unwrap();
    assert_eq!(to, Screen::Room(key));
    assert_eq!(window(&camp, to).0.back.as_deref(), Some("Ada"));
    assert_eq!(back(&camp, to), Some(Click::Open(Screen::Colonist(id))));
    // So is a room opened from the sheet's gear tab.
    screens::apply(&mut camp, to, &Click::Open(Screen::Camp), false);
    let to = screens::apply(&mut camp, crate::core::ui::body::open(id, &crate::core::ui::body::GEAR), &Click::Open(Screen::Room(key)), false).unwrap();
    assert_eq!(back(&camp, to), Some(Click::Open(Screen::Colonist(id))));
    // A room picked in the table returns to the camp overview on Back.
    screens::apply(&mut camp, to, &Click::Open(Screen::Camp), false);
    let to = screens::apply(&mut camp, Screen::Rooms, &Click::Open(Screen::Room(key)), false).unwrap();
    assert_eq!(window(&camp, to).0.back, None);
    assert_eq!(back(&camp, to), Some(Click::Open(Screen::Camp)));
    // A room that is gone leaves the table with nothing selected.
    camp.rt.rooms.rooms.clear();
    let (view, _) = window(&camp, Screen::Room(key));
    assert_eq!((view.rows.len(), view.selected, view.detail.is_none()), (0, None, true));
}

#[test]
fn every_room_line_is_translated() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let read = |p: &str| std::fs::read_to_string(root.join(p)).unwrap();
    let en: serde_json::Value = serde_json::from_str(&read("assets/foundry_settlements/lang/en_us.json")).unwrap();
    let de: serde_json::Value = serde_json::from_str(&read("assets/foundry_settlements/lang/de_de.json")).unwrap();
    // The colonist's room lines are the body sheet's.
    let src = read("src/core/room_info.rs") + &read("src/core/ui/body.rs");
    let mut n = 0;
    for part in src.split("line!(\"").skip(1) {
        let key = part.split('"').next().unwrap();
        assert!(en.get(key).is_some() && de.get(key).is_some(), "{key}");
        n += 1;
    }
    assert!(n > 60, "{n}");
    for key in ["message.foundry_settlements.not_in_room", "message.foundry_settlements.room_gone", "screen.foundry_settlements.rooms_button"] {
        assert!(en.get(key).is_some() && de.get(key).is_some(), "{key}");
    }
}
