//! The settlement's land and its dealings with the world outside (Areas, Comms, Quests, Ark) and what other pages got
//! with them: every order is offered where it belongs, with the rank it takes and the reason it is greyed.

use super::kit_tests::rows_of;
use super::paper::placed;
use super::paper_tests::{control_at, en, texts_of};
use super::sheet_tests::paper_of;
use super::view::Txt;
use super::{ark, build, comms, quests, registry};
use crate::core::areas::{AreaClick, Target};
use crate::core::camp::{Camp, Known};
use crate::core::caravan::{Caravan, CaravanState};
use crate::core::caravan_trade::Ally;
use crate::core::caravan_travel::Trip;
use crate::core::chronicle::{Means, Victory};
use crate::core::comms::{Ask, Deal, Goods, Incoming, Peer, Proposal};
use crate::core::endgame::{self, Part, Startup};
use crate::core::factions::{FactionKind, Status};
use crate::core::permissions::Rank;
use crate::core::pod_launcher::{Dest, Flight, Launch};
use crate::core::quest_sites::Site;
use crate::core::quests::{Curse, Kind, Quest, Reward, State};
use crate::core::screens::{Click, Live, Screen};
use crate::core::timing::{MC_DAY, MC_HOUR};
use crate::core::utility_gear::{Gear, Worn};
use crate::core::{Pos, Work};
use comms::CommsClick;

const NOW: u64 = 30 * MC_DAY;
const HELM: Pos = [6, 81, 0];
const IRON: &str = "minecraft:iron_ingot";
const COW: u128 = 9;
const MEMBER: u128 = 502;
const VISITOR: u128 = 504;

fn goods(item: &str, n: u32) -> Goods {
    [(item.to_owned(), n)].into()
}

fn tab(id: &str) -> Screen {
    Screen::Tab { window: registry::Window::Colony, target: 0, tab_id: registry::id_of(registry::tabs(registry::Window::Colony).iter().find(|t| t.id == id).unwrap()) }
}

/// A settlement in the middle of everything: painted land, a console with neighbours and offers, a quest of every kind
/// and state, a starting reactor, a dormant ark, caravans that wait, a worn device.
pub(crate) fn fixture() -> (Camp, Live, Vec<Screen>) {
    let (mut camp, _, worker) = super::paper_tests::camp();
    camp.name = "Ashford".into();
    camp.colony_id = 1;
    camp.hall = Some([0, 64, 0]);
    camp.rt.last_tick = Some(NOW);
    for (player, rank) in [(501, Rank::Officer), (MEMBER, Rank::Member), (503, Rank::Friend), (VISITOR, Rank::Visitor)] {
        camp.permissions.set_rank(player, rank);
    }
    let people: Vec<_> = camp.colonists.iter().map(|c| c.id).collect();

    // The land.
    let yard = camp.area_add(Some("Yard")).unwrap();
    camp.area_paint(Target::Area(yard), [-8, 60, -8], [8, 70, 8], false).unwrap();
    camp.area_add(Some("Still blank")).unwrap();
    camp.areas.safe = Some(yard);
    camp.colonists[1].area = Some(yard);
    camp.herd.push(crate::core::animals::HerdAnimal { uuid: COW, kind: "minecraft:cow".into(), area: Some(yard), ..Default::default() });

    // The console: an ally, neutral factions, other settlements, offers either way, a load and pods.
    camp.factions.ensure(7, 50);
    let ally = camp.factions.list.iter().find(|f| f.kind == FactionKind::CivilSettlement && !f.locked()).unwrap().id;
    camp.factions.set(ally, 100.0);
    camp.known.push(Known { pos: [400, 0], faction: ally, name: "Market".into(), ..Default::default() });
    camp.rt.powered_telegraphs = vec![[2, 64, 0]];
    assert!(camp.begin_airship(NOW, MC_DAY, 3));
    let peer = |colony, name: &str| Peer { colony, name: name.into(), listening: true, ..Peer::default() };
    camp.rt.comms.peers = vec![peer(2, "Brook"), Peer { allied: true, pact: true, ..peer(3, "Cedarfall") }, Peer { listening: false, ..peer(4, "Dunmore") }];
    camp.rt.comms.peers.extend((5..25).map(|i| peer(i, &format!("Village {i}"))));
    let deal = || Deal::Trade { give: goods("minecraft:bread", 12), want: goods(IRON, 4) };
    camp.rt.comms.inbox = vec![Incoming { from: 2, name: "Brook".into(), id: 1, deal: deal() }, Incoming { from: 3, name: "Cedarfall".into(), id: 2, deal: Deal::Pact }];
    camp.comms.proposals = vec![Proposal { id: 5, to: 2, deal: Deal::Alliance, expires: NOW + MC_DAY, held: false }];
    (camp.rt.comms.desk.item, camp.rt.comms.desk.give, camp.rt.comms.desk.want) = (IRON.into(), goods(IRON, 32), goods("minecraft:bread", 8));
    camp.rt.comms.stock.insert(IRON.into(), 64);
    camp.rt.comms.launch_tubes = vec![[0, 64, 8]];
    camp.comms.flights = vec![Flight { dest: Dest::Land([90, 90]), goods: goods(IRON, 1), lands: NOW + 600, held: false }];
    camp.rt.caravan.friends = vec![Ally { colony: 2, name: "Brook".into(), pos: [640, 0] }];
    let party = |id, member, by_pod, waiting| Caravan { id, members: vec![people[member]], state: CaravanState::Packing, trip: Trip { by_pod, waiting, ..Trip::default() }, ..Caravan::default() };
    camp.caravans = vec![party(1, 2, true, true), party(2, 3, false, false)];

    // The board: every kind, and every state.
    let quest = |id, kind, state| Quest {
        id,
        kind,
        state,
        until: NOW + 2 * MC_DAY,
        seed: 1,
        points: 100,
        asker: Some(ally),
        site: Some(Site { pos: [300, 70, -120], ..Site::default() }),
        rewards: vec![
            Reward { items: vec![("minecraft:emerald".into(), 24)], ..Reward::default() },
            Reward { items: vec![("minecraft:emerald".into(), 8)], goodwill: 15, ..Reward::default() },
            Reward { recruit: Some((Work::Mine, 5)), ..Reward::default() },
        ],
    };
    camp.quest_board.list = vec![
        quest(1, Kind::Stash { foe: ally }, State::Offered),
        quest(2, Kind::Outpost { foe: ally }, State::Active),
        quest(3, Kind::Trade { item: IRON.into(), count: 40 }, State::Active),
        quest(4, Kind::Vein { ore: "minecraft:iron_ore".into() }, State::Won { choice: None }),
        quest(5, Kind::Mast { curse: Curse::Dread, foe: ally }, State::Active),
        quest(6, Kind::Refugee { guest: None }, State::Won { choice: Some(1) }),
        quest(7, Kind::PeaceTalks, State::GivenUp),
    ];
    camp.quest_board.owed = vec![("minecraft:emerald".into(), 8)];

    // The ark: a part too few, the reactor warming up, one aboard.
    camp.research.done.extend(Part::ALL.map(|p| p.research().to_owned()));
    camp.endgame.helm = Some(HELM);
    survey(&mut camp, 11);
    camp.endgame.startup = Some(Startup { reactor: [5, 81, 0], ready: NOW + 40 * MC_HOUR, next_wave: NOW + MC_DAY, wave: 2, landing: false, seen: NOW });
    camp.endgame.passengers = vec![people[0]];
    camp.endgame.vessel = Some([900, 64, -300]);
    camp.endgame.victories = vec![Victory { at: 12 * MC_DAY, settlement: "Ashford".into(), leader: "Ada".into(), means: Means::Ark, launched: vec!["Bram".into(), "Cedrith".into()], days: 11, peak_wealth: 120_000, fallen: Vec::new() }];

    camp.colonists[0].utility = Some(Worn { gear: Gear::SmokeSatchel, quality: Default::default(), used: 0, ward: Default::default() });
    camp.colonists[1].utility = Some(Worn { gear: Gear::WardBelt, quality: Default::default(), used: 0, ward: Default::default() });
    let mut screens = vec![Screen::Camp, Screen::Orders, Screen::Areas, Screen::Area(yard), comms::screen(), ark::screen().unwrap(), tab(quests::TAB.id), Screen::Caravans, Screen::Trade];
    screens.extend([worker, people[1]].map(|id| super::body::open(id, &super::body::GEAR)));
    (camp, Live::default(), screens)
}

/// An ark of `keels` keels and one of everything else it needs.
fn survey(camp: &mut Camp, keels: i32) {
    let part = |[x, y, z]: Pos| match (x, y, z) {
        (0..12, 80, 0) if x >= 12 - keels => Some(Part::Keel),
        (8..12, 79, 0) => Some(Part::Thruster),
        (5, 81, 0) => Some(Part::Reactor),
        (6, 81, 0) => Some(Part::Helm),
        (7 | 8, 81, 0) => Some(Part::Berth),
        _ => None,
    };
    camp.rt.endgame.survey = endgame::survey_by(|p| Some(part(p)), HELM);
}

/// The controls of a page for `viewer`: what each does, whether it can be pressed, its tooltip in English.
fn controls(camp: &Camp, live: &Live, screen: Screen, viewer: u128) -> Vec<(Click, bool, String, bool)> {
    let (view, targets) = build::view(camp, screen, viewer, live, 0).unwrap_or_else(|| panic!("{screen:?}"));
    placed(&targets.rows)
        .filter(|(_, _, c)| **c != Click::Nothing)
        .map(|(row, cell, click)| {
            let shown = control_at(rows_of(&view), row, cell);
            (click.clone(), shown.on, shown.tip, shown.right)
        })
        .collect()
}

/// Every text of a page for the owner, in English.
fn texts(camp: &Camp, screen: Screen) -> Vec<String> {
    let (view, _) = build::view(camp, screen, camp.owner, &Live::default(), 0).unwrap();
    match view.body {
        super::view::Body::Colonist(p) | super::view::Body::Letter(p) => texts_of(&p),
        _ => texts_of(&paper_of(view)),
    }
}

/// `want` in order of (click, whether it can be pressed, what the tooltip says).
fn expect(camp: &Camp, screen: Screen, viewer: u128, want: &[(Click, bool, &str)]) {
    let all = controls(camp, &Live::default(), screen, viewer);
    for (click, on, tip) in want {
        let shown = all.iter().find(|c| c.0 == *click).unwrap_or_else(|| panic!("{screen:?} lacks {click:?}: {all:#?}"));
        assert_eq!(shown.1, *on, "{viewer} {screen:?} {shown:?}");
        assert!(shown.2.contains(tip), "{viewer} {screen:?} {shown:?}");
    }
}

/// Nothing on the page changes anything for `viewer` (pages may still be opened).
fn only_reads(camp: &Camp, screen: Screen, viewer: u128) {
    for (click, on, tip, _) in controls(camp, &Live::default(), screen, viewer) {
        assert!(!on || matches!(click, Click::Open(_)), "{viewer} may press {click:?} on {screen:?}");
        assert!(on || !tip.is_empty(), "{screen:?}: {click:?} doesn't say why");
    }
}

#[test]
fn every_area_order_has_its_control() {
    let (mut camp, ..) = fixture();
    let (owner, first) = (camp.owner, camp.colonists[0].id);
    let (yard, blank) = (camp.areas.list[0].id, camp.areas.list[1].id);
    let area = Click::Area;
    let paint = |target| [false, true].map(|erase| (area(AreaClick::Paint { target, erase }), true, "Click two corners"));
    let mut all = vec![
        (area(AreaClick::Panic), true, "Everyone but the guards"),
        (area(AreaClick::Add), true, ""),
        (area(AreaClick::HomeAuto), true, ""),
        (area(AreaClick::Colonist { id: first }), true, "Left click: next"),
        (Click::Open(Screen::Area(yard)), true, ""),
        (Click::Open(Screen::Area(blank)), true, ""),
    ];
    all.extend(paint(Target::Home));
    expect(&camp, Screen::Areas, owner, &all);
    let mut one = vec![
        (area(AreaClick::Safe { id: yard }), true, ""),
        (area(AreaClick::Invert { id: yard }), true, "except this area"),
        (area(AreaClick::Copy { id: yard }), true, ""),
        (area(AreaClick::Rename { id: yard }), true, ""),
        (area(AreaClick::Delete { id: yard }), true, "unrestricted again"),
        (area(AreaClick::Animal { uuid: COW }), true, "Left click: next"),
        (area(AreaClick::Colonist { id: first }), true, "Left click: next"),
    ];
    one.extend(paint(Target::Area(yard)));
    expect(&camp, Screen::Area(yard), owner, &one);
    expect(&camp, Screen::Area(blank), owner, &[(area(AreaClick::Safe { id: blank }), false, "Paint some blocks first.")]);
    // The way there from the orders, and the area on the colonist's own page.
    expect(&camp, Screen::Orders, owner, &[(Click::Open(Screen::Areas), true, "")]);
    expect(&camp, super::body::open(first, &super::body::GEAR), owner, &[(area(AreaClick::Colonist { id: first }), true, "Left click: next")]);
    // No safe area: no panic. No room: no new area.
    camp.areas.safe = None;
    while camp.area_add(None).is_ok() {}
    expect(&camp, Screen::Areas, owner, &[(area(AreaClick::Panic), false, "mark it as the safe area first"), (area(AreaClick::Add), false, "at most")]);
    expect(&camp, Screen::Area(yard), owner, &[(area(AreaClick::Copy { id: yard }), false, "at most")]);
    for screen in [Screen::Areas, Screen::Area(yard)] {
        only_reads(&camp, screen, MEMBER);
        only_reads(&camp, screen, VISITOR);
    }
}

#[test]
fn every_order_of_the_console_has_its_control() {
    let (mut camp, ..) = fixture();
    let owner = camp.owner;
    let screen = comms::screen();
    let ally = camp.factions.list.iter().find(|f| f.status == Status::Ally).unwrap().id;
    let neutral = camp.factions.list.iter().find(|f| f.status == Status::Neutral && !f.locked()).map(|f| f.id);
    let click = Click::Comms;
    let ask = |a| click(CommsClick::Ask(a));
    let propose = |to, deal| ask(Ask::Propose { to, deal });
    let trade = Deal::Trade { give: goods(IRON, 32), want: goods("minecraft:bread", 8) };
    let load = goods(IRON, 32);
    let mut want = vec![
        (Click::Open(Screen::Trade), false, "powered Trade Beacon"),
        (click(CommsClick::Caravan(ally)), true, "Costs 15 goodwill"),
        (click(CommsClick::Aid(ally)), false, "No raid is going on."),
        (propose(2, Deal::Alliance), true, ""),
        (propose(2, Deal::Pact), true, ""),
        (propose(2, trade.clone()), true, ""),
        (ask(Ask::BreakAlliance { with: 3 }), true, ""),
        (ask(Ask::BreakPact { with: 3 }), true, ""),
        (propose(4, Deal::Pact), false, "Dunmore does not answer"),
        (click(CommsClick::Peers), true, ""),
        (ask(Ask::Answer { from: 2, id: 1, accept: true }), true, ""),
        (ask(Ask::Answer { from: 2, id: 1, accept: false }), true, ""),
        (ask(Ask::Answer { from: 3, id: 2, accept: true }), true, ""),
        (ask(Ask::Withdraw { id: 5 }), true, ""),
        (click(CommsClick::Item), true, ""),
        (click(CommsClick::Count), true, ""),
        (click(CommsClick::Load), true, ""),
        (click(CommsClick::Clear), true, ""),
        (click(CommsClick::Launch(Launch::Goods { dest: Dest::Colony(2), goods: load.clone() })), true, "Uses Cargo Pods: 1"),
        (click(CommsClick::Launch(Launch::Goods { dest: Dest::Faction(ally), goods: load })), true, "Uses Cargo Pods: 1"),
        (click(CommsClick::Launch(Launch::Caravan(1))), false, ""),
        (click(CommsClick::Pods { id: 1, wait: false }), true, ""),
        (click(CommsClick::Pods { id: 2, wait: true }), true, "until you launch it"),
    ];
    want.extend(neutral.map(|id| (click(CommsClick::Caravan(id)), true, "Costs 15 goodwill")));
    expect(&camp, screen, owner, &want);
    // The steps go both ways, and a load goes to either side.
    let all = controls(&camp, &Live::default(), screen, owner);
    for step in [CommsClick::Item, CommsClick::Count, CommsClick::Load, CommsClick::Peers] {
        let mut ways: Vec<bool> = all.iter().filter(|c| c.0 == click(step.clone())).map(|c| c.3).collect();
        ways.sort();
        assert_eq!(ways, [false, true], "{step:?}");
    }
    // In a raid the ally sends fighters; with a beacon the ship trades.
    camp.raids.active = Some(Default::default());
    camp.rt.powered_beacons = vec![[1, 64, 1]];
    expect(&camp, screen, owner, &[(click(CommsClick::Aid(ally)), true, "Costs 20 goodwill"), (Click::Open(Screen::Trade), true, "")]);
    // Goods on their way for an offer can't be promised twice.
    camp.rt.comms.pay = vec![(2, 1, goods(IRON, 4))];
    expect(&camp, screen, owner, &[(ask(Ask::Answer { from: 2, id: 1, accept: true }), false, "The goods for Brook"), (ask(Ask::Answer { from: 3, id: 2, accept: true }), true, "")]);
    // A member works the console; what costs the settlement goodwill or goods is an officer's.
    expect(&camp, screen, MEMBER, &[(click(CommsClick::Item), true, ""), (click(CommsClick::Caravan(ally)), false, "needs the right"), (propose(2, Deal::Alliance), false, "needs the right")]);
    only_reads(&camp, screen, VISITOR);
    // Without power nothing answers, and every button says so.
    camp.rt.powered_telegraphs.clear();
    for (click, on, tip, _) in controls(&camp, &Live::default(), screen, owner).into_iter().filter(|c| matches!(c.0, Click::Comms(_))) {
        assert!(!on && tip.contains("power"), "{click:?}: {tip}");
    }
}

#[test]
fn every_quest_order_has_its_control() {
    let (camp, live, _) = fixture();
    let owner = registry::tab_id(quests::TAB.id).unwrap();
    let screen = tab(quests::TAB.id);
    let click = |code, arg| Click::Custom { owner, code, arg };
    let free: Vec<_> = camp.colonists.iter().filter(|c| crate::core::caravan::eligible_colonist(&camp, c, NOW)).collect();
    assert!(!free.is_empty());
    let mut want = vec![(click(quests::ACCEPT, 1), true, ""), (click(quests::DECLINE, 1), true, ""), (click(quests::DECLINE, 2), true, ""), (click(quests::DECLINE, 3), true, "")];
    want.extend((0..3).map(|k| (click(quests::CLAIM + k, 4), true, "Choose reward")));
    want.extend(free.iter().map(|c| (click(quests::COURIER | 3, c.id.0), true, "Send ")));
    expect(&camp, screen, camp.owner, &want);
    let mine: Vec<_> = controls(&camp, &live, screen, camp.owner).into_iter().filter(|c| matches!(c.0, Click::Custom { .. })).collect();
    assert_eq!(mine.len(), want.len(), "a mast, a refugee, a paid and a given up quest take no answer: {mine:#?}");
    for viewer in [MEMBER, VISITOR] {
        only_reads(&camp, screen, viewer);
        assert!(controls(&camp, &live, screen, viewer).iter().all(|c| c.2.contains("Only the owner and officers")));
    }
    // Who asks, where it is, what it pays, how it stands and what is owed all stay on the page.
    let texts = texts(&camp, screen);
    let asker = &camp.factions.list.iter().find(|f| f.status == Status::Ally).unwrap().name;
    for part in ["Asked by", asker.as_str(), "At 300 -120", "Reward 2:", "48 hours to answer", "Under way, 48 hours left", "Given up", "The reward is on its way", "choose the reward", "Reward goods wait"] {
        assert!(texts.iter().any(|t| t.contains(part)), "{part}: {texts:#?}");
    }
}

#[test]
fn every_ark_order_has_its_control() {
    let (mut camp, live, _) = fixture();
    let owner = camp.owner;
    let screen = ark::screen().unwrap();
    let id = registry::tab_id(ark::TAB.id).unwrap();
    let click = |code, arg| Click::Custom { owner: id, code, arg };
    let (aboard, ashore) = (camp.colonists[0].id.0, camp.colonists[1].id.0);
    let away = camp.colonists[2].id.0;
    camp.colonists[2].on_caravan = Some(1);
    let people = [(click(ark::PASSENGER, aboard), true, "Boards"), (click(ark::PASSENGER, ashore), true, "Stays"), (click(ark::PASSENGER, away), false, "cannot board")];
    expect(&camp, screen, owner, &people);
    expect(&camp, screen, owner, &[(click(ark::LAUNCH, 0), false, "still needs: 40"), (click(ark::STOP, 0), true, ""), (Click::Open(Screen::Caravans), true, "")]);
    camp.rt.last_tick = Some(NOW + 50 * MC_HOUR);
    expect(&camp, screen, owner, &[(click(ark::LAUNCH, 0), false, "11 of 12")]);
    survey(&mut camp, 12);
    expect(&camp, screen, owner, &[(click(ark::LAUNCH, 0), true, "")]);
    camp.endgame.startup = None;
    expect(&camp, screen, owner, &[(click(ark::START, 0), true, "")]);
    survey(&mut camp, 11);
    expect(&camp, screen, owner, &[(click(ark::START, 0), false, "11 of 12")]);
    camp.endgame.helm = None;
    expect(&camp, screen, owner, &[(click(ark::START, 0), false, "elm")]);
    // The reactor is the owner's alone.
    only_reads(&camp, screen, 501);
    assert!(controls(&camp, &live, screen, 501).iter().filter(|c| matches!(c.0, Click::Custom { .. })).all(|c| c.2.to_lowercase().contains("owner")));
    let texts = texts(&camp, screen);
    for part in ["Starting it draws raiders", "A dormant ark lies at 900, -300", "Days survived: 11", "left on day 13"] {
        assert!(texts.iter().any(|t| t.contains(part)), "{part}: {texts:#?}");
    }
}

#[test]
fn the_device_the_season_and_the_waiting_party_stay_on_their_pages() {
    let (mut camp, live, _) = fixture();
    let owner = camp.owner;
    let [satchel, belt] = [0, 1].map(|i: usize| camp.colonists[i].id);
    let gear = |id| super::body::open(id, &super::body::GEAR);
    expect(&camp, gear(satchel), owner, &[(Click::Device { id: satchel }, true, "Left click: next"), (Click::UseDevice { id: satchel }, false, "Draft them first.")]);
    camp.colonists[0].drafted = true;
    expect(&camp, gear(satchel), owner, &[(Click::UseDevice { id: satchel }, true, "")]);
    expect(&camp, gear(satchel), MEMBER, &[(Click::UseDevice { id: satchel }, false, "rank")]);
    assert!(!controls(&camp, &live, gear(belt), owner).iter().any(|c| matches!(c.0, Click::UseDevice { .. })), "a belt works by itself");
    assert!(texts(&camp, gear(belt)).iter().any(|t| t.contains("Charge")));
    // The season stands first on the overview.
    let (view, _) = build::view(&camp, Screen::Camp, owner, &live, 0).unwrap();
    let super::view::Body::Overview(o) = &view.body else { panic!("not the overview") };
    assert_eq!(o.season, Txt::from(camp.calendar(camp.rt.last_tick.unwrap()).short()));
    let dict = super::no_cut_tests::load_lang("en_us");
    let tr = |k: &str| dict.get(k).cloned();
    let frame = super::compose::compose(&view, 0, &super::compose::Env { measure: &super::no_cut_tests::mc_measure, tr: &tr, pointer: [-1.0, -1.0], pressed: None });
    let season = en(&o.season);
    assert!(frame.cmds.iter().any(|c| matches!(c, super::compose::Cmd::Text { text, .. } if *text == season)), "{season}");
    // Pods or feet can be chosen for the next party, and a dormant ark as its goal.
    let toggles = |c: super::caravan::CaravanClick| Click::Caravan(c);
    expect(&camp, Screen::Caravans, owner, &[(toggles(super::caravan::CaravanClick::TogglePods), true, ""), (toggles(super::caravan::CaravanClick::DormantArk), true, "")]);
    expect(&camp, Screen::Caravans, 501, &[(toggles(super::caravan::CaravanClick::DormantArk), false, "owner")]);
    // A party whose goods find no room in the stores says so in its report.
    let waits = en(&Txt::from(crate::core::caravan_travel::waits_line(&camp.caravans[0])));
    camp.caravan_report.insert(owner, 1);
    camp.caravans[0].state = CaravanState::Returned;
    assert!(texts(&camp, Screen::Caravans).contains(&waits), "{waits}");
    camp.caravans[0].trip.waiting = false;
    assert!(!texts(&camp, Screen::Caravans).contains(&waits));
}
