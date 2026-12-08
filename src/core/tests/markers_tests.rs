use super::*;
use crate::core::captive_quests::{CaptiveQuest, QuestKind, StrangerCaptive};
use crate::core::captivity;
use crate::core::downed_fate::Kidnapped;
use crate::core::kidnap::{CaptiveState, DeathCause, KidnappedRecord, Reveal, Rumour};
use crate::core::markers::{self, CAPTIVE_COLOR, MapMarker, MarkerTracker, OVERWORLD};
use crate::core::permissions::Rank;

const OWNER: u128 = 1;
const FRIEND: u128 = 2;
const STRANGER: u128 = 3;
const HOSTILE: u128 = 4;

fn captive_record(camp: &mut Camp, name: &str, faction: u8) -> KidnappedRecord {
    let uuid = camp.next_id as u128 + 1000;
    camp.enlist(uuid, name, 100);
    let col = camp.colonists.pop().unwrap();
    let info = Kidnapped { record_id: col.id.0, name: name.into(), faction, by_kind: "barbarian".into(), since: 0, ransom: 70, demanded: false };
    KidnappedRecord::new(info, col, uuid, 0)
}

fn reveal(pos: Pos, until: u32, named: bool) -> Reveal {
    Reveal { pos, until, named, guards: 2, built: false, sleeper: false, spied: false, read: false }
}

#[test]
fn markers_only_what_is_known() {
    let mut camp = Camp::new(OWNER, "Haven", [0, 64, 0]);
    camp.permissions.set_rank(FRIEND, Rank::Friend);
    camp.permissions.set_rank(HOSTILE, Rank::Hostile);

    // 1. Unrevealed captive (even with a waiting rumour, or dead truth) produces NO marker.
    let mut unrevealed = captive_record(&mut camp, "Bram", 6);
    let bram_id = unrevealed.info.record_id;
    unrevealed.rumour = Some(Rumour { due: 48 });
    unrevealed.state = CaptiveState::Dead { cause: DeathCause::Wounds };
    camp.kidnapped.push(unrevealed);

    // 2. Unrevealed rescue quest produces NO marker.
    camp.quests.push(CaptiveQuest { kind: QuestKind::Rescue, record: Some(bram_id), stranger: None, reveal: None, until: 48_000 });
    assert!(markers::markers(&camp).is_empty(), "unrevealed captives and quests produce no markers");

    // 3. Revealed captive from a delivered letter produces a named marker.
    let mut revealed = captive_record(&mut camp, "Ada", 6);
    revealed.hours = 24;
    revealed.reveal = Some(reveal([240, 64, -120], 240, true));
    camp.kidnapped.push(revealed);

    // 4. Unnamed stranger quest produces a marker that NEVER names any captive.
    camp.captive_clock = 10 * captivity::HOUR_TICKS;
    camp.quests.push(CaptiveQuest {
        kind: QuestKind::Stranger,
        record: Some(bram_id),
        stranger: Some(StrangerCaptive { seed: 99, faction: 3 }),
        reveal: Some(reveal([-300, 64, 80], 58, false)),
        until: 58 * captivity::HOUR_TICKS,
    });

    let list = markers::markers(&camp);
    assert_eq!(list.len(), 2);

    let ada = list.iter().find(|m| m.pos == [240, 64, -120]).expect("Ada's outpost marker");
    assert_eq!(ada.dimension, OVERWORLD);
    assert_eq!(ada.colour, CAPTIVE_COLOR);
    assert_eq!(ada.hours_left, 216);
    assert_eq!(ada.label.key, "marker.foundry_settlements.captive_camp");
    assert!(ada.label.en.contains("%s"));

    let stranger = list.iter().find(|m| m.pos == [-300, 64, 80]).expect("Stranger quest marker");
    assert_eq!(stranger.hours_left, 48);
    assert_eq!(stranger.label.key, "marker.foundry_settlements.unknown_camp");
    assert!(stranger.label.args.is_empty(), "unnamed stranger label must never carry a name");

    // 5. Knowledge gate by rank: owner and friend (AccessHuts) see markers; stranger and hostile do not.
    let camps = [camp];
    assert_eq!(markers::player_markers(&camps, OWNER).len(), 2);
    assert_eq!(markers::player_markers(&camps, FRIEND).len(), 2);
    assert!(markers::player_markers(&camps, STRANGER).is_empty());
    assert!(markers::player_markers(&camps, HOSTILE).is_empty());

    // 6. Only the leader gets leader_marker_ids (for automatic compass delivery).
    assert_eq!(markers::leader_marker_ids(&camps, OWNER).len(), 2);
    assert!(markers::leader_marker_ids(&camps, FRIEND).is_empty());
}

#[test]
fn sent_on_change_only() {
    let mut camp = Camp::new(OWNER, "Haven", [0, 64, 0]);
    let mut tracker = MarkerTracker::default();
    let mut deliveries: Vec<(u128, Vec<MapMarker>)> = Vec::new();

    // Empty initially: nothing sent.
    assert!(!tracker.sync(OWNER, markers::markers(&camp), |p, ms| deliveries.push((p, ms.to_vec()))));
    assert!(deliveries.is_empty());

    // Reveal appears: delivered once.
    let mut rec = captive_record(&mut camp, "Ada", 6);
    rec.hours = 10;
    rec.reveal = Some(reveal([200, 64, 0], 100, true));
    camp.kidnapped.push(rec);

    assert!(tracker.sync(OWNER, markers::markers(&camp), |p, ms| deliveries.push((p, ms.to_vec()))));
    assert_eq!(deliveries.len(), 1);
    assert_eq!(deliveries[0].1.len(), 1);

    // Same markers again: NOT delivered.
    assert!(!tracker.sync(OWNER, markers::markers(&camp), |p, ms| deliveries.push((p, ms.to_vec()))));
    assert_eq!(deliveries.len(), 1);

    // Hours left changes (or pos moves): delivered again.
    camp.kidnapped[0].hours = 11;
    assert!(tracker.sync(OWNER, markers::markers(&camp), |p, ms| deliveries.push((p, ms.to_vec()))));
    assert_eq!(deliveries.len(), 2);
    assert_eq!(deliveries[1].1[0].hours_left, 89);

    // Unchanged again: NOT delivered.
    assert!(!tracker.sync(OWNER, markers::markers(&camp), |p, ms| deliveries.push((p, ms.to_vec()))));
    assert_eq!(deliveries.len(), 2);
}

#[test]
fn removed_on_end() {
    let mut camp = Camp::new(OWNER, "Haven", [0, 64, 0]);
    let mut rec = captive_record(&mut camp, "Ada", 6);
    rec.reveal = Some(reveal([200, 64, 0], 100, true));
    camp.kidnapped.push(rec);

    let mut tracker = MarkerTracker::default();
    let mut deliveries: Vec<Vec<MapMarker>> = Vec::new();

    assert!(tracker.sync(OWNER, markers::markers(&camp), |_, ms| deliveries.push(ms.to_vec())));
    assert_eq!(deliveries.len(), 1);
    assert_eq!(deliveries[0].len(), 1);

    // Outpost ends (reveal cleared): empty slice is delivered once so sinks remove the marker.
    camp.kidnapped[0].reveal = None;
    assert!(tracker.sync(OWNER, markers::markers(&camp), |_, ms| deliveries.push(ms.to_vec())));
    assert_eq!(deliveries.len(), 2);
    assert!(deliveries[1].is_empty());

    // Subsequent ticks with still no markers: nothing delivered.
    assert!(!tracker.sync(OWNER, markers::markers(&camp), |_, ms| deliveries.push(ms.to_vec())));
    assert_eq!(deliveries.len(), 2);
}

#[test]
fn captives_command_and_compass_lookup_agree_and_hide_unrevealed() {
    let mut camp = Camp::new(OWNER, "Haven", [0, 64, 0]);
    let mut hidden = captive_record(&mut camp, "Bram", 6);
    hidden.rumour = Some(Rumour { due: 48 });
    camp.kidnapped.push(hidden);

    let mut shown = captive_record(&mut camp, "Ada Smith", 6);
    shown.hours = 20;
    shown.reveal = Some(reveal([300, 64, 0], 120, true));
    camp.kidnapped.push(shown);

    // Compass lookup finds revealed captive (with `_` for spaces) and refuses unrevealed one.
    assert!(markers::find_revealed_marker(&camp, "Bram").is_none());
    let m = markers::find_revealed_marker(&camp, "Ada_Smith").expect("revealed marker found");
    assert_eq!(m.pos, [300, 64, 0]);
    assert_eq!(m.hours_left, 100);
    assert_eq!(markers::distance_blocks(camp.center, m.pos), 300);

    // `/foundry captives` (`known_lines`) includes the location line for the revealed outpost only.
    let lines = captivity::known_lines(&camp);
    let loc_lines: Vec<&Line> = lines.iter().filter(|l| l.key == "message.foundry_settlements.captive_marker_at").collect();
    assert_eq!(loc_lines.len(), 1);
    assert_eq!(*loc_lines[0], markers::location_line(camp.center, &m));
}
