//! The server's half of the colony sheets (stock, orders and zones, trade, operations) on the real
//! state, the hut block's window, and the guard that keeps chest menus out of Foundry.

use super::screens::{CampKey, Open, Shown, run_click, window_click};
use super::state::State;
use crate::core::body::{Kind, Side};
use crate::core::operations::OpClick;
use crate::core::screens::{Click, Screen};
use crate::core::traders::Act as Deal;
use crate::core::ui::build::{self, view};
use crate::core::ui::ids::{Act, Id};
use crate::core::ui::sheet_tests::{FRIEND, Fixture, fixture, left_eye, part_of};

const STRANGER: u128 = 0x5712A;
const NO_STYLE: &dyn Fn(&str, &str, u8) -> Option<crate::core::blueprint::Blueprint> = &|_, _, _| None;

/// A state with the fixture's camp and `screen` open for the owner, a Friend and a stranger.
fn state(screen: Screen) -> (State, CampKey, u128) {
    let f = fixture();
    let owner = f.camp.owner;
    let key = (owner, f.camp.name.clone());
    let mut s = State::default();
    for who in [owner, FRIEND, STRANGER] {
        let targets = view(&f.camp, screen, who, &f.live, 0).unwrap().1;
        s.screens.insert(who, Open { camp: key.clone(), screen, shown: Shown::Window(targets), window: Some(3) });
    }
    s.camps.push(f.camp);
    (s, key, owner)
}

/// What a deal or an order would change.
fn fingerprint(s: &State) -> String {
    let c = &s.camps[0];
    let bills: Vec<(u32, u32)> = c.colonists.iter().flat_map(|x| x.ops.iter().map(move |b| (x.id.0, b.id))).collect();
    let car = c.trade.caravan.as_ref().map(|v| (v.purse, v.offers.iter().map(|o| o.left).collect::<Vec<_>>(), v.captives.len()));
    let mut stock: Vec<_> = c.rt.trade.stock.iter().collect();
    stock.sort();
    format!("{bills:?} {car:?} {stock:?} {:?} {:?} {} {}", c.rt.trade.moves, c.rt.trade.cart, c.colonists.len(), c.rt.jail.notes.len())
}

fn press(s: &mut State, key: &CampKey, who: u128, id: Id) -> Option<Option<Screen>> {
    let (camp, screen, click) = window_click(s, who, id)?;
    assert_eq!(&camp, key);
    Some(run_click(s, who, key, screen, &click, id.right, NO_STYLE))
}

/// The button of the open window that stands for `click`.
fn button(s: &State, who: u128, click: &Click, right: bool) -> Id {
    let Shown::Window(t) = &s.screens[&who].shown else { panic!("unexpected cargo window") };
    if let Click::Trade(Deal::AdjustItem { item, delta }) = click {
        let row = t
            .rows
            .iter()
            .position(|c| matches!(c, Click::Trade(Deal::AdjustItem { item: i, .. }) if i == item))
            .unwrap_or_else(|| panic!("no trade row for {item}"));
        let op: u16 = if *delta < -10 { 0 } else if *delta < -1 { 1 } else if *delta < 0 { 2 } else if *delta == 1 { 3 } else if *delta <= 10 { 4 } else { 5 };
        return Id::new(Act::TradeStep, (row as u16) * 8 + op);
    }
    if let Click::Trade(Deal::ToggleCaptive(i)) = click {
        let row = t.rows.iter().position(|c| c == click).unwrap_or_else(|| panic!("no captive row for {i}"));
        return Id::new(Act::TradeStep, (row as u16) * 8 + 3);
    }
    let row = t.rows.iter().position(|c| c == click).unwrap_or_else(|| panic!("no row for {click:?}"));
    Id::new(Act::SheetRow, row as u16).with_right(right)
}

/// Every changing button of the sheets: (screen, the click, the right bit, the screen it leads to).
fn changing() -> Vec<(Screen, Click, bool, Screen)> {
    let f: Fixture = fixture();
    let (worker, bill) = (f.worker, f.bill);
    let arm = part_of(&f.camp, worker, Kind::Arm, Side::Left);
    let trade = |d: Deal, right| (Screen::Trade, Click::Trade(d), right, Screen::Trade);
    vec![
        trade(Deal::AdjustItem { item: "minecraft:bread".into(), delta: 1 }, false),
        trade(Deal::ToggleCaptive(0), false),
        trade(Deal::Hire(901), false),
        trade(Deal::AdjustItem { item: "minecraft:wheat".into(), delta: -1 }, false),
        trade(Deal::AdjustItem { item: "minecraft:wheat".into(), delta: -1000 }, false),
        (Screen::Operations(worker), Click::Op(OpClick::Bill { id: worker, bill }), true, Screen::Operations(worker)),
        (Screen::OperationPart(worker, arm), Click::Op(OpClick::Add { id: worker, part: arm, op: crate::core::surgery::OpKind::Remove, item: None }), false, Screen::Operations(worker)),
    ]
}

#[test]
fn the_owner_presses_and_it_is_applied() {
    for (screen, click, right, next) in changing() {
        let (mut s, key, owner) = state(screen);
        let before = fingerprint(&s);
        let id = button(&s, owner, &click, right);
        assert_eq!(press(&mut s, &key, owner, id), Some(Some(next)), "{click:?}");
        assert_ne!(fingerprint(&s), before, "{click:?}");
        assert!(s.dirty, "{click:?}");
    }
}

#[test]
fn a_friend_may_look_but_a_deal_or_an_order_changes_nothing() {
    for (screen, click, right, _) in changing() {
        let (mut s, key, _) = state(screen);
        let before = fingerprint(&s);
        let id = button(&s, FRIEND, &click, right);
        assert_eq!(press(&mut s, &key, FRIEND, id), Some(Some(screen)), "{click:?}");
        assert_eq!(fingerprint(&s), before, "{click:?}");
        assert!(!s.dirty, "{click:?}");
    }
    // Looking is not gated: a side tab, Back, a part of the body.
    let (mut s, key, _) = state(Screen::Stock);
    assert_eq!(press(&mut s, &key, FRIEND, Id::new(Act::SheetTab, 1)), Some(Some(Screen::Citizens)));
    assert_eq!(press(&mut s, &key, FRIEND, Id::new(Act::Back, 0)), Some(Some(Screen::Camp)));
    assert!(!s.dirty);
}

#[test]
fn a_stranger_is_refused_every_button_of_the_sheets() {
    let mut all: Vec<(Screen, Id)> = Vec::new();
    for (screen, click, right, _) in changing() {
        let (s, _, owner) = state(screen);
        all.push((screen, button(&s, owner, &click, right)));
    }
    all.extend([(Screen::Stock, Id::new(Act::SheetTab, 0)), (Screen::Orders, Id::new(Act::SheetRow, 0)), (Screen::Trade, Id::new(Act::Close, 0))]);
    for (screen, id) in all {
        let (mut s, key, _) = state(screen);
        let before = fingerprint(&s);
        // Not admitted: nothing is applied and there is no next screen.
        assert_eq!(press(&mut s, &key, STRANGER, id), Some(None), "{screen:?} {id:?}");
        assert_eq!(fingerprint(&s), before, "{screen:?} {id:?}");
        assert!(!s.dirty, "{screen:?} {id:?}");
    }
}

#[test]
fn a_left_press_of_a_bill_without_the_right_bit_cancels_nothing() {
    let f = fixture();
    let screen = Screen::Operations(f.worker);
    let (mut s, key, owner) = state(screen);
    let id = button(&s, owner, &Click::Op(OpClick::Bill { id: f.worker, bill: f.bill }), false);
    assert_eq!(press(&mut s, &key, owner, id), Some(Some(screen)));
    assert_eq!(s.camps[0].colonists[s.camps[0].index(f.worker).unwrap()].ops.len(), 1);
}

#[test]
fn a_hut_block_finds_its_workplace_only_for_a_player_the_colony_admits() {
    let f = fixture();
    let (owner, wp) = (f.camp.owner, f.wp);
    let at = f.camp.workplaces.iter().find(|w| w.id == wp).unwrap().origin;
    let camps = [f.camp];
    let found = |who: u128, at: [i32; 3]| super::huts::workplace_of(&camps, who, at).map(|x| x.1);
    assert_eq!(found(owner, at), Some(wp));
    assert_eq!(found(FRIEND, at), Some(wp), "a Friend may look at the hut");
    assert_eq!(found(STRANGER, at), None);
    assert_eq!(found(owner, [900, 0, 900]), None, "no workplace: the list of huts answers");
    // The window it opens is the hut's, with the viewer's own rights.
    let (v, t) = view(&camps[0], Screen::Hut(wp), FRIEND, &f.live, 0).unwrap();
    assert_eq!((t.screen, v.manage), (Screen::Hut(wp), false));
    // Held (a use inside a host call under the lock): nothing opens.
    super::state::with_state(|_| assert!(super::huts::workplace_core(owner, at).is_none()));
}

// ---------------------------------------------------------------------------- no chest menus

/// Every kind of screen. The match fails to compile when a variant is added without being listed here.
fn every_screen(f: &Fixture, corpse: u32) -> Vec<Screen> {
    use Screen::*;
    let eye = left_eye(&f.camp, f.worker);
    let room = crate::core::room_info::RoomKey { building: 0, min: [0, 64, 0] };
    let all = [
        Camp,
        Citizens,
        Colonist(f.worker),
        Stock,
        StockStorage(0),
        Research,
        Orders,
        Prison,
        Arrest,
        Trade,
        Requests,
        Hut(f.wp),
        Rooms,
        Room(room),
        Permissions(1),
        Operations(f.worker),
        OperationPart(f.worker, eye),
        WorkOrders(0),
        HutTab(f.wp, 1),
        ColonistTab(f.worker, 2),
        Bench,
        Bills(None),
        BillAdd(crate::core::bills::Bench::Tailor),
        Tonics,
        TonicPolicy(1),
        TonicRule(1, crate::core::tonics::Tonic::HearthAle),
        Butcher([0, 64, 0]),
        Activity,
        Corpse(corpse),
        Memorials,
        CraftPermissions,
        Factions { faction: 0, pane: 0 },
        Reactivate { pos: [0, 64, 0] },
        Work,
        Schedule { picked: None, copying: false, brush: None },
        Build(0),
        Person(901),
        Tab { window: crate::core::ui::registry::Window::Hut, target: f.wp, tab_id: crate::core::ui::registry::id_of(&crate::core::ui::hut::BUILD) },
        Tab { window: crate::core::ui::registry::Window::Body, target: f.worker.0, tab_id: crate::core::ui::registry::id_of(&crate::core::ui::body::SKILLS) },
        Tab { window: crate::core::ui::registry::Window::Colony, target: 0, tab_id: crate::core::ui::registry::id_of(&crate::core::ui::sheet::STOCK) },
        MakeList(None),
        Infestation,
        Areas,
    ];
    for s in all {
        match s {
            Work | Schedule { .. } | Camp | Citizens | Colonist(_) | Stock | StockStorage(_) | Research | Orders | Prison | Arrest | Trade | Requests | Hut(_) | Rooms | Room(_) | Permissions(_) | Operations(_) | OperationPart(..) | WorkOrders(_) | HutTab(..) | ColonistTab(..) | Bench | Bills(_) | BillAdd(_) | Tonics | TonicPolicy(_) | TonicRule(..) | Butcher(_) | Activity | Corpse(_) | Memorials | CraftPermissions | Factions { .. } | Reactivate { .. } | Build(_) | Person(_) | MakeList(_) | Infestation | Areas | Tab { .. } => {}
            // ANIMALS/MOBS/INFESTATION: these need live data or are covered by their own tests.
            Animals(_) | Animal(_) | HutAnimals(_) | Golems | Letter(_) | Asks | Caravans | Seller { .. } | BatteryBuffer { .. } | Recipe(_) | Bill(_) | Area(_) => {}
        }
    }
    all.to_vec()
}

#[test]
fn every_screen_is_a_drawn_window() {
    let mut f = fixture();
    let deceased = f.camp.colonists.iter().find(|c| c.id != f.worker).unwrap().id;
    let pos = [3, 64, 3];
    let corpse = f.camp.died(deceased, "fall", pos, 100).unwrap();
    f.camp.corpses.iter_mut().find(|record| record.id == corpse).unwrap().placed = true;
    for screen in every_screen(&f, corpse) {
        assert!(build::is_window(screen), "{screen:?} is not a window");
        let (v, t) = view(&f.camp, screen, f.camp.owner, &f.live, 0).unwrap_or_else(|| panic!("{screen:?} has no window"));
        if matches!(screen, Screen::Corpse(_) | Screen::Memorials) {
            assert!(t.rows.contains(&Click::RevivalMark { corpse, pos, mark: true }), "{screen:?} lacks a revival control");
        }
        assert_eq!(crate::core::ui::view::View::decode(&v.encode()), Some(v), "{screen:?}");
        assert!(build::resolve(&t, Id::new(Act::Close, 0)).is_some(), "{screen:?} can't be closed");
    }
}

fn sources(dir: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            sources(&path, out);
        } else if path.extension().is_some_and(|x| x == "rs") {
            out.push(path);
        }
    }
}

/// The shipped code opens menus only as the mod's own drawn window: no `open_chest_menu` (or any other
/// `.open_..menu` of a vanilla container) anywhere, and the screens' code names no vanilla menu type.
#[test]
fn no_chest_menu_is_ever_opened() {
    let src = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut files = Vec::new();
    sources(&src, &mut files);
    assert!(files.len() > 40, "the scan sees the source: {}", files.len());
    let chest = "open_chest_menu";
    let vanilla = "minecraft:generic_";
    // Test modules don't ship (and this one holds the words it looks for).
    for path in files.iter().filter(|p| !p.file_name().unwrap().to_string_lossy().ends_with("tests.rs")) {
        let text = std::fs::read_to_string(path).unwrap();
        let code: String = text.lines().filter(|l| !l.trim_start().starts_with("//")).collect::<Vec<_>>().join("\n");
        let name = path.display();
        assert!(!code.contains(chest), "{name} opens a chest menu: Foundry's screens are drawn windows");
        for (at, _) in code.match_indices(".open_") {
            let method: String = code[at + 1..].chars().take_while(|c| c.is_ascii_alphanumeric() || *c == '_').collect();
            let menu = method.ends_with("_menu") || method.contains("container");
            assert!(!menu || method == "open_mod_menu", "{name} opens a menu with {method}");
        }
        // `part_player.rs` guards the player's own vanilla containers against body parts; it opens nothing.
        if path.file_name().is_some_and(|n| n != "part_player.rs") {
            assert!(!code.split(vanilla).skip(1).any(|suffix| suffix.starts_with(|c: char| c.is_ascii_digit())), "{name} names a vanilla chest menu type");
        }
    }
    // The one way a screen opens: the window menu.
    let screens = std::fs::read_to_string(src.join("engine/screens.rs")).unwrap();
    assert!(screens.contains("window::open("), "screens open the drawn window");
    assert_eq!(super::window::MENU, "foundry_settlements:window");
}
