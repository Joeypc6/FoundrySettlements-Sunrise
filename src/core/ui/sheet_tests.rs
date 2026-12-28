//! The colony sheets (stock, orders and zones, trade, operations): what each lists, that every button
//! stands for the click the chest page's slot did, that a rank without the right gets dead buttons,
//! and that nothing leaves the window.

use super::build::{self, Targets};
use super::compose::{self, Cmd, Env, Frame, Target, compose};
use super::ids::{Act, Id};
use super::orders::{DamagedRow, Orders};
use super::paper::{self, PaperView, Row, RowButton, Tone, placed};
use super::paper_tests::{control, en, english, id_of_click, row_of, tips_of};
use super::registry::{self, Window};
use super::sheet;
use super::view::{Body, MAX_BYTES, Txt, View};
use crate::core::body::{Kind, Side};
use crate::core::camp::{Camp, ZoneKind};
use crate::core::events::{Guest, Role};
use crate::core::operations::OpClick;
use crate::core::permissions::Rank;
use crate::core::prison;
use crate::core::screens::{Click, Live, Screen};
use crate::core::surgery::{OpKind, PartRef};
use crate::core::traders::{self, Act as Deal, Caravan, Captive, Offer};
use crate::core::{ColonistId, Reason, Work, body_sheet};
use std::cell::RefCell;

pub(crate) const FRIEND: u128 = 0xF41E7D;

/// A fixed-width font: 6 pixels a character.
fn measure(s: &str) -> f32 {
    s.chars().count() as f32 * 6.0
}

fn root() -> std::path::PathBuf {
    std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

/// What the sheets show: a camp with a farm hut, zones, a trading slaver caravan, a visitor looking
/// for work, goods and silver in the stockpile, an ordered operation and a prisoner.
pub(crate) struct Fixture {
    pub camp: Camp,
    pub wp: u32,
    pub worker: ColonistId,
    pub captive: ColonistId,
    pub bill: u32,
    pub live: Live,
}

pub(crate) fn left_eye(camp: &Camp, id: ColonistId) -> PartRef {
    part_of(camp, id, Kind::Eye, Side::Left)
}

pub(crate) fn part_of(camp: &Camp, id: ColonistId, kind: Kind, side: Side) -> PartRef {
    let body = &camp.colonists[camp.index(id).unwrap()].body;
    PartRef::of(body, body.find(kind, side).unwrap()).unwrap()
}

pub(crate) fn fixture() -> Fixture {
    let (mut camp, wp, worker) = super::paper_tests::camp();
    camp.name = "Ironhold".into();
    camp.permissions.set_rank(FRIEND, Rank::Friend);
    for (c, name) in camp.colonists.iter_mut().zip(["Alda Brook", "Brannoch", "Cedrith", "Dunmore"]) {
        c.name = name.into();
    }
    camp.add_zone(ZoneKind::Stockpile, [4, 64, 4], [8, 66, 8]).unwrap();
    camp.add_zone(ZoneKind::Farm, [10, 63, 10], [18, 63, 18]).unwrap();
    camp.trade.caravan = Some(Caravan {
        kind: traders::Kind::Slaver, sky: false,
        name: "Oswin the Trader".into(),
        uuid: 900,
        arrived: 0,
        leaves: 24_000,
        purse: 1200,
        offers: vec![
            Offer { item: "minecraft:iron_sword".into(), lot: 1, left: 2 },
            Offer { item: "minecraft:arrow".into(), lot: 16, left: 0 },
            Offer { item: "minecraft:bread".into(), lot: 8, left: 3 },
        ],
        captives: vec![Captive { name: "Wren of the Marsh".into(), kind: prison::Kind::Innocent, price: 270 }],
        spot: [0, 64, 0],
        edge: [40, 64, 0],
        departing: false,
        met: true,
        missing: 0,
        faction: 0,
        pack_animals: Vec::new(),
    });
    // BN1: one order the camp can't make yet (no bench) and one locked recipe beside it.
    camp.order_part("peg_leg", 2).unwrap();
    camp.trade.guests.push(Guest { uuid: 901, name: "Hartley".into(), role: Role::Hireable { skill: Work::Mine, level: 4, fee: 180, tavern: true }, ..Guest::default() });
    for (item, n) in [(traders::SILVER, 640), ("minecraft:iron_ingot", 40), ("minecraft:wheat", 120), ("minecraft:dirt", 12)] {
        camp.rt.trade.stock.insert(item.into(), n);
    }
    let eye = left_eye(&camp, worker);
    let bill = camp.add_bill(worker, eye, OpKind::Remove, None).unwrap();
    camp.rt.op_gaps.insert((worker.0, bill), Reason::MissingPart("foundry_settlements:wooden_arm".into()));
    let captive = camp.add_prisoner(500, "Grimbold Vane", prison::Kind::Raider, [5, 64, 5], 0);
    let mut live = Live::default();
    for (item, n) in [("minecraft:cobblestone", 512), ("minecraft:oak_log", 80), ("minecraft:bread", 23), ("foundry_settlements:wooden_arm", 1)] {
        live.stock.insert(item.into(), n);
    }
    Fixture { camp, wp, worker, captive, bill, live }
}

impl Fixture {
    pub fn screens(&self) -> Vec<Screen> {
        vec![
            Screen::Stock,
            Screen::Activity,
            Screen::Orders,
            Screen::Trade,
            Screen::Bench,
            Screen::Bills(None),
            Screen::BillAdd(crate::core::bills::Bench::Fabrication),
            Screen::Tonics,
            Screen::TonicPolicy(2),
            Screen::TonicRule(2, crate::core::tonics::Tonic::HearthAle),
            Screen::Operations(self.worker),
            Screen::Operations(self.captive),
            Screen::OperationPart(self.worker, part_of(&self.camp, self.worker, Kind::Arm, Side::Left)),
            Screen::OperationPart(self.captive, part_of(&self.camp, self.captive, Kind::Heart, Side::Center)),
        ]
    }

    fn view(&self, screen: Screen, who: u128) -> (View, Targets) {
        build::view(&self.camp, screen, who, &self.live, 0).expect("a window")
    }

    fn sheet(&self, screen: Screen) -> (PaperView, Targets) {
        let (view, t) = self.view(screen, self.camp.owner);
        (paper_of(view), t)
    }
}

pub(crate) fn paper_of(view: View) -> PaperView {
    match view.body {
        Body::Stock(p) | Body::Zones(p) | Body::Trade(p) | Body::Operations(p) | Body::Bench(p) | Body::Activity(p) => p,
        other => panic!("not a colony sheet: {other:?}"),
    }
}

/// Every text of a sheet in English.
fn texts(p: &PaperView) -> Vec<String> {
    super::paper_tests::texts_of(p)
}

fn clicks(t: &Targets) -> Vec<Click> {
    t.clicks().filter(|c| **c != Click::Nothing).cloned().collect()
}

fn run(view: &View, scroll: usize, pointer: [f32; 2]) -> Frame {
    let tr = english();
    compose(view, scroll, &Env { measure: &measure, tr: &tr, pointer, pressed: None })
}

/// The button ids a frame can send from enabled buttons, over every scroll position.
fn sendable(view: &View) -> Vec<Id> {
    let first = run(view, 0, [-1.0, -1.0]);
    let max = first.list.as_ref().map_or(0, |l| l.geom.max_scroll());
    let mut out: Vec<Id> = Vec::new();
    for scroll in 0..=max {
        let frame = if scroll == 0 { first.clone() } else { run(view, scroll, [-1.0, -1.0]) };
        for h in frame.hits {
            if let Target::Send(id) = h.target {
                let id = id.with_scroll(0);
                if h.enabled && !out.contains(&id) {
                    out.push(id);
                }
            }
        }
    }
    out
}

/// The buttons of a sheet's entries, each with the click it stands for.
fn buttons(p: &PaperView, t: &Targets) -> Vec<(Click, RowButton)> {
    placed(&t.rows).flat_map(|(row, cell, click)| match (&p.rows[row], cell) {
        (Row::Goods { buttons, .. }, None) => buttons.iter().map(|b| (click.clone(), b.clone())).collect(),
        (Row::Choice { options, .. }, Some(k)) => vec![(click.clone(), options[k].clone())],
        _ => Vec::new(),
    }).collect()
}

#[test]
fn every_sheet_survives_the_wire_and_stays_inside_the_window() {
    let f = fixture();
    for screen in f.screens() {
        for who in [f.camp.owner, FRIEND] {
            let (view, _) = f.view(screen, who);
            let bytes = view.encode();
            assert!(bytes.len() < MAX_BYTES, "{screen:?}: {} bytes", bytes.len());
            assert_eq!(View::decode(&bytes), Some(view.clone()), "{screen:?}");
            assert_eq!(compose::size(view.kind()), [420.0, 244.0]);
            let max = compose::list_geom(&view).unwrap().max_scroll();
            for scroll in 0..=max {
                for pointer in [[-1.0, -1.0], [120.0, 55.0], [300.0, 100.0], [360.0, 170.0]] {
                    let frame = run(&view, scroll, pointer);
                    for c in &frame.cmds {
                        let r = match c {
                            Cmd::Sprite { dst, .. } => *dst,
                            Cmd::Fill { rect, .. } => *rect,
                            Cmd::Text { at, text, .. } => [at[0], at[1], measure(text), 8.0],
                            Cmd::Item { at, size, .. } => [at[0], at[1], *size, *size],
                            Cmd::Tooltip(_) | Cmd::Slanted { .. } => continue,
                        };
                        assert!(r[0] >= -0.01 && r[1] >= -0.01 && r[0] + r[2] <= frame.size[0] + 0.01 && r[1] + r[3] <= frame.size[1] + 0.01, "{screen:?}: {c:?} outside {:?}", frame.size);
                    }
                }
            }
        }
    }
}

/// A line of text in the list never runs under a button of its row.
#[test]
fn row_texts_stop_before_the_buttons() {
    let f = fixture();
    for screen in f.screens() {
        let (view, _) = f.view(screen, f.camp.owner);
        let frame = run(&view, 0, [-1.0, -1.0]);
        let rows: Vec<_> = frame.hits.iter().filter(|h| matches!(h.target, Target::Send(id) if id.act == Act::Cell || id.act == Act::SheetRow && h.rect[2] < 100.0)).map(|h| h.rect).collect();
        for c in &frame.cmds {
            let Cmd::Text { at, text, .. } = c else { continue };
            for b in &rows {
                let overlaps_y = at[1] + 8.0 > b[1] && at[1] < b[1] + b[3];
                let starts_before = at[0] < b[0] && at[0] + measure(text) > b[0] + 0.01;
                assert!(!(overlaps_y && starts_before), "{screen:?}: {text:?} runs under a button at {b:?}");
            }
        }
    }
}

#[test]
fn every_enabled_button_resolves_to_a_click_of_the_servers_list() {
    let f = fixture();
    for screen in f.screens() {
        let (view, t) = f.view(screen, f.camp.owner);
        for id in sendable(&view) {
            assert!(build::resolve(&t, id).is_some(), "{screen:?}: {id:?}");
        }
    }
}

#[test]
fn the_infestation_tab_shows_after_events_once_a_site_exists() {
    let mut f = fixture();
    f.camp.infest_sites.push(crate::core::infest::Site { id: 1, ..Default::default() });
    let (_, t) = f.sheet(Screen::Stock);
    let slot = registry::slot(&sheet::INFESTATION);
    assert!(slot > registry::slot(&super::event_log::TAB));
    assert_eq!(build::resolve(&t, Id::new(Act::SheetTab, slot.into())), Some(Click::Open(Screen::Infestation)));
}

#[test]
fn the_side_tabs_back_and_close_are_the_chest_pages_bottom_row() {
    let f = fixture();
    let pages = super::tests::colony_pages();
    let arm = part_of(&f.camp, f.worker, Kind::Arm, Side::Left);
    for (screen, back) in [
        (Screen::Stock, Screen::Camp),
        (Screen::Activity, Screen::Camp),
        (Screen::Orders, Screen::Camp),
        (Screen::Trade, Screen::Camp),
        (Screen::Bench, Screen::Camp),
        (Screen::Operations(f.worker), Screen::Colonist(f.worker)),
        (Screen::Operations(f.captive), Screen::Prison),
        (Screen::OperationPart(f.worker, arm), Screen::Operations(f.worker)),
    ] {
        let (_, t) = f.sheet(screen);
        let r = |act, row| build::resolve(&t, Id::new(act, row));
        assert_eq!(r(Act::Back, 0), Some(Click::Open(back)), "{screen:?}");
        assert_eq!(r(Act::Close, 0), Some(Click::Close));
        for (tab, to) in &pages {
            assert_eq!(r(Act::SheetTab, registry::slot(tab).into()), to.map(Click::Open), "{screen:?} {}", tab.id);
        }
        assert_eq!(r(Act::SheetTab, pages.len() as u16), None);
        assert_eq!(r(Act::SheetRow, 4000), None);
        // Another window's actions are refused: a hut's or a body sheet's rows, a prison order.
        for act in [Act::PaperRow, Act::PaperTab, Act::PrisonerOrder, Act::PermToggle, Act::OrderCancel] {
            assert_eq!(r(act, 0), None, "{screen:?} {act:?}");
        }
    }
    // And a sheet's row press means nothing on the hut window it may have led to.
    let (_, hut) = build::view(&f.camp, Screen::Hut(f.wp), f.camp.owner, &f.live, 0).unwrap();
    assert_eq!(build::resolve(&hut, Id::new(Act::SheetRow, 0)), None);
    assert_eq!(build::resolve(&hut, Id::new(Act::SheetTab, 1)), None);
}

#[test]
fn the_stock_lists_every_item_and_opens_storage_access() {
    let mut f = fixture();
    let (p, t) = f.sheet(Screen::Stock);
    let items: Vec<&str> = p.rows.iter().filter_map(|r| match r { Row::Goods { icon, .. } => Some(icon.as_str()), _ => None }).collect();
    assert_eq!(items, ["minecraft:bread", "minecraft:cobblestone", "minecraft:oak_log", "foundry_settlements:wooden_arm"]);
    let headers: Vec<String> = p.rows.iter().filter_map(|r| match r { Row::Header(h) => Some(en(h)), _ => None }).collect();
    assert_eq!(headers, ["Food", "Materials", "Body parts"]);
    assert!(texts_and_values(&p).iter().any(|s| s == "512 in stock"));
    assert_eq!(clicks(&t), vec![Click::Open(Screen::StockStorage(0))]);
    assert_eq!(en(&p.sub), "Kinds: 4, items: 616");
    f.live.stock.clear();
    let (p, _) = f.sheet(Screen::Stock);
    assert!(texts(&p).iter().any(|s| s == "Mark a stockpile zone with chests in it"));
}

/// The items of the list, without the rail's and the header's icons.
fn listed(f: &compose::Frame) -> Vec<String> {
    f.cmds.iter().filter_map(|c| if let Cmd::Item { item, at, .. } = c && at[0] > 40.0 && at[1] > 40.0 { Some(item.clone()) } else { None }).collect()
}

#[test]
fn stock_search_sort_and_hover_locations_work() {
    use crate::core::stock::{Category, StockEntry, StockLocation, StorageKind};
    use super::compose::{self, Cmd, Env, StockFilter, StockSort};
    let mut f = fixture();
    f.live.stock_entries = vec![
        StockEntry {
            item: "minecraft:oak_log".into(),
            count: 64,
            category: Category::Materials,
            locations: vec![
                StockLocation { kind: StorageKind::Stockpile, count: 50 },
                StockLocation { kind: StorageKind::Hut("Builder".into()), count: 14 },
            ],
            quality: None,
            rot_pct: None,
            deterioration_pct: None,
        },
        StockEntry {
            item: "minecraft:cobblestone".into(),
            count: 120,
            category: Category::Materials,
            locations: vec![StockLocation { kind: StorageKind::Stockpile, count: 120 }],
            quality: None,
            rot_pct: None,
            deterioration_pct: None,
        },
        StockEntry {
            item: "minecraft:bread".into(),
            count: 10,
            category: Category::Food,
            locations: vec![StockLocation { kind: StorageKind::IceBox, count: 10 }],
            quality: Some(4),
            rot_pct: Some(30),
            deterioration_pct: None,
        },
    ];
    let (view, _) = f.view(Screen::Stock, f.camp.owner);
    let tr = super::paper_tests::english();
    let measure = |s: &str| s.chars().count() as f32 * 6.0;
    let env = Env { measure: &measure, tr: &tr, pointer: [0.0, 0.0], pressed: None };

    // Search filters to bread only.
    let filtered = compose::compose_stock(&view, 0, StockFilter { query: "bread", sort: StockSort::Count, focused: true }, &env);
    assert_eq!(listed(&filtered), ["minecraft:bread"]);
    let texts_out: Vec<&str> = filtered.cmds.iter().filter_map(|c| if let Cmd::Text { text, .. } = c { Some(text.as_str()) } else { None }).collect();
    assert!(texts_out.iter().any(|t| t.contains("Excellent") && t.contains("Rot 30%")), "{texts_out:?}");
    assert!(filtered.hits.iter().any(|h| h.tip.as_deref().is_some_and(|t| t.contains("Ice box: 10"))));

    // Sort by name puts Cobblestone before Oak log, and Sort by count keeps Cobblestone (120) before Oak log (64).
    let by_name = compose::compose_stock(&view, 0, StockFilter { query: "", sort: StockSort::Name, focused: false }, &env);
    // The way to the storage rules, with its chest, stands above the unfiltered goods.
    assert_eq!(listed(&by_name), ["minecraft:chest", "minecraft:bread", "minecraft:cobblestone", "minecraft:oak_log"]);
}

/// A viewer's language: the mod's file plus the vanilla names the test needs.
fn viewer(locale: &str, vanilla: &'static [(&'static str, &'static str)]) -> impl Fn(&str) -> Option<String> {
    let path = root().join(format!("assets/foundry_settlements/lang/{locale}.json"));
    let map: std::collections::HashMap<String, String> = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    move |key| map.get(key).cloned().or_else(|| vanilla.iter().find(|(k, _)| *k == key).map(|(_, v)| (*v).to_owned()))
}

const TURKISH: &[(&str, &str)] = &[("language.code", "tur_TR"), ("block.minecraft.oak_log", "Meşe kütüğü"), ("item.minecraft.stick", "Çubuk")];
const ARABIC: &[(&str, &str)] = &[("language.code", "ara_SA"), ("block.minecraft.oak_log", "جذع بلوط"), ("item.minecraft.stick", "عصا")];

#[test]
fn goods_rows_and_tips_use_the_viewers_language() {
    use crate::core::stock::{Category, StockEntry, StockLocation, StorageKind};
    use super::compose::{StockFilter, StockSort};
    let mut f = fixture();
    let entry = |item: &str, locations| StockEntry { item: item.into(), count: 64, category: Category::Materials, locations, quality: Some(4), rot_pct: Some(30), deterioration_pct: Some(5) };
    let kinds = [StorageKind::Stockpile, StorageKind::Staging, StorageKind::IceBox, StorageKind::Freezer, StorageKind::Placed, StorageKind::Carried, StorageKind::Hut(String::new()), StorageKind::Hut("builder".into())];
    let many = (0..20).map(|i| StockLocation { kind: StorageKind::Hut(format!("custom_{i}")), count: 1 });
    let locations: Vec<StockLocation> = kinds.into_iter().map(|kind| StockLocation { kind, count: 7 }).chain(many).collect();
    f.live.stock_entries = vec![entry("minecraft:oak_log", locations), entry("mymod:iron_gear", Vec::new())];
    let stored = f.live.stock_entries.clone();
    let (view, _) = f.view(Screen::Stock, f.camp.owner);
    assert_eq!(View::decode(&view.encode()), Some(view.clone()));
    assert_eq!(f.live.stock_entries, stored);
    for (locale, vanilla, name, stockpile, quality, rot) in [
        ("tr_tr", TURKISH, "Meşe kütüğü", "Depo: 7", "Mükemmel", "Çürüme %30"),
        ("ar_sa", ARABIC, "جذع بلوط", "المخزن: 7", "ممتاز", "التعفن 30%"),
    ] {
        let tr = viewer(locale, vanilla);
        let measure = |s: &str| s.chars().count() as f32 * 2.0;
        let draw = |pointer| compose::compose_stock(&view, 0, StockFilter { query: "", sort: StockSort::Count, focused: false }, &Env { measure: &measure, tr: &tr, pointer, pressed: None });
        let frame = draw([0.0, 0.0]);
        let shown: Vec<&str> = frame.cmds.iter().filter_map(|c| if let Cmd::Text { text, .. } = c { Some(text.as_str()) } else { None }).collect();
        assert!(shown.contains(&name), "{locale}: {shown:?}");
        assert!(shown.contains(&"Iron gear"), "{locale}: {shown:?}");
        assert!(!shown.iter().any(|t| t.contains("minecraft") || t.contains("mymod") || t.contains("İron")), "{locale}: {shown:?}");
        let tip = frame.hits.iter().filter_map(|h| h.tip.as_deref()).find(|t| t.contains(stockpile)).unwrap_or_else(|| panic!("{locale}: no location tip"));
        for want in [quality, rot, "custom 19: 1"] {
            assert!(tip.contains(want), "{locale} {want}: {tip}");
        }
        assert!(!tip.contains("Stockpile") && !tip.contains("foundry_settlements"), "{locale}: {tip}");
        assert_eq!(tip.lines().count(), 30, "{tip}");
        let found = compose::compose_stock(&view, 0, StockFilter { query: &name.to_lowercase(), sort: StockSort::Name, focused: true }, &Env { measure: &measure, tr: &tr, pointer: [0.0, 0.0], pressed: None });
        assert!(found.cmds.iter().any(|c| matches!(c, Cmd::Item { item, .. } if item == "minecraft:oak_log")), "{locale}");
    }
}

#[test]
fn item_names_in_job_lines_follow_the_viewer_and_fall_back_to_the_id() {
    use crate::core::jobs::{Detail, Job, JobKey};
    let job = |seed: &str| Job { key: JobKey::Dig { pos: [0, 0, 0] }, at: [0, 0, 0], urgent: false, detail: Detail::Plant { seed: seed.into() } };
    let line = crate::core::camp::describe(&job("minecraft:stick"));
    let modded = crate::core::camp::describe(&job("mymod:iron_gear"));
    assert_eq!(line.to_english(), "Plant stick");
    for (locale, vanilla, name) in [("tr_tr", TURKISH, "Çubuk"), ("ar_sa", ARABIC, "عصا")] {
        let tr = viewer(locale, vanilla);
        let shown = Txt::from(&line).render(&tr);
        assert!(shown.contains(name) && !shown.contains("stick"), "{locale}: {shown}");
        let shown = Txt::from(&modded).render(&tr);
        assert!(shown.contains("iron gear") && !shown.contains("mymod"), "{locale}: {shown}");
        let hall = crate::core::hall::Txt::from(&line).render(&tr);
        assert!(hall.contains(name), "{locale}: {hall}");
    }
    assert_eq!(crate::core::hall::Txt::from(&modded).english(), modded.to_english());
}

#[test]
fn reason_and_memory_lines_name_items_in_the_viewers_language() {
    use crate::core::Reason;
    let tr = viewer("tr_tr", TURKISH);
    let stick = "minecraft:stick".to_owned();
    let gift = crate::core::people::EventKind::Gift { item: stick.clone(), from: Default::default() };
    for line in [Reason::WaitingFor(stick.clone()).line(), Reason::MissingPart(stick.clone()).line(), Reason::PartRotten(stick.clone()).line(), gift.describe()] {
        let shown = Txt::from(&line).render(&tr);
        assert!(shown.contains("Çubuk") && !shown.contains("stick"), "{shown}");
    }
}

const TURKISH_SEARCH: &[(&str, &str)] = &[("language.code", "tur_TR"), ("item.minecraft.string", "İp"), ("item.minecraft.potion", "İksir"), ("block.minecraft.lantern", "Işık"), ("block.minecraft.sand", "Kum")];

#[test]
fn turkish_stock_search_and_sort_fold_the_dotted_and_dotless_i() {
    use crate::core::stock::{Category, StockEntry};
    use super::compose::{StockFilter, StockSort};
    let mut f = fixture();
    let ids = ["minecraft:sand", "mymod:iron_gear", "minecraft:string", "minecraft:lantern", "minecraft:potion"];
    f.live.stock_entries = ids.iter().map(|item| StockEntry { item: (*item).into(), count: 1, category: Category::Materials, locations: Vec::new(), quality: None, rot_pct: None, deterioration_pct: None }).collect();
    let (view, _) = f.view(Screen::Stock, f.camp.owner);
    let turkish = viewer("tr_tr", TURKISH_SEARCH);
    let english = viewer("en_us", &[("language.code", "en_us"), ("item.minecraft.string", "String")]);
    let found = |tr: &dyn Fn(&str) -> Option<String>, query: &str| -> Vec<String> {
        let frame = compose::compose_stock(&view, 0, StockFilter { query, sort: StockSort::Name, focused: true }, &Env { measure: &|_| 1.0, tr, pointer: [0.0, 0.0], pressed: None });
        listed(&frame)
    };
    for (query, item) in [("ip", "minecraft:string"), ("İp", "minecraft:string"), ("iksir", "minecraft:potion"), ("ışık", "minecraft:lantern"), ("Işık", "minecraft:lantern"), ("iron", "mymod:iron_gear"), ("Iron", "mymod:iron_gear"), ("Iron gear", "mymod:iron_gear"), ("Iron g", "mymod:iron_gear")] {
        assert_eq!(found(&turkish, query), [item], "{query}");
    }
    assert_eq!(found(&turkish, "")[1..], ["minecraft:potion", "minecraft:string", "mymod:iron_gear", "minecraft:sand", "minecraft:lantern"]);
    for query in ["string", "STRING", "Iron"] {
        assert_eq!(found(&english, query).len(), 1, "{query}");
    }
}

/// A stockpile of hundreds of kinds still opens: the list stops at the budget and says how many more.
#[test]
fn a_huge_stock_stays_under_the_wire_budget() {
    let mut f = fixture();
    for i in 0..600 {
        f.live.stock.insert(format!("minecraft:a_rather_long_item_name_number_{i}"), i + 1);
    }
    let (view, t) = f.view(Screen::Stock, f.camp.owner);
    let bytes = view.encode();
    assert!(bytes.len() < MAX_BYTES, "{} bytes", bytes.len());
    assert_eq!(View::decode(&bytes), Some(view.clone()));
    let p = paper_of(view);
    assert!(p.rows.len() <= paper::MAX_PAPER_ROWS);
    assert_eq!(p.rows.len(), t.rows.len());
    assert!(texts(&p).last().unwrap().starts_with("... and "), "{:?}", texts(&p).last());
}

#[test]
fn orders_and_zones_open_the_work_orders_and_every_hut() {
    let f = fixture();
    let (p, t) = f.sheet(Screen::Orders);
    let mut want = vec![Click::Open(Screen::WorkOrders(0))];
    want.extend(f.camp.workplaces.iter().map(|w| Click::Open(Screen::Hut(w.id))));
    // Fewer, more, and the ores.
    want.extend([Click::MiningKeep, Click::MiningKeep, Click::MiningOres]);
    want.push(Click::Open(Screen::MakeList(None)));
    want.push(Click::Open(Screen::Bills(None)));
    want.push(Click::Open(Screen::Tonics));
    want.push(Click::Open(Screen::Areas));
    want.push(Click::Open(Screen::CraftPermissions));
    want.extend(crate::core::medical_policy::MedGroup::ALL.map(|group| Click::MedicineDefault { group }));
    want.push(Click::PreventiveDoses);
    assert_eq!(clicks(&t), want);
    assert_eq!(p.tab, sheet::tab_of(Screen::Orders));
    let shown: Vec<String> = texts(&p).into_iter().chain(tips_of(&p.rows)).collect();
    for z in ["#", "5 x 5", "From 4 64 4 to 8 66 8", "9 x 9", "From 10 63 10 to 18 63 18"] {
        assert!(shown.iter().any(|s| s.contains(z)), "{z}: {shown:?}");
    }
    assert!(shown.iter().any(|s| s.starts_with("Tier 1, 1 of ")), "{shown:?}");
}

#[test]
fn the_trade_rows_stand_for_the_chest_pages_deals() {
    let mut f = fixture();
    f.camp.rt.trade.stock.insert(traders::EMERALD.into(), 3);
    let (p, t) = f.sheet(Screen::Trade);
    let adj = |item: &str| Click::Trade(Deal::AdjustItem { item: item.into(), delta: 0 });
    // Two-sided trade window: Accept, Reset, merged accepted items (sorted), captive, then hireling.
    // Never silver, the currency; emeralds are goods; unaccepted items (dirt) are greyed out with Click::Nothing.
    let c = clicks(&t);
    assert!(c.contains(&Click::Trade(Deal::Accept)));
    assert!(c.contains(&Click::Trade(Deal::Reset)));
    assert!(c.contains(&adj("minecraft:iron_ingot")));
    assert!(c.contains(&adj("minecraft:wheat")));
    assert!(c.contains(&Click::Trade(Deal::ToggleCaptive(0))));
    assert!(c.contains(&Click::Trade(Deal::Hire(901))));
    assert!(c.contains(&adj(traders::EMERALD)));
    assert!(!c.contains(&adj(traders::SILVER)));
    assert!(!c.contains(&adj("minecraft:dirt")));
    let cards: Vec<(String, String)> = p.rows.iter().filter_map(|r| if let Row::Tiles(tiles) = r { Some(tiles) } else { None }).flatten().map(|t| (en(&t.label), en(&t.value))).collect();
    for (label, value) in [("Treasury", "640"), ("Trader", "1200")] {
        assert!(cards.iter().any(|(l, v)| l == label && v == value), "{label}: {cards:?}");
    }
    for want in ["Hartley", "Fee: 180 silver"] {
        assert!(texts_and_values(&p).iter().any(|s| s.contains(want)), "{want}: {:?}", texts_and_values(&p));
    }
    // Quantity controls send Act::TradeStep with row * 8 + op.
    let row = t.rows.iter().position(|c| *c == adj("minecraft:wheat")).unwrap() as u16;
    let (view, _) = f.view(Screen::Trade, f.camp.owner);
    let ids = sendable(&view);
    assert!(ids.contains(&Id::new(Act::TradeStep, row * 8 + 0)), "Sell all");
    assert!(ids.contains(&Id::new(Act::TradeStep, row * 8 + 1)), "Sell 10");
    assert!(ids.contains(&Id::new(Act::TradeStep, row * 8 + 2)), "Sell 1");
    // A caravan that is leaving deals no more: every deal button/row except the hire is disabled.
    f.camp.trade.caravan.as_mut().unwrap().departing = true;
    let (p, t) = f.sheet(Screen::Trade);
    let deals: Vec<_> = buttons(&p, &t).into_iter().filter(|(click, _)| matches!(click, Click::Trade(_))).collect();
    assert!(deals.len() > 3, "{deals:?}");
    for (click, b) in deals {
        assert_eq!(b.enabled, matches!(click, Click::Trade(Deal::Hire(_))), "{click:?}");
    }
    for r in &p.rows {
        if let Row::Trade { enabled, .. } = r {
            assert!(!enabled, "departing caravan disables trade rows");
        }
    }
    // Nobody here: the hireling can still be hired.
    f.camp.trade.caravan = None;
    let (p, t) = f.sheet(Screen::Trade);
    assert!(clicks(&t).contains(&Click::Trade(Deal::Hire(901))));
    assert!(texts(&p).iter().any(|s| s == "Caravans come about five times a year"));
}

fn texts_and_values(p: &PaperView) -> Vec<String> {
    let mut out = texts(p);
    out.extend(p.rows.iter().filter_map(|r| match r { Row::Goods { value, .. } => Some(en(value)), _ => None }));
    out
}

#[test]
fn the_operations_rows_cancel_a_bill_and_open_each_part() {
    let f = fixture();
    let (p, t) = f.sheet(Screen::Operations(f.worker));
    let c = &f.camp.colonists[f.camp.index(f.worker).unwrap()];
    let mut want = vec![Click::Op(OpClick::Bill { id: f.worker, bill: f.bill })];
    want.extend(body_sheet::rows(&c.body).into_iter().map(|r| Click::Open(Screen::OperationPart(f.worker, r.part))));
    assert_eq!(clicks(&t), want);
    // The limbs, senses and organs the chest page listed are all there.
    for (kind, side) in [(Kind::Eye, Side::Left), (Kind::Heart, Side::Center), (Kind::Kidney, Side::Right), (Kind::Foot, Side::Left), (Kind::Jaw, Side::Center)] {
        assert!(want.contains(&Click::Open(Screen::OperationPart(f.worker, part_of(&f.camp, f.worker, kind, side)))), "{kind:?}");
    }
    // The reason a bill waits is shown, and its Cancel sends the right click that deletes it.
    assert!(texts(&p).iter().any(|s| s.contains("wooden arm")), "{:?}", texts(&p));
    let cancel = id_of_click(&t, Act::SheetRow, &Click::Op(OpClick::Bill { id: f.worker, bill: f.bill })).unwrap();
    let (view, _) = f.view(Screen::Operations(f.worker), f.camp.owner);
    assert!(sendable(&view).contains(&cancel.with_right(true)));
    assert!(!sendable(&view).contains(&cancel));
}

#[test]
fn a_parts_operations_are_the_chest_pages_offers() {
    let f = fixture();
    let arm = part_of(&f.camp, f.worker, Kind::Arm, Side::Left);
    let (p, t) = f.sheet(Screen::OperationPart(f.worker, arm));
    let c = clicks(&t);
    assert_eq!(c[0], Click::Op(OpClick::Add { id: f.worker, part: arm, op: OpKind::Remove, item: None }));
    assert!(c.iter().all(|c| matches!(c, Click::Op(OpClick::Add { id, part, .. }) if *id == f.worker && *part == arm)));
    assert!(!c.iter().any(|c| matches!(c, Click::Op(OpClick::Add { op: OpKind::Harvest, .. }))), "no harvest of a colonist");
    assert!(texts(&p).iter().any(|s| s == "Operations on this part"));
    // A colonist's heart can't be taken: the offer shows, dead.
    let heart = part_of(&f.camp, f.worker, Kind::Heart, Side::Center);
    let (p, t) = f.sheet(Screen::OperationPart(f.worker, heart));
    assert!(texts(&p).iter().any(|s| s.contains("refused for a colonist")), "{:?}", texts(&p));
    assert!(!clicks(&t).iter().any(|c| matches!(c, Click::Op(OpClick::Add { op: OpKind::Remove, .. }))));
    assert!(buttons(&p, &t).iter().any(|(click, b)| !b.enabled && *click == Click::Nothing));
    // A prisoner's can, marked, and a prisoner can be harvested.
    let heart = part_of(&f.camp, f.captive, Kind::Heart, Side::Center);
    let (p, t) = f.sheet(Screen::OperationPart(f.captive, heart));
    assert!(clicks(&t).contains(&Click::Op(OpClick::Add { id: f.captive, part: heart, op: OpKind::Harvest, item: None })));
    assert!(buttons(&p, &t).iter().any(|(_, b)| b.marked && b.enabled));
    assert!(texts(&p).iter().any(|s| s.contains("WOULD KILL")));
    // A part that is gone, or a colonist who is, has no window.
    assert!(build::view(&f.camp, Screen::Operations(ColonistId(999)), f.camp.owner, &f.live, 0).is_none());
    assert!(build::view(&f.camp, Screen::OperationPart(ColonistId(999), arm), f.camp.owner, &f.live, 0).is_none());
}

#[test]
fn trade_tooltips_wrap_and_books_have_readable_names() {
    let mut f = fixture();
    let book = "minecraft:enchanted_book#minecraft:loyalty=3";
    let offer = &mut f.camp.trade.caravan.as_mut().unwrap().offers[0];
    (offer.item, offer.lot, offer.left) = (book.to_owned(), 1, 1);
    let (p, t) = f.sheet(Screen::Trade);
    let shown = texts(&p);
    let row = row_of(&t, &Click::Trade(Deal::AdjustLimit { item: book.into(), buy: true })).expect("its standing order");
    let Row::Choice { title, options, .. } = &p.rows[row] else { panic!("{:?}", p.rows[row]) };
    let Txt::Template { en: shape, args } = title else { panic!("{title:?}") };
    let loyalty = Txt::Key { key: "enchantment.minecraft.loyalty".into(), args: Vec::new() };
    assert_eq!((shape.as_str(), args.as_slice()), ("%s (%s %s)", &[Txt::item("minecraft:enchanted_book"), loyalty, Txt::lit("III")][..]));
    assert_eq!(options.iter().map(|o| en(&o.label)).collect::<Vec<_>>(), ["Buy up to -", "Sell above -"]);
    assert!(!shown.iter().any(|s| s.contains("#minecraft")), "{shown:?}");
    let (view, _) = f.view(Screen::Trade, f.camp.owner);
    let (mut hovered, mut wrapped) = (0, false);
    for scroll in 0..60 {
        for h in run(&view, scroll, [-1.0, -1.0]).hits.iter().filter(|h| h.tip.is_some()) {
            let frame = run(&view, scroll, [h.rect[0] + 1.0, h.rect[1] + 1.0]);
            for lines in frame.cmds.iter().filter_map(|c| match c { Cmd::Tooltip(l) => Some(l), _ => None }) {
                hovered += 1;
                wrapped |= lines.len() > 1 && lines.iter().any(|l| l.starts_with("Left click raises"));
                assert!(lines.iter().all(|l| measure(l) <= 200.0), "{lines:?}");
                assert!(!lines.iter().any(|l| l.contains("emerald")), "{lines:?}");
            }
        }
    }
    assert!(hovered > 0 && wrapped, "the limit tip was hovered and wrapped");
}

#[test]
fn hut_requests_trade_rows_and_goods_lines_name_items_in_the_viewers_language() {
    use crate::core::modules::{RequestKind, RequestSource};
    let tr = viewer("tr_tr", TURKISH);
    let stick = "minecraft:stick";
    let mut f = fixture();
    let hut = f.camp.workplaces[0].id;
    f.camp.modules.board.raise(RequestSource::Hut(hut), RequestKind::Item, stick, 4, crate::core::modules::Reason::Lacks, 1).unwrap();
    let offer = &mut f.camp.trade.caravan.as_mut().unwrap().offers[0];
    (offer.item, offer.lot, offer.left) = (stick.to_owned(), 1, 1);
    for (screen, want) in [(super::hut::open(hut, &super::hut::REQUESTS), "Çubuk x4"), (Screen::Trade, "Çubuk")] {
        let p = match f.view(screen, f.camp.owner).0.body {
            Body::Hut(p) | Body::Trade(p) => p,
            other => panic!("{other:?}"),
        };
        let shown: Vec<String> = p.rows.iter().filter_map(|r| match r {
            Row::Goods { title, .. } | Row::Trade { title, .. } | Row::Choice { title, .. } => Some(title.render(&tr)),
            _ => None,
        }).collect();
        assert!(shown.iter().any(|s| s == want), "{want}: {shown:?}");
        assert!(!shown.iter().any(|s| s.contains("stick")), "{shown:?}");
    }
    let goods = [(traders::SILVER.to_owned(), 5), (stick.to_owned(), 3)].into();
    let line = Txt::from(&crate::core::comms::goods_line(&goods)).render(&tr);
    assert!(line.contains("3 Çubuk") && line.contains("5 ") && !line.contains("stick"), "{line}");
    // Damaged building repair needs in Orders localize item names and survive wire roundtrip even with >8 item kinds.
    let origin = f.camp.workplaces[0].origin;
    let extra_blocks = [
        "minecraft:oak_planks",
        "minecraft:spruce_planks",
        "minecraft:birch_planks",
        "minecraft:cobblestone",
        "minecraft:stone_bricks",
        "minecraft:glass",
        "minecraft:torch",
        "minecraft:oak_stairs",
        "minecraft:oak_fence",
    ];
    let mut cells: Vec<_> = (0..3)
        .map(|dx| crate::core::damage::Seen { pos: [origin[0] + dx, origin[1], origin[2]], block: "minecraft:oak_log".to_owned(), props: Vec::new(), turned: false })
        .collect();
    for (i, block) in extra_blocks.iter().enumerate() {
        cells.push(crate::core::damage::Seen { pos: [origin[0] + 3 + i as i32, origin[1], origin[2]], block: (*block).to_owned(), props: Vec::new(), turned: false });
    }
    assert!(f.camp.record_removed_with(origin, cells, crate::core::damage::Cause::Explosion, 1));
    let (view, _) = f.view(Screen::WorkOrders(0), f.camp.owner);
    let wire_view = View::decode(&view.encode()).expect("orders view wire roundtrip");
    let Body::Orders(orders) = wire_view.body else { panic!("expected orders") };
    let needs = orders.damaged[0].needs.render(&tr);
    assert!(needs.contains("3 Meşe kütüğü") && !needs.contains("oak_log") && !needs.contains("oak log"), "{needs}");
    assert!(!needs.contains("%s"), "unfilled placeholder left after wire roundtrip: {needs}");
    for block in extra_blocks {
        let want = format!("1 {}", crate::core::modules::item_name(block));
        assert!(needs.contains(&want), "missing {want} after wire roundtrip: {needs}");
    }
}

#[test]
fn a_rank_without_the_right_sees_dead_buttons_and_can_still_look_around() {
    let f = fixture();
    let arm = part_of(&f.camp, f.worker, Kind::Arm, Side::Left);
    for screen in [Screen::Trade, Screen::Operations(f.worker), Screen::OperationPart(f.worker, arm)] {
        let (view, t) = f.view(screen, FRIEND);
        let p = paper_of(view.clone());
        let changes: Vec<_> = buttons(&p, &t).into_iter().filter(|(click, _)| !matches!(click, Click::Open(_))).collect();
        assert!(!changes.is_empty(), "{screen:?}");
        for (click, b) in changes {
            assert!(!b.enabled, "{screen:?}: {click:?}");
        }
        // No enabled button of theirs changes the camp: only tabs, Back, Close and looking at a part.
        for id in sendable(&view) {
            let click = build::resolve(&t, id).unwrap();
            assert!(matches!(click, Click::Open(_) | Click::Close), "{screen:?}: {click:?}");
        }
        // A dead button explains itself.
        let frame_tips: Vec<String> = run(&view, 0, [-1.0, -1.0]).hits.into_iter().filter(|h| !h.enabled).filter_map(|h| h.tip).collect();
        assert!(frame_tips.iter().any(|t| t.contains("Your rank needs the right")), "{screen:?}: {frame_tips:?}");
    }
}

#[test]
fn every_lang_key_of_the_sheets_is_in_both_languages() {
    let f = fixture();
    let asked = RefCell::new(Vec::new());
    let mut keys = Vec::new();
    let en_tr = english();
    let tr = |k: &str| {
        asked.borrow_mut().push(k.to_owned());
        en_tr(k)
    };
    for screen in f.screens() {
        for who in [f.camp.owner, FRIEND] {
            let (view, _) = f.view(screen, who);
            let p = paper_of(view.clone());
            p.title.keys(&mut keys);
            p.sub.keys(&mut keys);
            p.rows.iter().for_each(|r| r.keys(&mut keys));
            for scroll in 0..=compose::list_geom(&view).unwrap().max_scroll() {
                let _ = compose(&view, scroll, &Env { measure: &measure, tr: &tr, pointer: [100.0, 60.0], pressed: None });
            }
        }
    }
    // Item names probe `item.` then `block.` keys of any id, most of them vanilla's.
    keys.extend(asked.into_inner().into_iter().filter(|k| k != compose::LANGUAGE_CODE && !k.starts_with("item.") && !k.starts_with("block.")));
    keys.extend(registry::tabs(Window::Colony).iter().map(|t| t.title.to_owned()));
    keys.sort();
    keys.dedup();
    let lang = |name: &str| -> serde_json::Value { serde_json::from_str(&std::fs::read_to_string(root().join(format!("assets/foundry_settlements/lang/{name}.json"))).unwrap()).unwrap() };
    let (en, de) = (lang("en_us"), lang("de_de"));
    for k in &keys {
        let e = en.get(k).and_then(|v| v.as_str()).unwrap_or_else(|| panic!("{k} is not in en_us"));
        let d = de.get(k).and_then(|v| v.as_str()).unwrap_or_else(|| panic!("{k} is not in de_de"));
        assert_eq!(e.matches("%s").count(), d.matches("%s").count(), "{k}: the arguments differ between the languages");
        if k.starts_with("ui.foundry_settlements.") && ["sheet_", "stock_", "zones_", "trade_", "ops_", "bench_"].iter().any(|p| k["ui.foundry_settlements.".len()..].starts_with(p)) {
            assert_ne!(e, d, "{k} is not translated");
        }
    }
}

#[test]
fn a_goods_row_survives_the_wire_and_a_third_button_is_refused() {
    let row = Row::Goods {
        icon: "minecraft:bread".into(),
        title: super::view::Txt::lit("bread"),
        sub: super::view::Txt::lit(""),
        value: super::view::Txt::lit("x4"),
        tone: Tone::Good,
        buttons: vec![RowButton { label: super::view::Txt::lit("a"), tip: None, right: true, enabled: true, marked: false }; 2],
        tip: None,
    };
    let paper = PaperView { offer_base: 0, tab: 0, title: super::view::Txt::lit("t"), sub: super::view::Txt::lit("s"), row_h: 20, rows: vec![row.clone()], back: true };
    let view = View { title: super::view::Txt::lit("t"), scroll: 0, manage: true, edit_perms: true, hidden_tabs: 0, extra_tabs: Vec::new(), body: Body::Stock(paper) };
    assert_eq!(View::decode(&view.encode()), Some(view.clone()));
    for cut in 0..view.encode().len() {
        assert_eq!(View::decode(&view.encode()[..cut]), None);
    }
}

/// Writes the commands of the sheets for `tools/ui_preview.py` (`FOUNDRY_UI_DUMP=1 cargo test --lib
/// dump_the_sheets`).
#[test]
fn dump_the_sheets_for_the_preview() {
    let f = fixture();
    let tr = english();
    let arm = part_of(&f.camp, f.worker, Kind::Arm, Side::Left);
    let heart = part_of(&f.camp, f.captive, Kind::Heart, Side::Center);
    let shot = |name: &str, screen: Screen, who: u128, scroll: usize, pointer: [f32; 2]| {
        let (view, _) = f.view(screen, who);
        let frame = compose(&view, scroll, &Env { measure: &measure, tr: &tr, pointer, pressed: None });
        let cmds: Vec<_> = frame
            .cmds
            .iter()
            .map(crate::core::ui::paper_tests::cmd_json)
            .collect();
        serde_json::json!({"name": format!("windows-d-{name}"), "size": frame.size, "pointer": pointer, "cmds": cmds})
    };
    let owner = f.camp.owner;
    let windows = vec![
        shot("stock", Screen::Stock, owner, 0, [0.0, 0.0]),
        shot("orders", Screen::Orders, owner, 0, [0.0, 0.0]),
        shot("trade", Screen::Trade, owner, 0, [0.0, 0.0]),
        shot("trade-sell", Screen::Trade, owner, 99, [320.0, 160.0]),
        shot("trade-friend", Screen::Trade, FRIEND, 3, [0.0, 0.0]),
        shot("bench", Screen::Bench, owner, 0, [0.0, 0.0]),
        shot("bench-recipes", Screen::Bench, owner, 6, [330.0, 90.0]),
        shot("operations", Screen::Operations(f.worker), owner, 0, [0.0, 0.0]),
        shot("operation-part", Screen::OperationPart(f.worker, arm), owner, 0, [0.0, 0.0]),
        shot("operation-part-prisoner", Screen::OperationPart(f.captive, heart), owner, 0, [0.0, 0.0]),
    ];
    let out = serde_json::to_string_pretty(&serde_json::json!({"windows": windows, "font_px": 6.0})).unwrap();
    super::paper_tests::rewrite("tools/ui_preview_cmds_d.json", "FOUNDRY_UI_DUMP", &out);
}

#[test]
fn storage_access_page_lists_excluded_chests_and_paginates() {
    let mut f = fixture();
    f.live.storage_access = (0..101).map(|x| ([x, 64, 0], x == 0)).collect();
    let (view, targets) = f.view(Screen::StockStorage(0), f.camp.owner);
    let Body::Zones(paper) = view.body else { panic!("expected storage sheet") };
    let first = Click::ToggleStorage { pos: [0, 64, 0] };
    assert_eq!(targets.clicks().next(), Some(&first));
    let kept_out = control(&paper.rows, &targets, &first).unwrap();
    assert!(kept_out.on && kept_out.marked && kept_out.label == "Allow colonists", "{kept_out:?}");
    assert!(targets.offers(&Click::Open(Screen::StockStorage(1))));
    let (friend, targets) = f.view(Screen::StockStorage(0), FRIEND);
    let Body::Zones(paper) = friend.body else { panic!("expected storage sheet") };
    assert!(!control(&paper.rows, &targets, &first).unwrap().on);
    let (_, next) = f.view(Screen::StockStorage(1), f.camp.owner);
    assert!(next.offers(&Click::ToggleStorage { pos: [100, 64, 0] }));
}

fn repair_tip(manage: bool, held: bool, ordered: bool) -> String {
    let damaged = vec![DamagedRow { name: Txt::lit("Farm"), blocks: 3, needs: Txt::lit("3 oak planks"), held, ordered, armed: false }];
    let body = Body::Orders(Orders { rows: Vec::new(), damaged, total: 0, requests: 0 });
    let view = View { title: Txt::lit("t"), scroll: 0, manage, edit_perms: manage, hidden_tabs: 0, extra_tabs: Vec::new(), body };
    let hit = run(&view, 0, [-1.0, -1.0]).hits.into_iter().find(|h| matches!(h.target, Target::Send(i) if i.act == Act::DamageRepair)).expect("the repair button");
    assert_eq!(hit.enabled, manage && !held && !ordered);
    hit.tip.expect("a tooltip")
}

#[test]
fn a_disabled_repair_button_says_why() {
    let tr = english();
    assert_eq!(repair_tip(true, true, false), tr("message.foundry_settlements.repair_held").unwrap());
    assert_eq!(repair_tip(true, false, true), tr("ui.foundry_settlements.damage_ordered_tip").unwrap());
}

#[test]
fn a_repair_refused_for_rank_says_no_rights() {
    let no_rights = english()("ui.foundry_settlements.no_rights").unwrap();
    for (held, ordered) in [(false, false), (true, false), (false, true)] {
        assert_eq!(repair_tip(false, held, ordered), no_rights, "held {held}, ordered {ordered}");
    }
}

fn hut_repair_button(viewer: u128, held: bool, ordered: bool) -> (bool, String) {
    let (mut camp, wp, _) = super::paper_tests::camp();
    camp.permissions.set_rank(FRIEND, Rank::Friend);
    camp.rt.damage.settings.auto = false;
    let origin = camp.workplaces[0].origin;
    let part = crate::core::blueprint::hut(Work::Farm, 1).parts[0].clone();
    let pos = [origin[0] + part.at[0], origin[1] + part.at[1], origin[2] + part.at[2]];
    let seen = crate::core::damage::Seen { pos, block: part.block.clone(), props: Vec::new(), turned: false };
    assert!(camp.record_removed(origin, vec![seen], 100));
    if ordered {
        assert_eq!(camp.repair_now().orders, 1);
    }
    if held {
        camp.fires.fires.push(crate::core::fire::Fire { at: pos, block: part.block, size: 0.5, hp: 100.0, flam: 1.0, cause: crate::core::fire::Cause::Debug, next: u64::MAX, visual: None, incident: 0 });
    }
    let (view, targets) = build::view(&camp, Screen::HutTab(wp, 2), viewer, &Live::default(), 0).unwrap();
    let Body::Hut(p) = view.body else { panic!("expected the hut window") };
    let repair = control(&p.rows, &targets, &Click::DamageRepair { building: origin }).expect("the repair button");
    (repair.on, repair.tip)
}

#[test]
fn the_hut_repair_button_puts_the_rank_refusal_first() {
    let owner = super::paper_tests::camp().0.owner;
    let tr = english();
    for (held, ordered, key) in [
        (false, false, "ui.foundry_settlements.damage_repair_tip"),
        (true, false, "message.foundry_settlements.repair_held"),
        (false, true, "ui.foundry_settlements.damage_ordered_tip"),
    ] {
        assert_eq!(hut_repair_button(owner, held, ordered), (!held && !ordered, tr(key).unwrap()), "owner, held {held}, ordered {ordered}");
        let (on, tip) = hut_repair_button(FRIEND, held, ordered);
        assert!(!on && tip.starts_with("Your rank needs the right"), "friend, held {held}, ordered {ordered}: {tip}");
    }
}
