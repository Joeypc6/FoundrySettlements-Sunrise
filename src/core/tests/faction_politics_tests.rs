use super::*;

fn world() -> (Roster, Vec<Camp>) {
    let roster = Roster::new(42);
    let camps = (1..=2)
        .map(|owner| {
            let mut camp = Camp::new(owner, "Ironhold", [0, 64, 0]);
            camp.factions.ensure(42, 50);
            camp
        })
        .collect();
    (roster, camps)
}

/// The first seed whose change matches, applied to a fresh world.
fn draw(
    setup: fn(&mut Roster, &mut [Camp]),
    wanted: fn(Change) -> bool,
) -> (Roster, Vec<Camp>, Change) {
    (0..500)
        .find_map(|seed| {
            let (mut roster, mut camps) = world();
            setup(&mut roster, &mut camps);
            let change = apply(&mut roster, &mut camps, seed, DAY)?;
            wanted(change).then_some((roster, camps, change))
        })
        .expect("no seed gave that change")
}

fn goodwill(camp: &Camp, id: u8) -> f32 {
    camp.factions.get(id).unwrap().goodwill
}

#[test]
fn an_alliance_forms_with_a_letter_and_goodwill_in_every_camp() {
    let (roster, camps, change) = draw(|_, _| {}, |c| matches!(c, Change::Alliance(..)));
    let Change::Alliance(a, b) = change else {
        unreachable!()
    };
    assert_eq!(roster.relation(a, b), Status::Ally);
    assert_eq!(roster.relation(b, a), Status::Ally);
    let (_, fresh) = world();
    for camp in &camps {
        assert_eq!(goodwill(camp, a), goodwill(&fresh[0], a) + PACT_GOODWILL);
        assert_eq!(camp.rt.jail.notes.len(), 1);
    }
}

#[test]
fn an_alliance_breaks() {
    let (roster, _, change) = draw(
        |r, _| r.set_relation(0, 1, Status::Ally),
        |c| matches!(c, Change::Split(0, 1)),
    );
    assert_eq!(change, Change::Split(0, 1));
    assert_eq!(roster.relation(0, 1), Status::Neutral);
}

#[test]
fn a_hostile_faction_turns_neutral_only_where_it_was_hostile() {
    let (_, camps, change) = draw(
        |_, camps| {
            camps[0].factions.set(0, -90.0);
        },
        |c| matches!(c, Change::Thaw(0)),
    );
    assert_eq!(change, Change::Thaw(0));
    assert_eq!(camps[0].factions.get(0).unwrap().status, Status::Neutral);
    let (_, fresh) = world();
    assert_eq!(goodwill(&camps[1], 0), goodwill(&fresh[1], 0));
}

#[test]
fn a_leader_dies_and_a_successor_is_named() {
    let (mut roster, camps, change) = draw(|_, _| {}, |c| matches!(c, Change::LeaderDies(_)));
    let Change::LeaderDies(id) = change else {
        unreachable!()
    };
    let old = roster.get(id).unwrap().leader.clone();
    let (_, fresh) = world();
    assert_eq!(
        (goodwill(&camps[0], id) - goodwill(&fresh[0], id)).abs(),
        LEADER_GOODWILL
    );
    let named = roster.tick_succession(DAY + 3 * DAY);
    assert_eq!(named.len(), 1);
    assert_ne!(named[0].1, old);
}

#[test]
fn the_world_changes_at_most_once_per_cooldown() {
    let (mut roster, mut camps) = world();
    assert!(apply(&mut roster, &mut camps, 1, DAY).is_some());
    assert!(apply(&mut roster, &mut camps, 2, DAY + 1).is_none());
    assert!(apply(&mut roster, &mut camps, 2, DAY + WORLD_COOLDOWN_DAYS * DAY).is_some());
}

#[test]
fn shifted_relations_save_and_old_saves_load() {
    let mut roster = Roster::new(42);
    roster.set_relation(1, 0, Status::Ally);
    roster.politics_at = Some(5);
    let mut saved = serde_json::to_value(&roster).unwrap();
    assert_eq!(
        serde_json::from_value::<Roster>(saved.clone()).unwrap(),
        roster
    );
    let old = saved.as_object_mut().unwrap();
    old.remove("shifts");
    old.remove("politics_at");
    let old: Roster = serde_json::from_value(saved).unwrap();
    assert!(old.shifts.is_empty() && old.politics_at.is_none());
}
