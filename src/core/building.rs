//! The building table (H1a): buildings have their own ids (`baker`, `crusher`, ...) apart from works.
//! Several huts share one work column (colony-sim-style work types) while each keeps its own MineColonies
//! blueprint, hut block and recipe set.
//!
//! A building's id names its blueprint files (`<style>/<id><level>.json`), its hut block
//! (`foundry_settlements:hut_<id>`) and its blueprints' names (`<id>_hut_<level>`). The first hut of
//! each work keeps the work's own name as its id (`cook`, `smith`, ...: older saves and orders already
//! use them); the rest are listed in [`EXTRA`]. MineColonies' own hut names that Foundry folds into one
//! of those are [`ALIASES`].

use super::Work;

/// A hut beyond the first of its work: (id, work, MineColonies' name for it).
pub const EXTRA: &[(&str, Work, &str)] = &[
    // Cook: cook (the work's own hut), baker, kitchen (MineColonies' blueprint name: cookery).
    ("baker", Work::Cook, "Bakery"),
    ("kitchen", Work::Cook, "Chef's Kitchen"),
    // Craft: sawmill (the work's own hut), the rest of the workshops.
    ("crusher", Work::Craft, "Crusher"),
    ("sifter", Work::Craft, "Sifter"),
    ("smeltery", Work::Craft, "Smeltery"),
    ("stonesmeltery", Work::Craft, "Stone Smeltery"),
    ("glassblower", Work::Craft, "Glassblower"),
    ("fletcher", Work::Craft, "Fletcher"),
    ("concretemixer", Work::Craft, "Concrete Mixer"),
    // Ranch: cowboy (the work's own hut).
    ("chickenherder", Work::Ranch, "Chicken Herder"),
    ("swineherder", Work::Ranch, "Swineherder"),
    ("shepherd", Work::Ranch, "Shepherd"),
    ("rabbithutch", Work::Ranch, "Rabbit Hutch"),
    ("beekeeper", Work::Ranch, "Beekeeper"),
    ("stable", Work::Ranch, "Stable"),
    // Farm: farmer (the work's own hut).
    ("plantation", Work::Farm, "Plantation"),
    ("florist", Work::Farm, "Florist"),
    // Guard: guard tower (the work's own hut), barracks and the rest.
    ("barracks", Work::Guard, "Barracks"),
    ("barrackstower", Work::Guard, "Barracks Tower"),
    ("gatehouse", Work::Guard, "Gatehouse"),
    ("combatacademy", Work::Guard, "Combat Academy"),
    // Research: library (the work's own hut).
    ("university", Work::Research, "University"),
    ("school", Work::Research, "School"),
    ("enchanter", Work::Research, "Enchanter"),
    ("mysticalsite", Work::Research, "Mystical Site"),
    // Doctor: hospital (the work's own hut), alchemist (potions).
    ("alchemist", Work::Doctor, "Alchemist"),
    // Haul: deliveryman (the work's own hut), warehouse (central store).
    ("warehouse", Work::Haul, "Warehouse"),
    // Mine: miner (the work's own hut), the three quarries.
    ("netherworker", Work::Mine, "Nether Worker"),
    ("quarry", Work::Mine, "Simple Quarry"),
    ("mediumquarry", Work::Mine, "Medium Quarry"),
    ("largequarry", Work::Mine, "Large Quarry"),
    // Electrician: the colony's AE2 network hub (core/net_hub.rs); the trade has no hut of its own.
    ("networkhub", Work::Electrician, "Network Hub"),
    // Clean: composter (the work's own hut).
    ("graveyard", Work::Clean, "Graveyard"),
];

/// Buildings that are no work's hut: (id, name). The tavern houses visitors who can be recruited (RC3).
pub const OTHER: &[(&str, &str)] = &[("tavern", "Tavern")];

/// MineColonies' names for the hut each work's own id stands for, and for the huts folded into another.
pub const ALIASES: &[(&str, &str)] = &[
    ("builder", "build"),
    ("farmer", "farm"),
    ("miner", "mine"),
    ("simplequarry", "quarry"),
    ("deliveryman", "haul"),
    ("blacksmith", "smith"),
    ("guardtower", "guard"),
    ("hospital", "doctor"),
    ("lumberjack", "lumber"),
    ("library", "research"),
    ("cowboy", "ranch"),
    ("mechanic", "operate"),
    ("archery", "hunt"),
    ("composter", "clean"),
    ("dyer", "tailor"),
    ("sawmill", "craft"),
    ("stonemason", "art"),
    ("fisherman", "fish"),
    ("cookery", "kitchen"),
    ("prison", "warden"),
];

/// A building id as written (a work's name, one of [`EXTRA`], [`OTHER`] or an alias) as its own id.
pub fn canonical(id: &str) -> Option<String> {
    let id = id.to_ascii_lowercase();
    let id = ALIASES.iter().find(|(a, _)| *a == id).map_or(id.as_str(), |(_, c)| *c);
    if let Some(w) = Work::ALL.into_iter().find(|w| w.name() == id) {
        return Some(w.name().to_owned());
    }
    if EXTRA.iter().any(|(i, ..)| *i == id) || OTHER.iter().any(|(i, _)| *i == id) {
        return Some(id.to_owned());
    }
    None
}

/// A building's id as its blueprint files are named (`<style>/<id><level>.json`): the same as
/// [`canonical`], except the warden's hut, whose files are `prison*.json`.
pub fn file_id(id: &str) -> Option<String> {
    let c = canonical(id)?;
    Some(match Work::ALL.into_iter().find(|w| w.name() == c) {
        Some(w) => w.building().to_owned(),
        None => c,
    })
}

/// The work a building's colonists work in: its column of the roster. `None` for a building that is no
/// workplace (the tavern), or an unknown id. Accepts every spelling [`canonical`] does, and a work's
/// title (`Work::parse`).
pub fn work_of(id: &str) -> Option<Work> {
    let lower = id.to_ascii_lowercase();
    if let Some((_, w, _)) = EXTRA.iter().find(|(i, ..)| *i == lower) {
        return Some(*w);
    }
    if let Some(w) = Work::parse(&lower) {
        return Some(w);
    }
    let (_, c) = ALIASES.iter().find(|(a, _)| *a == lower)?;
    work_of(c)
}

/// Whether `id` names a building (a hut of some work, or the tavern).
pub fn is_building(id: &str) -> bool {
    canonical(id).is_some() || work_of(id).is_some()
}

/// Every hut id of `work`: its own first, then the extras.
pub fn huts_of(work: Work) -> Vec<&'static str> {
    std::iter::once(work.name()).chain(EXTRA.iter().filter(|(_, w, _)| *w == work).map(|(i, ..)| *i)).collect()
}

/// Every id that has a hut block beyond the works' own: the extras and the other buildings.
pub fn extra_ids() -> impl Iterator<Item = &'static str> {
    EXTRA.iter().map(|(i, ..)| *i).chain(OTHER.iter().map(|(i, _)| *i))
}

/// A building's English name (a work's own hut: `<work title> hut`).
pub fn title(id: &str) -> String {
    if let Some((_, _, t)) = EXTRA.iter().find(|(i, ..)| *i == id) {
        return (*t).to_owned();
    }
    if let Some((_, t)) = OTHER.iter().find(|(i, _)| *i == id) {
        return (*t).to_owned();
    }
    match Work::parse(id) {
        Some(w) => format!("{} hut", w.title()),
        None => id.to_owned(),
    }
}

/// The blueprint file stem(s) MineColonies calls a building (`kitchen`: `cookery`), for the importer.
pub const FILES: &[(&str, &str)] = &[("kitchen", "cookery")];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_h1a_table_maps_every_hut_to_its_work_column() {
        let cases: &[(Work, &[&str])] = &[
            (Work::Cook, &["cook", "baker", "kitchen", "cookery"]),
            (Work::Craft, &["sawmill", "crusher", "sifter", "smeltery", "stonesmeltery", "glassblower", "fletcher", "concretemixer"]),
            (Work::Tailor, &["dyer"]),
            (Work::Ranch, &["cowboy", "chickenherder", "swineherder", "shepherd", "rabbithutch", "beekeeper", "stable"]),
            (Work::Farm, &["farmer", "plantation", "florist"]),
            (Work::Guard, &["guardtower", "barracks", "barrackstower", "gatehouse", "combatacademy"]),
            (Work::Hunt, &["archery"]),
            (Work::Research, &["library", "university", "school", "enchanter", "mysticalsite"]),
            (Work::Doctor, &["hospital", "alchemist"]),
            (Work::Haul, &["deliveryman", "warehouse"]),
            (Work::Mine, &["miner", "netherworker", "quarry", "simplequarry", "mediumquarry", "largequarry"]),
            (Work::Clean, &["composter", "graveyard"]),
            (Work::Fish, &["fisherman", "fish"]),
            (Work::Warden, &["prison", "warden"]),
        ];
        for (work, ids) in cases {
            for id in *ids {
                assert_eq!(work_of(id), Some(*work), "{id}");
                assert!(is_building(id), "{id}");
            }
        }
        assert_eq!(work_of("tavern"), None, "the tavern is no workplace");
        assert!(is_building("tavern"));
        assert!(!is_building("moat"));
    }

    #[test]
    fn buildings_have_their_own_ids_unique_and_apart_from_works() {
        let mut seen = std::collections::HashSet::new();
        for id in extra_ids() {
            assert!(seen.insert(id), "{id} twice");
            assert_eq!(canonical(id).as_deref(), Some(id));
            assert!(Work::ALL.iter().all(|w| w.name() != id), "{id} is a work's name");
            assert!(ALIASES.iter().all(|(a, _)| *a != id), "{id} is an alias");
        }
        // Aliases land on a building and never loop.
        for (a, c) in ALIASES {
            assert_ne!(a, c);
            assert!(canonical(c).as_deref() == Some(*c), "{a} -> {c}");
        }
        assert_eq!(canonical("Cookery").as_deref(), Some("kitchen"));
        assert_eq!(canonical("sawmill").as_deref(), Some("craft"));
    }

    #[test]
    fn a_hut_block_name_never_collides_across_buildings() {
        // Every id (works' own, extras, tavern) gives a distinct `hut_<id>` block.
        let mut names: Vec<String> = Work::ALL.iter().map(|w| w.name().to_owned()).collect();
        names.extend(extra_ids().map(str::to_owned));
        let n = names.len();
        names.sort();
        names.dedup();
        assert_eq!(names.len(), n);
        assert_eq!(huts_of(Work::Cook), ["cook", "baker", "kitchen"]);
    }
}
