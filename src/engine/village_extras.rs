//! VILLAGES V7: world datapack for `villages.vanilla` and Foundry advancement grants.

use super::state;
use crate::core::camp::VillageAdvancement;
use crate::core::permissions::Action;
use crate::core::village_rules::Mode;
use crate::tr;
use mod_api::*;
use std::collections::BTreeSet;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::Mutex;

const PACK_DIR_NAME: &str = "foundry_vanilla_villages";

const VANILLA_PACK_MCMETA: &str = r#"{
  "pack": {
    "description": "Foundry Settlements: vanilla villages",
    "min_format": 121,
    "max_format": 121
  }
}
"#;

const VANILLA_VILLAGES_JSON: &str = r#"{
  "structures": [
    { "structure": "minecraft:village_plains", "weight": 1 },
    { "structure": "minecraft:village_desert", "weight": 1 },
    { "structure": "minecraft:village_savanna", "weight": 1 },
    { "structure": "minecraft:village_snowy", "weight": 1 },
    { "structure": "minecraft:village_taiga", "weight": 1 }
  ],
  "placement": {
    "type": "minecraft:random_spread",
    "salt": 10387312,
    "spacing": 34,
    "separation": 8
  }
}
"#;

static LAST_MODE: AtomicU8 = AtomicU8::new(0);

fn last_mode() -> Mode {
    match LAST_MODE.load(Ordering::Relaxed) {
        1 => Mode::Removed,
        2 => Mode::Vanilla,
        _ => Mode::Unknown,
    }
}

fn set_last_mode(mode: Mode) {
    LAST_MODE.store(mode as u8, Ordering::Relaxed);
}

/// Awards the game refused because the player could not be changed just then (dead, or suspended in
/// another action): tried again next tick.
static REFUSED: Mutex<Vec<(u128, Identifier)>> = Mutex::new(Vec::new());

pub fn reset() {
    set_last_mode(Mode::Unknown);
    REFUSED.lock().unwrap_or_else(|e| e.into_inner()).clear();
}

pub fn tick(host: &mut dyn ServerHost) {
    sync_datapack(host);
}

fn pack_dir(world_dir: &Path) -> PathBuf {
    world_dir.join("datapacks").join(PACK_DIR_NAME)
}

fn write_vanilla_pack(world_dir: &Path) -> io::Result<()> {
    let root = pack_dir(world_dir);
    let set_dir = root.join("data").join("minecraft").join("worldgen").join("structure_set");
    std::fs::create_dir_all(&set_dir)?;
    std::fs::write(root.join("pack.mcmeta"), VANILLA_PACK_MCMETA)?;
    std::fs::write(set_dir.join("villages.json"), VANILLA_VILLAGES_JSON)?;
    Ok(())
}

fn remove_vanilla_pack(world_dir: &Path) -> io::Result<()> {
    let root = pack_dir(world_dir);
    match std::fs::remove_dir_all(&root) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e),
    }
}

fn tell_ops(host: &mut dyn ServerHost, text: Text) {
    for p in host.players().server_players() {
        if p.permission_level(&*host).unwrap_or(0) >= 2 {
            let _ = p.tell(host, text.clone());
        }
    }
}

fn revert_vanilla_rule(to: bool) {
    state::with_state(|s| {
        s.rules.villages_vanilla = to;
        s.dirty = true;
    });
}

fn sync_datapack(host: &mut dyn ServerHost) {
    let mode = super::villages::mode();
    if mode == Mode::Unknown {
        return;
    }
    let prev = last_mode();
    if prev == mode {
        return;
    }
    let notify = prev != Mode::Unknown;
    let Some(world_dir) = host.world_dir() else {
        if notify {
            let revert_to = prev == Mode::Vanilla;
            revert_vanilla_rule(revert_to);
            tell_ops(host, tr!("message.foundry_settlements.villages_pack_failed", "Could not write the world data pack: %s", "no world directory"));
        } else {
            set_last_mode(mode);
        }
        return;
    };
    let result = match mode {
        Mode::Vanilla => {
            if !notify && pack_dir(&world_dir).exists() {
                Ok(())
            } else {
                write_vanilla_pack(&world_dir)
            }
        }
        Mode::Removed => remove_vanilla_pack(&world_dir),
        Mode::Unknown => return,
    };
    match result {
        Ok(()) => {
            set_last_mode(mode);
            if notify {
                let msg = match mode {
                    Mode::Vanilla => tr!("message.foundry_settlements.villages_vanilla_on", "Vanilla villages are on. Reopen the world; only new chunks get villages."),
                    Mode::Removed => tr!("message.foundry_settlements.villages_vanilla_off", "Vanilla villages are off. Reopen the world to apply it to new chunks."),
                    Mode::Unknown => return,
                };
                tell_ops(host, msg);
            }
        }
        Err(e) => {
            log::warn!("Foundry Settlements: world data pack sync failed: {e}");
            let revert_to = match prev {
                Mode::Vanilla => true,
                Mode::Removed => false,
                Mode::Unknown => mode != Mode::Vanilla,
            };
            revert_vanilla_rule(revert_to);
            set_last_mode(if revert_to { Mode::Vanilla } else { Mode::Removed });
            tell_ops(host, tr!("message.foundry_settlements.villages_pack_failed", "Could not write the world data pack: %s", e));
        }
    }
}

fn advancement_id(adv: VillageAdvancement) -> &'static str {
    match adv {
        VillageAdvancement::HeroOfTheVillage => "minecraft:adventure/hero_of_the_village",
        VillageAdvancement::Trade => "minecraft:adventure/trade",
    }
}

fn advancement_identifier(adv: VillageAdvancement) -> Option<Identifier> {
    Identifier::parse(advancement_id(adv)).ok()
}

fn plan_advancement_grants(pending: Vec<(Vec<u128>, VillageAdvancement)>) -> Vec<(u128, Identifier)> {
    let mut seen: BTreeSet<(u128, &'static str)> = BTreeSet::new();
    let mut grants = Vec::new();
    for (members, adv) in pending {
        let id_str = advancement_id(adv);
        let Some(id) = advancement_identifier(adv) else {
            log::warn!("Foundry Settlements: invalid advancement id `{id_str}`");
            continue;
        };
        for uuid in members {
            if seen.insert((uuid, id_str)) {
                grants.push((uuid, id.clone()));
            }
        }
    }
    grants
}

/// Runs at the end of the server tick: inside the level's tick the players can't be given advancements.
pub fn grant_advancements(host: &mut dyn ServerHost) {
    let pending: Vec<(Vec<u128>, VillageAdvancement)> = state::with_state(|s| {
        let mut out = Vec::new();
        for camp in &mut s.camps {
            if camp.rt.advancements.is_empty() {
                continue;
            }
            let members = camp.permissions.who_can(camp.owner, Action::ReceiveMessages);
            for adv in camp.rt.advancements.drain(..) {
                out.push((members.clone(), adv));
            }
        }
        out
    });
    let mut grants = std::mem::take(&mut *REFUSED.lock().unwrap_or_else(|e| e.into_inner()));
    for grant in plan_advancement_grants(pending) {
        if !grants.contains(&grant) {
            grants.push(grant);
        }
    }
    for (uuid, id) in grants {
        let Some(player) = host.player(uuid) else { continue };
        match player.award_advancement(host, &id, None) {
            Ok(_) => {}
            Err(AdvancementError::PlayerUnavailable) => REFUSED.lock().unwrap_or_else(|e| e.into_inner()).push((uuid, id)),
            Err(err) => log::warn!("Foundry Settlements: awarding `{id}` to {uuid:032x} failed: {err}"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vanilla_villages_json_lists_five_villages_with_vanilla_placement() {
        let set: serde_json::Value = serde_json::from_str(VANILLA_VILLAGES_JSON).unwrap();
        let structures = set["structures"].as_array().unwrap();
        assert_eq!(structures.len(), 5);
        let ids: BTreeSet<&str> = structures.iter().map(|s| s["structure"].as_str().unwrap()).collect();
        assert_eq!(
            ids,
            BTreeSet::from(["minecraft:village_plains", "minecraft:village_desert", "minecraft:village_savanna", "minecraft:village_snowy", "minecraft:village_taiga"])
        );
        for s in structures {
            assert_eq!(s["weight"], serde_json::json!(1));
        }
        assert_eq!(
            set["placement"],
            serde_json::json!({ "type": "minecraft:random_spread", "salt": 10387312, "spacing": 34, "separation": 8 })
        );
    }

    #[test]
    fn vanilla_pack_mcmeta_matches_game_format() {
        let meta: serde_json::Value = serde_json::from_str(VANILLA_PACK_MCMETA).unwrap();
        assert_eq!((&meta["pack"]["min_format"], &meta["pack"]["max_format"]), (&serde_json::json!(121), &serde_json::json!(121)));
    }

    #[test]
    fn write_and_remove_vanilla_pack_round_trip() {
        let root = std::env::temp_dir().join(format!("foundry_v7_test_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        write_vanilla_pack(&root).unwrap();
        let pack = pack_dir(&root);
        assert!(pack.join("pack.mcmeta").is_file());
        let json_path = pack.join("data/minecraft/worldgen/structure_set/villages.json");
        assert!(json_path.is_file());
        assert_eq!(std::fs::read_to_string(&json_path).unwrap(), VANILLA_VILLAGES_JSON);
        remove_vanilla_pack(&root).unwrap();
        assert!(!pack.exists());
        // Removing an already-absent pack is a no-op.
        remove_vanilla_pack(&root).unwrap();
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn advancement_identifiers_match_spec() {
        assert_eq!(
            advancement_identifier(VillageAdvancement::HeroOfTheVillage).as_ref().map(Identifier::as_str),
            Some("minecraft:adventure/hero_of_the_village")
        );
        assert_eq!(
            advancement_identifier(VillageAdvancement::Trade).as_ref().map(Identifier::as_str),
            Some("minecraft:adventure/trade")
        );
    }

    #[test]
    fn plan_advancement_grants_deduplicates_per_player_and_advancement() {
        let planned = plan_advancement_grants(vec![
            (vec![1, 2, 1], VillageAdvancement::HeroOfTheVillage),
            (vec![2, 3], VillageAdvancement::HeroOfTheVillage),
            (vec![1], VillageAdvancement::Trade),
        ]);
        let summary: Vec<(u128, &str)> = planned.iter().map(|(u, id)| (*u, id.as_str())).collect();
        assert_eq!(
            summary,
            vec![
                (1, "minecraft:adventure/hero_of_the_village"),
                (2, "minecraft:adventure/hero_of_the_village"),
                (3, "minecraft:adventure/hero_of_the_village"),
                (1, "minecraft:adventure/trade"),
            ]
        );
    }

    #[test]
    fn reset_clears_cached_mode() {
        set_last_mode(Mode::Vanilla);
        assert_eq!(last_mode(), Mode::Vanilla);
        reset();
        assert_eq!(last_mode(), Mode::Unknown);
    }

    #[test]
    fn bell_recipe_loads_and_matches_spec() {
        let recipe: serde_json::Value = serde_json::from_str(include_str!("../../data/foundry_settlements/recipe/bell.json")).unwrap();
        assert_eq!(recipe["type"], serde_json::json!("minecraft:crafting_shaped"));
        assert_eq!(recipe["pattern"], serde_json::json!([" S ", "GGG", "G G"]));
        assert_eq!(recipe["key"]["S"], serde_json::json!("minecraft:stick"));
        assert_eq!(recipe["key"]["G"], serde_json::json!("minecraft:gold_ingot"));
        assert_eq!(recipe["result"]["id"], serde_json::json!("minecraft:bell"));
        assert_eq!(recipe["result"]["count"], serde_json::json!(1));
    }

    #[test]
    fn trade_click_grants_trade_advancement_but_hire_does_not() {
        use crate::core::camp::Camp;
        use crate::core::events::{Guest, Role};
        use crate::core::screens::{self, Click, Screen};
        use crate::core::traders::{Act, Caravan, SILVER, Kind, Offer};
        use crate::core::Work;

        let mut camp = Camp::new(1, "Test", [0, 64, 0]);
        camp.rt.last_tick = Some(100);
        camp.rt.trade.stock.insert(SILVER.to_owned(), 1000);
        camp.trade.caravan = Some(Caravan { sky: false,
            kind: Kind::Bulk,
            name: "Merchant".into(),
            uuid: 10,
            arrived: 0,
            leaves: 24_000,
            purse: 50,
            offers: vec![Offer { item: "minecraft:bread".into(), lot: 1, left: 2 }],
            captives: Vec::new(),
            spot: [0, 64, 0],
            edge: [10, 64, 0],
            departing: false,
            met: true,
            missing: 0,
            faction: 0,
            pack_animals: Vec::new(),
        });
        camp.trade.guests.push(Guest {
            uuid: 42,
            name: "Ada".into(),
            role: Role::Hireable { skill: Work::Farm, level: 2, fee: 5, tavern: false },
            arrived: 0,
            leaves: 24_000,
            caravan: false,
            edge: [10, 64, 0],
            stay_from: None,
            told: true,
            leaving: false,
            missing: 0,
            faction: None,
            going_home: false,
            stripped: false,
            tended: false,
            wild: false,
        });

        screens::apply(&mut camp, Screen::Trade, &Click::Trade(Act::Hire(42)), false);
        assert!(camp.rt.advancements.is_empty(), "Act::Hire must not trigger What a Deal!");

        screens::apply(&mut camp, Screen::Trade, &Click::Trade(Act::Buy(0)), false);
        assert_eq!(camp.rt.advancements, vec![VillageAdvancement::Trade]);

        // A failed trade (out of emeralds) does not push another advancement.
        camp.rt.advancements.clear();
        camp.rt.trade.stock.insert(SILVER.to_owned(), 0);
        screens::apply(&mut camp, Screen::Trade, &Click::Trade(Act::Buy(0)), false);
        assert!(camp.rt.advancements.is_empty());
    }

    #[test]
    fn raid_victory_grants_hero_of_the_village_and_other_endings_do_not() {
        use crate::core::camp::Camp;
        use crate::core::raid_run::{self, Ending};
        use crate::core::raids::{Active, Culture, Phase};
        use crate::core::{BlockView, ColonistId, Counts, Face, Pos, Reason, Vec3, World};

        struct DummyWorld;
        impl World for DummyWorld {
            fn time(&self) -> u64 { 1000 }
            fn is_night(&self) -> bool { false }
            fn colonist_pos(&self, _: ColonistId) -> Option<Vec3> { None }
            fn walk_to(&mut self, _: ColonistId, _: Pos, _: f64) {}
            fn stop(&mut self, _: ColonistId) {}
            fn block(&self, _: Pos) -> BlockView { BlockView::Air }
            fn container(&self, _: Pos) -> Option<Counts> { None }
            fn cargo(&self, _: ColonistId) -> Counts { Counts::new() }
            fn take(&mut self, _: ColonistId, _: Pos, _: Face, _: &str, _: u32) -> Result<u32, Reason> { Err(Reason::NoStation) }
            fn put(&mut self, _: ColonistId, _: Pos, _: Face, _: &str, _: u32) -> Result<u32, Reason> { Err(Reason::NoStation) }
            fn place(&mut self, _: ColonistId, _: Pos, _: &str, _: Option<f32>, _: &[(String, String)]) -> Result<(), Reason> { Err(Reason::NoStation) }
            fn harvest(&mut self, _: ColonistId, _: Pos) -> Result<(), Reason> { Err(Reason::NoStation) }
            fn use_on(&mut self, _: ColonistId, _: Pos, _: &str) -> Result<(), Reason> { Err(Reason::NoStation) }
            fn eat(&mut self, _: ColonistId, _: &str) -> Result<u32, Reason> { Err(Reason::NoFood) }
            fn sleep(&mut self, _: ColonistId, _: Option<Pos>) -> Result<(), Reason> { Ok(()) }
        }

        let make_active = |mercy: bool| Active {
            culture: Culture::Barbarian,
            faction: None,
            started: 0,
            bar: 0,
            nights_left: 3,
            phase: Phase::Raiding,
            amount: 4,
            level: 100,
            diff_mod: 1.0,
            tier: 1,
            beds: 2,
            points: Vec::new(),
            lost: 0,
            dead_raiders: 4,
            mercy,
            initial: 4,
            updated: 0,
            few_said: false,
            ..Active::default()
        };

        let mut w = DummyWorld;
        let mut camp = Camp::new(1, "Test", [0, 64, 0]);
        camp.raids.active = Some(make_active(false));
        raid_run::end(&mut camp, &mut w, Ending::Defeated);
        assert_eq!(camp.rt.advancements, vec![VillageAdvancement::HeroOfTheVillage]);

        for (ending, mercy) in [(Ending::Peaceful, false), (Ending::Mercy, true), (Ending::Nightfall, false)] {
            camp.rt.advancements.clear();
            camp.raids.active = Some(make_active(mercy));
            raid_run::end(&mut camp, &mut w, ending);
            assert!(camp.rt.advancements.is_empty(), "{ending:?} must not grant Hero of the Village");
        }
    }

    #[test]
    fn villages_guide_page_has_five_lines_and_is_listed() {
        assert!(super::super::guide_pages::PAGES.contains(&("villages", 5)));
        let lines = super::super::guide_pages::page("villages");
        // Title + 5 body lines + navigation row.
        assert_eq!(lines.len(), 7);
    }
}
