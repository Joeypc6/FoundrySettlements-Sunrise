//! #347: loadout rules are saved, edited and restocked from the colony's chests.

use super::*;
use crate::core::body::HERBAL_MEDICINE;
use crate::core::jobs::Action;
use crate::core::loadout::{Loadout, LoadoutAct, Loadouts, TORCH};

fn miner(m: &mut Mock) -> (Camp, ColonistId) {
    let mut camp = camp_with(1, m);
    camp.colonists[0].hired = Some(Work::Mine);
    camp.colonists[0].priorities.set(Work::Doctor, 3);
    camp.rt.stockpiles = vec![STOCK];
    let id = camp.colonists[0].id;
    (camp, id)
}

fn takes(camp: &mut Camp, m: &Mock) -> Option<(String, u32)> {
    let task = camp.plan_loadout_restock(0, m, 0)?;
    camp.rt.reserved.clear();
    task.stages.iter().find_map(|s| match &s.action {
        Action::Take { item, count, .. } => Some((item.clone(), *count)),
        _ => None,
    })
}

#[test]
fn rules_are_edited_per_colonist_and_per_work_and_saved() {
    let mut m = Mock::default();
    let (mut camp, id) = miner(&mut m);
    assert_eq!(camp.loadout_of(0), Loadout::built_in(Some(Work::Mine)));
    assert!(camp.edit_loadout(id, LoadoutAct::Meals, true));
    assert_eq!(camp.loadout_of(0).meals, 2);
    camp.edit_loadout(id, LoadoutAct::SaveDefault, false);
    assert!(camp.loadouts.own.is_empty());
    assert_eq!(camp.default_loadout(Some(Work::Mine)).meals, 2);
    camp.edit_loadout(id, LoadoutAct::Torches, false);
    assert_eq!(camp.loadout_of(0).torch_stacks, 3);
    let saved: Loadouts =
        serde_json::from_str(&serde_json::to_string(&camp.loadouts).unwrap()).unwrap();
    assert_eq!(saved, camp.loadouts);
    camp.edit_loadout(id, LoadoutAct::Reset, false);
    camp.edit_loadout(id, LoadoutAct::ResetDefault, false);
    assert_eq!(camp.loadouts, Loadouts::default());
}

#[test]
fn restocks_tool_medicine_and_torches_up_to_the_rule() {
    let mut m = Mock::default();
    let (mut camp, id) = miner(&mut m);
    stock(&mut m, "minecraft:stone_pickaxe", 1);
    stock(&mut m, TORCH, 200);
    stock(&mut m, HERBAL_MEDICINE, 5);
    assert_eq!(
        takes(&mut camp, &m),
        Some(("minecraft:stone_pickaxe".to_owned(), 1))
    );
    add(m.cargo.entry(id).or_default(), "minecraft:stone_pickaxe", 1);
    assert_eq!(takes(&mut camp, &m), Some((TORCH.to_owned(), 64)));
    add(m.cargo.entry(id).or_default(), TORCH, 128);
    assert_eq!(takes(&mut camp, &m), None);
    camp.edit_loadout(id, LoadoutAct::Medicine, false);
    assert_eq!(takes(&mut camp, &m), Some((HERBAL_MEDICINE.to_owned(), 2)));
}

#[test]
fn only_what_the_rule_keeps_stays_in_the_pack() {
    let mut m = Mock::default();
    let (mut camp, id) = miner(&mut m);
    let mut cargo = Counts::from([(TORCH.to_owned(), 150), ("minecraft:bread".to_owned(), 5)]);
    camp.keep_loadout(0, &m, &mut cargo);
    assert_eq!((cargo[TORCH], cargo["minecraft:bread"]), (22, 2));
    camp.edit_loadout(id, LoadoutAct::Meals, false);
    let mut cargo = Counts::from([("minecraft:bread".to_owned(), 5)]);
    camp.keep_loadout(0, &m, &mut cargo);
    assert_eq!(cargo["minecraft:bread"], 1);
}
