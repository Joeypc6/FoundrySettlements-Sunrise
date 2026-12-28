//! SCALE1 (#864): what a paused settlement's stamps, animals, hives, bodies and raid look like when it goes on.

use super::animals::data::AnimalDef;
use super::animals::{AnimalData, HerdAnimal, Owner, train};
use super::camp::{Camp, Colonist};
use super::infest::{Hive, hive};
use super::inspirations::{Inspiration, Kind};
use super::jail::Duty;
use super::part_spoil::HeldPart;
use super::shield_belt::Ward;
use super::utility_gear::{Frenzy, Gear, RocketAim, Rocketeer, Rocketeers, Smoke, Worn};
use super::storyteller::{Major, MajorKind, StoryState};
use super::timing::MC_DAY;
use super::tonics::Tonic;
use super::{ColonistId, corpses, mobs, raids};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

/// So late that no number but a stamp comes near it.
const NOW: u64 = 9_000_000_000;
const PAUSE: u64 = 3 * MC_DAY + 500;
/// Stamps lie this close to `NOW`.
const NEAR: u64 = 1_000_000;

/// Saved stamps that tell when something happened and never run out: they keep the time they had.
const HISTORY: &[&str] = &["chronicle[].at", "endgame.victories[].at"];

fn camp() -> Camp {
    let mut c = Camp::new(0xA1, "Oak", [0, 64, 0]);
    c.colony_id = 7;
    c.rt.last_tick = Some(NOW);
    for k in 0..3 {
        c.recruit(100 + k, &format!("P{k}"), 0).unwrap();
    }
    c
}

/// Stops the camp for [`PAUSE`] ticks, with a restart of the server halfway.
fn paused(mut c: Camp) -> Camp {
    c.set_running(false, NOW);
    for t in [20, 40, MC_DAY] {
        c.tick_paused(NOW + t);
    }
    let mut c: Camp = serde_json::from_str(&serde_json::to_string(&c).unwrap()).unwrap();
    c.set_running(true, NOW + PAUSE);
    assert_eq!(c.clock.frozen, PAUSE);
    c
}

/// Every number of a save that lies near `NOW`, by its place with the indices and map keys left out.
fn stamps(v: &Value, at: &str, out: &mut BTreeMap<String, Vec<u64>>) {
    match v {
        Value::Number(n) => {
            if let Some(n) = n.as_u64().filter(|n| n.abs_diff(NOW) <= NEAR) {
                out.entry(at.to_owned()).or_default().push(n);
            }
        }
        Value::Array(list) => list.iter().for_each(|v| stamps(v, &format!("{at}[]"), out)),
        Value::Object(map) => {
            for (key, v) in map {
                let named = key.starts_with(|c: char| c.is_ascii_lowercase() || c.is_ascii_uppercase()) && !key.contains([':', ',']);
                stamps(v, &if named { format!("{at}.{key}") } else { format!("{at}[]") }, out);
            }
        }
        _ => {}
    }
}

fn stamps_of(c: &Camp) -> BTreeMap<String, Vec<u64>> {
    let mut out = BTreeMap::new();
    stamps(&serde_json::to_value(c).unwrap(), "", &mut out);
    out.into_iter().map(|(k, v)| (k.trim_start_matches('.').to_owned(), v)).collect()
}

fn of<T: serde::de::DeserializeOwned>(v: Value) -> T {
    serde_json::from_value(v).unwrap()
}

/// Every clock a person carries.
fn clocks(c: &mut Colonist) {
    c.joined = NOW - 900;
    c.last_slept = NOW - 800;
    c.child_until = Some(NOW + 700);
    c.bitten = Some(NOW - 5);
    c.hand = Some(HeldPart::new("foundry_settlements:arm", 1.0, 0.1, NOW - 3));
    c.exposure.last = NOW - 2;
    c.mind.last_check = NOW - 1;
    c.mind.orders = vec![NOW - 40];
    c.inspiration = Some(Inspiration { kind: Kind::GoFrenzy, until: NOW + 900 });
    c.tonics.dose(Tonic::SparkTonic, 1.0, [0.0; 3], NOW - 200);
    c.utility = Some(Worn { gear: Gear::WardBelt, quality: Default::default(), used: 0, ward: Ward { energy: 4.0, since: NOW + 60, broken: true } });
}

/// A settlement with something running in every part of its save that keeps a clock of its own.
fn full() -> Camp {
    let mut c = camp();
    c.colonists.iter_mut().for_each(clocks);
    for ill in ["plague", "gut_parasites", "asthma"] {
        assert!(super::wound_debug::sicken(&mut c.colonists[0].body, ill));
    }
    c.colonists[1].body.dosed_left = 30.0;
    c.casks.push(super::tonic_casks::Cask { pos: [4, 64, 4], count: 3, ready: NOW + 1_500 });
    let mut taken = c.colonists[0].clone();
    taken.id = ColonistId(90);
    let body = c.died(c.colonists[2].id, "minecraft:zombie", [1, 64, 1], NOW - 600).unwrap();
    let body = c.corpses.iter().find(|b| b.id == body).unwrap().clone();
    c.bagged.push(super::net_cells::Bagged { token: 1, corpse: body.clone(), seen: NOW - 10 });
    c.risen.push(mobs::risen::RisenRecord { camp_owner: c.owner, entity: 5, corpse: body.clone(), phase: Default::default() });
    c.burials.push(corpses::Burial { name: body.name.clone(), grave: [5, 64, 5], died: body.died, buried: NOW - 100, hut: None, body: Some(Box::new(body.clone())) });
    c.memorials[0].revived = Some(NOW - 1);
    c.pending_drops.push(corpses::PendingDrop { key: 0, at: [0; 3], apparel: Vec::new(), gear: Vec::new(), next_try: NOW + 40 });
    c.infected.push(super::infected::Infected { colonist: taken.clone(), stage: super::infected::Stage::Turning, dimension: "minecraft:overworld".into(), pos: [0.0; 3], gear_key: None });
    let info = of(serde_json::json!({"record_id": 1, "name": "P9", "faction": 2, "by_kind": "x", "since": NOW - 50, "ransom": 10}));
    c.kidnapped.push(super::kidnap::KidnappedRecord::new(info, taken, 1, NOW));
    c.escape_repairs.insert(ColonistId(1), super::escape::Repair { marks: Vec::new(), since: NOW - 30, paused_at: Some(NOW - 20) });

    let asker = super::modules::RequestSource::Colonist(ColonistId(1));
    let want = c.modules.board.raise(asker, super::modules::RequestKind::Item, "minecraft:dirt", 1, super::modules::Reason::Lacks, NOW - 60).unwrap();
    c.modules.board.fulfil(want, 1, NOW - 10).unwrap();
    c.modules.decor.next_ask.insert(1, NOW + 5_000);
    c.modules.decor.asks.insert(want, super::decor::Ask { colonist: ColonistId(1), kind: super::decor::Kind::Bed, why: super::decor::Why::Beauty, room: [0; 3], target: [0; 3], baseline: BTreeMap::new(), expires: NOW + 9_000, ordered: false });
    (c.wood.asked_inside, c.wood.asked_outside, c.mining.asked_at) = (Some(NOW - 7), Some(NOW - 8), Some(NOW - 9));
    (c.pets.stray_rolled, c.pets.parrot_warned, c.freezer.complaint) = (Some(NOW - 7), Some(NOW - 8), Some(NOW - 9));
    c.heating.coolers.push(([1, 64, 1], super::heating::Source2::Ice, NOW - 70));
    c.research.last_unit = NOW - 11;
    c.research.active.push(super::research_tree::Active { id: "x".into(), units_left: 3, started: NOW - 400, paid: Vec::new() });
    let batch = super::recipes::run::MachineBatch { machine: "minecraft:furnace".into(), inputs: Vec::new(), outputs: Vec::new(), ticks: 200, powered: false, runs: 1, planned_on: None, reusable: Vec::new(), fuel: None };
    c.start_machine_run(batch);
    c.machine_runs[0].since = NOW - 12;
    c.mine_sites.push(super::mine_site::SiteState { revisit: NOW + 300, ..Default::default() });
    c.factions = super::factions::FactionBook::new(3);
    c.factions.list[0].last_call = Some(NOW - 1_000);
    let mut store = super::perish::BoxLedger::new([3, 64, 3], NOW - 13);
    (store.roof_checked, store.complained) = (NOW - 14, Some(NOW - 15));
    c.ledger.boxes.push(store);
    c.needs.since.insert("food".into(), NOW - 16);
    c.asks.seen.insert("death".into(), NOW - 600);
    c.asks.last.insert("food".into(), NOW - 17);

    let still = Some(([0, 64, 0], NOW - 21));
    c.leads.push(super::animals::leading::Lead {
        colonist: ColonistId(1),
        animal: 4,
        since: NOW - 22,
        home: None,
        arrived: Some(NOW - 21),
        respot: NOW + 20,
        waiting: Some(NOW - 19),
        still,
        loose: false,
        freed: NOW - 18,
        halt: Some(([0.0; 3], NOW - 17)),
        walk: Some(super::animals::leading::WalkIn { since: NOW - 16, next: NOW + 4, pen: 1, to: [0; 3], outside: 0.0 }),
        gates: Vec::new(),
        via: Some(super::animals::leading::Via { gate: [0; 3], front: [0.0; 3], past: [0.0; 3], through: true, push: false, since: NOW - 25 }),
    });
    c.herd.push(HerdAnimal { uuid: 8, kind: "minecraft:wolf".into(), data: trained(), ..Default::default() });
    c.cures.push(mobs::cure::Treatment { zombie: 1, bed: [0; 3], started: NOW - 23, progress: 5 });
    c.illagers.quiet_until = NOW + 600;
    c.illagers.patrol.insert(6, NOW - 24);
    c.shocked.push(mobs::constructs::Shocked { uuid: 9, until: NOW + 40, adapted_until: NOW + 640 });
    c.mob_events.next_at = NOW + 800;
    c.infest.last_outbreak = NOW - 900;
    c.raids.active = Some(raids::Active { started: NOW - 200, updated: NOW - 25, charge_at: NOW + 28, siege: Some(super::raid_siege::Works { next: NOW + 29, ..Default::default() }), landing: Some(super::raid_pods::Landing { at: NOW + 31, ..Default::default() }), ..Default::default() });
    c.smoke.push(Smoke { at: [0.0; 3], until: NOW + 61 });
    c.raid_ai.fates.downed.push(super::raid_fate::Down { uuid: 3, kind: "x".into(), faction: None, since: NOW - 62, turned_record: None, stunned: Some(NOW + 63) });
    c.raid_ai.frenzied.push(Frenzy { uuid: 3, until: NOW + 64 });
    c.raid_ai.rockets = Rocketeers { raid: Some(NOW - 200), list: vec![Rocketeer { uuid: 4, gear: Gear::SiegeLauncher, aim: Some(RocketAim { to: [0.0; 3], fire_at: NOW + 65 }) }] };
    c.trade.events.next_at = NOW + 1_000;
    c.trade.events.ash = super::ash_fall::AshState { until: NOW + 1_400, last: NOW - 28, next_wither: NOW + 1_500, row: 0, next_sweep: NOW + 1_600 };
    c.trade.events.hums.push(super::hazards::Hum { kind: super::hazards::HumKind::Dread, tier: super::hazards::HumTier::Low, until: NOW + 1_700 });
    c.trade.events.storms.push(super::weather_events::StormEffect { id: "storm".into(), pos: [0; 3], radius: 9, until: NOW + 1_800, next: NOW + 1_900, seed: 1 });
    c.trade.events.war_machine = Some(of(serde_json::json!({"at": [20, 64, 0], "phase": "awake", "intact": [0], "landed": NOW - 29, "guards_retry_at": NOW + 2_000})));
    c.story = StoryState {
        since: NOW - 2_000,
        planned_from: NOW - 1_500,
        last: Some(NOW - 1_400),
        adapted_at: NOW - 27,
        calm_from: NOW + 1_100,
        quiet_until: NOW + 1_200,
        next: Some(Major { at: NOW + 1_300, kind: MajorKind::Raid, strength: 1.0 }),
        ..Default::default()
    };
    let (a, b) = (ColonistId(1), ColonistId(2));
    c.social = super::social_days::SocialDays {
        couples: vec![super::social_days::Couple { engaged: Some(NOW - 30), ask_after: NOW + 31, next_tender: NOW + 32, ..super::social_days::Couple::new(a, b, 0) }],
        gathering: Some(of(serde_json::json!({"kind": "party", "at": [0, 64, 0], "began": true, "until": NOW + 33}))),
        funerals: vec![super::social_events::Funeral { name: "P9".into(), person: 9, grave: [1, 64, 1], lapses: NOW + 34 }],
        next_ceremony: NOW + 35,
        next_party: NOW + 36,
        brawl: Some(super::social_events::Brawl { a, b, until: NOW + 37, swing: [NOW + 38, NOW + 39], flees: false }),
        next_brawl: NOW + 40,
        ..Default::default()
    };
    c.defences.track([1, 64, 2], super::defences::Device::Trap(super::traps::TrapKind::BlastMine));
    c.defences.track([1, 64, 3], super::defences::Device::Turret(super::turrets::TurretKind::Sentry));
    c.defences.track([1, 64, 4], super::defences::Device::Mortar);
    (c.defences.traps[0].cool_until, c.defences.turrets[0].next_shot, c.defences.mortars[0].next_shot) = (NOW + 28, NOW + 29, NOW + 30);
    c.defences.flights.push(super::mortars::Flight { at: [60, 64, 0], shell: super::mortars::Shell::Blast, lands_at: NOW + 31 });
    c.quest_board.next_offer_at = NOW + 1_400;
    c.quest_board.list.push(super::quests::Quest {
        id: 1,
        kind: super::quests::Kind::Refugee { guest: None },
        state: super::quests::State::Active,
        until: NOW + 1_500,
        seed: 1,
        points: 0,
        asker: None,
        site: None,
        rewards: Vec::new(),
    });
    c.chronicle_add(super::chronicle::What::Built, "a hut", NOW - 26);
    c.comms = super::comms::Comms {
        next_id: 1,
        aid: Some(super::comms::Aid { faction: 1, at: NOW + 610, count: 3, paid: 20.0 }),
        aid_calls: [(1, NOW - 28)].into(),
        proposals: vec![super::comms::Proposal { id: 1, to: 9, deal: super::comms::Deal::Pact, expires: NOW + 620, held: false }],
        pacts: vec![super::comms::Pact { with: 9, name: "Elm".into(), ends: Some(NOW + 630) }],
        payments: Vec::new(),
        deliveries: vec![super::comms::Delivery { at: NOW + 640, goods: [("minecraft:dirt".to_owned(), 1)].into(), told: false, landed: false }],
        flights: vec![super::pod_launcher::Flight { dest: super::pod_launcher::Dest::Faction(1), goods: [("minecraft:dirt".to_owned(), 1)].into(), lands: NOW + 650, held: false }],
    };
    c.endgame.founded = NOW - 3_000;
    c.endgame.startup = Some(super::endgame::Startup { reactor: [0; 3], ready: NOW + 1_400, next_wave: NOW + 1_500, wave: 1, landing: true, seen: NOW - 28 });
    c.endgame.victories.push(super::chronicle::Victory { at: NOW - 29, ..Default::default() });
    c
}

fn wolf() -> AnimalDef {
    AnimalDef { wildness: Some(0.85), ..Default::default() }
}

/// A wolf of settlement 7, half taught, its next lapse half a day off, fed just now.
fn trained() -> AnimalData {
    AnimalData {
        owner: Some(Owner::Colony(7)),
        training: [3, 1, 0, 0],
        food: 0.5,
        fed_at: NOW,
        decay_at: NOW + MC_DAY / 2,
        down_until: NOW + 300,
        next_tame: NOW + 400,
        next_train: NOW + 500,
        loot_until: NOW + 600,
        next_product: vec![NOW + 700, 0],
        ..Default::default()
    }
}

#[test]
fn every_saved_stamp_waits_or_is_history() {
    let c = full();
    let before = stamps_of(&c);
    let after = stamps_of(&paused(c));
    let (mut stood, mut moved) = (BTreeSet::new(), BTreeSet::new());
    for (path, was) in &before {
        let is = after.get(path).cloned().unwrap_or_default();
        if is == was.iter().map(|t| t + PAUSE).collect::<Vec<_>>() {
            moved.insert(path.as_str());
        } else {
            stood.insert(path.as_str());
        }
    }
    assert_eq!(stood, HISTORY.iter().copied().collect(), "shift a stamp that ran on in `timing.rs`, or list it as history");
    // The save above really holds what the settlement waits with.
    for path in [
        "corpses[].died",
        "memorials[].died",
        "burials[].body.died",
        "bagged[].corpse.last",
        "risen[].corpse.died",
        "escape_repairs[].since",
        "escape_repairs[].paused_at",
        "modules.decor.asks[].expires",
        "modules.decor.next_ask[]",
        "modules.board.items[].closed",
        "heating.coolers[][]",
        "research.last_unit",
        "leads[].since",
        "leads[].arrived",
        "leads[].waiting",
        "leads[].still[]",
        "leads[].halt[]",
        "leads[].walk.next",
        "machine_runs[].since",
        "wood.asked_inside",
        "wood.asked_outside",
        "mining.asked_at",
        "pets.stray_rolled",
        "pets.parrot_warned",
        "freezer.complaint",
        "ledger.boxes[].complained",
        "colonists[].memory.recent[].time",
        "ledger.boxes[].roof_checked",
        "herd[].data.decay_at",
        "colonists[].joined",
        "colonists[].hand.stamp",
        "colonists[].inspiration.until",
        "colonists[].tonics.doses[].until",
        "colonists[].tonics.habits[].last",
        "colonists[].tonics.overdose.until",
        "colonists[].tonics.seen",
        "kidnapped[].colonist.tonics.habits[].last",
        "casks[].ready",
        "kidnapped[].colonist.child_until",
        "infected[].colonist.bitten",
        "raids.active.started",
        "raids.active.charge_at",
        "raids.active.siege.next",
        "raids.active.landing.at",
        "colonists[].utility.ward.since",
        "smoke[].until",
        "raid_ai.fates.downed[].stunned",
        "raid_ai.frenzied[].until",
        "raid_ai.rockets.raid",
        "raid_ai.rockets.list[].aim.fire_at",
        "story.since",
        "story.planned_from",
        "story.last",
        "story.adapted_at",
        "story.calm_from",
        "story.quiet_until",
        "story.next.at",
        "social.couples[].engaged",
        "social.couples[].ask_after",
        "social.couples[].next_tender",
        "social.gathering.until",
        "social.funerals[].lapses",
        "social.next_ceremony",
        "social.next_party",
        "social.brawl.until",
        "social.brawl.swing[]",
        "social.next_brawl",
        "defences.traps[].cool_until",
        "defences.turrets[].next_shot",
        "defences.mortars[].next_shot",
        "defences.flights[].lands_at",
        "comms.aid.at",
        "comms.aid_calls[]",
        "comms.proposals[].expires",
        "comms.pacts[].ends",
        "comms.deliveries[].at",
        "comms.flights[].lands",
        "quest_board.next_offer_at",
        "quest_board.list[].until",
        "trade.events.ash.until",
        "trade.events.ash.last",
        "trade.events.hums[].until",
        "trade.events.storms[].until",
        "trade.events.storms[].next",
        "trade.events.war_machine.landed",
        "trade.events.war_machine.guards_retry_at",
        "endgame.founded",
        "endgame.startup.ready",
        "endgame.startup.next_wave",
        "endgame.startup.seen",
        "shocked[].until",
        "shocked[].adapted_until",
    ] {
        assert!(moved.contains(path), "{path} is not in {moved:#?}");
    }
}

#[test]
fn a_carriers_duty_and_a_game_wait_too() {
    let mut c = camp();
    let cot = [0, 64, 0];
    let duties = [
        Duty::Talk { prisoner: ColonistId(1), since: NOW - 5 },
        Duty::Feed { prisoner: ColonistId(1), item: None, since: NOW - 5 },
        Duty::Rescue { guest: 1, since: NOW - 5 },
        Duty::Tame { guest: 1, since: NOW - 5 },
        Duty::Out { cot, since: NOW - 5 },
        Duty::Carry { target: 1, kind: super::prison::Kind::Raider, cot, picked: false, since: NOW - 5, next_try: NOW + 9 },
    ];
    for duty in duties {
        c.colonists[0].duty = Some(duty);
        c.clock = Default::default();
        c.set_running(false, NOW);
        c.set_running(true, NOW + PAUSE);
        let mut duty = c.colonists[0].duty.clone().unwrap();
        let carry = matches!(duty, Duty::Carry { .. });
        let stamps: Vec<u64> = duty.stamps().map(|t| *t).collect();
        assert_eq!(stamps, if carry { vec![NOW + PAUSE - 5, NOW + PAUSE + 9] } else { vec![NOW + PAUSE - 5] });
    }
}

#[test]
fn couples_marry_by_the_days_the_settlement_lived() {
    let mut c = camp();
    let day = NOW / MC_DAY;
    c.social.couples.push(super::social_days::Couple::new(ColonistId(1), ColonistId(2), day));
    c.set_running(false, NOW);
    for t in 1..=(PAUSE / 20) {
        c.tick_paused(NOW + t * 20);
    }
    assert_eq!(c.social.couples[0].since, day + PAUSE / MC_DAY, "short steps add up to whole days");
}

// ---- Animals

#[test]
fn an_animal_unloaded_through_the_pause_keeps_its_training_and_is_not_starved() {
    let mut c = camp();
    c.herd.push(HerdAnimal { uuid: 8, kind: "minecraft:wolf".into(), data: trained(), ..Default::default() });
    // What its entity saved when its chunk was unloaded, and nothing touched since.
    let mut away: AnimalData = serde_json::from_str(&serde_json::to_string(&trained()).unwrap()).unwrap();
    let c = paused(c);
    let now = NOW + PAUSE;

    let mut stale = away.clone();
    train::decay(&mut stale, &wolf(), now);
    assert!(stale.training != away.training, "without the checkpoint it forgets");

    away.thaw(c.clock.frozen);
    assert_eq!(away, c.herd[0].data, "the entity and the herd's row agree");
    assert_eq!((away.fed_at, away.decay_at, away.down_until), (now, now + MC_DAY / 2, now + 300));
    assert_eq!((away.next_tame, away.next_train, away.loot_until), (now + 400, now + 500, now + 600));
    assert_eq!(away.next_product, [now + 700, 0], "0 still means never");
    let taught = away.training;
    assert!(!train::decay(&mut away, &wolf(), now) && away.training == taught);
    assert_eq!(now.saturating_sub(away.fed_at), 0, "no hunger to catch up with");

    // Read again, or loaded in a settlement that runs on: nothing more moves.
    let once = away.clone();
    away.thaw(c.clock.frozen);
    assert_eq!(away, once);
}

#[test]
fn an_animal_catches_up_over_several_pauses_and_across_loading() {
    let mut a = trained();
    a.thaw(100);
    a.thaw(100);
    a.thaw(PAUSE);
    assert_eq!((a.fed_at, a.frozen_seen), (NOW + PAUSE, PAUSE));
    // A settlement founded anew under the same number has stood still for less.
    a.thaw(0);
    assert_eq!((a.fed_at, a.frozen_seen), (NOW + PAUSE, 0));
}

#[test]
fn a_dead_animals_body_waits_with_its_settlement() {
    let mut a = AnimalData { corpse: Some(super::animals::CorpseState { died: NOW - 50, last: NOW, ..Default::default() }), ..trained() };
    a.thaw(PAUSE);
    let body = a.corpse.unwrap();
    assert_eq!((body.died, body.last), (NOW + PAUSE - 50, NOW + PAUSE));
}

#[test]
fn an_animal_saved_before_pauses_loads_and_saves_as_it_was() {
    let old = r#"{"fed_at":5}"#;
    let a: AnimalData = serde_json::from_str(old).unwrap();
    assert_eq!((a.fed_at, a.frozen_seen), (5, 0));
    assert!(!serde_json::to_string(&a).unwrap().contains("frozen_seen"));
}

// ---- Hives

#[test]
fn an_unloaded_hive_neither_spawns_nor_spreads_for_the_pause() {
    let fresh = hive::new_hive(NOW, 1, (7, 0));
    let mut h = fresh;
    hive::thaw(&mut h, (7, PAUSE));
    assert_eq!((h.next_insect, h.next_spread, h.next_jelly), (fresh.next_insect + PAUSE, fresh.next_spread + PAUSE, fresh.next_jelly + PAUSE));
    assert!(!hive::due(h.next_insect, NOW + PAUSE) && hive::due(fresh.next_insect, NOW + PAUSE));
    let once = h;
    hive::thaw(&mut h, (7, PAUSE));
    assert_eq!(h, once, "only once");
}

#[test]
fn a_hive_waits_only_with_the_settlement_it_stands_on() {
    let mut wild = hive::new_hive(NOW, 1, (0, 0));
    let clocks = wild.next_insect;
    hive::thaw(&mut wild, (7, PAUSE));
    assert_eq!((wild.next_insect, wild.held), (clocks, Some((7, PAUSE))), "claimed after the pause");
    hive::thaw(&mut wild, (0, 0));
    assert_eq!(wild.next_insect, clocks, "and lost again");
    // One saved before settlements could stand still.
    let mut old = Hive { held: None, ..hive::new_hive(NOW, 1, (0, 0)) };
    hive::thaw(&mut old, (7, 40));
    assert_eq!((old.next_insect, old.held), (clocks + 40, Some((7, 40))));
}

// ---- Bodies

#[test]
fn an_unburied_body_does_not_rise_early_and_its_memorial_still_finds_it() {
    let mut c = camp();
    c.rt.rules.undead_rise = true;
    c.rt.rules.undead_rise_after_hours = 24;
    let id = c.died(c.colonists[0].id, "minecraft:zombie", [1, 64, 1], NOW - 1_000).unwrap();
    c.corpses[0].placed = true;
    let rules = c.rt.rules.clone();
    let mut c = paused(c);
    c.rt.rules = rules;
    let now = NOW + PAUSE;
    let body = c.corpses.iter().find(|b| b.id == id).unwrap();
    assert_eq!(body.died, now - 1_000);
    assert!(c.memorials.iter().any(|m| m.name == body.name && m.died == body.died));
    assert!(mobs::risen::candidates(&c, now, false).is_empty(), "dead for one hour of the settlement's life");
    assert_eq!(mobs::risen::candidates(&c, now + 23_000, false), [id], "and due a day after the death");
}

// ---- The raid

#[test]
fn a_raids_bar_keeps_its_name_through_pauses() {
    let mut c = camp();
    c.raids.active = Some(raids::Active { started: NOW - 200, ..Default::default() });
    let c = paused(paused_again(c));
    let raid = c.raids.active.as_ref().unwrap();
    assert!(raid.started > NOW);
    assert_eq!(raid.bar_id(), NOW - 200);
    let old: raids::Active = serde_json::from_str(r#"{"started":77}"#).unwrap();
    assert_eq!(old.bar_id(), 77, "a raid from an older save");
    assert!(!serde_json::to_string(&old).unwrap().contains("\"bar\""));
}

/// A first, shorter pause that ends at `NOW`.
fn paused_again(mut c: Camp) -> Camp {
    c.set_running(false, NOW - 100);
    c.set_running(true, NOW);
    c.clock = Default::default();
    c
}
