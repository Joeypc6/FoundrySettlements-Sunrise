//! #157: a mod's mob gets the effects its vanilla counterpart gets, through the same code.

use crate::core::animals::data::{self, AnimalDef};
use crate::core::animals::describe;
use crate::core::animals::ui_tab::named_kind;
use crate::core::filth::Kind;
use crate::core::filth_sources::{
    SpeciesTraits, animal_rate, combat_bleeds, death_filth, mod_species, note_species,
};
use crate::core::hall;
use crate::core::health::{BIRD, FISH, GOLEM, HUMANOID, INSECT, QUADRUPED, SLIME};
use crate::core::jobs::{Detail, Job, JobKey};
use crate::core::mobs::predator::warning;
use crate::core::ui::build::counted_kind;
use crate::core::ui::view::Txt;

fn traits(body: &str) -> SpeciesTraits<'_> {
    SpeciesTraits {
        body,
        flesh_group: true,
        skeleton: false,
        arthropod: false,
        mechanical: false,
        pen: false,
        body_size: 1.0,
    }
}

fn translate(key: &str) -> Option<String> {
    match key {
        "entity.testmod.beast" => Some("Tier".into()),
        "job.foundry_settlements.animal_slaughter" => Some("%s schlachten".into()),
        "message.foundry_settlements.mobs_predator_hunt" => Some("%s jagt".into()),
        _ => None,
    }
}

#[test]
fn a_mod_mob_is_cared_for_whether_listed_tagged_or_neither() {
    let care = |mapped: Option<AnimalDef>, kind: &str, monster: bool| {
        mapped.or_else(|| data::unlisted(kind, monster, !monster, false))
    };
    let listed = data::decode(&serde_json::json!({ "wildness": 0.2 }));
    assert_eq!(
        care(listed, "testmod:beast", false).map(|d| d.wildness()),
        Some(0.2)
    );
    let tagged = data::decode(&serde_json::json!({}));
    assert_eq!(
        care(tagged.clone(), "testmod:ghoul", true),
        tagged,
        "a tag entry is not overridden"
    );
    let beast = care(None, "testmod:beast", false).expect("an unlisted mod animal");
    assert!(
        beast.downable() && beast.corpse() && beast.tameable() && !beast.tame_only_when_downed()
    );
    let ghoul = care(None, "testmod:ghoul", true).expect("an unlisted mod monster");
    assert!(
        ghoul.downable() && ghoul.corpse() && ghoul.tameable() && ghoul.tame_only_when_downed()
    );
    assert!(data::is_hostile(true, Some(&ghoul)));
    assert_eq!((beast.hunger(), ghoul.hunger()), (0.0, 0.0), "another mod's pets never starve by our rules");
}

#[test]
fn vanilla_excluded_and_non_animal_kinds_get_no_default() {
    for kind in [
        "minecraft:enderman",
        "minecraft:cow",
        "foundry_settlements:turned",
        "cow",
    ] {
        assert_eq!(data::unlisted(kind, true, true, false), None, "{kind}");
    }
    assert_eq!(data::unlisted("testmod:boss", true, false, true), None);
    assert_eq!(data::unlisted("testmod:orb", false, false, false), None);
}

#[test]
fn a_mod_mob_bleeds_like_its_vanilla_counterpart() {
    note_species("testmod:bleeder", mod_species(traits(QUADRUPED)));
    note_species("testmod:raging", mod_species(traits(HUMANOID)));
    note_species("testmod:crawler", mod_species(traits(INSECT)));
    note_species("testmod:blob", mod_species(traits(SLIME)));
    for (modded, vanilla) in [
        ("testmod:bleeder", "minecraft:cow"),
        ("testmod:raging", "minecraft:zombie"),
        ("testmod:crawler", "minecraft:spider"),
        ("testmod:blob", "minecraft:slime"),
    ] {
        assert_eq!(death_filth(modded), death_filth(vanilla), "{modded}");
        assert_eq!(combat_bleeds(modded), combat_bleeds(vanilla), "{modded}");
    }
    assert_eq!(death_filth("testmod:bleeder"), Some((Kind::Blood, 2)));
    for dry in [
        traits(GOLEM),
        traits(FISH),
        SpeciesTraits {
            skeleton: true,
            ..traits(HUMANOID)
        },
        SpeciesTraits {
            mechanical: true,
            ..traits(HUMANOID)
        },
        SpeciesTraits {
            flesh_group: false,
            ..traits(QUADRUPED)
        },
    ] {
        assert_eq!(mod_species(dry).blood, None, "{dry:?}");
    }
}

#[test]
fn a_penned_mod_animal_dirties_the_floor_like_a_farm_animal_of_its_size() {
    let penned = |body, size| {
        mod_species(SpeciesTraits {
            pen: true,
            body_size: size,
            ..traits(body)
        })
    };
    note_species("testmod:milker", penned(QUADRUPED, 2.4));
    note_species("testmod:fleece", penned(QUADRUPED, 1.2));
    note_species("testmod:clucker", penned(BIRD, 0.3));
    note_species("testmod:loose", mod_species(traits(QUADRUPED)));
    for (modded, vanilla) in [
        ("testmod:milker", "minecraft:cow"),
        ("testmod:fleece", "minecraft:sheep"),
        ("testmod:clucker", "minecraft:chicken"),
        ("testmod:loose", "minecraft:wolf"),
    ] {
        assert_eq!(animal_rate(modded), animal_rate(vanilla), "{modded}");
    }
}

#[test]
fn a_mod_mob_shows_its_own_translated_name() {
    let job = Job {
        key: JobKey::Hunt { target: 1 },
        at: [0, 64, 0],
        urgent: false,
        detail: Detail::Slaughter {
            kind: "testmod:beast".into(),
        },
    };
    let line = describe(&job);
    assert_eq!(line.to_english(), "Slaughter a beast");
    assert_eq!(hall::Txt::from(&line).render(&translate), "Tier schlachten");
    assert_eq!(Txt::from(&line).render(&translate), "Tier schlachten");
    assert_eq!(
        Txt::from(&warning("testmod:beast")).render(&translate),
        "Tier jagt"
    );
    assert_eq!(
        named_kind("Bessie", "testmod:beast").render(&translate),
        "Bessie (Tier)"
    );
    assert_eq!(
        named_kind("Bessie", "testmod:beast").render(&|_| None),
        "Bessie (beast)"
    );
    assert_eq!(counted_kind("3 testmod:beast").render(&translate), "3 Tier");
    assert_eq!(
        counted_kind("3 zombie").render(&translate),
        "3 zombie",
        "an older save"
    );
}
