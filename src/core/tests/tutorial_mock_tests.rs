//! #667: every step of every shipped chapter is open in a new colony and holds after the colony action it asks for.

use super::*;
use crate::core::claims::Claim;
use crate::core::power::{
    CableMaterial, CableSpec, CableThickness, Face, PowerGrid, PowerNode, chunk_of,
};
use crate::core::power_machines::{ConsumerKind, ConsumerState, GeneratorKind, GeneratorState};
use crate::core::tutorial::tutorial_tests::SHIPPED;
use crate::core::tutorial::{Book, Condition, Deed, Entry, Facts, Mods, Progress};

const HUT: Pos = [20, 64, 20];

fn shipped() -> Book {
    let (book, errors) = Book::load(
        SHIPPED
            .iter()
            .map(|(id, json)| ((*id).to_owned(), (*json).to_owned()))
            .collect(),
    );
    assert!(errors.is_empty(), "{errors:?}");
    book
}

/// What the game half reads from the world for the same colony.
fn facts<'a>(camp: &'a Camp, m: &Mock) -> Facts<'a> {
    let mut stock = Counts::new();
    for pos in &camp.rt.stockpiles {
        for (item, n) in m.containers.get(pos).into_iter().flatten() {
            *stock.entry(item.clone()).or_default() += n;
        }
    }
    let worn: Vec<_> = camp
        .colonists
        .iter()
        .filter(|c| c.prisoner.is_none())
        .map(|c| m.equipment(c.id))
        .collect();
    let armed = worn
        .iter()
        .filter(|w| {
            w.get(&Slot::MainHand)
                .is_some_and(|item| is_combat_weapon(item))
        })
        .count() as u32;
    let armoured = worn
        .iter()
        .filter(|w| Slot::ARMOUR.into_iter().any(|slot| w.contains_key(&slot)))
        .count() as u32;
    Facts {
        camp: Some(camp),
        stock,
        armed,
        armoured,
    }
}

fn recruit(camp: &mut Camp, m: &mut Mock) -> ColonistId {
    let k = camp.colonists.len();
    let id = camp.recruit(100 + k as u128, &format!("C{k}"), 0).unwrap();
    m.pos.insert(id, [k as f64, 64.0, 0.0]);
    m.uuid_ids.insert(100 + k as u128, id);
    // No random traits or passions, as in `camp_with`.
    for c in &mut camp.colonists {
        c.traits.clear();
        c.passions = crate::core::passions::Passions::interested_all();
    }
    camp.rt.rules.mood_passion_interested = 0;
    id
}

/// Puts items in a stockpile, laying one out first if there is none.
fn supply(camp: &mut Camp, m: &mut Mock, item: &str, n: u32) {
    if !m.containers.contains_key(&STOCK) {
        m.containers.insert(STOCK, Counts::new());
        camp.add_zone(ZoneKind::Stockpile, [9, 64, 9], [11, 64, 11])
            .unwrap();
    }
    stock(m, item, n);
    replan(camp, m);
}

/// Sends the colony's power grid through one bright tick.
fn power(camp: &mut Camp, lamp: bool, wired: bool) {
    let rules = crate::core::rules::Rules::default();
    let mut grid = PowerGrid::default();
    let (panel, cable, light) = ([0, 65, 0], [1, 65, 0], [2, 65, 0]);
    grid.set_node(
        panel,
        PowerNode::Generator(GeneratorState::new(
            GeneratorKind::SolarPanelUlv,
            Face::East,
        )),
    );
    if wired {
        grid.set_node(
            cable,
            PowerNode::cable(CableSpec::new(
                CableMaterial::Copper,
                CableThickness::X1,
                true,
            )),
        );
    }
    if lamp {
        grid.set_node(
            light,
            PowerNode::Consumer(ConsumerState::new(ConsumerKind::ElectricLight)),
        );
    }
    for pos in [panel, cable, light] {
        grid.on_chunk_load(chunk_of(pos));
    }
    let mut events = Vec::new();
    grid.begin_tick();
    grid.step_generators(|_| (true, false), &rules, &mut events);
    grid.step_consumers(&rules);
    camp.sync_power_with_rules(&grid, &rules);
}

/// Does in the colony what the condition asks for.
fn act(
    condition: &Condition,
    entry: &Entry,
    camp: &mut Camp,
    m: &mut Mock,
    progress: &mut Progress,
) {
    match condition {
        Condition::All { of } => of.iter().for_each(|c| act(c, entry, camp, m, progress)),
        Condition::TownHall {} => camp.hall = Some(CENTER),
        Condition::Colonists { n } => (0..*n).for_each(|_| {
            recruit(camp, m);
        }),
        Condition::Did { action } => {
            progress.note(Deed::Did(*action));
        }
        Condition::Opened { tab } => {
            progress.note(Deed::Tab(tab));
        }
        Condition::Confirmed {} => progress.confirm(std::slice::from_ref(entry)),
        Condition::Zones { kind, .. } => {
            camp.add_zone(ZoneKind::parse(kind).unwrap(), [2, 64, 2], [4, 64, 4])
                .unwrap();
        }
        Condition::Stock { items, n } => supply(camp, m, &items[0], *n),
        Condition::Meals { n } => supply(camp, m, "minecraft:bread", *n),
        Condition::Beds { n } => {
            for i in 0..*n as i32 {
                ordinary_bed(m, [3 + i * 2, 64, -5]);
            }
            replan(camp, m);
        }
        Condition::HospitalBeds { .. } => {
            ordinary_bed(m, [5, 64, -5]);
            for half in [[5, 64, -5], [5, 64, -6]] {
                block(m, half, crate::core::beds::HOSPITAL_BED);
            }
            replan(camp, m);
        }
        Condition::Venues { .. } => {
            block(m, [6, 64, -5], "foundry_settlements:game_of_ur_board");
            replan(camp, m);
        }
        Condition::Buildings { building, .. } => {
            built_hut(
                camp,
                m,
                building,
                crate::core::building::work_of(building).unwrap(),
                HUT,
            );
        }
        Condition::Workers { work, .. } => {
            let work = work
                .as_deref()
                .map_or(Work::Build, |w| Work::parse(w).unwrap());
            // The hospital is locked until its research, which the chapter before this one does.
            if work == Work::Doctor {
                research(camp, m);
                crate::core::research_tree::study(camp, u32::MAX);
            }
            let id = recruit(camp, m);
            built_hut(camp, m, work.name(), work, HUT);
            camp.hire(id, work).unwrap();
        }
        Condition::Orders { kind, .. } => order(camp, m, kind),
        Condition::Researching {} => research(camp, m),
        Condition::Researched { .. } => {
            research(camp, m);
            crate::core::research_tree::study(camp, u32::MAX);
        }
        Condition::Armed { .. } => {
            let id = recruit(camp, m);
            built_hut(camp, m, "guard", Work::Guard, HUT);
            camp.hire(id, Work::Guard).unwrap();
            supply(camp, m, "minecraft:iron_sword", 1);
            assert!(
                run(camp, m, 2000, |_, m| m
                    .equipment(id)
                    .contains_key(&Slot::MainHand)),
                "the guard fetches the sword"
            );
        }
        Condition::Armoured { .. } => {
            let id = recruit(camp, m);
            supply(camp, m, "minecraft:leather_helmet", 1);
            assert!(
                run(camp, m, 2000, |_, m| m
                    .equipment(id)
                    .contains_key(&Slot::Head)),
                "the colonist puts the cap on"
            );
        }
        Condition::Drafted { .. } => {
            let id = recruit(camp, m);
            camp.draft(camp.owner, id, true, false).unwrap();
        }
        Condition::Raids { .. } => camp.raids.begin(crate::core::raids::Active::default()),
        Condition::Prisoners { .. } => {
            camp.add_prisoner(900, "Rex", crate::core::prison::Kind::Raider, [4, 64, 4], 0);
        }
        Condition::Desks { .. } => {
            block(m, [6, 64, -7], "minecraft:lectern");
            replan(camp, m);
        }
        Condition::PowerGeneration { .. } => power(camp, false, false),
        Condition::PowerDemand { .. } | Condition::PoweredMachines { .. } => power(camp, true, true),
        other => panic!("{}: this test cannot reach {other:?}", entry.key),
    }
}

/// Puts a carrot in stock and starts Stamina, as the Start research button does.
fn research(camp: &mut Camp, m: &mut Mock) {
    supply(camp, m, "minecraft:carrot", 1);
    crate::core::research_tree::start(camp, m, "civilian/stamina", 0).unwrap();
}

fn order(camp: &mut Camp, m: &mut Mock, kind: &str) {
    match kind {
        "build" => {
            camp.add_order(blueprint::hut(Work::Cook, 1), HUT, 0, None)
                .unwrap();
        }
        "upgrade" => {
            let hut = built_hut(camp, m, "build", Work::Build, HUT);
            camp.upgrade(hut, None, |_, _, _| None).unwrap();
        }
        "repair" => {
            let hut = built_hut(camp, m, "build", Work::Build, HUT);
            camp.repair(hut, None, |_, _, _| None).unwrap();
        }
        "remove" => {
            let at = [3, 64, 3];
            block(m, at, "minecraft:oak_fence");
            let claim = Claim::of(camp);
            crate::core::build_orders::order_deconstruct(
                camp,
                &claim,
                at,
                "minecraft:oak_fence",
                false,
            )
            .unwrap();
        }
        other => panic!("unknown order kind {other}"),
    }
}

#[test]
fn every_shipped_step_is_open_in_a_new_colony_and_holds_after_the_action() {
    let book = shipped();
    let mods: Mods = book
        .required_mods()
        .into_iter()
        .map(str::to_owned)
        .collect();
    let steps = book.steps(&mods);
    assert_eq!(steps.len(), 45);
    for entry in &steps {
        let done_when = &entry.step.done_when;
        // Each side of an `any` has to work on its own.
        let ways: Vec<&Condition> = match done_when {
            Condition::Any { of } => of.iter().collect(),
            other => vec![other],
        };
        for way in ways {
            let mut m = Mock::default();
            let mut camp = Camp::new(7, "Test", CENTER);
            let mut progress = Progress::default();
            assert!(
                !facts(&camp, &m).met(done_when, &entry.key, &progress),
                "{}: true before {way:?}",
                entry.key
            );
            act(way, entry, &mut camp, &mut m, &mut progress);
            assert!(
                facts(&camp, &m).met(done_when, &entry.key, &progress),
                "{}: still false after {way:?}",
                entry.key
            );
        }
    }
}

#[test]
fn the_ten_chapters_load_in_the_issue_order_and_a_missing_mod_hides_its_step() {
    let book = shipped();
    let ids: Vec<&str> = book
        .chapters
        .iter()
        .map(|c| c.id.trim_start_matches("foundry_settlements:"))
        .collect();
    assert_eq!(
        ids,
        [
            "first_steps",
            "food_beds_stock",
            "jobs",
            "building",
            "research",
            "health_mood",
            "defence",
            "materials_power",
            "wider_world",
            "other_mods"
        ]
    );
    let shown = |mods: &[&str]| {
        let mods: Mods = mods.iter().map(|m| (*m).to_owned()).collect();
        book.visible(&mods)
            .into_iter()
            .filter(|(chapter, _)| chapter.id == "foundry_settlements:other_mods")
            .flat_map(|(_, steps)| steps.into_iter().map(|e| e.step.id.clone()))
            .collect::<Vec<_>>()
    };
    assert!(
        shown(&[]).is_empty(),
        "with none of the mods the chapter is hidden"
    );
    assert_eq!(shown(&["jade"]), ["jade"]);
    assert_eq!(
        shown(&["carryon", "jade", "travelerstitles", "frontier"]),
        ["carryon", "jade", "travelerstitles", "frontier"]
    );
}

#[test]
fn a_study_place_and_a_connected_machine_are_what_tick() {
    let book = shipped();
    let mods = Mods::default();
    let steps = book.steps(&mods);
    let step = |key: &str| steps.iter().find(|e| e.key == format!("foundry_settlements:{key}")).expect("shipped step");
    let holds = |camp: &Camp, m: &Mock, key: &str| {
        let entry = step(key);
        facts(camp, m).met(&entry.step.done_when, &entry.key, &Progress::default())
    };

    let mut m = Mock::default();
    let mut camp = Camp::new(7, "Test", CENTER);
    supply(&mut camp, &mut m, "minecraft:paper", 8);
    assert!(!holds(&camp, &m, "research/desk"), "paper without a lectern");
    block(&mut m, [6, 64, -7], "minecraft:lectern");
    replan(&mut camp, &mut m);
    assert!(holds(&camp, &m, "research/desk"));

    power(&mut camp, true, false);
    assert!(!holds(&camp, &m, "materials_power/machine"), "a lamp with no cable to it");
    power(&mut camp, true, true);
    assert!(holds(&camp, &m, "materials_power/machine"));
}

#[test]
fn what_the_deconstruct_step_names_can_be_ordered() {
    use crate::core::build_menu::{Category, catalogue};
    let lang: serde_json::Value = serde_json::from_str(include_str!("../../../assets/foundry_settlements/lang/en_us.json")).expect("lang");
    let text = lang["tutorial.foundry_settlements.building.deconstruct.text"].as_str().expect("text").to_lowercase();
    let camp = Camp::new(7, "Test", CENTER);
    let offered = catalogue(&camp, |_| false).into_iter().filter(|e| e.palette_pickable() && e.locked.is_none() && e.category == Category::Defence);
    let named: Vec<_> = offered.filter(|e| e.id.rsplit(':').next().is_some_and(|block| text.contains(&block.replace('_', " ")))).collect();
    assert_eq!(named.len(), 1, "{text}");
}
