use super::*;
use crate::core::world_file::{VERSION, WorldFile};

fn camp_with_crypt() -> Camp {
    let mut camp = Camp::new(1, "Testville", [0, 64, 0]);
    camp.trade.events.crypt = Some(SealedCrypt {
        at: [20, 50, 20],
        opened: false,
        survivor: false,
    });
    camp
}

#[test]
fn an_older_save_hands_its_crypt_to_the_world_and_deleting_the_camp_keeps_it_found() {
    let old: WorldFile = serde_json::from_str(r#"{"version":1}"#).unwrap();
    assert!(!old.crypt_found);
    let mut camps = vec![camp_with_crypt()];
    let file = WorldFile {
        version: VERSION,
        crypt_found: found(old.crypt_found, &camps),
        ..WorldFile::default()
    };
    camps.clear();
    let loaded: WorldFile = serde_json::from_str(&file.encode()).unwrap();
    assert!(found(loaded.crypt_found, &camps));
}

#[test]
fn a_world_without_a_crypt_has_not_found_one() {
    assert!(!found(false, &[Camp::new(1, "Testville", [0, 64, 0])]));
}
