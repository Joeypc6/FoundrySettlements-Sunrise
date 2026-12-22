use super::camp::Camp;
use super::claims::Claim;
use super::diplomacy::Roster;
use super::factions::FactionKind;
use super::map::{self, Areas, Colony, Discovery, Seen, Visited};
use super::permissions::{Permissions, Rank};
use super::raids::{Active, Pending, Point};
use super::sites::{self, SiteKey};

const OWNER: u128 = 1;
const FRIEND: u128 = 2;
const STRANGER: u128 = 3;
const HOSTILE: u128 = 4;

fn claim(owner: u128, center: [i32; 3], radius: i32) -> Claim {
    Claim { owner, perms: Permissions::defaults(), name: format!("Camp {}", center[0]), hall: None, center, radius, farming: 0, ores: 0, fully_abandoned: false }
}

fn colony(claim: Claim) -> Colony {
    Colony { claim, fires: Vec::new(), raid: None, captives: Vec::new(), dangers: Vec::new(), infest: Vec::new() }
}

fn view_of(colonies: &[Colony], player: u128) -> map::View {
    view_knowing(colonies, &Visited::new(), player)
}

#[test]
fn old_danger_markers_are_private_and_disappear_after_clearing() {
    let mut camp = Camp::new(OWNER, "Test", [0, 64, 0]);
    assert!(super::mobs::dangers::record_danger(&mut camp, super::mobs::DangerKind::AncientCity, [100, 0, 0]));
    let colonies = [Colony::of(&camp)];
    assert_eq!(view_of(&colonies, OWNER).marks.iter().filter(|m| m.letter == 'D').count(), 1);
    assert!(!view_of(&colonies, STRANGER).marks.iter().any(|m| m.letter == 'D'));
    assert!(!view_of(&[Colony::with_old_dangers(&camp, false)], OWNER).marks.iter().any(|m| m.letter == 'D'));
    assert_eq!(camp.dangers.len(), 1);
    assert!(view_of(&[Colony::with_old_dangers(&camp, true)], OWNER).marks.iter().any(|m| m.letter == 'D'));
    let id = camp.dangers[0].id;
    assert!(super::mobs::dangers::clear_danger(&mut camp, id, 10));
    assert!(!view_of(&[Colony::of(&camp)], OWNER).marks.iter().any(|m| m.letter == 'D'));
}

fn view_knowing(colonies: &[Colony], visited: &Visited, player: u128) -> map::View {
    let areas = Areas::new(colonies.iter().map(|c| c.claim.clone()).collect());
    map::view(&areas, colonies, visited, &Roster::new(1), player, [0, 64, 0])
}

fn seen(cx: i32, faction: FactionKind) -> Seen {
    Seen { key: SiteKey::Seed { set: 0, cx, cz: 0 }, pos: sites::centre([cx, 0]), faction: faction.slot() }
}

/// A seed colony of world 3 and a spot on its middle.
fn a_colony_site() -> (SiteKey, [i32; 3]) {
    let [cx, cz] = sites::candidate(3, &sites::SETS[0], 1, 1);
    let c = sites::centre([cx, cz]);
    (SiteKey::Seed { set: 0, cx, cz }, [c[0], 64, c[1]])
}

const OAK: &str = "foundry_settlements:medieval_oak_colony";

#[test]
fn a_player_who_has_not_met_the_faction_gets_nothing() {
    let visited = Visited::from([(OWNER, vec![seen(40, FactionKind::CivilGuild)])]);
    let v = view_knowing(&[], &visited, STRANGER);
    assert_eq!(v, map::View::default());
}

#[test]
fn a_known_faction_colony_has_the_faction_colour_and_name() {
    let visited = Visited::from([(OWNER, vec![seen(40, FactionKind::CivilGuild)])]);
    let v = view_knowing(&[], &visited, OWNER);
    assert_eq!(v.areas.len(), 1);
    assert_eq!(v.areas[0].label, Roster::new(1).get(FactionKind::CivilGuild.slot()).unwrap().name);
    assert_eq!(v.areas[0].color, 0x5E7C16);
    assert_eq!(v.areas[0].chunk_count(), 81);
    assert!(map::expand(&v.areas[0].runs).contains(&[40, 0]));
}

#[test]
fn own_colonies_come_before_faction_ones_and_a_claimed_site_is_not_drawn() {
    let visited = Visited::from([(OWNER, vec![seen(0, FactionKind::CivilGuild), seen(40, FactionKind::Pirates)])]);
    let colonies = [colony(claim(OWNER, [0, 64, 0], 4))];
    let ids: Vec<String> = view_knowing(&colonies, &visited, OWNER).areas.into_iter().map(|a| a.id).collect();
    assert_eq!(ids, ["colony-0-0", "faction-3-648-8"]);
    let far: Vec<Colony> = (0..25).map(|i| colony(claim(OWNER, [2000 + i * 9 * 16, 64, 0], 4))).collect();
    let full = view_knowing(&far, &visited, OWNER);
    assert_eq!(full.areas.len(), 25);
    assert!(full.areas.iter().all(|a| a.id.starts_with("colony-")), "the nearer faction sites give way");
}

#[test]
fn a_site_is_visited_from_96_blocks_and_not_from_97() {
    let (key, at) = a_colony_site();
    let probe = |_: &sites::SeedSet, _: [i32; 2]| Some(OAK.to_owned());
    let mut known = Vec::new();
    assert!(!Discovery::default().visit(OWNER, &mut known, [at[0] + 97, 64, at[2]], 0, 3, 100, probe));
    assert!(!known.iter().any(|s: &Seen| s.key == key));
    let mut discovery = Discovery::default();
    for t in 0..20 {
        discovery.visit(OWNER, &mut known, [at[0] + 96, 64, at[2]], t * map::PROBE_EVERY, 3, 100, probe);
    }
    assert!(known.iter().any(|s| s.key == key && s.pos == [at[0], at[2]]));
}

#[test]
fn lookups_are_at_most_one_per_five_seconds_and_none_for_a_known_site() {
    let (key, at) = a_colony_site();
    let asked = std::cell::Cell::new(0);
    let probe = |_: &sites::SeedSet, _: [i32; 2]| {
        asked.set(asked.get() + 1);
        None
    };
    let others = sites::near(3, at, map::VISIT_REACH).len() - 1;
    let mut known = vec![Seen { key, pos: [at[0], at[2]], faction: 0 }];
    let mut discovery = Discovery::default();
    for time in 0..map::PROBE_EVERY {
        discovery.visit(OWNER, &mut known, at, time, 3, 100, probe);
    }
    assert_eq!(asked.get(), others.min(1), "the known site is not looked up");
    known.clear();
    let mut discovery = Discovery::default();
    asked.set(0);
    discovery.visit(OWNER, &mut known, at, 1000, 3, 100, probe);
    discovery.visit(OWNER, &mut known, at, 1000 + map::PROBE_EVERY - 1, 3, 100, probe);
    assert_eq!(asked.get(), 1);
    discovery.visit(FRIEND, &mut Vec::new(), at, 1001, 3, 100, probe);
    assert_eq!(asked.get(), 1 + others.min(1), "a looked-up site is not looked up again for anyone");
}

#[test]
fn an_abandoned_colony_or_an_empty_cell_is_not_remembered() {
    let (_, at) = a_colony_site();
    let mut known = Vec::new();
    let mut discovery = Discovery::default();
    for t in 0..20 {
        assert!(!discovery.visit(OWNER, &mut known, at, t * map::PROBE_EVERY, 3, 0, |set, _| (set.name == "empty_colony").then(|| OAK.to_owned())));
    }
    assert!(known.is_empty());
}

#[test]
fn visited_sites_survive_a_save_and_older_saves_have_none() {
    let visited = Visited::from([(u128::MAX - 5, vec![seen(40, FactionKind::Norsemen)])]);
    assert_eq!(map::decode_visited(&map::encode_visited(&visited)), Ok(visited));
    assert_eq!(map::decode_visited("{}"), Ok(Visited::new()));
}

fn bytes(v: &map::View) -> usize {
    serde_json::to_string(v).unwrap().len()
}

#[test]
fn non_member_sees_no_colony_area() {
    let colonies = [colony(claim(OWNER, [0, 64, 0], 4))];
    let v = view_of(&colonies, STRANGER);
    assert!(v.areas.is_empty());
    assert!(v.marks.is_empty());
}

#[test]
fn member_sees_own_colony_area() {
    let colonies = [colony(claim(OWNER, [0, 64, 0], 4))];
    let v = view_of(&colonies, OWNER);
    assert_eq!(v.areas.len(), 1);
    assert_eq!(v.areas[0].chunk_count(), 81);
    assert_eq!(v.areas[0].label, "Camp 0");
}

#[test]
fn lower_rank_member_without_access_huts_sees_no_area() {
    let mut c = claim(OWNER, [0, 64, 0], 4);
    c.perms.set_rank(HOSTILE, Rank::Hostile);
    let v = view_of(&[colony(c)], HOSTILE);
    assert!(v.areas.is_empty());
}

#[test]
fn friend_with_access_sees_the_area() {
    let mut c = claim(OWNER, [0, 64, 0], 4);
    c.perms.set_rank(FRIEND, Rank::Friend);
    let v = view_of(&[colony(c)], FRIEND);
    assert_eq!(v.areas.len(), 1);
}

#[test]
fn non_member_sees_no_fire_in_a_colony_they_do_not_admit() {
    let mut c = colony(claim(OWNER, [0, 64, 0], 4));
    c.fires.push([3, 64, 5]);
    let v = view_of(&[c], STRANGER);
    assert!(v.marks.is_empty());
    assert!(!serde_json::to_string(&v).unwrap().contains("fire-"));
}

#[test]
fn member_sees_their_fire_marker() {
    let mut c = colony(claim(OWNER, [0, 64, 0], 4));
    c.fires.push([3, 64, 5]);
    let v = view_of(&[c], OWNER);
    assert_eq!(v.marks.len(), 1);
    assert_eq!(v.marks[0].letter, map::FIRE_LETTER);
}

#[test]
fn scheduled_but_unannounced_raid_sends_nothing() {
    let mut camp = Camp::new(OWNER, "Camp", [0, 64, 0]);
    camp.raids.next = Some(Pending::default());
    assert!(view_of(&[Colony::of(&camp)], OWNER).marks.is_empty());
    camp.raids.active = Some(Active { points: vec![Point { spawn: [90, 64, 0], ..Point::default() }], ..Active::default() });
    let marks = view_of(&[Colony::of(&camp)], OWNER).marks;
    assert_eq!(marks.iter().map(|m| (m.letter, m.pos)).collect::<Vec<_>>(), [(map::RAID_LETTER, [90, 64, 0])]);
}

#[test]
fn announced_raid_marks_the_members_only() {
    let mut c = colony(claim(OWNER, [0, 64, 0], 4));
    c.raid = Some([100, 70, -40]);
    assert_eq!(view_of(&[c.clone()], OWNER).marks.len(), 1);
    assert!(view_of(&[c], STRANGER).marks.is_empty());
}

#[test]
fn a_fire_that_is_out_is_not_sent() {
    let mut c = colony(claim(OWNER, [0, 64, 0], 4));
    c.fires.push([3, 64, 5]);
    assert_eq!(view_of(&[c.clone()], OWNER).marks.len(), 1);
    c.fires.clear();
    assert!(view_of(&[c], OWNER).marks.is_empty());
}

#[test]
fn areas_are_rebuilt_only_when_the_claims_change() {
    let mut cache = None;
    let a = vec![claim(OWNER, [0, 64, 0], 4)];
    assert!(map::refresh(&mut cache, a.clone()));
    assert!(!map::refresh(&mut cache, a.clone()));
    assert!(!map::refresh(&mut cache, a.clone()));
    let mut moved = a;
    moved[0].radius = 5;
    assert!(map::refresh(&mut cache, moved));
    let kept = cache.as_ref().unwrap().claims.clone();
    assert!(!map::refresh(&mut cache, kept));
}

#[test]
fn overlapping_claims_split_chunks_to_the_first_holder() {
    let colonies = [colony(claim(OWNER, [0, 64, 0], 4)), colony(claim(FRIEND, [128, 64, 0], 4))];
    let owned = map::owned_chunks(&colonies.iter().map(|c| c.claim.clone()).collect::<Vec<_>>());
    assert_eq!(owned[0].len() + owned[1].len(), 81 + 81 - 9);
    assert!(owned[1].iter().all(|c| c[0] > 4));
}

#[test]
fn payload_stays_under_caps_with_many_colonies_and_markers() {
    let mut colonies: Vec<Colony> = (0..40).map(|i| colony(claim(OWNER, [i * 9 * 16, 64, 0], 4))).collect();
    colonies[0].fires = (0..200).map(|i| [i, 64, 0]).collect();
    let v = view_of(&colonies, OWNER);
    assert!(v.areas.len() <= map::MAX_AREAS);
    assert!(v.areas.iter().map(|a| a.chunk_count()).sum::<u64>() <= map::MAX_CHUNKS as u64);
    assert!(v.marks.len() <= map::MAX_MARKERS);
    assert!(bytes(&v) <= map::MAX_BYTES);
}

#[test]
fn a_view_far_out_with_long_names_is_trimmed_to_the_byte_cap() {
    let mut colonies: Vec<Colony> = (0..40)
        .map(|i| {
            let mut c = claim(OWNER, [-29_999_000 + i * 9 * 16, 64, 29_999_000], 4);
            c.name = "\u{e9}".repeat(128);
            colony(c)
        })
        .collect();
    colonies[0].fires = (0..200).map(|i| [-29_999_000 + i % 64, 64 + i / 64, 29_999_000]).collect();
    colonies[39].raid = Some([29_999_999, 64, -29_999_999]);
    let v = view_of(&colonies, OWNER);
    assert!(bytes(&v) <= map::MAX_BYTES, "{} bytes", bytes(&v));
    assert!(!v.areas.is_empty());
    assert!(v.areas.iter().all(|a| a.label.chars().count() == map::MAX_LABEL));
    assert!(v.marks.iter().any(|m| m.letter == map::RAID_LETTER));
    assert_eq!(map::decode(&[serde_json::to_string(&v).unwrap()]), Ok(v));
}

#[test]
fn a_fire_is_shown_only_to_those_who_admit_the_claim_holding_it() {
    let first = colony(claim(STRANGER, [0, 64, 0], 4));
    let mut second = colony(claim(OWNER, [128, 64, 0], 4));
    second.fires = vec![[0, 64, 0], [500, 64, 0]];
    let colonies = [first, second];
    assert!(view_of(&colonies, OWNER).marks.is_empty(), "held by the first claim, or by none");
    assert_eq!(view_of(&colonies, STRANGER).marks.iter().map(|m| m.pos).collect::<Vec<_>>(), [[0, 64, 0]]);
}

#[test]
fn raids_come_before_fires_and_fires_go_nearest_first() {
    let stride = map::FIRE_MERGE_RADIUS + 2;
    let mut colonies: Vec<Colony> = (0..10)
        .map(|k| {
            let cx = k * 9 * 16;
            let mut c = colony(claim(OWNER, [cx, 64, 0], 4));
            for i in 0..20 {
                let x = cx - 40 + (i % 5) * stride;
                let z = -40 + (i / 5) * stride;
                c.fires.push([x, 64, z]);
            }
            c
        })
        .collect();
    let mut raided = colony(claim(OWNER, [4000, 64, 0], 4));
    raided.raid = Some([4100, 64, 0]);
    colonies.push(raided);
    let v = view_of(&colonies, OWNER);
    assert_eq!(v.marks.len(), map::MAX_MARKERS);
    assert!(v.marks.iter().any(|m| m.letter == map::RAID_LETTER));
    // The fires kept are the nearest: every kept distance is at most every dropped distance.
    let dist = |p: [i32; 3]| i64::from(p[0]).pow(2) + i64::from(p[2]).pow(2);
    let kept: Vec<i64> = v.marks.iter().filter(|m| m.letter == map::FIRE_LETTER).map(|m| dist(m.pos)).collect();
    let worst = kept.iter().copied().max().unwrap();
    let all: Vec<i64> = colonies.iter().flat_map(|c| c.fires.iter()).map(|&p| dist(p)).collect();
    let dropped = all.len() - kept.len();
    assert!(all.iter().filter(|&&d| d > worst).count() <= dropped, "{kept:?}");
    assert!(kept.contains(&all.iter().copied().min().unwrap()));
}

#[test]
fn walking_among_the_same_marks_gives_the_same_view() {
    let mut c = colony(claim(OWNER, [0, 64, 0], 4));
    c.fires = vec![[10, 64, 0], [-10, 64, 0], [0, 64, 20]];
    let areas = Areas::new(vec![c.claim.clone()]);
    let cs = [c];
    let visited = Visited::from([(OWNER, vec![seen(-40, FactionKind::CivilGuild), seen(40, FactionKind::Pirates)])]);
    let a = map::view(&areas, &cs, &visited, &Roster::new(1), OWNER, [12, 64, 0]);
    let b = map::view(&areas, &cs, &visited, &Roster::new(1), OWNER, [-12, 64, 0]);
    assert_eq!(a.areas.len(), 3);
    assert_eq!(a, b);
}

#[test]
fn the_client_refuses_a_view_over_any_cap() {
    let area = |runs: Vec<[i32; 3]>| map::Area { id: "a".into(), color: 0, label: String::new(), runs, faction: None, discovered: false };
    let mark = map::Mark { id: "m".into(), letter: 'F', color: 0, pos: [0, 0, 0] };
    let send = |areas: Vec<map::Area>, marks: Vec<map::Mark>| map::decode(&[serde_json::to_string(&map::View { areas, marks, biome_titles: false }).unwrap()]);
    let huge = area(vec![[0, i32::MIN, i32::MAX]]);
    assert_eq!(huge.chunk_count(), 1 << 32);
    assert!(send(vec![huge], Vec::new()).is_err());
    assert!(send(vec![area(Vec::new()); map::MAX_AREAS + 1], Vec::new()).is_err());
    assert!(send(Vec::new(), vec![mark; map::MAX_MARKERS + 1]).is_err());
    assert!(send(vec![area(vec![[0, 0, map::MAX_CHUNKS as i32]])], Vec::new()).is_err());
    assert!(send(vec![area(vec![[0, 1, map::MAX_CHUNKS as i32]])], Vec::new()).is_ok());
    assert!(map::decode(&[" ".repeat(map::MAX_BYTES), "{\"areas\":[],\"marks\":[]}".into()]).is_err());
}

#[test]
fn colony_that_does_not_fit_is_left_out_whole() {
    let colonies: Vec<Colony> = (0..26).map(|i| colony(claim(OWNER, [i * 9 * 16, 64, 0], 4))).collect();
    let v = view_of(&colonies, OWNER);
    assert_eq!(v.areas.len(), 25);
    assert_eq!(v.areas.iter().map(|a| a.chunk_count()).sum::<u64>(), 25 * 81);
    assert!(v.areas.iter().all(|a| a.chunk_count() == 81));
}

#[test]
fn runs_round_trip_to_the_same_chunks() {
    let chunks = vec![[3, 1], [1, 1], [2, 1], [7, 4], [1, 1]];
    let mut expanded = map::expand(&map::runs(&chunks));
    expanded.sort();
    assert_eq!(expanded, vec![[1, 1], [2, 1], [3, 1], [7, 4]]);
}

#[test]
fn colour_is_from_the_palette() {
    assert!(map::PALETTE.contains(&map::colour_of([1234, 64, -987])));
}

#[test]
fn revealed_captive_marks_members_only_and_drops_when_ended() {
    use super::downed_fate::Kidnapped;
    use super::kidnap::{KidnappedRecord, Reveal};

    let mut camp = Camp::new(OWNER, "Haven", [0, 64, 0]);
    camp.permissions.set_rank(FRIEND, Rank::Friend);
    camp.permissions.set_rank(HOSTILE, Rank::Hostile);
    camp.enlist(101, "Ada", 100);
    let col = camp.colonists.remove(0);
    let info = Kidnapped { record_id: col.id.0, name: "Ada".into(), faction: 6, by_kind: "barbarian".into(), since: 0, ransom: 70, demanded: false };
    let mut rec = KidnappedRecord::new(info, col, 101, 0);
    rec.reveal = Some(Reveal { pos: [250, 64, -120], until: 216, named: true, guards: 2, built: false, sleeper: false, spied: false, read: false });
    camp.kidnapped.push(rec);

    let c = Colony::of(&camp);
    let v_owner = view_of(&[c.clone()], OWNER);
    assert_eq!(v_owner.marks.len(), 1);
    assert_eq!(v_owner.marks[0].letter, map::CAPTIVE_LETTER);
    assert_eq!(v_owner.marks[0].color, map::CAPTIVE_COLOR);
    assert_eq!(v_owner.marks[0].pos, [250, 64, -120]);
    assert_eq!(view_of(&[c.clone()], FRIEND).marks, v_owner.marks);
    assert!(view_of(&[c.clone()], STRANGER).marks.is_empty());
    assert!(view_of(&[c], HOSTILE).marks.is_empty());

    camp.kidnapped[0].reveal = None;
    let c_ended = Colony::of(&camp);
    assert!(view_of(&[c_ended], OWNER).marks.is_empty());
}

fn titles_of(colonies: &[Colony], player: u128) -> Vec<map::TitleRegion> {
    map::title_regions(&view_of(colonies, player).areas, "Entering %s")
}

#[test]
fn a_member_gets_a_title_region_over_the_whole_claim() {
    let regions = titles_of(&[colony(claim(OWNER, [-160, 64, 32], 4))], OWNER);
    assert_eq!(regions.len(), 1);
    let r = &regions[0];
    assert_eq!(r.id, "colony--160-32");
    assert_eq!(r.title, "Entering Camp -160");
    assert_eq!(r.subtitle, None);
    assert_eq!(r.color, map::colour_of([-160, 64, 32]));
    let mut chunks = r.chunks.clone();
    chunks.sort();
    let want: Vec<[i32; 2]> = (-14..=-6).flat_map(|x| (-2..=6).map(move |z| [x, z])).collect();
    assert_eq!(chunks, want);
}

#[test]
fn a_player_who_does_not_know_the_colony_gets_no_title_region() {
    let mut c = claim(OWNER, [0, 64, 0], 4);
    c.perms.set_rank(HOSTILE, Rank::Hostile);
    let colonies = [colony(c)];
    assert!(titles_of(&colonies, STRANGER).is_empty());
    assert!(titles_of(&colonies, HOSTILE).is_empty());
}

#[test]
fn only_known_colonies_get_regions_and_overlap_stays_with_the_first_claim() {
    let colonies = [colony(claim(OWNER, [0, 64, 0], 4)), colony(claim(FRIEND, [128, 64, 0], 4))];
    let regions = titles_of(&colonies, FRIEND);
    assert_eq!(regions.len(), 1);
    assert_eq!(regions[0].title, "Entering Camp 128");
    assert_eq!(regions[0].chunks.len(), 81 - 9);
}

#[test]
fn a_visited_faction_colony_is_titled_by_its_name_without_a_subtitle() {
    let visited = Visited::from([(OWNER, vec![seen(40, FactionKind::CivilGuild)])]);
    let areas = view_knowing(&[], &visited, OWNER).areas;
    let regions = map::title_regions(&areas, "Entering %s");
    assert_eq!(regions.len(), 1);
    assert_eq!(regions[0].title, format!("Entering {}", areas[0].label));
    assert_eq!(regions[0].subtitle, None);
    assert!(map::title_regions(&view_knowing(&[], &visited, STRANGER).areas, "Entering %s").is_empty());
}

#[test]
fn a_faction_area_gets_the_faction_as_subtitle() {
    let mut areas = view_of(&[colony(claim(OWNER, [0, 64, 0], 4))], OWNER).areas;
    areas[0].faction = Some("Iron Pact".into());
    assert_eq!(map::title_regions(&areas, "Entering %s")[0].subtitle.as_deref(), Some("Iron Pact"));
}

#[test]
fn a_colony_name_is_put_into_the_translated_template_once() {
    let mut areas = view_of(&[colony(claim(OWNER, [0, 64, 0], 4))], OWNER).areas;
    areas[0].label = "100%s".into();
    assert_eq!(map::title_regions(&areas, "Du betrittst %s")[0].title, "Du betrittst 100%s");
}

#[test]
fn an_area_without_a_faction_field_still_parses() {
    let area: map::Area = serde_json::from_str(r#"{"id":"a","color":1,"label":"A","runs":[[0,0,0]]}"#).unwrap();
    assert_eq!(area.faction, None);
}

#[test]
fn colony_of_excludes_safe_heat_blocks_and_extinguished_fires() {
    use super::fire::{Cause, Fire, MIN_SIZE};
    let mut camp = Camp::new(OWNER, "Haven", [0, 64, 0]);
    let record = |at, block: &str, size, hp| Fire { at, block: block.into(), size, hp, flam: 1.0, cause: Cause::Adopted, next: 0, visual: None, incident: 1 };
    camp.fires.fires = vec![
        record([0, 64, 0], "minecraft:oak_planks", 0.5, 90.0),
        record([20, 64, 0], "minecraft:campfire", 0.5, 90.0),
        record([21, 64, 0], "minecraft:soul_campfire", 0.5, 90.0),
        record([22, 64, 0], "minecraft:furnace", 0.5, 90.0),
        record([23, 64, 0], "foundry_settlements:fireplace", 0.5, 90.0),
        record([24, 64, 0], "minecraft:white_candle", 0.5, 90.0),
        record([25, 64, 0], "minecraft:torch", 0.5, 90.0),
        record([26, 64, 0], "minecraft:lava", 0.5, 90.0),
        record([27, 64, 0], "minecraft:netherrack", 0.5, 90.0),
        record([28, 64, 0], "minecraft:soul_sand", 0.5, 90.0),
        record([29, 64, 0], "minecraft:soul_soil", 0.5, 90.0),
        record([30, 64, 0], "minecraft:oak_planks", 0.5, 0.0),
        record([31, 64, 0], "minecraft:oak_planks", MIN_SIZE - 0.01, 90.0),
    ];
    let c = Colony::of(&camp);
    assert_eq!(c.fires, vec![[0, 64, 0]]);
    let v = view_of(&[c], OWNER);
    assert_eq!(v.marks.len(), 1);
    assert_eq!(v.marks[0].pos, [0, 64, 0]);
}

#[test]
fn fire_markers_require_a_live_fire_at_the_visual_position() {
    use super::fire::{Cause, Fire};
    let fire = |at, visual| Fire {
        at,
        block: "minecraft:oak_planks".into(),
        size: 0.6,
        hp: 90.0,
        flam: 1.0,
        cause: Cause::Spark,
        next: 0,
        visual,
        incident: 1,
    };
    let records = [
        fire([4, 64, 4], Some([4, 65, 4])),
        fire([8, 64, 4], Some([8, 65, 4])),
        fire([12, 64, 4], None),
    ];
    let positions = map::live_fire_positions(&records, |pos| pos == [4, 65, 4]);
    assert_eq!(positions, [[4, 65, 4]], "stale and missing visuals are omitted");
}

#[test]
fn fires_outside_colony_claim_produce_no_marker() {
    let mut c = colony(claim(OWNER, [0, 64, 0], 4));
    // Claim radius 4 around chunk (0,0) ends at x = 4*16 + 15 = 79; x = 80 is in the rim outside the claim.
    c.fires = vec![[80, 64, 0], [-65, 64, 0], [0, 64, 80]];
    assert!(view_of(&[c], OWNER).marks.is_empty());
}

#[test]
fn dousing_a_fire_removes_its_marker() {
    use super::fire::{Cause, Doused, Fire};
    let mut camp = Camp::new(OWNER, "Haven", [0, 64, 0]);
    camp.fires.fires.push(Fire { at: [4, 64, 4], block: "minecraft:oak_planks".into(), size: 0.6, hp: 90.0, flam: 1.0, cause: Cause::Spark, next: 0, visual: None, incident: 1 });
    assert_eq!(view_of(&[Colony::of(&camp)], OWNER).marks.len(), 1);
    assert!(camp.fires.douse([4, 64, 4], Doused::Beaten, &mut Vec::new()));
    assert!(view_of(&[Colony::of(&camp)], OWNER).marks.is_empty());
}

#[test]
fn nearby_fires_merge_into_one_marker_while_distant_fires_stay_separate() {
    let mut c = colony(claim(OWNER, [0, 64, 0], 4));
    // Cluster 1: connected chain within FIRE_MERGE_RADIUS around (4, 64, 0).
    // Cluster 2: separate blaze far away at (40, 64, 40).
    c.fires = vec![[0, 64, 0], [4, 64, 0], [8, 64, 0], [40, 64, 40], [42, 65, 42]];
    let live_fires = c.fires.clone();
    let v = view_of(&[c], OWNER);
    let mut positions: Vec<[i32; 3]> = v.marks.iter().filter(|m| m.letter == map::FIRE_LETTER).map(|m| m.pos).collect();
    positions.sort();
    assert_eq!(positions, vec![[4, 64, 0], [40, 64, 40]]);
    assert!(positions.iter().all(|pos| live_fires.contains(pos)), "every grouped marker remains on a live fire");
}

#[test]
fn stranger_fire_never_merges_with_or_shifts_member_marker() {
    let mut first = colony(claim(OWNER, [0, 64, 0], 4));
    first.fires = vec![[78, 64, 0]];
    let mut second = colony(claim(STRANGER, [160, 64, 0], 4));
    // Inside STRANGER's claim, 2 blocks from OWNER's fire.
    second.fires = vec![[80, 64, 0]];
    let v = view_of(&[first, second], OWNER);
    assert_eq!(v.marks.len(), 1);
    assert_eq!(v.marks[0].pos, [78, 64, 0]);
}

#[test]
fn near_claim_border_checks_distance_to_claim_edge() {
    // Radius 4 around chunk (0,0) spans x in [-64, 79], z in [-64, 79].
    let c = claim(OWNER, [0, 64, 0], 4);
    assert!(map::near_claim_border(&c, [0, 64, 0], 64));
    assert!(map::near_claim_border(&c, [79 + 64, 64, 0], 64));
    assert!(!map::near_claim_border(&c, [79 + 65, 64, 0], 64));
    assert!(map::near_claim_border(&c, [-64 - 64, 64, 0], 64));
    assert!(!map::near_claim_border(&c, [-64 - 65, 64, 0], 64));
    assert!(map::near_claim_border(&c, [79, 64, 79], 0));
    assert!(!map::near_claim_border(&c, [80, 64, 79], 0));
}

#[test]
fn discovered_colony_stays_on_map_per_player_and_survives_save() {
    let mut c = colony(claim(OWNER, [0, 64, 0], 4));
    c.fires = vec![[4, 64, 4]];
    let colonies = [c];
    let areas = Areas::new(colonies.iter().map(|c| c.claim.clone()).collect());
    let mut seen = Vec::new();
    assert!(!map::discover_colonies(&colonies, &mut seen, [79 + 65, 64, 0], 64));
    assert!(seen.is_empty());
    assert!(map::discover_colonies(&colonies, &mut seen, [79 + 64, 64, 0], 64));
    assert_eq!(seen, vec!["colony-0-0".to_owned()]);
    assert!(!map::discover_colonies(&colonies, &mut seen, [0, 64, 0], 64));

    let discovered = map::DiscoveredColonies::from([(STRANGER, seen)]);
    let round_trip = map::decode_discovered(&map::encode_discovered(&discovered)).unwrap();
    assert_eq!(round_trip, discovered);
    assert_eq!(map::decode_discovered("{}"), Ok(map::DiscoveredColonies::new()));

    // Once discovered, STRANGER still sees the colony area even after walking far away, but not its fires.
    let v = map::view_with_discovered(&areas, &colonies, &Visited::new(), &round_trip, &Roster::new(1), STRANGER, [5000, 64, 5000]);
    assert_eq!(v.areas.len(), 1);
    assert_eq!(v.areas[0].id, "colony-0-0");
    assert!(v.marks.is_empty(), "non-member should not see internal fire markers");

    // Another player who has not approached it still sees nothing.
    let other = map::view_with_discovered(&areas, &colonies, &Visited::new(), &round_trip, &Roster::new(1), FRIEND, [5000, 64, 5000]);
    assert!(other.areas.is_empty());
}

#[test]
fn faction_site_discovery_respects_configurable_radius() {
    let (key, at) = a_colony_site();
    let probe = |_: &sites::SeedSet, _: [i32; 2]| Some(OAK.to_owned());
    let mut known = Vec::new();
    // 4 chunks (64 blocks) + 64 block discovery radius = 128 blocks from center.
    assert!(!Discovery::default().visit_with_radius(OWNER, &mut known, [at[0] + 129, 64, at[2]], 0, 3, 100, 64, probe));
    assert!(!known.iter().any(|s: &Seen| s.key == key));
    let mut discovery = Discovery::default();
    for t in 0..20 {
        discovery.visit_with_radius(OWNER, &mut known, [at[0] + 128, 64, at[2]], t * map::PROBE_EVERY, 3, 100, 64, probe);
    }
    assert!(known.iter().any(|s| s.key == key && s.pos == [at[0], at[2]]));
}

#[test]
fn a_colony_known_only_by_walking_near_is_mapped_but_never_titled() {
    let colonies = [colony(claim(OWNER, [0, 64, 0], 4))];
    let areas = Areas::new(colonies.iter().map(|c| c.claim.clone()).collect());
    let discovered = map::DiscoveredColonies::from([(STRANGER, vec!["colony-0-0".to_owned()])]);
    let view = |player| map::view_with_discovered(&areas, &colonies, &Visited::new(), &discovered, &Roster::new(1), player, [0, 64, 0]);
    let stranger = view(STRANGER);
    assert_eq!(stranger.areas.len(), 1);
    assert!(stranger.areas[0].discovered);
    assert!(map::title_regions(&stranger.areas, "Entering %s").is_empty());
    assert!(!view(OWNER).areas[0].discovered);
    assert_eq!(map::title_regions(&view(OWNER).areas, "Entering %s").len(), 1);
    assert!(view(FRIEND).areas.is_empty());
}
