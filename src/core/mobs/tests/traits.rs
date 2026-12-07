use crate::core::animals::data::AnimalDef;
use crate::core::mobs::traits::{Traits, traits};
use crate::core::mobs::{TAG_HIVE_LOCKED, TAG_RAID, TAG_RISEN, TAG_VISITOR};

fn default_row() -> AnimalDef {
    AnimalDef::default()
}

#[test]
fn hard_bosses_are_never_tameable_downable_or_corpse_even_with_pack_row() {
    let row = default_row();
    for boss in ["minecraft:ender_dragon", "minecraft:wither", "minecraft:warden"] {
        assert_eq!(traits(boss, Some(&row), &[]), Traits::NONE, "{boss}");
    }
}

#[test]
fn players_colonists_and_no_row_mobs_are_all_false() {
    let row = default_row();
    assert_eq!(traits("minecraft:player", Some(&row), &[]), Traits::NONE);
    assert_eq!(traits("foundry_settlements:colonist", Some(&row), &[]), Traits::NONE);
    assert_eq!(traits("minecraft:cod", None, &[]), Traits::NONE);
    assert_eq!(traits("minecraft:bat", None, &[]), Traits::NONE);
}

#[test]
fn bee_allay_and_zombie_villager_respect_row_booleans() {
    let no_body = AnimalDef { downable: Some(false), corpse: Some(false), ..AnimalDef::default() };
    assert_eq!(traits("minecraft:bee", Some(&no_body), &[]), Traits { tameable: true, downable: false, corpse: false });
    assert_eq!(traits("minecraft:allay", Some(&no_body), &[]), Traits { tameable: true, downable: false, corpse: false });

    let zv = AnimalDef { tameable: Some(false), downable: Some(true), corpse: Some(false), ..AnimalDef::default() };
    assert_eq!(traits("minecraft:zombie_villager", Some(&zv), &[]), Traits { tameable: false, downable: true, corpse: false });
}

#[test]
fn zombie_risen_raider_visitor_and_hive_locked_tags() {
    let row = default_row();
    assert_eq!(traits("minecraft:zombie", Some(&row), &[]), Traits { tameable: true, downable: true, corpse: true });
    assert_eq!(traits("minecraft:zombie", Some(&row), &[TAG_RISEN.to_owned()]), Traits::NONE);
    assert_eq!(traits("minecraft:ravager", Some(&row), &[TAG_RAID.to_owned()]), Traits::NONE);
    assert_eq!(
        traits("minecraft:llama", Some(&row), &[TAG_VISITOR.to_owned()]),
        Traits { tameable: false, downable: true, corpse: true }
    );
    assert_eq!(
        traits("minecraft:spider", Some(&row), &[TAG_HIVE_LOCKED.to_owned()]),
        Traits { tameable: false, downable: true, corpse: true }
    );
}
