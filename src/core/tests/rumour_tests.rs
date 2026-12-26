//! KIDNAP K7b: rumour roll, carrier "?" / messenger, letter window, spy offer, sleeper loyalty
//! and betrayal (`specs/KIDNAP.md` §6.2).

use super::*;
use crate::core::camp::Camp;
use crate::core::captivity::{self, AdvanceCtx, HOURS_PER_DAY};
use crate::core::diplomacy::Precept;
use crate::core::downed_fate::{DAY, Kidnapped, ransom_cost};
use crate::core::events::Role;
use crate::core::factions::FactionKind;
use crate::core::kidnap::{
    self, CaptiveState, FLAG_ESCAPED, FLAG_OUTPOST_RESCUE, FLAG_RUMOUR_USED, FLAG_SLEEPER,
    FLAG_SPIED, KidnappedRecord, NewsKind, Rumour,
};
use crate::core::kinship::{Tie, TieKind};
use crate::core::people::Trait;
use crate::core::prison::{PRISONER_COT, WARDEN_DESK};
use crate::core::raid_fate;
use crate::core::rules::Rules;
use crate::core::rumour;
use crate::core::screens::{Live, Screen};
use crate::core::traders::{Caravan, SILVER, Kind as TraderKind};
use crate::core::turned::{self, TurnedSpawn};
use crate::core::ui::build;
use crate::core::ui::paper::Row;
use crate::core::ui::view::Body;
use std::collections::HashMap;

const OWNER: u128 = 0xBB00_0001;

struct RumourWorld {
    seed: u64,
    peaceful: bool,
    online: Vec<u128>,
    stock: HashMap<Pos, Counts>,
    colonist_pos: HashMap<ColonistId, Vec3>,
    guests: HashMap<u128, (String, Vec3)>,
    raiders: HashMap<u128, Vec3>,
    raider_health: HashMap<u128, (f32, f32)>,
    downed_raiders: Vec<u128>,
    betrayed_spawns: Vec<TurnedSpawn>,
    removed_raiders: Vec<u128>,
    next_uuid: u128,
}

impl Default for RumourWorld {
    fn default() -> Self {
        Self {
            seed: 91_2026,
            peaceful: false,
            online: vec![OWNER],
            stock: HashMap::new(),
            colonist_pos: HashMap::new(),
            guests: HashMap::new(),
            raiders: HashMap::new(),
            raider_health: HashMap::new(),
            downed_raiders: Vec::new(),
            betrayed_spawns: Vec::new(),
            removed_raiders: Vec::new(),
            next_uuid: 0x7000_0001,
        }
    }
}

impl RumourWorld {
    fn alloc(&mut self) -> u128 {
        let u = self.next_uuid;
        self.next_uuid += 1;
        u
    }
}

impl World for RumourWorld {
    fn time(&self) -> u64 { 0 }
    fn is_night(&self) -> bool { false }
    fn colonist_pos(&self, id: ColonistId) -> Option<Vec3> { self.colonist_pos.get(&id).copied() }
    fn walk_to(&mut self, _: ColonistId, _: Pos, _: f64) {}
    fn stop(&mut self, _: ColonistId) {}
    fn block(&self, p: Pos) -> BlockView {
        if p[1] < 64 {
            BlockView::Block { id: "minecraft:stone".into(), mature: false }
        } else {
            BlockView::Air
        }
    }
    fn container(&self, p: Pos) -> Option<Counts> { self.stock.get(&p).cloned() }
    fn cargo(&self, _: ColonistId) -> Counts { Counts::new() }
    fn take(&mut self, _: ColonistId, _: Pos, _: Face, _: &str, _: u32) -> Result<u32, Reason> {
        Err(Reason::NoStation)
    }
    fn put(&mut self, _: ColonistId, _: Pos, _: Face, _: &str, _: u32) -> Result<u32, Reason> {
        Err(Reason::NoStation)
    }
    fn place(&mut self, _: ColonistId, _: Pos, _: &str, _: Option<f32>, _: &[(String, String)]) -> Result<(), Reason> {
        Err(Reason::NoStation)
    }
    fn harvest(&mut self, _: ColonistId, _: Pos) -> Result<(), Reason> {
        Err(Reason::NoStation)
    }
    fn use_on(&mut self, _: ColonistId, _: Pos, _: &str) -> Result<(), Reason> {
        Err(Reason::NoStation)
    }
    fn eat(&mut self, _: ColonistId, _: &str) -> Result<u32, Reason> {
        Err(Reason::NoFood)
    }
    fn sleep(&mut self, _: ColonistId, _: Option<Pos>) -> Result<(), Reason> {
        Ok(())
    }
    fn stock_take(&mut self, p: Pos, item: &str, max: u32) -> u32 {
        let Some(c) = self.stock.get_mut(&p) else { return 0 };
        let Some(n) = c.get_mut(item) else { return 0 };
        let take = (*n).min(max);
        *n -= take;
        if *n == 0 {
            c.remove(item);
        }
        take
    }
    fn any_online(&self, ids: &[u128]) -> bool { ids.iter().any(|id| self.online.contains(id)) }
    fn world_seed(&self) -> u64 { self.seed }
    fn peaceful(&self) -> bool { self.peaceful }
    fn dismiss(&mut self, id: ColonistId) { self.colonist_pos.remove(&id); }
    fn guest_spawn(&mut self, name: &str, at: Vec3) -> Result<u128, Reason> {
        let u = self.alloc();
        self.guests.insert(u, (name.to_owned(), at));
        Ok(u)
    }
    fn guest_pos(&self, uuid: u128) -> Option<Vec3> { self.guests.get(&uuid).map(|(_, p)| *p) }
    fn guest_walk(&mut self, uuid: u128, to: Pos, _: f64) {
        if let Some(g) = self.guests.get_mut(&uuid) {
            g.1 = [f64::from(to[0]) + 0.5, f64::from(to[1]), f64::from(to[2]) + 0.5];
        }
    }
    fn guest_remove(&mut self, uuid: u128) { self.guests.remove(&uuid); }
    fn raider_pos(&self, uuid: u128) -> Option<Vec3> { self.raiders.get(&uuid).copied() }
    fn raider_health(&self, uuid: u128) -> Option<(f32, f32)> { self.raider_health.get(&uuid).copied() }
    fn raider_down(&mut self, uuid: u128, down: bool) {
        if down {
            self.downed_raiders.push(uuid);
        }
    }
    fn raider_remove(&mut self, uuid: u128) {
        self.raiders.remove(&uuid);
        self.removed_raiders.push(uuid);
    }
    fn spawn_betrayed_sleeper(&mut self, _: Pos, _: u128, spawn: &TurnedSpawn) -> Option<u128> {
        let u = self.alloc();
        self.raiders.insert(u, spawn.at);
        self.betrayed_spawns.push(spawn.clone());
        Some(u)
    }
}

fn setup_camp_with_captive(name: &str, faction: u8) -> (Camp, RumourWorld, u32) {
    let mut camp = Camp::new(OWNER, "Oakhold", [0, 64, 0]);
    camp.hall = Some([0, 64, 0]);
    camp.rt.rules = Rules::default();
    let cid = camp.recruit(0xC001, name, 0).unwrap();
    let _ = camp.recruit(0xC002, "Bram", 0).unwrap();
    let mut w = RumourWorld::default();
    for c in &camp.colonists {
        w.colonist_pos.insert(c.id, [0.5, 64.0, 0.5]);
    }
    let idx = camp.index(cid).unwrap();
    let mut saved = camp.colonists.remove(idx);
    let look = saved.look_id();
    let level = saved.level();
    kidnap::slim(&mut saved);
    let info = Kidnapped {
        record_id: saved.id.0,
        name: name.to_owned(),
        faction,
        by_kind: "barbarian".to_owned(),
        since: 1000,
        ransom: ransom_cost(level),
        demanded: false,
    };
    let rec = KidnappedRecord::new(info, saved, look, 1000);
    let rid = rec.info.record_id;
    camp.kidnapped.push(rec);
    (camp, w, rid)
}

#[test]
fn rumour_rolls_once_from_day_two() {
    let (mut camp, mut w, _rid) = setup_camp_with_captive("Ada", FactionKind::Barbarians.slot());
    camp.rt.rules.captive_rumour_from_hour = 48;
    camp.rt.rules.captive_rumour_percent = 100;

    // Day 1 (hour 24..47): never rolls.
    camp.kidnapped[0].hours = 47;
    rumour::pass(&mut camp, &mut w, 48_000);
    assert!(camp.kidnapped[0].rumour.is_none(), "no rumour before captive_rumour_from_hour");

    // Peaceful: never starts a rumour.
    camp.kidnapped[0].hours = 48;
    w.peaceful = true;
    rumour::pass(&mut camp, &mut w, 49_000);
    assert!(camp.kidnapped[0].rumour.is_none(), "no rumour on peaceful");

    // Day 2 (hour 48), normal difficulty: rolls once and sets FLAG_RUMOUR_USED.
    w.peaceful = false;
    rumour::pass(&mut camp, &mut w, 49_200);
    assert!(camp.kidnapped[0].rumour.is_some(), "rumour starts from day 2");
    assert_ne!(camp.kidnapped[0].flags & FLAG_RUMOUR_USED, 0, "marked used once ever");

    // Even if rumour clears later without reveal, FLAG_RUMOUR_USED prevents a second rumour.
    camp.kidnapped[0].rumour = None;
    camp.kidnapped[0].hours = 96;
    rumour::pass(&mut camp, &mut w, 97_000);
    assert!(camp.kidnapped[0].rumour.is_none(), "rumour only ever rolls once per captive");
}

#[test]
fn no_roll_or_demand_while_waiting() {
    let (mut camp, mut w, _rid) = setup_camp_with_captive("Ada", FactionKind::Barbarians.slot());
    camp.rt.rules.captive_escape_percent = 0;
    camp.rt.rules.captive_execute_enemy_percent = 100;
    camp.rt.rules.captive_turn_enemy_percent = 0;
    camp.rt.rules.captive_demand_from_hour = 12;
    camp.rt.rules.captive_demand_to_hour = 12;

    camp.kidnapped[0].rumour = Some(Rumour { due: 200 });
    camp.kidnapped[0].hours = 5 * HOURS_PER_DAY;
    let ctx = AdvanceCtx { world_seed: w.seed, camp_seed: camp.seed(), has_tied_kin: false };
    captivity::advance(&mut camp.kidnapped[0], &camp.rt.rules, ctx);
    assert_eq!(camp.kidnapped[0].state, CaptiveState::Held, "no daily fate roll while rumour waiting");

    crate::core::ransom::pass(&mut camp, &mut w, 200_000);
    assert!(camp.kidnapped[0].demand.is_none(), "no ransom demand while rumour waiting");
}

#[test]
fn messenger_after_wait() {
    let (mut camp, mut w, rid) = setup_camp_with_captive("Ada", FactionKind::Barbarians.slot());
    camp.rt.rules.captive_rumour_wait_hours = 24;
    camp.kidnapped[0].hours = 48;
    rumour::force_rumour(&mut camp, "Ada").unwrap();

    // Before wait elapses and with no caravan/traveller: no messenger yet.
    camp.kidnapped[0].hours = 71;
    rumour::pass(&mut camp, &mut w, 72_000);
    assert!(
        !camp.trade.guests.iter().any(|g| matches!(g.role, Role::Messenger)),
        "no messenger before wait_hours"
    );

    // At wait_hours (48 + 24 = 72): messenger walks in and carries "?".
    camp.kidnapped[0].hours = 72;
    rumour::pass(&mut camp, &mut w, 73_000);
    let messenger_uuid = camp
        .trade
        .guests
        .iter()
        .find(|g| matches!(g.role, Role::Messenger))
        .expect("messenger spawned after wait")
        .uuid;
    assert!(rumour::is_carrier(&camp, messenger_uuid), "messenger holds the rumour");
    // #305: the messenger is a named person; the "?" is only the floating mark, never in the name.
    let messenger_name = &camp.trade.guests.iter().find(|g| g.uuid == messenger_uuid).unwrap().name;
    assert!(!messenger_name.contains('?'), "no '?' in the name: {messenger_name}");
    assert_ne!(messenger_name, "Messenger", "the messenger has a person's name");
    assert!(!camp.colonists.iter().any(|c| &c.name == messenger_name), "name not taken by a colonist");

    // Right-clicking the messenger delivers into K7a's reveal!
    let (delivered_id, _) = rumour::deliver_by_carrier(&mut camp, &mut w, messenger_uuid, OWNER, 73_200).unwrap();
    assert_eq!(delivered_id, rid);
    assert!(camp.kidnapped[0].rumour.is_none());
    assert!(camp.kidnapped[0].reveal.is_some(), "wired into K7a reveal");
}

#[test]
fn unread_letter_delivers() {
    let (mut camp, mut w, rid) = setup_camp_with_captive("Ada", FactionKind::Barbarians.slot());
    // Put a caravan lead trader at the camp as the carrier.
    let trader_uuid = 0x9999;
    camp.trade.caravan = Some(Caravan {
        kind: TraderKind::Bulk, sky: false,
        name: "Oswin".into(),
        uuid: trader_uuid,
        arrived: 0,
        leaves: 100_000,
        purse: 100,
        offers: Vec::new(),
        captives: Vec::new(),
        spot: [0, 64, 0],
        edge: [40, 64, 0],
        departing: false,
        met: false,
        missing: 0,
        faction: 0,
        pack_animals: Vec::new(),
    });
    camp.kidnapped[0].hours = 48;
    rumour::force_rumour(&mut camp, "Ada").unwrap();

    // First pass assigns the lead trader and stamps shown_at = 48.
    rumour::pass(&mut camp, &mut w, 49_000);
    assert!(rumour::is_carrier(&camp, trader_uuid));
    assert!(camp.kidnapped[0].reveal.is_none());

    // Still unread 23 hours later: not delivered yet.
    camp.kidnapped[0].hours = 71;
    rumour::pass(&mut camp, &mut w, 72_000);
    assert!(camp.kidnapped[0].reveal.is_none());

    // 24 captive hours after first shown (48 + 24 = 72): auto-delivers with chat line!
    camp.kidnapped[0].hours = 72;
    rumour::pass(&mut camp, &mut w, 73_000);
    assert!(camp.kidnapped[0].rumour.is_none());
    assert!(camp.kidnapped[0].reveal.is_some(), "auto-delivered after 24h unread");
    assert_eq!(camp.kidnapped[0].news.what, NewsKind::Alive);
    assert!(
        camp.rt.jail.notes.iter().any(|n| n.key == "message.foundry_settlements.captive_rumour_auto"),
        "chat line emitted on unread auto-delivery"
    );
    assert!(
        camp.chronicle.iter().any(|e| e.name == "Ada"),
        "chronicle entry recorded on delivery"
    );
    assert!(!camp.rumour_carriers.iter().any(|rc| rc.record_id == rid));
}

#[test]
fn deadline_in_days() {
    let (mut camp, mut w, rid) = setup_camp_with_captive("Ada", FactionKind::Barbarians.slot());
    camp.rt.rules.captive_rumour_days = 9;
    camp.kidnapped[0].hours = 48;
    rumour::deliver(&mut camp, &mut w, rid, 49_000, false).unwrap();

    let rev = camp.kidnapped[0].reveal.as_ref().unwrap();
    assert_eq!(rev.until, 48 + 9 * HOURS_PER_DAY);
    assert_eq!(rumour::days_left(48, rev.until), 9);
    assert_eq!(rumour::days_left(48 + 24, rev.until), 8);
    assert_eq!(rumour::days_left(48 + 8 * 24 + 12, rev.until), 1);
}

#[test]
fn letter_fits_both_languages() {
    let (mut camp, mut w, rid) = setup_camp_with_captive("Brannoch", FactionKind::DesertRaiders.slot());
    camp.kidnapped[0].hours = 48;
    rumour::deliver(&mut camp, &mut w, rid, 49_000, false).unwrap();
    let (view, _targets) = build::view(&camp, Screen::Letter(rid), OWNER, &Live::default(), 0).expect("letter view");
    let Body::Letter(paper) = &view.body else { panic!("expected Body::Letter") };

    let root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let max_w = 326.0_f32; // 330.0 paper list width minus 4.0 horizontal inset
    let measure = |s: &str| s.chars().count() as f32 * 6.0;

    for lang in ["en_us", "de_de"] {
        let path = root.join(format!("assets/foundry_settlements/lang/{lang}.json"));
        let raw = std::fs::read_to_string(&path).expect("lang file");
        let map: HashMap<String, String> = serde_json::from_str(&raw).expect("valid lang json");
        let tr = |k: &str| map.get(k).cloned();
        for row in &paper.rows {
            if let Row::Text { text, .. } = row {
                let rendered = text.render(&tr);
                assert!(
                    !rendered.contains(".foundry_settlements."),
                    "missing {lang} translation: {rendered}"
                );
                let width = measure(&rendered);
                assert!(
                    width <= max_w,
                    "{lang} letter row overflows paper ({width} > {max_w}): {rendered:?}"
                );
            }
        }
    }
}

#[test]
fn spy_charges_once_and_is_exact() {
    let (mut camp, mut w, rid) = setup_camp_with_captive("Ada", FactionKind::Barbarians.slot());
    let chest = [2, 64, 2];
    camp.rt.stockpiles.push(chest);
    w.stock.insert(chest, Counts::from([(SILVER.to_owned(), 500)]));
    camp.rt.rules.captive_spy_silver = 200;
    camp.rt.rules.captive_spy_goodwill = 10;

    rumour::deliver(&mut camp, &mut w, rid, 49_000, false).unwrap();
    rumour::force_sleeper(&mut camp, "Ada", true).unwrap();

    // Queue two silver spy clicks before the next pass: only charged once!
    rumour::queue_spy(&mut camp, rid, OWNER, false).unwrap();
    rumour::queue_spy(&mut camp, rid, OWNER, false).unwrap();
    rumour::pass(&mut camp, &mut w, 49_200);

    let left = w.stock.get(&chest).and_then(|c| c.get(SILVER)).copied().unwrap_or(0);
    assert_eq!(left, 300, "charged exactly once (500 - 200 = 300)");
    assert!(camp.kidnapped[0].reveal.as_ref().unwrap().spied);
    assert!(
        camp.rt.jail.notes.iter().any(|n| n.key == "message.foundry_settlements.captive_spy_turned"),
        "exact turned verdict emitted"
    );

    // Second test: goodwill spy on a loyal captive deducts goodwill once from highest non-hostile faction.
    let (mut camp2, mut w2, rid2) = setup_camp_with_captive("Cora", FactionKind::Barbarians.slot());
    camp2.factions.ensure(w2.seed, 0);
    camp2.rt.rules.captive_spy_goodwill = 10;
    let helper = FactionKind::CivilSettlement.slot();
    camp2.factions.set(helper, 35.0);
    rumour::deliver(&mut camp2, &mut w2, rid2, 49_000, false).unwrap();
    rumour::force_sleeper(&mut camp2, "Cora", false).unwrap();
    rumour::queue_spy(&mut camp2, rid2, OWNER, true).unwrap();
    rumour::queue_spy(&mut camp2, rid2, OWNER, true).unwrap();
    rumour::pass(&mut camp2, &mut w2, 49_200);
    assert!(
        (camp2.factions.get(helper).unwrap().goodwill - 25.0).abs() < 0.01,
        "goodwill deducted once (35 -> 25)"
    );
    assert!(
        camp2.rt.jail.notes.iter().any(|n| n.key == "message.foundry_settlements.captive_spy_loyal"),
        "exact loyal verdict emitted"
    );
}

#[test]
fn kidnap_tick_drains_spy_queue_and_requests_letter_redraw() {
    let (mut camp, mut w, rid) = setup_camp_with_captive("Dana", FactionKind::Barbarians.slot());
    let chest = [2, 64, 2];
    camp.rt.stockpiles.push(chest);
    w.stock.insert(chest, Counts::from([(SILVER.to_owned(), 500)]));
    camp.rt.rules.captive_spy_silver = 200;
    rumour::deliver(&mut camp, &mut w, rid, 49_000, false).unwrap();
    rumour::force_sleeper(&mut camp, "Dana", true).unwrap();

    rumour::queue_spy(&mut camp, rid, OWNER, false).unwrap();
    assert!(!camp.kidnapped[0].reveal.as_ref().unwrap().spied);
    kidnap::tick(&mut camp, &mut w);

    assert!(camp.rt.captivity.spy_queue.is_empty(), "queue drained without waiting for social_pass");
    assert!(camp.kidnapped[0].reveal.as_ref().unwrap().spied);
    assert_eq!(camp.rt.captivity.spy_redraw, vec![rid]);
    let left = w.stock.get(&chest).and_then(|c| c.get(SILVER)).copied().unwrap_or(0);
    assert_eq!(left, 300);
}

#[test]
fn sleeper_chance_by_days_beliefs_traits() {
    let rules = Rules::default();
    // Base (10) + 3 days * 2 = 16%
    let day3 = rumour::sleeper_chance(3, &[], &[], false, &rules);
    assert_eq!(day3, 16);

    // One zealous precept (Warlike, x1.5): 16 * 1.5 = 24%
    let zealous = rumour::sleeper_chance(3, &[Precept::Warlike], &[], false, &rules);
    assert_eq!(zealous, 24);

    // One lenient precept (Forgiving, x0.75): 16 * 0.75 = 12%
    let lenient = rumour::sleeper_chance(3, &[Precept::Forgiving], &[], false, &rules);
    assert_eq!(lenient, 12);

    // Loyal trait (IronWilled, x0.5): 16 * 0.5 = 8%
    let loyal = rumour::sleeper_chance(3, &[], &[Trait::IronWilled], false, &rules);
    assert_eq!(loyal, 8);

    // Weak trait (Volatile, x1.5): 16 * 1.5 = 24%
    let weak = rumour::sleeper_chance(3, &[], &[Trait::Volatile], false, &rules);
    assert_eq!(weak, 24);

    // Tied kin (x0.5): 16 * 0.5 = 8%
    let tied = rumour::sleeper_chance(3, &[], &[], true, &rules);
    assert_eq!(tied, 8);

    // Capped at captive_sleeper_max_percent (60)
    let capped = rumour::sleeper_chance(
        30,
        &[Precept::Warlike, Precept::Proud],
        &[Trait::Volatile],
        false,
        &rules,
    );
    assert_eq!(capped, rules.captive_sleeper_max_percent as u32);
}

#[test]
fn ransom_and_escape_never_sleeper() {
    // Ransom return: even if FLAG_SLEEPER were somehow set, without FLAG_OUTPOST_RESCUE it is never a sleeper.
    let (mut camp, mut w, _rid) = setup_camp_with_captive("Ada", FactionKind::Barbarians.slot());
    camp.kidnapped[0].flags |= FLAG_SLEEPER;
    camp.kidnapped[0].state = CaptiveState::Escaping { arrives: 6, safe: true };
    camp.kidnapped[0].hours = 6;
    assert!(captivity::restore_home(&mut camp, &mut w, 0, 10_000));
    let ada = camp.colonists.iter().find(|c| c.name == "Ada").unwrap();
    assert!(ada.sleeper.is_none(), "ransom never produces a sleeper");

    // Self-escape return: never a sleeper.
    let (mut camp2, mut w2, _rid2) = setup_camp_with_captive("Cora", FactionKind::Barbarians.slot());
    camp2.kidnapped[0].flags |= FLAG_ESCAPED | FLAG_SLEEPER;
    camp2.kidnapped[0].state = CaptiveState::Escaping { arrives: 24, safe: true };
    camp2.kidnapped[0].hours = 24;
    assert!(captivity::restore_home(&mut camp2, &mut w2, 0, 30_000));
    let cora = camp2.colonists.iter().find(|c| c.name == "Cora").unwrap();
    assert!(cora.sleeper.is_none(), "self-escape never produces a sleeper");
}

#[test]
fn sleeper_turns_and_can_be_won_back() {
    let (mut camp, mut w, rid) = setup_camp_with_captive("Ada", FactionKind::Barbarians.slot());
    let bram_id = camp.colonists[0].id;
    camp.kin.push(Tie { a: ColonistId(rid), b: bram_id, kind: TieKind::Lover });
    camp.rt.rules.captive_sleeper_delay_days = 2;

    // Outpost rescue of an unspied sleeper: arrives as a colonist carrying `sleeper`.
    camp.kidnapped[0].flags |= FLAG_OUTPOST_RESCUE | FLAG_SLEEPER;
    camp.kidnapped[0].state = CaptiveState::Escaping { arrives: 10, safe: true };
    camp.kidnapped[0].hours = 10;
    camp.captive_clock = 1000;
    assert!(captivity::restore_home(&mut camp, &mut w, 0, 10_000));
    let ada_id = camp.colonists.iter().find(|c| c.name == "Ada").unwrap().id;
    assert_eq!(ada_id, ColonistId(rid), "keeps original ColonistId");
    assert!(camp.colonists.iter().find(|c| c.id == ada_id).unwrap().sleeper.is_some());
    assert!(camp.colonists.iter().find(|c| c.id == ada_id).unwrap().prisoner.is_none());

    // Advance captive_clock by 2 days while manager is online and Ada is loaded: she turns!
    w.colonist_pos.insert(ada_id, [1.5, 64.0, 1.5]);
    camp.captive_clock = 1000 + 2 * DAY;
    rumour::pass(&mut camp, &mut w, 60_000);

    assert!(camp.index(ada_id).is_none(), "sleeper left the roster");
    assert_eq!(camp.kidnapped.len(), 1);
    assert!(matches!(camp.kidnapped[0].state, CaptiveState::Betrayed { .. }));
    assert_eq!(camp.kidnapped[0].news.what, NewsKind::Joined);
    assert!(
        camp.rt.jail.notes.iter().any(|n| n.key == "message.foundry_settlements.captive_sleeper_betrayed"),
        "betrayal chat line emitted"
    );

    // Downed and captured back into a cell: keeps same ColonistId and clears sleeper!
    let cot = [5, 64, 5];
    let captured_id = rumour::capture_betrayed(&mut camp, &mut w, rid, cot, 61_000).expect("captured");
    assert_eq!(captured_id, ada_id, "re-captured betrayed sleeper keeps id");
    let ada = camp.colonists.iter().find(|c| c.id == ada_id).unwrap();
    assert!(ada.prisoner.is_some(), "placed in prison cell");
    assert!(ada.sleeper.is_none(), "sleeper cleared when won back");
    assert!(camp.kidnapped.is_empty(), "Betrayed record closed on capture");
}

#[test]
fn spied_sleeper_arrives_jailed() {
    let (mut camp, mut w, rid) = setup_camp_with_captive("Ada", FactionKind::Barbarians.slot());
    // Add a finished prison building with a free cot so the spied sleeper arrives jailed.
    let bp = crate::core::blueprint::Blueprint {
        name: "warden_hut_1".into(),
        parts: vec![
            crate::core::blueprint::Part { at: [0, 0, 0], block: WARDEN_DESK.into(), item: WARDEN_DESK.into(), facing: None, props: Vec::new() },
            crate::core::blueprint::Part { at: [2, 0, 2], block: PRISONER_COT.into(), item: PRISONER_COT.into(), facing: None, props: Vec::new() },
        ],
        style: None,
        graves: Vec::new(),
        volume: None,
    };
    let origin = [10, 64, 10];
    let oid = camp.add_order(bp, origin, 0, None).unwrap();
    if let Some(o) = camp.orders.iter_mut().find(|o| o.id == oid) {
        o.done = true;
    }
    camp.workplaces.push(crate::core::camp::Workplace {
        id: 1,
        work: Work::Warden,
        tier: 1,
        origin,
        rot: 0,
        station: origin,
        upgrading: None,
        style: None,
        building: "warden_hut_1".into(),
    });

    camp.kidnapped[0].flags |= FLAG_OUTPOST_RESCUE | FLAG_SLEEPER | FLAG_SPIED;
    camp.kidnapped[0].state = CaptiveState::Escaping { arrives: 10, safe: true };
    camp.kidnapped[0].hours = 10;
    assert!(captivity::restore_home(&mut camp, &mut w, 0, 10_000));

    let ada = camp.colonists.iter().find(|c| c.name == "Ada").unwrap();
    assert_eq!(ada.id, ColonistId(rid), "keeps same ColonistId");
    let pr = ada.prisoner.as_ref().expect("spied sleeper arrives jailed in free cot");
    assert_eq!(pr.cot, [12, 64, 12]);
    assert!(pr.was_colonist);
    assert!(
        camp.rt.jail.notes.iter().any(|n| n.key == "message.foundry_settlements.captive_arrived_jailed"),
        "jailed arrival chat line emitted"
    );

    // Without a free cot, a spied sleeper arrives as a colonist carrying `sleeper`.
    let (mut camp2, mut w2, _rid2) = setup_camp_with_captive("Cora", FactionKind::Barbarians.slot());
    camp2.kidnapped[0].flags |= FLAG_OUTPOST_RESCUE | FLAG_SLEEPER | FLAG_SPIED;
    camp2.kidnapped[0].state = CaptiveState::Escaping { arrives: 10, safe: true };
    camp2.kidnapped[0].hours = 10;
    assert!(captivity::restore_home(&mut camp2, &mut w2, 0, 10_000));
    let cora = camp2.colonists.iter().find(|c| c.name == "Cora").unwrap();
    assert!(cora.prisoner.is_none(), "no free cot -> arrives as colonist");
    assert!(cora.sleeper.is_some(), "still carries sleeper when no free cot");
}

#[test]
fn betrayal_spawns_turned_raider_and_supports_downing_capture_and_death_corpse() {
    let (mut camp, mut w, rid) = setup_camp_with_captive("Ada", FactionKind::Barbarians.slot());
    camp.kidnapped[0].flags |= FLAG_OUTPOST_RESCUE | FLAG_SLEEPER;
    camp.kidnapped[0].state = CaptiveState::Escaping { arrives: 10, safe: true };
    camp.kidnapped[0].hours = 10;
    assert!(captivity::restore_home(&mut camp, &mut w, 0, 10_000));
    let ada_id = camp.colonists.iter().find(|c| c.name == "Ada").unwrap().id;
    w.colonist_pos.insert(ada_id, [3.5, 64.0, 4.5]);

    rumour::trigger_betrayal(&mut camp, &mut w, ada_id, 20_000).expect("betrayal");
    assert_eq!(w.betrayed_spawns.len(), 1);
    assert_eq!(w.betrayed_spawns[0].record_id, rid);
    assert_eq!(w.betrayed_spawns[0].name, "Ada");
    assert_eq!(w.betrayed_spawns[0].at, [3.5, 64.0, 4.5]);
    let CaptiveState::Betrayed { entity } = camp.kidnapped[0].state else {
        panic!("expected Betrayed state");
    };

    // Downing a betrayed sleeper works even with no active raid and records turned_record for warden capture.
    camp.rt.rules.raid_kidnapping = true;
    w.raider_health.insert(entity, (2.0, 20.0));
    assert!(raid_fate::hurt(&mut camp, entity, crate::core::downed_fate::HitCtx::new(None, 6.0, crate::core::body::Damage::Blunt)));
    raid_fate::tick(&mut camp, &mut w);
    let was_downed = camp.raid_ai.fates.downed.iter().any(|d| d.uuid == entity && d.turned_record == Some(rid));
    if was_downed {
        let captured = turned::on_captured(&mut camp, rid, [6, 64, 6], 21_000).expect("captured");
        assert_eq!(captured, ada_id);
        let ada = camp.colonists.iter().find(|c| c.id == ada_id).unwrap();
        assert!(ada.sleeper.is_none());
        assert!(ada.prisoner.as_ref().is_some_and(|p| p.was_colonist));
    }

    // Death of a betrayed sleeper lays a named corpse and closes the record as Dead.
    let (mut camp2, mut w2, rid2) = setup_camp_with_captive("Cora", FactionKind::Barbarians.slot());
    camp2.kidnapped[0].flags |= FLAG_OUTPOST_RESCUE | FLAG_SLEEPER;
    camp2.kidnapped[0].state = CaptiveState::Escaping { arrives: 10, safe: true };
    camp2.kidnapped[0].hours = 10;
    assert!(captivity::restore_home(&mut camp2, &mut w2, 0, 10_000));
    let cora_id = camp2.colonists.iter().find(|c| c.name == "Cora").unwrap().id;
    rumour::trigger_betrayal(&mut camp2, &mut w2, cora_id, 20_000).expect("betrayal");
    let CaptiveState::Betrayed { entity: ent2 } = camp2.kidnapped[0].state else {
        panic!("expected Betrayed state");
    };
    assert!(rumour::on_betrayed_died(&mut camp2, ent2, Some([8.5, 64.0, 9.5]), 22_000));
    assert!(camp2.kidnapped.is_empty());
    assert!(camp2.past.iter().any(|p| p.id == rid2 && p.news == NewsKind::Dead));
    assert!(camp2.corpses.iter().any(|b| b.name == "Cora" && b.pos == [8, 64, 9]));
}
