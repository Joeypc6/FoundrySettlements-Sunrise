//! The work orders, requests, rooms and research windows: the wire form, the button ids, what they
//! draw (states, disabled buttons, nothing outside the window, every text translated) and the samples
//! `tools/ui_preview.py` renders.

use super::build::{self, Targets};
use super::compose::{self, Cmd, Env, Target, compose};
use super::ids::{Act, Id};
use super::layout;
use super::orders::{OrderRow, Orders, RequestRow, Requests};
use super::research::{self, BranchTab, NodeDetail, NodeRow, NodeState, Research};
use super::rooms::{RoomDetail, RoomRow, Rooms};
use super::view::*;
use crate::core::camp::Camp;
use crate::core::modules::{Reason, RequestKind, RequestSource};
use crate::core::rooms::{Hint, Space, scan};
use crate::core::screens::{Click, Live, Screen};
use crate::core::{BlockView, Pos};
use std::cell::RefCell;

fn root() -> std::path::PathBuf {
    std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn lang(name: &str) -> serde_json::Value {
    serde_json::from_str(&std::fs::read_to_string(root().join(format!("assets/foundry_settlements/lang/{name}.json"))).unwrap()).unwrap()
}

fn english() -> impl Fn(&str) -> Option<String> {
    let en = lang("en_us");
    move |k| en.get(k).and_then(|v| v.as_str()).map(str::to_owned)
}

/// A fixed-width font: 6 pixels a character.
fn measure(s: &str) -> f32 {
    s.chars().count() as f32 * 6.0
}

#[test]
fn a_request_names_its_item_and_hut_in_the_viewers_language() {
    let mut camp = Camp::new(1, "Heim", [0, 64, 0]);
    camp.workplaces.push(crate::core::camp::Workplace { id: 9, work: crate::core::Work::Farm, tier: 1, origin: [0, 64, 0], rot: 0, station: [0, 64, 0], upgrading: None, style: None, building: String::new() });
    camp.modules.board.raise(RequestSource::Hut(9), RequestKind::Item, "minecraft:wheat_seeds", 8, Reason::Lacks, 0).unwrap();
    let (view, _) = build::view(&camp, Screen::Requests, camp.owner, &Live::default(), 0).unwrap();
    let Body::Requests(q) = view.body else { panic!("the requests window") };
    let de = lang("de_de");
    let tr = |k: &str| if k == "item.minecraft.wheat_seeds" { Some("Weizenkörner".to_owned()) } else { de.get(k).and_then(|v| v.as_str()).map(str::to_owned) };
    assert!(q.rows[0].name.render(&tr).contains("Weizenkörner"), "{}", q.rows[0].name.render(&tr));
    assert!(q.rows[0].who.render(&tr).contains("Bauernhof"), "{}", q.rows[0].who.render(&tr));
}

fn run(view: &View, scroll: usize, pointer: [f32; 2]) -> compose::Frame {
    let tr = english();
    compose(view, scroll, &Env { measure: &measure, tr: &tr, pointer, pressed: None })
}

fn texts(f: &compose::Frame) -> Vec<String> {
    f.cmds.iter().filter_map(|c| if let Cmd::Text { text, .. } = c { Some(text.clone()) } else { None }).collect()
}

fn sends(f: &compose::Frame) -> Vec<(Act, u16, bool)> {
    f.hits.iter().filter_map(|h| if let Target::Send(id) = h.target { Some((id.act, id.row, h.enabled)) } else { None }).collect()
}

// ---------------------------------------------------------------- sample views

fn view(manage: bool, body: Body) -> View {
    View { title: Txt::lit("Ironhold - research (1 running, 2 researchers)"), scroll: 0, manage, edit_perms: manage, hidden_tabs: 0, extra_tabs: Vec::new(), body }
}

fn key(k: &str) -> Txt {
    Txt::key(k)
}

pub(crate) fn sample_orders(manage: bool, n: usize) -> View {
    let names = ["#12 farmer hut (level 2)", "#14 guard tower", "#15 builder hut (level 3)", "#18 small cottage", "#21 warehouse (level 4)"];
    let rows = (0..n)
        .map(|i| OrderRow {
            name: Txt::lit(names[i % names.len()]),
            what: Txt::Template { en: "%s - %s".into(), args: vec![Txt::lit(if i % 3 == 2 { "Upgrade" } else { "Build" }), Txt::lit("Solid")] },
            placed: (i as u32 * 37) % 120,
            total: 120,
            priority: 4 - i as i32,
            builder: (i % 3 != 1).then(|| ["Alda", "Brannoch", "Cedrith"][i % 3].to_owned()),
            armed: i == 2,
            short: i % 2 == 0,
            info: Txt::lit("Needs 12 oak_planks"),
        })
        .collect();
    view(manage, Body::Orders(Orders { rows, damaged: Vec::new(), total: n as u16, requests: 3 }))
}

pub(crate) fn sample_requests(manage: bool, n: usize) -> View {
    let items = ["wheat x16", "iron ingot x4", "sculpture x1", "oak planks x32", "bread x8"];
    let rows = (0..n)
        .map(|i| RequestRow {
            name: Txt::lit(items[i % items.len()]),
            who: Txt::lit(["From farmer hut (#3) - Waiting for a hauler", "From Ada - Brannoch is bringing it"][i % 2]),
            reason: Txt::lit("Lacks it for its work"),
            decor: i == 2,
        })
        .collect();
    view(manage, Body::Requests(Requests { rows, total: n as u16, orders: 5 }))
}

pub(crate) fn sample_rooms(n: usize, selected: Option<u16>, back: bool) -> View {
    let names = ["Alda's bedroom", "dining room", "Brannoch's bedroom", "workshop", "prison cell", "storeroom", "rec room", "kitchen", "barracks", "hospital"];
    let rows: Vec<RoomRow> = (0..n)
        .map(|i| RoomRow {
            name: Txt::lit(names[i % names.len()]),
            imp: [38, 64, 12, 97, 4, 55][i % 6],
            beauty: [14, 31, -12, 6, -40, 0][i % 6],
            clean: [20, 0, -75, 10, -140, 0][i % 6],
            space: [24, 80, 15, 120, 8, 40][i % 6],
            wealth: [530, 1240, 80, 2900, 20, 400][i % 6],
            filth: [0, 0, 4, 1, 9, 0][i % 6],
        })
        .collect();
    let detail = selected.map(|_| RoomDetail {
        title: Txt::lit("Alda's bedroom"),
        building: Txt::lit("In small cottage"),
        area: 24,
        doors: 1,
        imp_name: key("room.foundry_settlements.imp_mediocre"),
        imp: 384,
        mood: Txt::lit("bedroom: +1"),
        feels: Some(Txt::lit("Felt by Alda")),
        beauty_word: key("room.foundry_settlements.beauty_neutral"),
        space_word: key("room.foundry_settlements.cramped"),
        clean_word: key("room.foundry_settlements.clean_clean"),
        temp: Some((214, key("room.foundry_settlements.temp_ok"))),
        counts: [2, 1, 2, 0, 0, 0, 1],
        owners: vec!["Alda".into(), "Dunmore".into()],
    });
    view(true, Body::Rooms(Rooms { back: back.then(|| "Alda".to_owned()), rows, selected, detail }))
}

pub(crate) fn sample_research(manage: bool, selected: Option<u16>, state: NodeState) -> View {
    let branches = [("civilian", 3, 68), ("combat", 0, 68), ("technology", 7, 77)].map(|(id, done, total)| BranchTab { id: id.into(), done, total }).to_vec();
    let tree: [(&str, u8, NodeState); 12] = [
        ("foundry/masonry", 0, NodeState::Done),
        ("foundry/metallurgy", 1, NodeState::Running(45)),
        ("foundry/prosthetics", 2, NodeState::Locked),
        ("technology/woodwork", 0, NodeState::Done),
        ("technology/stringwork", 1, NodeState::Available),
        ("technology/sieving", 2, NodeState::Locked),
        ("technology/veinminer", 0, NodeState::Available),
        ("technology/goodveins", 1, NodeState::Locked),
        ("technology/richveins", 2, NodeState::Locked),
        ("foundry/husbandry", 0, NodeState::Available),
        ("technology/bonemeal", 0, NodeState::Available),
        ("technology/croprotation", 1, NodeState::Locked),
    ];
    let nodes = tree.iter().map(|(id, d, s)| NodeRow { id: (*id).into(), depth: *d, state: *s }).collect();
    let detail = selected.map(|s| NodeDetail {
        id: tree[usize::from(s)].0.into(),
        state,
        status: Txt::lit(match state {
            NodeState::Done => "Researched",
            NodeState::Running(_) => "Researching: 44 of 80 units left",
            NodeState::Available => "Ready to start",
            NodeState::Locked => "Needs the Masonry research first",
        }),
        cost: "8 iron ingot, 4 coal".into(),
        materials: vec![BuildMaterial { item: "minecraft:iron_ingot".into(), name: Txt::lit("iron ingot"), have: 3, need: 8 }],
        hours: "0.6".into(),
    });
    let graph = crate::core::ui::research_layout::Graph {
        branches: vec!["Civilian".into()],
        nodes: tree.iter().enumerate().map(|(i, (id, _, state))| crate::core::ui::research_layout::GraphNode {
            card: crate::core::ui::research_layout::Card { branch: 0, column: 0, row: i as u16, icon: "minecraft:stone".into(), unlocks: vec![] },
            id: (*id).into(), state: *state,
        }).collect(),
        links: vec![],
    };
    view(manage, Body::Research(Research { graph, branches, branch: 0, nodes, selected, detail, note: Some(Txt::lit("Needs 8 iron ingot in the stockpile")), queue: vec![], waiting: None }))
}

fn all_samples() -> Vec<(&'static str, View)> {
    vec![
        ("orders", sample_orders(true, 7)),
        ("orders_denied", sample_orders(false, 3)),
        ("orders_empty", sample_orders(true, 0)),
        ("requests", sample_requests(true, 7)),
        ("requests_empty", sample_requests(true, 0)),
        ("rooms", sample_rooms(9, Some(0), false)),
        ("rooms_back", sample_rooms(3, Some(1), true)),
        ("rooms_none", sample_rooms(4, None, false)),
        ("rooms_empty", sample_rooms(0, None, false)),
        ("research", sample_research(true, Some(1), NodeState::Running(45))),
        ("research_ready", sample_research(true, Some(4), NodeState::Available)),
        ("research_done", sample_research(true, Some(0), NodeState::Done)),
        ("research_locked", sample_research(false, Some(2), NodeState::Locked)),
        ("research_none", sample_research(true, None, NodeState::Available)),
    ]
}

#[test]
fn every_view_survives_the_wire_and_cut_bytes_are_refused() {
    for (name, view) in all_samples() {
        let bytes = view.encode();
        assert!(bytes.len() < MAX_BYTES, "{name}: {} bytes", bytes.len());
        assert_eq!(View::decode(&bytes), Some(view), "{name}");
        for cut in 0..bytes.len() {
            assert_eq!(View::decode(&bytes[..cut]), None, "{name} cut at {cut}");
        }
        let mut extra = bytes.clone();
        extra.push(0);
        assert_eq!(View::decode(&extra), None, "{name}: trailing bytes");
    }
}

#[test]
fn the_real_windows_fit_the_wire_with_a_big_camp() {
    let (mut camp, _) = camp();
    for k in 0..150 {
        camp.modules.board.raise(RequestSource::Hut(1000 + k), RequestKind::Item, "minecraft:oak_planks", 64, Reason::Lacks, 1);
    }
    for screen in screens() {
        let (view, targets) = build::view(&camp, screen, camp.owner, &Live::default(), 0).unwrap();
        let bytes = view.encode();
        assert!(bytes.len() < MAX_BYTES, "{screen:?}: {} bytes", bytes.len());
        assert!(View::decode(&bytes).is_some(), "{screen:?}");
        // A list that stops short keeps exactly the rows it sent, and still says how many there are.
        if let Body::Requests(q) = &view.body {
            assert!(q.rows.len() < usize::from(q.total) && q.total == 152, "{} of {}", q.rows.len(), q.total);
            assert_eq!(targets.ext.requests.len(), q.rows.len());
        }
    }
}

// ---------------------------------------------------------------- a camp with something in every window

struct Grid(std::collections::HashMap<Pos, String>);

impl Space for Grid {
    fn block(&self, p: Pos) -> BlockView {
        match self.0.get(&p) {
            Some(id) => BlockView::Block { id: id.clone(), mature: false },
            None if p[1] < 64 => BlockView::Block { id: "minecraft:stone".into(), mature: false },
            None => BlockView::Air,
        }
    }
}

/// The owner's camp with two orders, two requests, one room with a sleeper and the research branches.
/// Returns it with the id of its first colonist.
pub(crate) fn camp() -> (Camp, crate::core::ColonistId) {
    let mut camp = super::tests::camp();
    for x in [0, 200] {
        camp.add_order(crate::core::blueprint::workshop(), [x + 40, 64, 40], 0, None).unwrap();
    }
    camp.modules.board.raise(RequestSource::Hut(1), RequestKind::Item, "minecraft:wheat", 4, Reason::Lacks, 1).unwrap();
    camp.modules.board.raise(RequestSource::Hut(2), RequestKind::Item, "minecraft:coal", 2, Reason::Lacks, 1).unwrap();
    let mut g = Grid(Default::default());
    for x in -1..=5 {
        for z in -1..=5 {
            for y in 64..67 {
                if x == -1 || x == 5 || z == -1 || z == 5 {
                    g.0.insert([x, y, z], "minecraft:oak_planks".into());
                }
            }
            g.0.insert([x, 67, z], "minecraft:oak_planks".into());
        }
    }
    g.0.insert([1, 64, 1], "minecraft:red_bed".into());
    g.0.insert([1, 64, 2], "minecraft:red_bed".into());
    camp.rt.rooms.rooms = scan(&g, ([-1, 64, -1], [5, 67, 5]), Hint::default(), 1).unwrap().rooms;
    let sleeper = camp.colonists.iter().find(|c| c.prisoner.is_none()).unwrap().id;
    camp.colonists.iter_mut().find(|c| c.id == sleeper).unwrap().bed = Some([1, 64, 1]);
    (camp, sleeper)
}

fn screens() -> [Screen; 4] {
    [Screen::WorkOrders(0), Screen::Requests, Screen::Rooms, Screen::Research]
}

fn targets(camp: &Camp, screen: Screen) -> Targets {
    build::view(camp, screen, camp.owner, &Live::default(), 0).unwrap().1
}

// ---------------------------------------------------------------- the id -> click map

#[test]
fn every_button_id_maps_to_the_click_it_stands_for() {
    let (mut camp, sleeper) = camp();
    let r = |t: &Targets, act, row| build::resolve(t, Id::new(act, row));
    let ids: Vec<u32> = crate::core::work_orders_ui::sorted(&camp).iter().map(|o| o.id).collect();
    let requests: Vec<u32> = camp.modules.board.list(crate::core::modules::Scope::Open).iter().map(|q| q.id).collect();

    let t = targets(&camp, Screen::WorkOrders(0));
    assert_eq!(r(&t, Act::WorkTab, 1), Some(Click::Open(Screen::Requests)));
    assert_eq!(r(&t, Act::WorkTab, 0), Some(Click::Open(Screen::WorkOrders(0))));
    assert_eq!(r(&t, Act::WorkTab, 2), None);
    assert_eq!(r(&t, Act::SheetTab, 0), Some(Click::Open(Screen::Camp)), "the colony side tabs work here");
    assert_eq!(r(&t, Act::SheetTab, super::registry::slot(&super::sheet::PERMISSIONS).into()), Some(Click::Open(Screen::Permissions(2))));
    assert_eq!(r(&t, Act::Back, 0), Some(Click::Open(Screen::Camp)));
    assert_eq!(r(&t, Act::Close, 0), Some(Click::Close));
    assert_eq!(r(&t, Act::OrderStep, 3), Some(Click::OrderStep { id: ids[1], up: true }));
    assert_eq!(r(&t, Act::OrderStep, 2), Some(Click::OrderStep { id: ids[1], up: false }));
    assert_eq!(r(&t, Act::OrderCancel, 1), Some(Click::OrderCancel { id: ids[1] }));
    assert_eq!(r(&t, Act::OrderStep, 4), None);

    let t = targets(&camp, Screen::Requests);
    assert_eq!(r(&t, Act::RequestHandIn, 0), Some(Click::RequestHandIn(requests[0])));
    assert_eq!(r(&t, Act::RequestWithdraw, 1), Some(Click::RequestWithdraw(requests[1])));
    assert_eq!(r(&t, Act::RequestHandIn, 2), None);
    assert_eq!(r(&t, Act::OrderCancel, 0), None, "the orders tab's action");

    let key = crate::core::room_info::key_of(&camp.rt.rooms.rooms[0]);
    let t = targets(&camp, Screen::Rooms);
    assert_eq!(r(&t, Act::RoomSelect, 0), Some(Click::Open(Screen::Room(key))));
    assert_eq!(r(&t, Act::RoomOwner, 0), None, "no room is selected");
    let t = targets(&camp, Screen::Room(key));
    assert_eq!(r(&t, Act::RoomOwner, 0), Some(Click::Open(Screen::Colonist(sleeper))));
    assert_eq!(r(&t, Act::RoomOwner, 1), None);
    assert_eq!(r(&t, Act::RoomSelect, 1), None);

    let t = targets(&camp, Screen::Research);
    assert_eq!(r(&t, Act::ResearchTab, 2), Some(Click::ResearchView { tab: 2, page: 0 }));
    assert_eq!(r(&t, Act::ResearchTab, t.ext.branches as u16), None);
    assert_eq!(r(&t, Act::ResearchSelect, 0), Some(Click::ResearchView { tab: 0, page: 1 }));
    assert_eq!(r(&t, Act::ResearchSelect, t.ext.nodes.len() as u16), None);
    assert_eq!(r(&t, Act::ResearchStart, 0), None, "no topic is selected");
    assert_eq!(r(&t, Act::Back, 0), Some(Click::Open(Screen::Camp)));
    assert_eq!(r(&t, Act::PaperTab, 0), None, "the research sheet refuses hut/body tabs");
    camp.research.view = (0, 1);
    let t = targets(&camp, Screen::Research);
    let first = t.ext.nodes[0];
    assert_eq!(r(&t, Act::ResearchStart, 0), Some(Click::ResearchStart(first)));
    assert_eq!(r(&t, Act::ResearchCancel, 0), Some(Click::ResearchCancel(first)));
}

#[test]
fn a_window_refuses_the_actions_of_other_windows() {
    let (camp, _) = camp();
    let mine = [Act::OrderStep, Act::OrderCancel, Act::OrderBuilder, Act::WorkTab, Act::RequestHandIn, Act::RequestWithdraw, Act::RoomSelect, Act::RoomOwner, Act::ResearchTab, Act::ResearchSelect, Act::ResearchStart, Act::ResearchCancel];
    // None of lane C's actions reaches the town hall, prison or arrest windows.
    for screen in [Screen::Camp, Screen::Citizens, Screen::Permissions(1), Screen::Prison, Screen::Arrest] {
        let t = targets(&camp, screen);
        for act in mine {
            assert_eq!(build::resolve(&t, Id::new(act, 0)), None, "{screen:?} {act:?}");
        }
    }
    // And lane A's list actions reach none of these windows.
    for screen in screens() {
        let t = targets(&camp, screen);
        for act in [Act::OpenCitizen, Act::PermRank, Act::PermToggle, Act::PermPlayer, Act::PrisonerOrder, Act::PrisonerOps, Act::OpenArrest, Act::ArrestGuest] {
            assert_eq!(build::resolve(&t, Id::new(act, 0)), None, "{screen:?} {act:?}");
        }
    }
}

#[test]
fn every_changing_click_needs_manage_huts_and_looking_needs_nothing() {
    use crate::core::permissions::Action;
    use crate::core::screens::click_needs;
    for click in [
        Click::OrderStep { id: 1, up: true },
        Click::OrderCancel { id: 1 },
        Click::RequestHandIn(1),
        Click::RequestWithdraw(1),
        Click::ResearchStart("civilian/stamina"),
        Click::ResearchCancel("civilian/stamina"),
        Click::ResearchQueue("civilian/stamina"),
        Click::ResearchUnqueue("civilian/stamina"),
    ] {
        assert_eq!(click_needs(&click), Some(Action::ManageHuts), "{click:?}");
    }
    for click in [Click::ResearchView { tab: 1, page: 3 }, Click::Open(Screen::Rooms), Click::Close] {
        assert_eq!(click_needs(&click), None, "{click:?}");
    }
}

// ---------------------------------------------------------------- what is drawn

#[test]
fn research_layout_uses_available_screen_and_keeps_note_on_map() {
    for size in [[427.0, 240.0], [640.0, 360.0], [854.0, 480.0]] {
        let map = compose::research_map_bounds(size);
        assert!(map[2] > size[0] * 0.75 && map[3] > size[1] * 0.55);
        assert!(map[0] >= 0.0 && map[1] >= 0.0 && map[0] + map[2] <= size[0] && map[1] + map[3] <= size[1]);
        let env = Env { measure: &measure, tr: &|_| None, pointer: [0.0, 0.0], pressed: None };
        let frame = compose::compose_research_sized(&sample_research(true, Some(1), NodeState::Running(45)), 0, compose::research_map::Viewport { pan: [map[0] + 4.0, map[1] + 14.0], zoom: 1.0 }, size, &env);
        let note = compose::research_note_bounds(size);
        assert!(frame.hits.iter().any(|h| matches!(h.target, Target::Send(id) if id.act == Act::ResearchCancel) && h.rect[0] >= map[0] && h.rect[0] + h.rect[2] <= map[0] + map[2]));
        assert!(frame.hits.iter().filter(|h| matches!(h.target, Target::Send(id) if id.act == Act::ResearchSelect)).all(|h| h.rect[0] + h.rect[2] <= note[0]));
    }
}

#[test]
fn research_client_controls_follow_branch_and_note_visibility() {
    let mut view = sample_research(false, Some(1), NodeState::Running(45));
    let env = Env { measure: &measure, tr: &|_| None, pointer: [0.0, 0.0], pressed: None };
    let bounds = compose::research_map_bounds([427.0, 240.0]);
    let mut viewport = compose::research_map::Viewport::default();
    let Body::Research(r) = &view.body else { panic!("research") };
    assert!(viewport.center_running(r, bounds));
    let frame = compose::compose_research(&view, 0, viewport, &env);
    assert!(frame.hits.iter().any(|h| h.target == Target::ResearchJumpRunning && h.enabled));
    assert!(frame.hits.iter().any(|h| h.target == Target::ResearchCloseNote && h.enabled));
    let Body::Research(r) = &mut view.body else { panic!("research") };
    r.detail = None;
    r.selected = None;
    let frame = compose::compose_research(&view, 0, viewport, &env);
    assert!(!frame.hits.iter().any(|h| h.target == Target::ResearchCloseNote));
    assert!(frame.hits.iter().any(|h| matches!(h.target, Target::Send(id) if id.act == Act::ResearchSelect)));
    let Body::Research(r) = &mut view.body else { panic!("research") };
    r.branch = 1;
    let before = viewport;
    assert!(!viewport.center_running(r, bounds));
    assert_eq!(viewport, before);
    let frame = compose::compose_research(&view, 0, viewport, &env);
    assert!(frame.hits.iter().any(|h| h.target == Target::ResearchJumpRunning && h.enabled));
}

#[test]
fn running_node_centers_after_switching_its_branch() {
    let mut view = sample_research(true, None, NodeState::Available);
    let Body::Research(r) = &mut view.body else { panic!("research") };
    r.graph.nodes[1].card.branch = 1;
    r.graph.nodes[1].card.column = 2;
    r.graph.nodes[1].card.row = 3;
    let bounds = compose::research_map_bounds([640.0, 360.0]);
    let mut viewport = compose::research_map::Viewport { pan: [25.0, 30.0], zoom: 1.25 };
    assert!(!viewport.center_running(r, bounds));
    r.branch = 1;
    assert!(viewport.center_running(r, bounds));
    assert_eq!(viewport.pan, [bounds[0] + bounds[2] / 2.0 - (2.0 * 145.0 + 56.0) * 1.25, bounds[1] + bounds[3] / 2.0 - (3.0 * 48.0 + 18.0) * 1.25]);
}

#[test]
fn running_branch_matches_authoritative_tab_routing() {
    let (mut camp, _) = camp();
    let tabs = crate::core::research_tree::visible_branches(&camp);
    let node = crate::core::research_tree::tree().in_branch(&tabs[1].id).next().unwrap();
    camp.research.active.push(crate::core::research_tree::Active { id: node.id.clone(), units_left: node.units, ..Default::default() });
    camp.research.view = (0, 0);
    let branch = super::research::running_branch(&camp).unwrap();
    assert_eq!(branch, 1);
    let t = targets(&camp, Screen::Research);
    let click = build::resolve(&t, Id::new(Act::ResearchTab, u16::from(branch))).unwrap();
    assert_eq!(click, Click::ResearchView { tab: branch, page: 0 });
    crate::core::screens::apply(&mut camp, Screen::Research, &click, false);
    let t = targets(&camp, Screen::Research);
    assert_eq!(t.ext.branch, branch);
    assert!(t.ext.nodes.iter().any(|id| *id == node.id));
    camp.research.active.clear();
    assert_eq!(super::research::running_branch(&camp), None);
}

#[test]
fn research_rows_draw_their_state() {
    let f = run(&sample_research(true, Some(1), NodeState::Running(45)), 0, [0.0, 0.0]);
    assert!(f.cmds.iter().any(|c| matches!(c, Cmd::Item { item, .. } if item == "minecraft:iron_ingot")), "research cost shows its item icon");
    assert!(f.list.is_none());
    assert_eq!(f.hit_at([51.0, 71.0]).map(|h| h.target), Some(Target::Send(crate::core::ui::ids::Id::new(Act::ResearchSelect, 0))));
    assert!(f.cmds.iter().any(|c| matches!(c, Cmd::Sprite { tex, .. } if tex == "icon_check")));
    let env = Env { measure: &measure, tr: &|_| None, pointer: [0.0, 0.0], pressed: None };
    let moved = compose::compose_research(&sample_research(true, Some(1), NodeState::Running(45)), 0, compose::research_map::Viewport { pan: [50.0, 56.0], zoom: 1.0 }, &env);
    assert!(moved.cmds.iter().any(|c| matches!(c, Cmd::Sprite { tex, .. } if tex == "locked_icon_light_gray")));
    assert_eq!(moved.hit_at([51.0, 153.0]).map(|h| h.target), Some(Target::Send(crate::core::ui::ids::Id::new(Act::ResearchSelect, 2))));
    assert!(f.cmds.iter().any(|c| matches!(c, Cmd::Fill { rect, argb: 0xFF86512B } if (rect[2] - 108.0 * 0.45).abs() < 0.01)));
    let all = texts(&f);
    assert!(all.iter().any(|t| t.starts_with("Researching: 44 of 80")), "{all:?}");
    assert!(all.iter().any(|t| t == "3/8"), "{all:?}");
    assert!(all.iter().any(|t| t == "Time: 0.6 h"), "{all:?}");
    assert!(all.iter().any(|t| t.starts_with("Smiths craft")), "the effects fit under the cost and time: {all:?}");
}

#[test]
fn research_cost_icons_stay_in_note_and_fallback_is_readable() {
    let mut v = sample_research(true, Some(1), NodeState::Available);
    let Body::Research(r) = &mut v.body else { panic!("research") };
    r.detail.as_mut().unwrap().materials.push(BuildMaterial { item: String::new(), name: Txt::lit("planks"), have: 2, need: 4 });
    let f = run(&v, 0, [0.0, 0.0]);
    let note = compose::research_note_bounds(f.size);
    assert!(f.cmds.iter().any(|command| match command {
        Cmd::Item { item, at, size } if item == "minecraft:iron_ingot" => {
            at[0] >= note[0] && at[1] >= note[1]
                && at[0] + size <= note[0] + note[2] && at[1] + size <= note[1] + note[3]
        }
        _ => false,
    }));
    assert!(texts(&f).iter().any(|text| text == "planks 2/4"));
}

#[test]
fn research_note_text_and_buttons_keep_clear_of_its_frame() {
    let f = run(&sample_research(true, Some(1), NodeState::Available), 0, [0.0, 0.0]);
    let note = compose::research_note_bounds(f.size);
    let paper = f.cmds.iter().position(|c| matches!(c, Cmd::Fill { rect, .. } if *rect == note)).expect("the note's paper");
    let texts: Vec<_> = f.cmds[paper..].iter().filter_map(|c| match c { Cmd::Text { at, .. } => Some(*at), _ => None })
        // The window's own footer comes after the note and below it.
        .filter(|at| at[1] < note[1] + note[3]).collect();
    assert!(texts.len() > 3, "{texts:?}");
    assert!(texts.iter().all(|at| at[0] >= note[0] + 6.0 && at[1] >= note[1] + 5.0 && at[1] + 8.0 <= note[1] + note[3] - 3.0), "{texts:?}");
}

#[test]
fn start_and_cancel_follow_the_state_and_the_rank() {
    let button = |manage, state| {
        let f = run(&sample_research(manage, Some(1), state), 0, [0.0, 0.0]);
        sends(&f).into_iter().filter(|s| matches!(s.0, Act::ResearchStart | Act::ResearchCancel)).collect::<Vec<_>>()
    };
    assert_eq!(button(true, NodeState::Available), [(Act::ResearchStart, 0, true)]);
    assert_eq!(button(true, NodeState::Running(1)), [(Act::ResearchCancel, 0, true)]);
    assert_eq!(button(false, NodeState::Available), [(Act::ResearchStart, 0, false)]);
    assert_eq!(button(false, NodeState::Running(1)), [(Act::ResearchCancel, 0, false)]);
    assert!(button(true, NodeState::Done).is_empty() && button(true, NodeState::Locked).is_empty());
}

#[test]
fn the_order_buttons_send_their_row_and_are_off_without_the_right() {
    let all = sends(&run(&sample_orders(true, 7), 0, [0.0, 0.0]));
    for want in [(Act::OrderStep, 0, true), (Act::OrderStep, 1, true), (Act::OrderCancel, 4, true), (Act::OrderBuilder, 0, true), (Act::SheetTab, super::registry::slot(&super::sheet::REQUESTS).into(), true)] {
        assert!(all.contains(&want), "{want:?} missing in {all:?}");
    }
    assert!(!all.iter().any(|s| s.0 == Act::OrderBuilder && s.1 == 1), "an unclaimed order has no builder to open");
    assert!(!all.iter().any(|s| s.1 >= 5 && s.0 == Act::OrderCancel), "five rows fit");
    let scrolled = sends(&run(&sample_orders(true, 7), 2, [0.0, 0.0]));
    assert!(scrolled.contains(&(Act::OrderCancel, 6, true)));
    let denied = sends(&run(&sample_orders(false, 3), 0, [0.0, 0.0]));
    assert!(denied.iter().filter(|s| matches!(s.0, Act::OrderStep | Act::OrderCancel)).all(|s| !s.2), "{denied:?}");
    // The armed row asks to be pressed again.
    let all = texts(&run(&sample_orders(true, 3), 0, [0.0, 0.0]));
    assert_eq!(all.iter().filter(|t| *t == "Sure?").count(), 1);
    assert_eq!(all.iter().filter(|t| *t == "Stop").count(), 2);
}

#[test]
fn request_buttons_say_hand_in_or_order_it() {
    let f = run(&sample_requests(true, 4), 0, [0.0, 0.0]);
    let all = texts(&f);
    assert_eq!(all.iter().filter(|t| *t == "Hand in").count(), 3);
    assert_eq!(all.iter().filter(|t| *t == "Order it").count(), 1);
    assert_eq!(all.iter().filter(|t| *t == "Withdraw").count(), 4);
    assert!(sends(&f).contains(&(Act::RequestWithdraw, 3, true)));
}

#[test]
fn the_rooms_table_lists_every_column_and_selects() {
    let f = run(&sample_rooms(9, Some(0), false), 0, [0.0, 0.0]);
    let all = texts(&f);
    for want in ["Imp.", "Beauty", "Clean", "Space", "Value", "Filth", "1240", "-4.0", "-1.40"] {
        assert!(all.iter().any(|t| t == want), "{want} missing in {all:?}");
    }
    assert!(all.iter().any(|t| t.starts_with("Impressiveness:")), "spelled-out Impressiveness missing in {all:?}");
    for icon in ["room_stat_impressiveness", "room_stat_beauty", "room_stat_space", "room_stat_clean"] {
        let count = f.cmds.iter().filter(|c| matches!(c, Cmd::Sprite { tex, .. } if tex == icon)).count();
        assert_eq!(count, 2, "{icon} should appear in header and detail");
    }
    assert!(f.hits.iter().any(|h| h.tip.as_deref() == Some("Impressiveness")), "Imp. header tooltip missing");
    assert!(sends(&f).contains(&(Act::RoomSelect, 6, true)), "seven rows fit");
    assert!(!sends(&f).iter().any(|s| s.0 == Act::RoomSelect && s.1 == 7));
    assert!(sends(&f).contains(&(Act::RoomOwner, 1, true)));
    assert!(sends(&f).contains(&(Act::Back, 0, true)));
    assert!(sends(&run(&sample_rooms(3, Some(1), true), 0, [0.0, 0.0])).contains(&(Act::Back, 0, true)));
}

#[test]
fn the_rooms_headings_keep_apart_from_their_neighbours_icons() {
    let view = sample_rooms(4, None, false);
    for name in ["en_us", "de_de", "tr_tr", "ar_sa"] {
        let file: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(format!("{}/assets/foundry_settlements/lang/{name}.json", env!("CARGO_MANIFEST_DIR"))).unwrap()).unwrap();
        let tr = move |k: &str| file.get(k).and_then(|v| v.as_str()).map(str::to_owned);
        let f = compose(&view, 0, &Env { measure: &measure, tr: &tr, pointer: [0.0, 0.0], pressed: None });
        let mut spans: Vec<_> = f
            .cmds
            .iter()
            .filter_map(|c| match c {
                Cmd::Text { at, text, .. } if at[1] == 36.0 => Some((at[0], at[0] + measure(text))),
                Cmd::Sprite { dst, .. } if dst[1] == 36.0 => Some((dst[0], dst[0] + dst[2])),
                _ => None,
            })
            .collect();
        assert!(spans.len() >= 7, "{name}: {spans:?}");
        spans.sort_by(|a, b| a.0.total_cmp(&b.0));
        assert!(spans.windows(2).all(|p| p[0].1 + 1.0 <= p[1].0), "{name}: {spans:?}");
    }
}

#[test]
fn nothing_is_drawn_outside_the_window() {
    for (name, view) in all_samples() {
        for scroll in [0, 3, 99] {
            let f = run(&view, scroll, [150.0, 100.0]);
            for c in &f.cmds {
                let r = match c {
                    Cmd::Sprite { dst, .. } => *dst,
                    Cmd::Fill { rect, .. } => *rect,
                    Cmd::Text { at, text, .. } => [at[0], at[1], measure(text), 8.0],
                    Cmd::Item { at, size, .. } => [at[0], at[1], *size, *size],
                    Cmd::Tooltip(_) | Cmd::Slanted { .. } => continue,
                };
                assert!(r[0] >= -0.01 && r[1] >= -0.01 && r[0] + r[2] <= f.size[0] + 0.01 && r[1] + r[3] <= f.size[1] + 0.01, "{name}: {c:?} outside {:?}", f.size);
            }
            for c in &f.cmds {
                if let Cmd::Sprite { tex, .. } = c {
                    assert!(layout::texture_size(tex).is_some(), "{name}: {tex} is not in layout::TEXTURES");
                }
            }
        }
    }
}

/// Every key these windows can show exists in both languages, with the same arguments.
#[test]
fn every_window_text_exists_in_english_and_german() {
    let asked = RefCell::new(Vec::<String>::new());
    let tr = |k: &str| {
        asked.borrow_mut().push(k.to_owned());
        None
    };
    let collect = |view: &View| {
        // The texts inside the view: render each against the recording translator.
        let mut keys = vec![];
        view.title.keys(&mut keys);
        match &view.body {
            Body::Orders(o) => o.rows.iter().for_each(|r| [&r.name, &r.what, &r.info].into_iter().for_each(|t| t.keys(&mut keys))),
            Body::Requests(q) => q.rows.iter().for_each(|r| [&r.name, &r.who, &r.reason].into_iter().for_each(|t| t.keys(&mut keys))),
            Body::Rooms(r) => {
                r.rows.iter().for_each(|x| x.name.keys(&mut keys));
                if let Some(d) = &r.detail {
                    [&d.title, &d.building, &d.imp_name, &d.mood, &d.beauty_word, &d.space_word, &d.clean_word].into_iter().for_each(|t| t.keys(&mut keys));
                }
            }
            Body::Research(r) => {
                r.detail.iter().for_each(|d| d.status.keys(&mut keys));
                r.note.iter().for_each(|n| n.keys(&mut keys));
            }
            _ => {}
        }
        asked.borrow_mut().extend(keys);
        for (scroll, pointer) in [(0, [0.0, 0.0]), (0, [150.0, 90.0]), (2, [300.0, 120.0])] {
            let _ = compose(view, scroll, &Env { measure: &measure, tr: &tr, pointer, pressed: None });
        }
    };
    for (_, view) in all_samples() {
        collect(&view);
    }
    // Real views too: kinds, stages, requests, room words and research states come from the core.
    let (mut camp, _) = camp();
    let key = crate::core::room_info::key_of(&camp.rt.rooms.rooms[0]);
    camp.rt.rooms.rooms[0].t_c = Some(20.0);
    for screen in screens().into_iter().chain([Screen::Room(key)]) {
        collect(&build::view(&camp, screen, camp.owner, &Live::default(), 0).unwrap().0);
    }
    for sel in [1, 2] {
        camp.research.view = (3, sel);
        collect(&build::view(&camp, Screen::Research, camp.owner, &Live::default(), 0).unwrap().0);
    }
    let (en, de) = (lang("en_us"), lang("de_de"));
    let mut keys = asked.into_inner();
    keys.sort();
    keys.dedup();
    assert!(keys.len() > 40, "{} keys asked", keys.len());
    for k in &keys {
        let e = en.get(k).and_then(|v| v.as_str()).unwrap_or_else(|| panic!("{k} is not in en_us"));
        let d = de.get(k).and_then(|v| v.as_str()).unwrap_or_else(|| panic!("{k} is not in de_de"));
        assert!(!e.is_empty() && !d.is_empty(), "{k}");
        assert_eq!(e.matches("%s").count(), d.matches("%s").count(), "{k}: the arguments differ between the languages");
    }
}

// ---------------------------------------------------------------- the preview's source

/// Writes the commands of these windows for `tools/ui_preview.py` (run with `FOUNDRY_UI_DUMP=1`).
#[test]
fn dump_the_lane_c_windows_for_the_preview() {
    let tr = english();
    let mut windows = vec![];
    // (name, view, scroll, pointer)
    let shots: Vec<(&str, View, usize, [f32; 2])> = vec![
        ("orders", sample_orders(true, 7), 0, [0.0, 0.0]),
        ("requests", sample_requests(true, 6), 0, [0.0, 0.0]),
        ("rooms", sample_rooms(9, Some(0), false), 0, [0.0, 0.0]),
        ("research", sample_research(true, Some(1), NodeState::Running(45)), 0, [0.0, 0.0]),
        ("research_ready", sample_research(true, Some(4), NodeState::Available), 0, [0.0, 0.0]),
    ];
    for (name, view, scroll, pointer) in shots {
        let f = compose(&view, scroll, &Env { measure: &measure, tr: &tr, pointer, pressed: None });
        let cmds: Vec<_> = f
            .cmds
            .iter()
            .map(crate::core::ui::paper_tests::cmd_json)
            .collect();
        windows.push(serde_json::json!({"name": name, "size": f.size, "pointer": pointer, "cmds": cmds}));
    }
    let out = serde_json::to_string_pretty(&serde_json::json!({"windows": windows, "font_px": 6.0})).unwrap();
    super::paper_tests::rewrite("tools/ui_preview_cmds_c.json", "FOUNDRY_UI_DUMP", &out);
}

/// The texts of the research window's right page.
fn right_page(f: &compose::Frame) -> Vec<String> {
    let note = compose::research_note_bounds(f.size);
    f.cmds
        .iter()
        .filter_map(|c| match c {
            Cmd::Text { text, at, .. } if super::list::inside(note, *at) => Some(text.clone()),
            _ => None,
        })
        .collect()
}

fn needs_note() -> Txt {
    Txt::from(crate::line!("error.foundry_settlements.research_needs", "Needs %s %s (have %s)", 64, "polished blackstone bricks", 0))
}

#[test]
fn every_topic_of_the_tree_is_shown_whole() {
    use crate::core::research_tree as rt;
    let (camp, _) = camp();
    for code in LANGS {
        let map = lang(code);
        let tr = move |k: &str| map.get(k).and_then(|v| v.as_str()).map(str::to_owned);
        let mut topics = 0;
        for node in rt::tree().branches.iter().flat_map(|b| rt::tree().in_branch(&b.id)) {
            topics += 1;
            let real = crate::core::ui::research::detail(&camp, node);
            for state in [real.state, NodeState::Available, NodeState::Running(50)] {
                // The status the game shows with that state.
                let status = match state {
                    s if s == real.state => real.status.clone(),
                    NodeState::Running(_) => Txt::from(crate::line!("screen.foundry_settlements.research_running", "Researching: %s of %s units left", node.units / 2, node.units)),
                    _ => Txt::key("ui.foundry_settlements.research_ready"),
                };
                let d = NodeDetail { state, status, ..real.clone() };
                let rows = vec![NodeRow { id: d.id.clone(), depth: 0, state }];
                let body = Research { graph: Default::default(), branches: vec![], branch: 0, nodes: rows, selected: Some(0), detail: Some(d.clone()), note: Some(needs_note()), queue: vec![], waiting: None };
                let f = compose(&view(true, Body::Research(body)), 0, &Env { measure: &measure, tr: &tr, pointer: [0.0, 0.0], pressed: None });
                let shown = right_page(&f).join(" ");
                // A word wider than the note is split over lines, so the lines are rejoined as drawn.
                let rejoined = right_page(&f).concat();
                let name = research::title(&d.id).render(&tr);
                let subtitle = research::subtitle(&d.id).render(&tr);
                let effects: Vec<String> = research::effects(&d.id).iter().map(|(e, _)| e.render(&tr)).collect();
                for word in name.split_whitespace().chain(subtitle.split_whitespace()).chain(effects.iter().flat_map(|e| e.split_whitespace())) {
                    assert!(rejoined.contains(word), "{code} {}: {word:?} is not in {shown:?}", node.id);
                }
                assert!(!f.hits.iter().any(|h| h.target == Target::Info && h.rect[3] > 20.0), "{code} {} {state:?} overflows: {shown:?}", node.id);
                assert!(effects.iter().all(|e| !e.contains("%s") && !e.contains("$s")), "{code} {}: {effects:?}", node.id);
            }
        }
        assert!(topics > 150, "{topics} topics");
    }
}

#[test]
fn effect_names_take_the_levels_value() {
    let shown = |name: &str, value| research::effect_text(crate::core::Line::lit(name), value).render(&|_| None);
    assert_eq!(shown("Archer Armor +%3$s%%", Some(0.05)), "Archer Armor +5%");
    assert_eq!(shown("Archer Damage +%s", Some(0.5)), "Archer Damage +0.5");
    assert_eq!(shown("Max Citizens to %2$s", Some(25.0)), "Max Citizens to 25");
    assert_eq!(shown("Fortune ore bonus", Some(10.0)), "Fortune ore bonus (10)");
    assert_eq!(shown("Unlocks the sifter", None), "Unlocks the sifter");
}

const LANGS: [&str; 4] = ["en_us", "de_de", "ar_sa", "tr_tr"];

fn translator(code: &str) -> impl Fn(&str) -> Option<String> {
    let map = lang(code);
    move |k| map.get(k).and_then(|v| v.as_str()).map(str::to_owned)
}

#[test]
fn every_research_text_has_a_key_matching_its_data() {
    use crate::core::{research_text, research_tree as rt};
    let en = lang("en_us");
    let t = rt::tree();
    let lines = t.branches.iter().map(research_text::branch)
        .chain(t.nodes.iter().map(research_text::node))
        .chain(t.nodes.iter().filter(|n| !n.subtitle.is_empty()).map(research_text::subtitle))
        .chain(t.effects.values().map(research_text::effect));
    for line in lines {
        assert!(!line.key.is_empty(), "no lang key for {:?}", line.en);
        assert_eq!(en.get(line.key).and_then(|v| v.as_str()), Some(line.en.as_str()), "{}", line.key);
    }
}

#[test]
fn research_data_without_a_key_keeps_its_english_name() {
    use crate::core::{research_text, research_tree as rt};
    let mut node = rt::tree().node("foundry/masonry").unwrap().clone();
    node.id = "addon/forge".into();
    node.name = "Custom Forge".into();
    let mut effect = rt::tree().effect("foundry:masonry").unwrap().clone();
    effect.id = "addon:forge".into();
    effect.name = "Forge heat +%s".into();
    for code in LANGS {
        let tr = translator(code);
        assert_eq!(Txt::from(research_text::node(&node)).render(&tr), "Custom Forge", "{code}");
        assert_eq!(research::effect_text(research_text::effect(&effect), Some(2.0)).render(&tr), "Forge heat +2", "{code}");
        assert_eq!(research::title("addon/unknown").render(&tr), "addon/unknown", "{code}");
    }
}

#[test]
fn translated_effects_keep_their_values() {
    use crate::core::{research_text, research_tree as rt};
    for code in LANGS {
        let (map, tr) = (lang(code), translator(code));
        for def in rt::tree().effects.values().filter(|e| e.unlocks.is_none()) {
            let line = research_text::effect(def);
            for &value in &def.levels {
                let shown = research::effect_text(line.clone(), Some(value)).render(&tr);
                let template = map.get(line.key).and_then(|v| v.as_str()).unwrap();
                let digits = if template.contains("%3$s") { (value * 100.0).round().to_string() } else { value.to_string() };
                if template.contains("$s") || template.contains("%s") || !line.en.contains('%') {
                    assert!(shown.contains(&digits), "{code} {}: {shown:?} lacks {digits}", def.id);
                }
                assert!(!shown.contains("$s") && !shown.contains("%s"), "{code} {}: {shown:?}", def.id);
            }
        }
    }
}

#[test]
fn the_research_window_is_translated_and_its_tabs_are_readable() {
    for unlockables in [false, true] {
        the_research_tabs_read(unlockables);
    }
}

fn the_research_tabs_read(unlockables: bool) {
    use crate::core::research_tree as rt;
    let (mut camp, _) = camp();
    if unlockables {
        camp.research.grant("unlockable/stringmesh");
    }
    let branches = rt::visible_branches(&camp);
    assert_eq!(branches.len(), if unlockables { 5 } else { 4 });
    for (tab, branch) in branches.iter().enumerate() {
        camp.research.view = (tab as u8, 1);
        let first = rt::tree().in_branch(&branch.id).next().unwrap();
        let built = build::view(&camp, Screen::Research, camp.owner, &Live::default(), 0).unwrap().0;
        let shown = View::decode(&built.encode()).expect("the window survives the wire");
        assert_eq!(shown, built);
        camp.research.view = (tab as u8, 0);
        let map = build::view(&camp, Screen::Research, camp.owner, &Live::default(), 0).unwrap().0;
        for code in LANGS {
            let tr = translator(code);
            let expect = |k: String| tr(&k).unwrap_or_else(|| panic!("{code} lacks {k}"));
            let topic = expect(format!("research.foundry_settlements.{}", first.id.replace('/', ".")));
            let size = [321.0, 241.0];
            let bounds = compose::research_map_bounds(size);
            let Body::Research(r) = &map.body else { panic!("research") };
            let card = &r.graph.nodes.iter().find(|n| n.id == first.id).expect("the tab's first card").card;
            let mut viewport = compose::research_map::Viewport::default();
            viewport.center_on(bounds, card.column, card.row);
            let env = Env { measure: &super::no_cut_tests::mc_measure, tr: &tr, pointer: [0.0, 0.0], pressed: None };
            let cards = compose::compose_research_sized(&map, 0, viewport, size, &env);
            assert!(cards.hits.iter().any(|h| h.tip.as_deref() == Some(topic.as_str())), "{code} {topic}: card tip");
            let f = research_sized(&shown, code, size);
            let note = texts(&f).join(" ");
            assert!(topic.split_whitespace().all(|w| note.contains(w)), "{code} {topic}: {note}");
            for (i, b) in branches.iter().enumerate() {
                let name = expect(format!("research.foundry_settlements.branch.{}", b.id));
                let hit = f.hits.iter().find(|h| matches!(h.target, Target::Send(id) if id.act == Act::ResearchTab && usize::from(id.row) == i)).unwrap();
                let drawn = f.cmds.iter().any(|c| matches!(c, Cmd::Text { text, at, .. } if super::list::inside(hit.rect, *at) && text.starts_with(&name)));
                let tip = hit.tip.as_deref().is_some_and(|t| t.starts_with(&name));
                assert!(drawn, "{code} tab {name:?} is cut");
                assert!(hit.rect[1] + hit.rect[3] <= bounds[1], "{code} tab {name:?} covers the map");
                assert!(tip || texts(&f).iter().any(|t| t.starts_with(&format!("{name} "))), "{code} tab {name:?} hides its count");
            }
        }
    }
}

#[test]
fn the_overview_names_the_studied_topic_in_the_viewers_language() {
    let (mut camp, _) = camp();
    camp.research.active.push(crate::core::research_tree::Active { id: "foundry/masonry".into(), units_left: 5, ..Default::default() });
    let built = build::view(&camp, Screen::Camp, camp.owner, &Live::default(), 0).unwrap().0;
    let shown = View::decode(&built.encode()).expect("the window survives the wire");
    assert_eq!(shown, built);
    for code in ["de_de", "ar_sa", "tr_tr"] {
        let tr = translator(code);
        let topic = tr("research.foundry_settlements.foundry.masonry").unwrap();
        let env = Env { measure: &super::no_cut_tests::mc_measure, tr: &tr, pointer: [0.0, 0.0], pressed: None };
        let f = compose::compose(&shown, 0, &env);
        // Drawn in full, or cut with the whole name under the pointer.
        let named = texts(&f).contains(&topic) || f.hits.iter().any(|h| h.tip.as_deref().is_some_and(|tip| tip.contains(&topic)));
        assert!(named, "{code}: {:?} lacks {topic:?}", texts(&f));
    }
}

#[test]
fn a_research_lock_names_the_topic_in_the_viewers_language() {
    let (camp, _) = camp();
    let lock = crate::core::build_menu::find_entry(&camp, "block:minecraft:loom", |_| true).unwrap().locked.expect("the loom is research-locked");
    for code in LANGS {
        let tr = translator(code);
        let dyer = tr("research.foundry_settlements.technology.rainbowheaven").unwrap();
        let shown = Txt::from(lock.line()).render(&tr);
        assert!(shown.contains(&dyer), "{code}: {shown:?} lacks {dyer:?}");
    }
}

#[test]
fn the_stockpile_note_is_only_for_a_topic_that_has_not_started() {
    let says = |state: NodeState, selected: Option<u16>| {
        let mut v = sample_research(true, selected, state);
        let Body::Research(r) = &mut v.body else { panic!("research") };
        r.note = Some(Txt::lit("Zinc?"));
        run(&v, 0, [0.0, 0.0]).cmds.iter().any(|c| matches!(c, Cmd::Text { text, .. } if text == "Zinc?"))
    };
    assert!(says(NodeState::Available, Some(1)));
    for state in [NodeState::Running(5), NodeState::Done, NodeState::Locked] {
        assert!(!says(state, Some(1)), "{state:?}");
    }
    assert!(!says(NodeState::Available, None));
    // Picking another topic drops the answer to the last press.
    let (mut camp, _) = camp();
    camp.research.note = Some(crate::line!("message.foundry_settlements.no_topic", "No such topic."));
    crate::core::screens::apply(&mut camp, Screen::Research, &Click::ResearchView { tab: 0, page: 2 }, false);
    assert_eq!(camp.research.note, None);
}

#[test]
fn a_cost_wraps_between_its_entries_and_the_effect_has_its_tooltip() {
    let mut v = sample_research(true, Some(1), NodeState::Running(45));
    if let Body::Research(r) = &mut v.body {
        r.detail.as_mut().unwrap().cost = "8 iron ingot, 4 coal, 12 cobblestone".into();
        r.detail.as_mut().unwrap().materials.clear();
    }
    let f = run(&v, 0, [0.0, 0.0]);
    let lines = right_page(&f);
    assert!(lines.iter().any(|l| l == "12 cobblestone"), "{lines:?}");
    let at = f.cmds.iter().find_map(|c| match c {
        Cmd::Text { text, at, .. } if text.starts_with("Smiths craft") => Some(*at),
        _ => None,
    });
    let [x, y] = at.expect("the effect");
    let over = run(&v, 0, [x + 2.0, y + 3.0]);
    let tip = over.cmds.iter().find_map(|c| match c {
        Cmd::Tooltip(lines) => Some(lines.join(" ")),
        _ => None,
    });
    assert!(tip.as_deref().is_some_and(|t| t.starts_with("Smiths craft missing tools")), "{tip:?}");
}

#[test]
fn a_disabled_buttons_label_is_readable_on_its_grey() {
    let lum = |c: [u8; 3]| {
        let ch = |v: u8| {
            let v = f32::from(v) / 255.0;
            if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
        };
        0.2126 * ch(c[0]) + 0.7152 * ch(c[1]) + 0.0722 * ch(c[2])
    };
    let [_, r, g, b] = layout::OFF_LABEL.to_be_bytes();
    // The middle of the `builder_button_*_disabled` textures.
    let ratio = (lum([128, 123, 104]) + 0.05) / (lum([r, g, b]) + 0.05);
    assert!(ratio >= 4.5, "{ratio}");
}

// ---------------------------------------------------------------- REPAIR-RP5

fn seen(pos: Pos, block: &str) -> crate::core::damage::Seen {
    crate::core::damage::Seen { pos, block: block.to_owned(), props: Vec::new(), turned: false }
}

#[test]
fn rp5_work_orders_damaged_section_rows_counts_and_actions() {
    let (mut camp, _) = camp();
    camp.rt.damage.settings.auto = false;
    camp.rt.last_tick = Some(100);
    // Add a standing residence and a town hall.
    let res_origin = [20, 64, 20];
    let bp = crate::core::blueprint::Blueprint {
        name: "residence_1".into(),
        parts: vec![
            crate::core::blueprint::Part { at: [0, 0, 0], block: "minecraft:oak_planks".into(), item: "minecraft:oak_planks".into(), facing: None, props: Vec::new() },
            crate::core::blueprint::Part { at: [1, 0, 0], block: "minecraft:oak_log".into(), item: "minecraft:oak_log".into(), facing: None, props: Vec::new() },
        ],
        style: None,
        graves: Vec::new(),
        volume: None,
    };
    let id = camp.add_order(bp, res_origin, 0, None).unwrap();
    assert!(camp.finish_order(id, 0));
    let hall = [0, 64, 0];
    camp.hall = Some(hall);
    assert!(camp.record_removed(res_origin, vec![seen(res_origin, "minecraft:oak_planks"), seen([21, 64, 20], "minecraft:oak_log")], 100));
    assert!(camp.record_removed(hall, vec![seen(hall, crate::core::damage::TOWN_HALL)], 100));
    // Fire near the town hall holds its repair.
    camp.fires.fires.push(crate::core::fire::Fire {
        at: [1, 64, 0],
        block: "minecraft:oak_planks".into(),
        size: 0.5,
        hp: 100.0,
        flam: 1.0,
        cause: crate::core::fire::Cause::Debug,
        next: u64::MAX,
        visual: None,
        incident: 0,
    });
    camp.damage.paused.push(res_origin);

    let (view, targets) = build::view(&camp, Screen::WorkOrders(0), camp.owner, &Live::default(), 0).unwrap();
    let bytes = view.encode();
    assert_eq!(View::decode(&bytes), Some(view.clone()));
    let Body::Orders(o) = &view.body else { panic!("orders") };
    assert_eq!(o.damaged.len(), 2);
    // BTreeMap orders by Pos: hall [0,64,0] is row 0, residence [20,64,20] is row 1.
    assert_eq!(o.damaged[0].blocks, 1);
    assert!(o.damaged[0].held);
    assert_eq!(o.damaged[1].blocks, 2);
    assert!(!o.damaged[1].held);

    let f = run(&view, 0, [0.0, 0.0]);
    let t = texts(&f);
    assert!(t.iter().any(|s| s == "Damaged"), "{t:?}");
    assert!(t.iter().any(|s| s.contains("Town Hall") && s.contains("1")), "{t:?}");
    assert!(t.iter().any(|s| s.contains("residence 1") && s.contains("2")), "{t:?}");
    assert!(t.iter().any(|s| s.contains("Waiting for the fire")), "{t:?}");
    let hits = sends(&f);
    // Hall repair is disabled (fire), residence repair is enabled; Damaged rows have no Clear button.
    assert!(hits.contains(&(Act::DamageRepair, 0, false)), "{hits:?}");
    assert!(hits.contains(&(Act::DamageRepair, 1, true)), "{hits:?}");
    assert!(!t.iter().any(|s| s == "Clear"), "Damaged rows must not offer Clear: {t:?}");
    assert!(Id::decode((77 << 16) | 1).is_none(), "removed DamageClear wire id must not decode");

    // Clicking Repair on the residence lifts pause and orders repair even with repair_auto false.
    let repair_click = build::resolve(&targets, Id::new(Act::DamageRepair, 1)).unwrap();
    assert_eq!(repair_click, Click::DamageRepair { building: res_origin });
    crate::core::screens::apply(&mut camp, Screen::WorkOrders(0), &repair_click, false);
    assert!(!camp.damage.paused.contains(&res_origin));
    assert!(camp.ghost_order(res_origin).is_some());
    assert_eq!(camp.damage.ghosts().iter().filter(|g| g.building == res_origin).count(), 2);
}

#[test]
fn rp5_hut_window_repair_button_and_lang_keys() {
    let (mut camp, _) = camp();
    camp.rt.damage.settings.auto = false;
    camp.rt.last_tick = Some(50);
    let bp = crate::core::blueprint::hut(crate::core::Work::Build, 1);
    let origin = [30, 64, 30];
    let id = camp.add_order(bp, origin, 0, None).unwrap();
    assert!(camp.finish_order(id, 0));
    let wp = camp.workplaces.iter().find(|w| w.origin == origin).unwrap().id;
    assert!(camp.record_removed(origin, vec![seen(origin, "minecraft:oak_planks")], 50));
    camp.damage.paused.push(origin);

    let (view, targets) = build::view(&camp, Screen::HutTab(wp, 2), camp.owner, &Live::default(), 0).unwrap();
    let Body::Hut(paper) = &view.body else { panic!("hut") };
    let wanted = Click::DamageRepair { building: origin };
    let repair = super::paper_tests::control(&paper.rows, &targets, &wanted).expect("hut Repair button");
    assert!(repair.on && repair.label == english()("ui.foundry_settlements.damage_repair_btn").unwrap(), "{repair:?}");
    let click = build::resolve(&targets, super::paper_tests::id_of_click(&targets, Act::PaperRow, &wanted).unwrap()).unwrap();
    crate::core::screens::apply(&mut camp, Screen::HutTab(wp, 2), &click, false);
    assert!(!camp.damage.paused.contains(&origin));
    assert!(camp.ghost_order(origin).is_some());

    // Both en_us and de_de hold every RP5 key.
    let (en, de) = (lang("en_us"), lang("de_de"));
    for key in [
        "message.foundry_settlements.building_damaged",
        "ui.foundry_settlements.damage_section",
        "ui.foundry_settlements.damage_row",
        "ui.foundry_settlements.damage_no_items",
        "ui.foundry_settlements.damage_repair",
        "ui.foundry_settlements.damage_repair_btn",
        "ui.foundry_settlements.damage_repair_tip",
        "ui.foundry_settlements.damage_ordered_tip",
        "ui.foundry_settlements.damage_clear_short",
    ] {
        assert!(en.get(key).and_then(|v| v.as_str()).is_some_and(|s| !s.is_empty()), "en_us missing {key}");
        assert!(de.get(key).and_then(|v| v.as_str()).is_some_and(|s| !s.is_empty()), "de_de missing {key}");
    }
}

#[test]
fn taken_terrain_is_one_colony_land_row_beside_real_buildings() {
    let hall = [0, 64, 0];
    let mut camp = Camp::new(1, "Ashford", hall);
    camp.hall = Some(hall);
    camp.rt.damage.settings.cap = usize::MAX;
    for x in 0..300 {
        assert!(camp.record_taken([x, 63, 3], "minecraft:dirt".into(), Vec::new(), 0));
    }
    let seen = crate::core::damage::Seen { pos: hall, block: crate::core::damage::TOWN_HALL.into(), props: Vec::new(), turned: false };
    assert!(camp.record_removed(hall, vec![seen], 0));
    let (view, _) = build::view(&camp, Screen::WorkOrders(0), camp.owner, &Live::default(), 0).unwrap();
    let Body::Orders(o) = &view.body else { panic!("orders") };
    assert_eq!(o.damaged.iter().map(|d| d.blocks).collect::<Vec<_>>(), vec![300, 1]);
    assert_eq!(o.damaged[0].name, Txt::key("message.foundry_settlements.damage_land"));
}

const RESEARCH_SIZES: [[f32; 2]; 6] = [[321.0, 241.0], [320.0, 240.0], [420.0, 244.0], [427.0, 240.0], [640.0, 360.0], [854.0, 480.0]];

/// The research window on `size` with the game's font, in `code`.
fn research_sized(view: &View, code: &str, size: [f32; 2]) -> compose::Frame {
    let map = lang(code);
    let tr = move |k: &str| map.get(k).and_then(|v| v.as_str()).map(str::to_owned);
    let env = Env { measure: &super::no_cut_tests::mc_measure, tr: &tr, pointer: [0.0, 0.0], pressed: None };
    compose::compose_research_sized(view, 0, compose::research_map::Viewport::default(), size, &env)
}

/// A tab of the strip on the left, which may end beside the footer.
fn is_tab(target: Target) -> bool {
    matches!(target, Target::Send(id) if id.act == Act::SheetTab)
}

#[test]
fn research_header_and_footer_fit_every_size() {
    let mut long = sample_research(true, Some(1), NodeState::Running(45));
    long.title = Txt::lit("The Most Serene Settlement of Upper Ironhold - research (123456 points)");
    let short = sample_research(true, Some(1), NodeState::Running(45));
    for code in ["en_us", "de_de"] {
        for size in RESEARCH_SIZES {
            for view in [&short, &long] {
                let f = research_sized(view, code, size);
                let at = format!("{code} {size:?}");
                let inside_window = |r: super::list::Rect| r[0] >= 0.0 && r[1] >= 0.0 && r[0] + r[2] <= size[0] && r[1] + r[3] <= size[1];
                for c in &f.cmds {
                    match c {
                        Cmd::Sprite { tex, dst } if tex.starts_with("builder_sketch_") => assert!(inside_window(*dst), "{at}: {tex} {dst:?}"),
                        Cmd::Text { text, at: p, .. } if p[1] == 16.0 => assert!(inside_window([p[0], p[1], super::no_cut_tests::mc_measure(text), 8.0]), "{at}: {text:?} {p:?}"),
                        _ => {}
                    }
                }
                let y = size[1] - 28.0;
                let drawn: Vec<_> = f.cmds.iter().filter_map(|c| match c { Cmd::Sprite { dst, .. } if dst[1] == y && dst[3] == layout::BUTTON_H => Some(*dst), _ => None }).collect();
                let hit: Vec<_> = f.hits.iter().filter(|h| h.rect[1] == y && !is_tab(h.target)).map(|h| h.rect).collect();
                assert_eq!((drawn.len(), &drawn), (3, &hit), "{at}");
                for (i, a) in drawn.iter().enumerate() {
                    assert!(inside_window(*a), "{at}: {a:?}");
                    for b in &drawn[i + 1..] {
                        assert!(a[0] + a[2] <= b[0] || b[0] + b[2] <= a[0], "{at}: {a:?} overlaps {b:?}");
                    }
                }
                assert!(!f.cuts.iter().any(|c| c.rect[1] > y), "{at}: {:?}", f.cuts);
                for c in f.cuts.iter().filter(|c| c.rect[1] == 16.0) {
                    assert!(f.hits.iter().any(|h| h.target == Target::Info && h.tip.as_ref() == Some(&c.full)), "{at}: {c:?}");
                }
            }
        }
    }
}

/// The Jump button's hit and the tooltip drawn when the pointer rests on it.
fn research_jump_hovered(view: &View, code: &str) -> (bool, Option<String>, Option<String>) {
    let size = [640.0, 360.0];
    let map = lang(code);
    let tr = move |k: &str| map.get(k).and_then(|v| v.as_str()).map(str::to_owned);
    let env = |pointer| Env { measure: &super::no_cut_tests::mc_measure, tr: &tr, pointer, pressed: None };
    let viewport = compose::research_map::Viewport::default();
    let idle = compose::compose_research_sized(view, 0, viewport, size, &env([0.0, 0.0]));
    let hit = idle.hits.iter().find(|h| h.target == Target::ResearchJumpRunning).expect("jump button");
    let centre = [hit.rect[0] + hit.rect[2] / 2.0, hit.rect[1] + hit.rect[3] / 2.0];
    let over = compose::compose_research_sized(view, 0, viewport, size, &env(centre));
    let drawn = over.cmds.iter().find_map(|c| match c { Cmd::Tooltip(lines) => Some(lines.join("\n")), _ => None });
    (hit.enabled, hit.tip.clone(), drawn)
}

#[test]
fn research_jump_without_running_research_says_so() {
    for manage in [true, false] {
        let mut view = sample_research(manage, Some(1), NodeState::Available);
        let Body::Research(r) = &mut view.body else { panic!("research") };
        for node in r.graph.nodes.iter_mut().filter(|n| matches!(n.state, NodeState::Running(_))) {
            node.state = NodeState::Available;
        }
        for (code, reason) in [("en_us", "No research is running"), ("de_de", "Es läuft keine Forschung")] {
            let (enabled, tip, drawn) = research_jump_hovered(&view, code);
            assert!(!enabled, "{code} {manage}");
            assert_eq!((tip.as_deref(), drawn.as_deref()), (Some(reason), Some(reason)), "{code} {manage}");
            assert_ne!(tip.as_ref(), lang(code).get("ui.foundry_settlements.no_rights").and_then(|v| v.as_str()).map(str::to_owned).as_ref());
        }
    }
}

#[test]
fn research_jump_with_running_research_stays_enabled() {
    for manage in [true, false] {
        let (enabled, tip, drawn) = research_jump_hovered(&sample_research(manage, Some(1), NodeState::Running(45)), "en_us");
        assert_eq!((enabled, tip, drawn), (true, None, None), "{manage}");
    }
}

#[test]
fn research_footer_buttons_keep_their_actions() {
    let view = sample_research(true, Some(1), NodeState::Running(45));
    for code in ["en_us", "de_de"] {
        for size in RESEARCH_SIZES {
            let f = research_sized(&view, code, size);
            let y = size[1] - 28.0;
            let mut row: Vec<_> = f.hits.iter().filter(|h| h.rect[1] == y && !is_tab(h.target)).collect();
            row.sort_by(|a, b| a.rect[0].total_cmp(&b.rect[0]));
            let targets: Vec<_> = row.iter().map(|h| (h.target, h.enabled)).collect();
            assert_eq!(targets, [(Target::Send(Id::new(Act::Back, 0)), true), (Target::ResearchJumpRunning, true), (Target::Send(Id::new(Act::Close, 0)), true)], "{code} {size:?}");
            for h in row {
                let centre = [h.rect[0] + h.rect[2] / 2.0, h.rect[1] + h.rect[3] / 2.0];
                assert_eq!(f.hit_at(centre).map(|got| got.target), Some(h.target), "{code} {size:?}");
            }
        }
    }
}
