use super::*;
const GREATBOW: &str = "foundry_settlements:greatbow";

const SPEAR: &str = "foundry_settlements:steel_spear";
const SHORT_BOW: &str = "foundry_settlements:short_bow";
const ARROW: &str = "minecraft:arrow";

fn tag_as_preferred(m: &mut Mock, item: &str) {
    m.tagged
        .insert((item.to_owned(), camp::GUARD_WEAPONS.to_owned()));
}

fn one(hired: Work) -> (Mock, Camp) {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    camp.colonists[0].hired = Some(hired);
    camp.rt.stockpiles = vec![STOCK];
    super::bow_data_tests::arm(&mut m, &super::bow_data_tests::SHIPPED_BOWS);
    (m, camp)
}

fn holds(m: &Mock, id: ColonistId, item: &str) -> bool {
    m.equipment(id)
        .get(&Slot::MainHand)
        .is_some_and(|held| held == item)
}

#[test]
fn a_guard_takes_the_spear_over_a_slightly_better_sword() {
    let (mut m, mut camp) = one(Work::Guard);
    let guard = camp.colonists[0].id;
    m.melee_ranks.insert(SPEAR.into(), 3);
    tag_as_preferred(&mut m, SPEAR);
    stock(&mut m, SPEAR, 1);
    stock(&mut m, "minecraft:iron_sword", 1);
    assert!(run(&mut camp, &mut m, 2000, |_, m| holds(m, guard, SPEAR)));
}

#[test]
fn preference_does_not_beat_a_weapon_far_better() {
    let mut m = Mock::default();
    m.melee_ranks.insert(SPEAR.into(), 4);
    tag_as_preferred(&mut m, SPEAR);
    assert!(camp::melee_rank(&m, SPEAR) > camp::melee_rank(&m, "minecraft:iron_sword"));
    assert!(camp::melee_rank(&m, SPEAR) < camp::melee_rank(&m, "minecraft:netherite_sword"));
}

#[test]
fn the_smith_makes_the_preferred_weapon_of_two() {
    let (mut m, mut camp) = one(Work::Guard);
    camp.research.grant("Metallurgy");
    camp.rt.tables.push([0, 64, 1]);
    for (output, rank) in [("test:blade", 4), (SPEAR, 3)] {
        m.melee_ranks.insert(output.into(), rank);
        m.melee_recipes.push(Recipe {
            inputs: vec![("test:bronze".into(), 1)],
            output: output.into(),
            count: 1,
            execution: None,
        });
    }
    tag_as_preferred(&mut m, SPEAR);
    stock(&mut m, "test:bronze", 1);
    let mut board = Vec::new();
    camp.plan_professions(&m, &mut board);
    assert!(
        board
            .iter()
            .any(|job| matches!(&job.key, JobKey::Craft { item } if item == SPEAR))
    );
    assert!(
        !board
            .iter()
            .any(|job| matches!(&job.key, JobKey::Craft { item } if item == "test:blade"))
    );
}

#[test]
fn every_spear_and_longsword_is_a_preferred_weapon() {
    let tag: serde_json::Value = serde_json::from_str(include_str!(
        "../../../data/foundry_settlements/tags/item/guard_weapons.json"
    ))
    .unwrap();
    let listed: Vec<&str> = tag["values"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|v| v.as_str())
        .collect();
    let items = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("data/foundry_settlements/sunrise/item");
    let mut found = 0;
    for entry in std::fs::read_dir(items).unwrap() {
        let name = entry.unwrap().file_name().into_string().unwrap();
        let Some(name) = name.strip_suffix(".json") else {
            continue;
        };
        if name.ends_with("_spear") || name.ends_with("_longsword") {
            found += 1;
            assert!(
                listed.contains(&format!("foundry_settlements:{name}").as_str()),
                "{name}"
            );
        }
    }
    assert!(found >= 10, "{found}");
}

#[test]
fn a_hunter_with_a_sword_still_takes_a_foundry_bow_from_stock() {
    let (mut m, mut camp) = one(Work::Hunt);
    let hunter = camp.colonists[0].id;
    m.equipment
        .entry(hunter)
        .or_default()
        .insert(Slot::MainHand, "minecraft:iron_sword".into());
    stock(&mut m, SHORT_BOW, 1);
    stock(&mut m, ARROW, 8);
    assert!(run(&mut camp, &mut m, 2000, |_, m| holds(
        m, hunter, SHORT_BOW
    )));
}

fn fletcher_world() -> (Mock, Camp) {
    let (mut m, mut camp) = one(Work::Hunt);
    camp.workplaces.push(Workplace {
        id: 1,
        work: Work::Craft,
        tier: 1,
        origin: [0, 64, 4],
        rot: 0,
        station: [0, 64, 4],
        upgrading: None,
        style: None,
        building: "fletcher".into(),
    });
    for (bow, inputs) in [
        (
            SHORT_BOW,
            vec![("minecraft:leather", 2), ("minecraft:string", 3)],
        ),
        (GREATBOW, vec![("minecraft:iron_block", 2)]),
    ] {
        m.making.push(craft_permission::Candidate {
            recipe: Recipe {
                inputs: inputs.into_iter().map(|(i, n)| (i.to_owned(), n)).collect(),
                output: bow.into(),
                count: 1,
                execution: None,
            },
            station: craft_permission::Station::Table,
        });
    }
    stock(&mut m, "minecraft:leather", 2);
    stock(&mut m, "minecraft:string", 3);
    (m, camp)
}

fn planned(camp: &mut Camp, m: &Mock) -> Vec<String> {
    camp.drop_idle_direct(|_| true);
    let mut board = Vec::new();
    camp.plan_fletching(m);
    camp.plan_direct_crafts(m, &mut board);
    board
        .into_iter()
        .filter_map(|job| match job.key {
            JobKey::Make { item } => Some(item),
            _ => None,
        })
        .collect()
}

#[test]
fn the_fletcher_makes_the_strongest_bow_the_stock_allows() {
    let (mut m, mut camp) = fletcher_world();
    assert_eq!(planned(&mut camp, &m), [SHORT_BOW]);
    stock(&mut m, "minecraft:iron_block", 2);
    assert_eq!(planned(&mut camp, &m), [GREATBOW]);
}

#[test]
fn no_bow_is_made_without_a_hut_a_need_or_a_yes() {
    let (mut m, mut camp) = fletcher_world();
    camp.answer_craft(SHORT_BOW, Some(craft_permission::Answer::Refused));
    assert!(planned(&mut camp, &m).is_empty());
    camp.answer_craft(SHORT_BOW, None);
    stock(&mut m, SHORT_BOW, 1);
    assert!(planned(&mut camp, &m).is_empty());
    m.containers.get_mut(&STOCK).unwrap().remove(SHORT_BOW);
    camp.colonists[0].hired = Some(Work::Farm);
    assert!(planned(&mut camp, &m).is_empty());
    camp.colonists[0].hired = Some(Work::Hunt);
    camp.workplaces.clear();
    assert!(planned(&mut camp, &m).is_empty());
}

#[test]
fn a_crafter_makes_the_bow_and_the_hunter_takes_it_up() {
    let (mut m, mut camp) = fletcher_world();
    let hunter = camp.colonists[0].id;
    let crafter = camp.recruit(200, "Fletch", 0).unwrap();
    m.pos.insert(crafter, [1.0, 64.0, 0.0]);
    camp.colonists[1].hired = Some(Work::Craft);
    stock(&mut m, ARROW, 8);
    assert!(run(&mut camp, &mut m, 6000, |_, m| holds(
        m, hunter, SHORT_BOW
    )));
}
