//! Unreadable saved data is never overwritten. Synthetic data only.

use super::*;
use mod_api::testing::{FakeHost, install_attachment_fixture};

struct World {
    host: FakeHost,
    save: AttachmentKey<Compound>,
}

impl World {
    fn new(saved: Option<Compound>) -> World {
        // Only this thread's pause flag: the global `reset()` would race other tests' shared state.
        set_paused_for_test(false);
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
    assert!(!state.loaded && state.camps_unreadable && state.camps.is_empty());
    // A camp founded this session must not replace the unreadable save.
    state.camps.push(Camp::new(9, "new", [100, 64, 0]));
    for _ in 0..3 {
        world.save(&mut state);
    }
    assert_eq!(world.saved(), Some(original.clone()));
    world.load(&mut state);
    assert!(!state.loaded && state.camps_unreadable);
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
fn unreadable_camps_pause_the_mod_before_anything_else_is_loaded() {
    let uuid = key(&format!("{:032x}", 5u128));
    let entry = |tag: Tag| {
        let mut data = Compound::new();
        data.insert(uuid.clone(), tag);
        Tag::Compound(data)
    };
    let stray = crate::core::strays::Stray {
        uuid: 6,
        name: "Synthetic".into(),
        what: crate::core::strays::StrayKind::Trader,
        dimension: "minecraft:overworld".into(),
        named: false,
    };
    let original = compound(&[
        ("json", bytes(b"{")),
        (
            "contribution_refunds",
            entry(Tag::Compound(compound(&[("count", Tag::Int(1))]))),
        ),
        ("cargo", entry(Tag::List(Vec::new()))),
        (
            "strays",
            bytes(crate::core::strays::encode(&[stray]).as_bytes()),
        ),
        ("next_colony", Tag::Int(4)),
        ("visited", bytes(&[0xff])),
    ]);
    let mut world = World::new(Some(original.clone()));
    let mut state = State::default();
    world.load(&mut state);
    assert!(!state.loaded && state.camps_unreadable);
    assert!(
        state.contribution_refunds.is_empty() && state.cargo.is_empty() && state.strays.is_empty()
    );
    assert!(state.preserved.is_empty() && state.next_colony == 0);
    world.save(&mut state);
    assert_eq!(world.saved(), Some(original));

    // A later call does no work, even if the attachment would now decode.
    let readable = compound(&[("json", bytes(camp::encode_all(&camps()).as_bytes()))]);
    world
        .save
        .set(&mut world.host, Holder::Level, readable)
        .expect("replace the save");
    world.load(&mut state);
    assert!(!state.loaded && state.camps.is_empty());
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

fn pause_world() {
    let mut world = World::new(Some(compound(&[("json", bytes(b"{"))])));
    world.load(&mut State::default());
    assert!(paused());
}

#[test]
fn a_paused_world_refuses_founding_hut_orders_and_colonist_damage() {
    let _q = QUEUE_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    pause_world();
    let _ = take_deferred();
    let mut host = FakeHost::new();
    let level = host.level.level();
    assert!(crate::engine::townhall::placement_paused(5, true));
    assert!(
        !crate::engine::townhall::placement_paused(5, false),
        "other blocks place as before"
    );
    assert!(!crate::engine::townhall::placement_paused(
        crate::engine::FAKE_UUID,
        true
    ));
    assert!(crate::engine::colonist_shielded(crate::engine::COLONIST));
    assert!(!crate::engine::colonist_shielded("minecraft:villager"));
    // Reentry: under the state's lock the gates still answer, and nothing is queued for later.
    with_state(|_| {
        assert!(paused());
        assert!(!crate::engine::townhall::found_named(
            &mut host,
            5,
            level,
            [0, 64, 0],
            None
        ));
        crate::engine::huts::order_hut(
            &mut host,
            5,
            "builder",
            0,
            [0, 64, 0],
            level,
            "synthetic:hut".into(),
        );
    });
    assert!(take_deferred().is_empty());
}

#[test]
fn a_new_world_with_a_valid_save_has_open_gates() {
    pause_world();
    // A new world starts unpaused (server stop clears the flag); a valid load must not pause it.
    let mut valid = World::new(Some(compound(&[("json", bytes(b"[]"))])));
    let mut state = State::default();
    valid.load(&mut state);
    assert!(state.loaded && !paused());
    assert!(!crate::engine::townhall::placement_paused(5, true));
    assert!(!crate::engine::colonist_shielded(crate::engine::COLONIST));
}
