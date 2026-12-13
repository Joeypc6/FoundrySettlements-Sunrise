//! Unreadable saved data is never overwritten. Synthetic data only.

use super::*;
use mod_api::testing::{FakeHost, install_attachment_fixture};

struct World {
    host: FakeHost,
    save: AttachmentKey<Compound>,
}

impl World {
    fn new(saved: Option<Compound>) -> World {
        let save = install_attachment_fixture(
            "foundry_settlements",
            AttachmentDescriptor::new("foundry_settlements:camps", Compound::new).serialize(CODEC),
        );
        let mut world = World {
            host: FakeHost::new(),
            save,
        };
        if let Some(data) = saved {
            world
                .save
                .set(&mut world.host, Holder::Level, data)
                .expect("seed the save");
        }
        world
    }

    fn load(&mut self, state: &mut State) {
        load_from(&self.save, &mut self.host, state);
    }

    fn save(&mut self, state: &mut State) {
        state.dirty = true;
        save_to(&self.save, &mut self.host, state);
    }

    fn saved(&mut self) -> Option<Compound> {
        self.save
            .get_existing(&mut self.host, Holder::Level, |v| v.cloned())
            .expect("readable attachment")
    }
}

fn bytes(data: &[u8]) -> Tag {
    Tag::ByteArray(data.to_vec())
}

fn compound(entries: &[(&str, Tag)]) -> Compound {
    let mut data = Compound::new();
    for (name, tag) in entries {
        data.insert(key(name), tag.clone());
    }
    data
}

fn camps() -> Vec<Camp> {
    let mut camp = Camp::new(7, "synthetic", [0, 64, 0]);
    camp.factions = crate::core::factions::FactionBook::new(1);
    vec![camp]
}

fn assert_protected(json: Tag) {
    let original = compound(&[("json", json), ("next_colony", Tag::Int(3))]);
    let mut world = World::new(Some(original.clone()));
    let mut state = State::default();
    world.load(&mut state);
    assert!(state.loaded && state.camps_unreadable && state.camps.is_empty());
    // A camp founded this session must not replace the unreadable save.
    state.camps.push(Camp::new(9, "new", [100, 64, 0]));
    for _ in 0..3 {
        world.save(&mut state);
        assert!(!state.dirty);
    }
    assert_eq!(world.saved(), Some(original.clone()));
    world.load(&mut state);
    assert!(state.camps_unreadable);
    world.save(&mut state);
    assert_eq!(world.saved(), Some(original));
}

#[test]
fn invalid_utf8_camps_are_never_overwritten() {
    assert_protected(bytes(&[b'[', 0xff, 0xfe, b']']));
}

#[test]
fn invalid_json_camps_are_never_overwritten() {
    assert_protected(bytes(b"[{\"version\":"));
    assert_protected(bytes(b""));
}

#[test]
fn an_unknown_faction_is_never_overwritten() {
    let text = camp::encode_all(&camps());
    let unknown = text.replacen("\"Pirates\"", "\"Martians\"", 1);
    assert_ne!(text, unknown);
    assert!(camp::decode_all(&unknown).is_err());
    assert_protected(bytes(unknown.as_bytes()));
}

#[test]
fn camps_of_the_wrong_tag_type_are_never_overwritten() {
    assert_protected(Tag::Int(1));
}

#[test]
fn nothing_is_written_before_the_save_was_loaded() {
    let original = compound(&[("json", bytes(b"[]"))]);
    let mut world = World::new(Some(original.clone()));
    world.save(&mut State::default());
    assert_eq!(world.saved(), Some(original));
}

#[test]
fn a_valid_save_loads_and_round_trips() {
    let json = camp::encode_all(&camps());
    let mut world = World::new(Some(compound(&[("json", bytes(json.as_bytes()))])));
    let mut state = State::default();
    world.load(&mut state);
    assert!(!state.camps_unreadable && state.preserved.is_empty());
    assert_eq!(state.camps.len(), 1);
    world.save(&mut state);
    let mut again = State::default();
    world.load(&mut again);
    assert_eq!(
        camp::encode_all(&again.camps),
        camp::encode_all(&state.camps)
    );
}

#[test]
fn empty_and_legacy_saves_load_and_save_normally() {
    for saved in [
        None,
        Some(Compound::new()),
        Some(compound(&[("json", bytes(b"[]"))])),
    ] {
        let mut world = World::new(saved);
        let mut state = State::default();
        world.load(&mut state);
        assert!(
            state.loaded
                && !state.camps_unreadable
                && state.preserved.is_empty()
                && state.camps.is_empty()
        );
        state.camps = camps();
        world.save(&mut state);
        let mut again = State::default();
        world.load(&mut again);
        assert_eq!(again.camps.len(), 1);
    }
}

#[test]
fn broken_sections_keep_their_bytes_while_camps_save() {
    let broken = bytes(&[b'{', 0xff]);
    for name in [
        "parts",
        "rules",
        "evolution",
        "visited",
        "discovered_colonies",
        "elder_deaths",
        "villages",
        "strays",
    ] {
        let mut world = World::new(Some(compound(&[
            ("json", bytes(b"[]")),
            (name, broken.clone()),
        ])));
        let mut state = State::default();
        world.load(&mut state);
        assert!(!state.camps_unreadable, "{name}");
        state.camps = camps();
        world.save(&mut state);
        world.save(&mut state);
        let saved = world.saved().expect("saved");
        assert_eq!(saved.get(&key(name)), Some(&broken), "{name}");
        let mut again = State::default();
        world.load(&mut again);
        assert_eq!(again.camps.len(), 1, "{name}");
        assert_eq!(again.preserved.get(&key(name)), Some(&broken), "{name}");
    }
}
