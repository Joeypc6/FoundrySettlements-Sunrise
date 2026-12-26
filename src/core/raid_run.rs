//! RAIDS R2: the raid runtime, ported from MineColonies' `HordeRaidEvent.java` and `RaidManager.java`
//! (GPL-3.0; see NOTICE): camp fires, preparation, the roster, respawns, the end and what the colony is told.

use super::body::Rng;
use super::camp::Camp;
use super::line::Line;
use super::permissions::Action;
use super::raid_tactics::{self, Tactic};
use super::raiders;
use super::raids::{self, Active, Bar, Culture, Horde, Member, Phase, Replaced, Spawn};
use super::{BlockView, Pos, World};
use crate::line;

/// MineColonies' raid event update (`onUpdate`).
const UPDATE: u64 = 500;
/// How often the running raid is looked at.
const STEP: u64 = 20;
/// Preparation: 3 updates, 6 when the raiders camp within [`NEAR`] of the colony.
const PREPARE: u64 = 3 * UPDATE;
const PREPARE_NEAR: u64 = 6 * UPDATE;
const NEAR: i64 = 100;
/// A raid of at most this many sounds the early horns.
const SMALL: u32 = 5;
/// "Only %s raiders left" from here down.
const FEW: u32 = 5;
pub const CAMPFIRE: &str = "minecraft:campfire";

/// Why a raid is over.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ending {
    /// All gone, or fewer than a tenth left.
    Defeated,
    /// The fourth nightfall.
    Nightfall,
    /// More than half the colony was lost.
    Mercy,
    Peaceful,
    /// Nobody of it came: neither won nor lost.
    CalledOff,
}

/// The raiders still in the raid, loaded or not.
pub fn alive(raid: &Active) -> u32 {
    raid.points.iter().map(|p| p.members.len() as u32).sum()
}

/// Whether the raider belongs to the camp's raid.
pub fn on_roster(camp: &Camp, uuid: u128) -> bool {
    camp.raids.active.as_ref().is_some_and(|a| a.points.iter().any(|p| p.members.iter().any(|m| m.uuid == uuid)))
}

pub(crate) fn receivers(camp: &Camp) -> Vec<u128> {
    camp.permissions.who_can(camp.owner, Action::ReceiveMessages)
}

fn colony_heart(camp: &Camp) -> Pos {
    camp.hall.unwrap_or(camp.center)
}

/// The compass direction of `to` as seen from `from`.
pub fn direction(from: Pos, to: Pos) -> Line {
    let (dx, dz) = (f64::from(to[0] - from[0]), f64::from(to[2] - from[2]));
    let degrees = dx.atan2(-dz).to_degrees().rem_euclid(360.0);
    match ((degrees + 22.5) / 45.0) as u32 % 8 {
        0 => line!("raid.foundry_settlements.north", "north"),
        1 => line!("raid.foundry_settlements.north_east", "north-east"),
        2 => line!("raid.foundry_settlements.east", "east"),
        3 => line!("raid.foundry_settlements.south_east", "south-east"),
        4 => line!("raid.foundry_settlements.south", "south"),
        5 => line!("raid.foundry_settlements.south_west", "south-west"),
        6 => line!("raid.foundry_settlements.west", "west"),
        _ => line!("raid.foundry_settlements.north_west", "north-west"),
    }
}

fn warning(culture: Culture, horde: &Horde, from: Line, colony: &str) -> Line {
    let (who, colony) = (culture.title(), colony.to_owned());
    match horde.size() {
        1 => line!("message.foundry_settlements.raid_warning_small", "Strangers have been spotted: %s, to the %s of %s!", who, from, colony),
        2 => line!("message.foundry_settlements.raid_warning_medium", "Colonists report rumours of %s to the %s of %s!", who, from, colony),
        3 => line!("message.foundry_settlements.raid_warning_big", "Buckle up! %s are coming from the %s for %s!", who, from, colony),
        _ => line!("message.foundry_settlements.raid_warning_huge", "A huge horde of %s is coming from the %s toward %s, and they are not here to play!", who, from, colony),
    }
}

fn beaten(culture: Culture, from: Line) -> Line {
    match culture {
        Culture::Barbarian => line!("message.foundry_settlements.raid_beaten_barbarian", "The Barbarians from the %s met their match and were defeated.", from),
        Culture::Pirate => line!("message.foundry_settlements.raid_beaten_pirate", "The Pirates from the %s decided that without a ship, a pirate's life is a poor career choice.", from),
        Culture::Egyptian => line!("message.foundry_settlements.raid_beaten_egyptian", "The ancient mummies from the %s have returned to dust.", from),
        Culture::Norsemen => line!("message.foundry_settlements.raid_beaten_norsemen", "The Norsemen from the %s have departed for Valhalla.", from),
        Culture::Amazon => line!("message.foundry_settlements.raid_beaten_amazon", "The Amazon warriors from the %s have been pushed back into the forest.", from),
        Culture::Illager => line!("message.foundry_settlements.raid_beaten_illager", "The Illagers from the %s have been driven off.", from),
        Culture::Construct => line!("message.foundry_settlements.raid_beaten_construct", "The last machine from the %s has wound down.", from),
    }
}

fn end_line(variant: u64, colony: &str) -> Line {
    let colony = colony.to_owned();
    match variant % 3 {
        0 => line!("message.foundry_settlements.raid_won_0", "Victory! %s successfully defended against the invaders!", colony),
        1 => line!("message.foundry_settlements.raid_won_1", "You defended %s against the raiders; they were a poor match for your defences!", colony),
        _ => line!("message.foundry_settlements.raid_won_2", "Together, the brave defenders of %s stood tall and drove the invaders into the shadows!", colony),
    }
}

fn horn(culture: Culture, initial: u32) -> &'static str {
    match culture {
        Culture::Egyptian => "foundry_settlements:raid.desert.desert_raid_warning",
        _ if initial <= SMALL => "foundry_settlements:raid.raid_alert_early",
        _ => "foundry_settlements:raid.raid_alert",
    }
}

fn victory(initial: u32) -> &'static str {
    if initial <= SMALL { "foundry_settlements:raid.raid_won_early" } else { "foundry_settlements:raid.raid_won" }
}

pub(super) fn bar(camp: &Camp, raid: &Active) -> Bar {
    let from = raid.points.first().map_or(colony_heart(camp), |p| p.spawn);
    let progress = if raid.landing.is_some() {
        1.0
    } else if super::raid_ships::has_ship(raid) {
        let left = super::raid_ships::spawners_left(raid);
        if left > 0 {
            (left as f32 / super::raid_ships::spawners_initial(raid).max(1) as f32).min(1.0)
        } else {
            (alive(raid) as f32 / raid.initial.max(1) as f32).min(0.15)
        }
    } else {
        (alive(raid) as f32 / raid.initial.max(1) as f32).min(1.0)
    };
    let side = direction(colony_heart(camp), from);
    let title = match raid.tactic {
        Tactic::Assault => line!("raid.foundry_settlements.bar", "%s - %s", raid.culture.title(), side),
        way => line!("raid.foundry_settlements.bar_tactic", "%s - %s - %s", raid.culture.title(), way.title(), side),
    };
    Bar {
        key: (camp.center, raid.bar_id()),
        title,
        progress,
        players: receivers(camp),
    }
}

pub(super) fn centred(p: Pos) -> [f64; 3] {
    [f64::from(p[0]) + 0.5, f64::from(p[1]), f64::from(p[2]) + 0.5]
}

fn between(rng: &mut Rng, low: i32, high: i32) -> i32 {
    low + (rng.next_u64() % (high - low + 1) as u64) as i32
}

/// A standing cell within 3 blocks of `spawn`, off the camp fires.
pub(super) fn muster(w: &dyn World, spawn: Pos, fires: &[Pos], rng: &mut Rng) -> Pos {
    let near = [spawn[0] + between(rng, -3, 3), spawn[1], spawn[2] + between(rng, -3, 3)];
    raids::floor_near(w, near, 1, 3).filter(|p| !fires.contains(&[p[0], p[1] - 1, p[2]])).unwrap_or(spawn)
}

/// `spawnCampFires`: one for every five raiders, 3 to 7 blocks out, three tries each.
pub(super) fn light_fires(w: &mut dyn World, spawn: Pos, size: u32, rng: &mut Rng) -> (Vec<Pos>, Vec<Replaced>) {
    let (mut fires, mut restore) = (Vec::new(), Vec::new());
    for _ in 0..(size / 5).max(1) {
        for _ in 0..3 {
            let angle = f64::from(rng.f32()) * std::f64::consts::TAU;
            let out = f64::from(between(rng, 3, 7));
            let near = [spawn[0] + (out * angle.cos()).round() as i32, spawn[1], spawn[2] + (out * angle.sin()).round() as i32];
            let Some(at) = raids::floor_near(w, near, 0, 3).filter(|p| !fires.contains(p)) else { continue };
            let Some((block, props)) = w.full_state(at) else { continue };
            if w.restore_block(at, CAMPFIRE, &[]) {
                fires.push(at);
                restore.push(Replaced { pos: at, block, props, placed: CAMPFIRE.to_owned() });
                break;
            }
        }
    }
    (fires, restore)
}

/// Spawns a unit into `members`; how many came, its rider included.
pub(super) fn bring(w: &mut dyn World, members: &mut Vec<Member>, spawn: &Spawn) -> usize {
    let kinds = std::iter::once((spawn.kind, spawn.elite)).chain(spawn.rider.map(|r| (r, false)));
    let before = members.len();
    members.extend(w.raider_spawn(spawn).into_iter().zip(kinds).map(|(uuid, (kind, elite))| Member { uuid, kind: kind.to_owned(), elite, turned_record: None }));
    members.len() - before
}

/// The warnings, the horn and the boss bar of a raid that is out.
fn announce(camp: &mut Camp, w: &mut dyn World, raid: &Active) {
    let heart = colony_heart(camp);
    if raid.landing.is_none() {
        for point in &raid.points {
            let note = warning(raid.culture, &point.horde, direction(heart, point.spawn), &camp.name);
            camp.rt.jail.notes.push(note);
        }
    }
    let way = raid_tactics::notice(camp, raid);
    camp.rt.jail.notes.extend(way);
    w.raid_sound(&receivers(camp), horn(raid.culture, raid.initial));
    w.raid_bar(&bar(camp, raid));
}

/// Puts a planned raid into the world (camp fires, raiders, warnings); true once it is out.
/// `raids::start` records it then.
pub fn launch(camp: &mut Camp, w: &mut dyn World, raid: &mut Active) -> bool {
    let mut rng = Rng::new(raid.started ^ (camp.center[0] as u64).rotate_left(24) ^ (camp.center[2] as u64).rotate_left(48) ^ 0x5241_4944);
    if raid.tactic == Tactic::Skyfall {
        if super::raid_pods::prepare(camp, w, raid, &mut rng) {
            raid.updated = raid.started;
            announce(camp, w, raid);
            return true;
        }
        raid.tactic = Tactic::Assault;
    }
    let hordes: Vec<Horde> = raid.points.iter().map(|p| p.horde).collect();
    let units = raiders::units(raid.culture, &hordes, raid.tier, raid.amount);
    let heart = colony_heart(camp);
    let mut room = camp.rt.raid_settings.max_raiders.max(0) as usize + 1;
    let mut any_land = false;
    let raid_faction = raid.faction.unwrap_or_else(|| super::kidnap::faction_for_culture(raid.culture));
    let mut turned_pending = super::turned::pick_for_raid(camp, raid_faction);
    let sites = raids::buildings(camp);
    let mut failed_ships = Vec::new();
    for (idx, (point, list)) in raid.points.iter_mut().zip(units).enumerate() {
        if point.ship {
            let mut placed = super::raid_ships::place(w, point, raid.culture, &mut rng);
            if !placed {
                for _ in 0..5 {
                    let Some(cand) = raids::spawn_point(w, heart, &sites, &mut rng) else { continue };
                    if !super::raid_ships::fits(w, cand, raid.culture, point.ship_amount.max(1)) {
                        continue;
                    }
                    point.spawn = cand;
                    if super::raid_ships::place(w, point, raid.culture, &mut rng) {
                        placed = true;
                        break;
                    }
                }
            }
            if placed {
                super::raid_ships::spawn_landing(w, point, raid.culture, raid.level, raid.diff_mod, raid.tier, heart, &mut room);
            } else {
                point.ship = false;
                failed_ships.push(idx);
            }
            continue;
        }
        any_land = true;
        let (fires, restore) = if raid.culture == Culture::Construct { Default::default() } else { light_fires(w, point.spawn, point.horde.total(), &mut rng) };
        let replace_idx = turned_pending
            .and_then(|_| list.iter().rposition(|u| u.rider.is_none() && !u.elite).or_else(|| list.iter().position(|u| u.rider.is_none())));
        for (ui, unit) in list.into_iter().enumerate() {
            let size = 1 + usize::from(unit.rider.is_some());
            if size > room {
                continue;
            }
            let at = centred(muster(w, point.spawn, &fires, &mut rng));
            if Some(ui) == replace_idx {
                if let Some(rec_id) = turned_pending {
                    if let Some(tspawn) = super::turned::build_spawn(camp, rec_id, raid.culture, at, raid.level, raid.diff_mod, raid.tier) {
                        if let Some(uuid) = w.turned_spawn(&tspawn) {
                            point.members.push(Member {
                                uuid,
                                kind: super::turned::ENTITY.to_owned(),
                                elite: false,
                                turned_record: Some(rec_id),
                            });
                            room -= 1;
                            turned_pending = None;
                            continue;
                        }
                    }
                }
            }
            let spawn = Spawn { kind: unit.kind, at, level: raid.level, diff_mod: raid.diff_mod, tier: raid.tier, elite: unit.elite, rider: unit.rider };
            room -= bring(w, &mut point.members, &spawn);
        }
        point.campfires = fires;
        point.restore = restore;
    }
    for idx in failed_ships.into_iter().rev() {
        raid.points.remove(idx);
    }
    raid.initial = alive(raid);
    if !any_land {
        raid.phase = Phase::Raiding;
    }
    if raid.initial == 0 && super::raid_ships::spawners_left(raid) == 0 {
        for point in &mut raid.points {
            camp.raids.restore.append(&mut point.restore);
            camp.raids.restore.append(&mut point.ship_blocks);
        }
        restore(camp, w);
        return false;
    }
    raid.updated = raid.started;
    match raid.tactic {
        Tactic::Siege => {
            if !super::raid_siege::pitch(camp, w, raid, &mut rng) {
                raid.tactic = Tactic::Assault;
            }
        }
        Tactic::Sappers => {
            for point in &mut raid.points {
                point.waypoints = super::raid_sappers::waypoints(camp, w, point.spawn);
            }
        }
        _ => {}
    }
    announce(camp, w, raid);
    true
}

/// Puts back what raids replaced, as the ground loads; a block somebody else put there since stays.
fn restore(camp: &mut Camp, w: &mut dyn World) {
    put_back(w, &mut camp.raids.restore);
}

/// Restores the replaced blocks whose ground is loaded, and forgets those done with.
pub(super) fn put_back(w: &mut dyn World, replaced: &mut Vec<Replaced>) {
    replaced.retain(|r| {
        let Some((now, _)) = w.full_state(r.pos) else { return true };
        let ours = r.is_placed(&now) || w.block(r.pos) == BlockView::Air;
        ours && now != r.block && !w.restore_block(r.pos, &r.block, &r.props)
    });
}

/// The running raid is over: raiders, camp fires and the bar go, the history is written.
pub fn end(camp: &mut Camp, w: &mut dyn World, why: Ending) {
    if camp.raids.active.is_none() {
        return;
    }
    super::kidnap::free_all(camp, w);
    super::raid_fate::spill_all_loot(camp, w);
    super::raid_fate::drop_stunned(camp, w);
    let fought = !matches!(why, Ending::Peaceful | Ending::CalledOff);
    let Some(raid) = camp.raids.active.as_mut() else { return };
    let mut blocks = Vec::new();
    let mut ship_blocks = Vec::new();
    let mut ended_turned = Vec::new();
    for point in &mut raid.points {
        for member in point.members.drain(..) {
            // The downed lie on until captured or dead.
            if why == Ending::Peaceful || !camp.raid_ai.fates.is_down(member.uuid) {
                w.raider_remove(member.uuid);
                if let Some(rec_id) = member.turned_record {
                    ended_turned.push(rec_id);
                }
            }
        }
        point.campfires.clear();
        point.spawners.clear();
        point.clear_spawners.clear();
        blocks.append(&mut point.restore);
        ship_blocks.append(&mut point.ship_blocks);
    }
    let (culture, initial, bar) = (raid.culture, raid.initial, raid.bar_id());
    let spawns: Vec<Pos> = raid.points.iter().map(|p| p.spawn).collect();
    super::mobs::illagers::ended(camp, culture);
    camp.raids.restore.append(&mut blocks);
    if why == Ending::Defeated {
        camp.raids.ship_restore.append(&mut ship_blocks);
    } else {
        camp.raids.restore.append(&mut ship_blocks);
    }
    w.raid_bar_remove((camp.center, bar));
    if why == Ending::Peaceful {
        camp.rt.jail.notes.push(line!("message.foundry_settlements.raid_peace", "The raiders are gone: there are no raids on peaceful."));
    } else if why == Ending::CalledOff {
        camp.rt.jail.notes.push(line!("message.foundry_settlements.raid_called_off", "The raiders never came. The raid is off."));
    } else {
        if why == Ending::Defeated {
            let heart = colony_heart(camp);
            for spawn in spawns {
                camp.rt.jail.notes.push(beaten(culture, direction(heart, spawn)));
            }
            // VILLAGES-V7: raid victory grants Hero of the Village.
            camp.rt.advancements.push(super::camp::VillageAdvancement::HeroOfTheVillage);
        }
        let note = if camp.raids.active.as_ref().is_some_and(|a| a.mercy) {
            line!("message.foundry_settlements.raid_mercy", "Defeat! The raiders took what they came for and will return another day.")
        } else {
            end_line(w.time() / STEP, &camp.name)
        };
        camp.rt.jail.notes.push(note);
        w.raid_sound(&receivers(camp), victory(initial));
    }
    let average = raids::spacing(camp).1;
    if let Some(outcome) = camp.raids.finish(average, fought) {
        if fought {
            let now = w.time();
            camp.story.raid_over(outcome, now);
            if outcome.mercy {
                camp.on_raiders_broke_us(now);
            } else if outcome.held_off {
                camp.on_raid_held_off(now);
            }
        }
    }
    restore(camp, w);
    for rec_id in ended_turned {
        super::turned::on_raid_ended(camp, rec_id);
    }
}

/// A loaded standing cell for a raider that was unloaded: its spawn point, else on the way to the colony.
fn way_back(w: &dyn World, spawn: Pos, heart: Pos) -> Option<Pos> {
    (0..=10).find_map(|k| {
        let along = |a: i32, b: i32| a + (b - a) * k / 10;
        raids::floor_near(w, [along(spawn[0], heart[0]), along(spawn[1], heart[1]), along(spawn[2], heart[2])], 8, 3)
    })
}

/// MineColonies' respawn: a raider that is neither dead nor captured but not loaded comes back as a new one.
fn respawn(camp: &Camp, w: &mut dyn World, raid: &mut Active) {
    let heart = colony_heart(camp);
    let (level, diff_mod, tier) = (raid.level, raid.diff_mod, raid.tier);
    for point in &mut raid.points {
        let mut at = None;
        for member in &mut point.members {
            if camp.raid_ai.fates.is_down(member.uuid) || w.raider_pos(member.uuid).is_some() {
                continue;
            }
            let Some(cell) = at.or_else(|| way_back(w, point.spawn, heart)) else { break };
            at = Some(cell);
            if let Some(rec_id) = member.turned_record {
                if let Some(tspawn) = super::turned::build_spawn(camp, rec_id, raid.culture, centred(cell), level, diff_mod, tier) {
                    if let Some(uuid) = w.turned_spawn(&tspawn) {
                        member.uuid = uuid;
                    }
                }
                continue;
            }
            let Some(kind) = raiders::unit_id(&member.kind) else { continue };
            let spawn = Spawn { kind, at: centred(cell), level, diff_mod, tier, elite: member.elite, rider: None };
            if let Some(&uuid) = w.raider_spawn(&spawn).first() {
                member.uuid = uuid;
            }
        }
    }
}

/// How long raiders wait at `spawn` before they march on `heart`.
pub(super) fn preparation(spawn: Pos, heart: Pos) -> u64 {
    let (dx, dz) = (i64::from(spawn[0] - heart[0]), i64::from(spawn[2] - heart[2]));
    if dx * dx + dz * dz < NEAR * NEAR { PREPARE_NEAR } else { PREPARE }
}

fn prepare_ticks(camp: &Camp, raid: &Active) -> u64 {
    raid.points.first().map_or(PREPARE, |p| preparation(p.spawn, colony_heart(camp)))
}

/// Every camp tick: the running raid's phases and its end.
pub fn tick(camp: &mut Camp, w: &mut dyn World) {
    let now = w.time();
    if now % (5 * STEP) == 0 && !camp.raids.restore.is_empty() {
        restore(camp, w);
    }
    if camp.raids.active.is_none() {
        return;
    }
    if w.peaceful() {
        return end(camp, w, Ending::Peaceful);
    }
    if now % STEP != 0 {
        return;
    }
    let Some(mut raid) = camp.raids.active.take() else { return };
    for point in &mut raid.points {
        super::raid_ships::prune_spawners(w, point);
    }
    let left = alive(&raid);
    let is_ship = super::raid_ships::has_ship(&raid);
    let spawners = super::raid_ships::spawners_left(&raid);
    let over = if raid.mercy {
        Some(Ending::Mercy)
    } else if raid.landing.is_none() && ((is_ship && spawners == 0 && left == 0) || (!is_ship && (left == 0 || left < raid.initial / 10))) {
        Some(Ending::Defeated)
    } else if raid.nights_left < 0 {
        Some(Ending::Nightfall)
    } else {
        None
    };
    if let Some(why) = over {
        camp.raids.active = Some(raid);
        return end(camp, w, why);
    }
    if raid.landing.is_some() {
        super::raid_pods::step(camp, w, &mut raid);
        let nobody = raid.landing.is_none() && raid.initial == 0;
        w.raid_bar(&bar(camp, &raid));
        camp.raids.active = Some(raid);
        if nobody {
            end(camp, w, Ending::CalledOff);
            super::endgame::landing_failed(camp, now);
        }
        return;
    }
    if raid.tactic == Tactic::Siege {
        super::raid_siege::settle(w, &mut raid);
    }
    if raid.siege.is_some() {
        super::raid_siege::step(camp, w, &mut raid);
    }
    let charge_at = if raid.charge_at == 0 { raid.started + prepare_ticks(camp, &raid) } else { raid.charge_at };
    if raid.phase == Phase::Preparing && raid.siege.is_none() && now >= charge_at {
        raid.phase = Phase::Raiding;
        if raid.tactic == Tactic::Split {
            camp.rt.jail.notes.push(line!("message.foundry_settlements.raid_split_charge", "The raiders are charging from every side!"));
        }
    }
    if now >= raid.updated + UPDATE {
        raid.updated = now;
        // Besiegers out of sight wait at their camp instead of turning up nearer.
        if raid.siege.is_none() {
            respawn(camp, w, &mut raid);
        }
        let heart = colony_heart(camp);
        let cap = camp.rt.raid_settings.max_raiders.max(0) as usize + 1;
        let mut room = cap.saturating_sub(alive(&raid) as usize);
        let (culture, level, diff_mod, tier) = (raid.culture, raid.level, raid.diff_mod, raid.tier);
        for point in &mut raid.points {
            super::raid_ships::spawn_landing(w, point, culture, level, diff_mod, tier, heart, &mut room);
        }
    }
    let glow = if is_ship { spawners == 0 } else { u64::from(alive(&raid)) * 100 < u64::from(raid.initial) * 15 };
    if glow {
        for member in raid.points.iter().flat_map(|p| &p.members) {
            w.raider_glow(member.uuid);
        }
    }
    w.raid_bar(&bar(camp, &raid));
    camp.raids.active = Some(raid);
    super::turned::check_sight(camp, w, now);
}

/// A nightfall, before the schedule: the running raid counts its nights and defeated ships depart.
pub fn nightfall(camp: &mut Camp, w: &mut dyn World) {
    if !camp.raids.ship_restore.is_empty() {
        camp.raids.restore.append(&mut camp.raids.ship_restore);
        restore(camp, w);
    }
    if let Some(raid) = camp.raids.active.as_mut() {
        raid.nights_left = raid.nights_left.saturating_sub(1);
    }
}

pub(crate) fn drop_member(camp: &mut Camp, uuid: u128) -> bool {
    drop_member_at(camp, uuid).is_some()
}

fn drop_member_at(camp: &mut Camp, uuid: u128) -> Option<usize> {
    let raid = camp.raids.active.as_mut()?;
    for (pi, point) in raid.points.iter_mut().enumerate() {
        if let Some(i) = point.members.iter().position(|m| m.uuid == uuid) {
            point.members.remove(i);
            return Some(pi);
        }
    }
    None
}

/// A raider of the raid died; false when it is not one.
pub fn died(camp: &mut Camp, uuid: u128) -> bool {
    let Some(pi) = drop_member_at(camp, uuid) else {
        return false;
    };
    camp.raids.raider_dead();
    if let Some(raid) = camp.raids.active.as_mut() {
        if let Some(point) = raid.points.get_mut(pi) {
            super::raid_ships::on_kill(point);
        }
        let left = alive(raid);
        if !super::raid_ships::has_ship(raid) && (1..=FEW).contains(&left) && !raid.few_said {
            raid.few_said = true;
            camp.rt.jail.notes.push(line!("message.foundry_settlements.raid_few", "Only %s raiders left!", left));
        }
    }
    true
}

/// A raider was taken prisoner: it leaves the raid and never comes back.
pub fn captured(camp: &mut Camp, uuid: u128) -> bool {
    drop_member(camp, uuid)
}

/// Somebody hit a raider of the raid: the waiting at the camp fires is over.
pub fn hit(camp: &mut Camp, uuid: u128) -> bool {
    if !on_roster(camp, uuid) {
        return false;
    }
    if let Some(raid) = camp.raids.active.as_mut() {
        raid.phase = Phase::Raiding;
    }
    true
}
