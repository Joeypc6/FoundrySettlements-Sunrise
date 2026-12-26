//! The Frontier minimap view (optional, `specs/MAP.md`). The server builds each player's view from what
//! that player may know; nothing here reads the world. Areas are cached per claim layout and rebuilt only
//! when the claims change.

use super::Pos;
use super::camp::Camp;
use super::claims::{self, Claim};
use super::diplomacy::Roster;
use super::factions::FactionKind;
use super::sites::{self, SeedSet, SiteKey};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Areas one player is sent.
pub const MAX_AREAS: usize = 32;
/// Chunks one player is sent, over all their areas (Frontier allows 4096 per source).
pub const MAX_CHUNKS: usize = 2048;
/// Point markers one player is sent.
pub const MAX_MARKERS: usize = 128;
/// The most bytes of view JSON one player is sent.
pub const MAX_BYTES: usize = 16 * 1024;
/// Characters of a label that are sent.
pub const MAX_LABEL: usize = 48;
/// A faction site is visited from its claim radius plus 32 blocks.
pub const VISIT_REACH: i32 = claims::CLAIM_RADIUS * 16 + 32;
/// Default blocks outside a colony's border at which it is discovered on the map.
pub const DEFAULT_DISCOVERY_RADIUS: i32 = 64;
/// Faction sites kept per player, the oldest forgotten first.
pub const MAX_SEEN: usize = 128;
/// Ticks between two structure lookups for one player.
pub const PROBE_EVERY: u64 = 100;
/// Lookup results kept in memory.
const MAX_PROBED: usize = 4096;

/// One colour per colony, picked by its centre (saved colonies have no other stable key).
pub const PALETTE: [u32; 8] = [0x3AB3DA, 0xE67E22, 0x2ECC71, 0x9B59B6, 0xF1C40F, 0xE84393, 0x16A085, 0xECF0F1];
pub const RAID_COLOR: u32 = 0xE74C3C;
pub const FIRE_COLOR: u32 = 0xFF7A1A;
pub const INFEST_LETTER: char = 'I';
pub const INFEST_COLOR: u32 = 0x8BC34A;
pub const CAPTIVE_COLOR: u32 = super::markers::CAPTIVE_COLOR;
pub const RAID_LETTER: char = 'R';
pub const FIRE_LETTER: char = 'F';
pub const CAPTIVE_LETTER: char = super::markers::CAPTIVE_LETTER;
/// Fires within this Chebyshev distance are merged into a single minimap marker.
pub const FIRE_MERGE_RADIUS: i32 = super::fire::INCIDENT_GAP;

/// Whether a fire record is an active, unwanted fire eligible for a minimap marker.
pub fn is_unwanted_fire(fire: &super::fire::Fire) -> bool {
    fire.hp > 0.0
        && fire.size >= super::fire::MIN_SIZE
        && !super::fire_materials::is_safe_heat_or_light(&fire.block)
        && !super::fire_materials::is_intentional_fire_base(&fire.block)
}

/// Positions of unwanted fire records whose visual is confirmed to still be fire in the world.
pub fn live_fire_positions(fires: &[super::fire::Fire], is_fire: impl Fn(Pos) -> bool) -> Vec<Pos> {
    fires
        .iter()
        .filter(|fire| is_unwanted_fire(fire))
        .filter_map(|fire| fire.visual.filter(|&pos| is_fire(pos)))
        .collect()
}

/// Merges nearby fire positions (connected components within `radius` Chebyshev) into one centroid per blaze.
pub fn merge_fires(fires: &[Pos], radius: i32) -> Vec<Pos> {
    let mut unique = fires.to_vec();
    unique.sort_unstable();
    unique.dedup();
    let mut visited = vec![false; unique.len()];
    let mut out = Vec::new();
    let mut stack = Vec::new();
    for start in 0..unique.len() {
        if visited[start] {
            continue;
        }
        visited[start] = true;
        stack.push(start);
        let (mut sx, mut sy, mut sz, mut count) = (0i64, 0i64, 0i64, 0i64);
        let mut component = Vec::new();
        while let Some(i) = stack.pop() {
            let p = unique[i];
            component.push(p);
            sx += i64::from(p[0]);
            sy += i64::from(p[1]);
            sz += i64::from(p[2]);
            count += 1;
            for j in 0..unique.len() {
                if !visited[j] {
                    let q = unique[j];
                    let d = (p[0] - q[0]).abs().max((p[1] - q[1]).abs()).max((p[2] - q[2]).abs());
                    if d <= radius {
                        visited[j] = true;
                        stack.push(j);
                    }
                }
            }
        }
        let centroid = [(sx / count) as i32, (sy / count) as i32, (sz / count) as i32];
        let nearest = |p: &Pos| {
            let dx = i128::from(p[0]) - i128::from(centroid[0]);
            let dy = i128::from(p[1]) - i128::from(centroid[1]);
            let dz = i128::from(p[2]) - i128::from(centroid[2]);
            (dx * dx + dy * dy + dz * dz, *p)
        };
        out.push(component.into_iter().min_by_key(nearest).expect("fire cluster has a member"));
    }
    out
}

/// What the server knows of one colony: its claim, its fires, its raid if announced, and revealed captive camps.
#[derive(Clone, Debug)]
pub struct Colony {
    pub claim: Claim,
    pub fires: Vec<Pos>,
    /// The announced raid's spawn point; None while only scheduled.
    pub raid: Option<Pos>,
    /// Revealed captive outposts and quest spots (`core/markers.rs`, KIDNAP K8).
    pub captives: Vec<super::markers::MapMarker>,
    pub dangers: Vec<super::mobs::Danger>,
    /// One place per outbreak with a living hive: outbreak (or site) key and place.
    pub infest: Vec<(String, Pos)>,
}

impl Colony {
    pub fn of(camp: &Camp) -> Colony {
        Self::with_old_dangers(camp, camp.rt.rules.old_dangers)
    }

    pub fn with_old_dangers(camp: &Camp, enabled: bool) -> Colony {
        Colony {
            claim: Claim::of(camp),
            fires: camp.fires.fires.iter().filter(|f| is_unwanted_fire(f)).map(|f| f.at).collect(),
            raid: camp.raids.active.as_ref().and_then(|a| a.points.first()).map(|p| p.spawn),
            captives: super::markers::markers(camp),
            dangers: camp.dangers.iter().filter(|d| enabled && !d.cleared).cloned().collect(),
            infest: hive_marks(camp),
        }
    }
}

fn hive_marks(camp: &Camp) -> Vec<(String, Pos)> {
    let mut out: Vec<(String, Pos)> = Vec::new();
    for s in camp.infest_sites.iter().filter(|s| s.kind == super::infest::SiteKind::Hive) {
        let key = match s.outbreak {
            Some(n) if n != 0 => format!("o{n}"),
            _ => format!("s{}", s.id),
        };
        if !out.iter().any(|m| m.0 == key) {
            out.push((key, s.pos));
        }
    }
    out
}

/// A colony's chunks as rows of runs `[z, x_from, x_to]` (inclusive), so a colony costs a few bytes.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Area {
    pub id: String,
    pub color: u32,
    pub label: String,
    pub runs: Vec<[i32; 3]>,
    /// The owning faction's name; None for a player colony.
    #[serde(default)]
    pub faction: Option<String>,
    /// A colony seen only by walking near it: on the map, but never titled "Entering".
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub discovered: bool,
}

impl Area {
    pub fn chunk_count(&self) -> u64 {
        self.runs.iter().map(|r| (i64::from(r[2]) - i64::from(r[1]) + 1).max(0) as u64).fold(0, u64::saturating_add)
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Mark {
    pub id: String,
    pub letter: char,
    pub color: u32,
    pub pos: Pos,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct View {
    pub areas: Vec<Area>,
    pub marks: Vec<Mark>,
}

/// The areas of every colony, rebuilt only when the claims change.
pub struct Areas {
    pub claims: Vec<Claim>,
    /// Aligned with `claims`; None for a colony that owns no chunk.
    areas: Vec<Option<Area>>,
}

/// Stable area id for a player colony.
pub fn colony_id(claim: &Claim) -> String {
    format!("colony-{}-{}", claim.center[0], claim.center[2])
}

/// Whether `at` is within `radius` blocks of `claim`'s chunk border (including inside).
pub fn near_claim_border(claim: &Claim, at: Pos, radius: i32) -> bool {
    let [cx, cz] = claims::chunk(claim.heart());
    let r = claim.radius.max(0);
    let min_x = (cx - r) * 16;
    let max_x = (cx + r + 1) * 16 - 1;
    let min_z = (cz - r) * 16;
    let max_z = (cz + r + 1) * 16 - 1;
    let dx = if at[0] < min_x { min_x - at[0] } else if at[0] > max_x { at[0] - max_x } else { 0 };
    let dz = if at[2] < min_z { min_z - at[2] } else if at[2] > max_z { at[2] - max_z } else { 0 };
    let lim = i64::from(radius.max(0));
    i64::from(dx) * i64::from(dx) + i64::from(dz) * i64::from(dz) <= lim * lim
}

/// Player colonies each player has discovered on the map, saved with the world.
pub type DiscoveredColonies = BTreeMap<u128, Vec<String>>;

pub fn encode_discovered(discovered: &DiscoveredColonies) -> String {
    serde_json::to_string(discovered).unwrap_or_default()
}

pub fn decode_discovered(text: &str) -> Result<DiscoveredColonies, String> {
    serde_json::from_str(text).map_err(|e| e.to_string())
}

/// Records any colony whose border is within `discovery_radius` blocks of `at`; true when one was added.
pub fn discover_colonies(colonies: &[Colony], seen: &mut Vec<String>, at: Pos, discovery_radius: i32) -> bool {
    let mut added = false;
    for colony in colonies {
        if !near_claim_border(&colony.claim, at, discovery_radius) {
            continue;
        }
        let id = colony_id(&colony.claim);
        if !seen.contains(&id) {
            seen.push(id);
            if seen.len() > MAX_SEEN {
                seen.remove(0);
            }
            added = true;
        }
    }
    added
}

impl Areas {
    pub fn new(claims: Vec<Claim>) -> Areas {
        let areas = owned_chunks(&claims)
            .into_iter()
            .zip(&claims)
            .map(|(chunks, c)| {
                let runs = runs(&chunks);
                (!runs.is_empty()).then(|| Area { id: colony_id(c), color: colour_of(c.center), label: label(&c.name), runs, faction: None, discovered: false })
            })
            .collect();
        Areas { claims, areas }
    }
}

/// Keeps the areas when the claims are unchanged, else rebuilds them; true when rebuilt.
pub fn refresh(cache: &mut Option<Areas>, claims: Vec<Claim>) -> bool {
    if cache.as_ref().is_some_and(|a| a.claims == claims) {
        return false;
    }
    *cache = Some(Areas::new(claims));
    true
}

/// A faction site a player has come to; `pos` is its middle block column.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Seen {
    pub key: SiteKey,
    pub pos: [i32; 2],
    pub faction: u8,
}

/// The faction sites each player knows, saved with the world.
pub type Visited = BTreeMap<u128, Vec<Seen>>;

pub fn encode_visited(visited: &Visited) -> String {
    serde_json::to_string(visited).unwrap_or_default()
}

pub fn decode_visited(text: &str) -> Result<Visited, String> {
    serde_json::from_str(text).map_err(|e| e.to_string())
}

/// The seed sites already looked up, and when each player last had one looked up.
#[derive(Default)]
pub struct Discovery {
    probed: BTreeMap<SiteKey, Option<String>>,
    last: BTreeMap<u128, u64>,
}

impl Discovery {
    /// Adds the inhabited seed sites `player` stands near to `seen`; true when one was added. `probe` (the
    /// structure that really starts there) is asked at most once per [`PROBE_EVERY`] and never for a known site.
    #[allow(clippy::too_many_arguments)]
    pub fn visit(&mut self, player: u128, seen: &mut Vec<Seen>, at: Pos, time: u64, seed: i64, inhabited_percent: i32, probe: impl FnOnce(&SeedSet, [i32; 2]) -> Option<String>) -> bool {
        self.visit_with_radius(player, seen, at, time, seed, inhabited_percent, VISIT_REACH - claims::CLAIM_RADIUS * 16, probe)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn visit_with_radius(
        &mut self,
        player: u128,
        seen: &mut Vec<Seen>,
        at: Pos,
        time: u64,
        seed: i64,
        inhabited_percent: i32,
        discovery_radius: i32,
        probe: impl FnOnce(&SeedSet, [i32; 2]) -> Option<String>,
    ) -> bool {
        let mut probe = Some(probe);
        let mut added = false;
        let reach = claims::CLAIM_RADIUS * 16 + discovery_radius.max(0);
        for key in sites::near(seed, at, reach) {
            let SiteKey::Seed { set, cx, cz } = key else { continue };
            if seen.iter().any(|s| s.key == key) {
                continue;
            }
            if !self.probed.contains_key(&key) {
                let due = self.last.get(&player).is_none_or(|&t| time.checked_sub(t).is_none_or(|d| d >= PROBE_EVERY));
                let Some(probe) = probe.take_if(|_| due) else { continue };
                if self.probed.len() >= MAX_PROBED {
                    self.probed.clear();
                }
                self.last.insert(player, time);
                self.probed.insert(key, probe(&sites::SETS[usize::from(set)], [cx, cz]));
            }
            let Some(Some(structure)) = self.probed.get(&key) else { continue };
            let Some(kind) = sites::owner(seed as u64, set, cx, cz, structure, inhabited_percent) else { continue };
            seen.push(Seen { key, pos: sites::centre([cx, cz]), faction: kind.slot() });
            if seen.len() > MAX_SEEN {
                seen.remove(0);
            }
            added = true;
        }
        added
    }
}

fn faction_colour(kind: FactionKind) -> u32 {
    match kind.colour() {
        "blue" => 0x3C44AA,
        "green" => 0x5E7C16,
        "brown" => 0x835432,
        "black" => 0x1D1D21,
        "lime" => 0x80C71F,
        "purple" => 0x8932B8,
        "red" => 0xB02E26,
        "yellow" => 0xFED83D,
        "orange" => 0xF9801D,
        "gray" => 0x474F52,
        _ => 0x9D9D97,
    }
}

/// A known site's area; None once a player's claim holds its middle.
fn faction_area(claims: &[Claim], roster: &Roster, site: &Seen) -> Option<Area> {
    let middle = [site.pos[0], 0, site.pos[1]];
    if claims::claimed_by(claims, middle).is_some() {
        return None;
    }
    let [cx, cz] = claims::chunk(middle);
    let r = claims::CLAIM_RADIUS;
    Some(Area {
        id: format!("faction-{}-{}-{}", site.faction, site.pos[0], site.pos[1]),
        color: faction_colour(FactionKind::from_id(site.faction)?),
        label: label(&roster.get(site.faction)?.name),
        runs: (cz - r..=cz + r).map(|z| [z, cx - r, cx + r]).collect(),
        faction: None,
        discovered: false,
    })
}

/// The view for `player`, from the cached areas, the colonies (in the same order as the claims) and the sites
/// the player knows. It is within every cap by construction: raids are added first, then fires, then the
/// player's colony areas, then discovered colonies, then faction areas, each nearest first.
pub fn view(areas: &Areas, colonies: &[Colony], visited: &Visited, roster: &Roster, player: u128, near: Pos) -> View {
    view_with_discovered(areas, colonies, visited, &DiscoveredColonies::new(), roster, player, near)
}

pub fn view_with_discovered(
    areas: &Areas,
    colonies: &[Colony],
    visited: &Visited,
    discovered: &DiscoveredColonies,
    roster: &Roster,
    player: u128,
    near: Pos,
) -> View {
    let from_near = |p: &Pos| (dist2([p[0], p[2]], [near[0], near[2]]), *p);
    let mut raids: Vec<Pos> = colonies.iter().filter(|c| c.claim.admits(player)).filter_map(|c| c.raid).collect();
    raids.sort_by_key(from_near);
    let mut captives: Vec<super::markers::MapMarker> =
        colonies.iter().filter(|c| c.claim.admits(player)).flat_map(|c| c.captives.iter().cloned()).collect();
    captives.sort_by_key(|m| (from_near(&m.pos), m.id.clone()));
    captives.dedup_by(|a, b| a.id == b.id);
    let held = |p: &Pos| claims::claimed_by(&areas.claims, *p).is_some_and(|i| areas.claims[i].admits(player));
    let held_fires: Vec<Pos> = colonies.iter().flat_map(|c| c.fires.iter().copied()).filter(held).collect();
    let mut fires = merge_fires(&held_fires, FIRE_MERGE_RADIUS);
    fires.sort_by_key(from_near);
    fires.dedup();
    let raids = raids.into_iter().map(|r| Mark { id: format!("raid-{}-{}", r[0], r[2]), letter: RAID_LETTER, color: RAID_COLOR, pos: r });
    let captives = captives.into_iter().map(|m| {
        let letter = match m.id.as_str() {
            id if id.starts_with(super::markers::PVP_PREFIX) => RAID_LETTER,
            id if id.starts_with(super::markers::QUEST_PREFIX) => super::markers::QUEST_LETTER,
            _ => CAPTIVE_LETTER,
        };
        Mark { id: m.id, letter, color: m.colour, pos: m.pos }
    });
    let fires = fires.into_iter().map(|f| Mark { id: format!("fire-{}-{}-{}", f[0], f[1], f[2]), letter: FIRE_LETTER, color: FIRE_COLOR, pos: f });
    let mut dangers: Vec<Mark> = colonies.iter().filter(|c| c.claim.admits(player)).flat_map(|c| c.dangers.iter().map(|d| Mark {
        id: format!("danger-{}-{}-{}-{}", c.claim.center[0], c.claim.center[2], d.id, d.pos[0]), letter: 'D', color: RAID_COLOR, pos: d.pos,
    })).collect();
    dangers.sort_by_key(|m| (from_near(&m.pos), m.id.clone()));

    let mut sites: Vec<Mark> = colonies.iter().filter(|c| c.claim.admits(player)).flat_map(|c| c.infest.iter().map(|(key, pos)| Mark {
        id: format!("infest-{}-{}-{}", c.claim.center[0], c.claim.center[2], key), letter: INFEST_LETTER, color: INFEST_COLOR, pos: *pos,
    })).collect();
    sites.sort_by_key(|m| (from_near(&m.pos), m.id.clone()));

    let mut out = View::default();
    let mut room = MAX_BYTES - json_len(&out);
    for mark in raids.chain(captives).chain(fires).chain(sites).chain(dangers) {
        if out.marks.len() < MAX_MARKERS && take(&mut room, &mark) {
            out.marks.push(mark);
        }
    }
    let mut mine: Vec<usize> = (0..colonies.len()).filter(|&i| colonies[i].claim.admits(player)).collect();
    mine.sort_by_key(|&i| dist2(claims::chunk(colonies[i].claim.heart()), claims::chunk(near)));
    let known_colonies = discovered.get(&player);
    let mut others: Vec<usize> = (0..colonies.len())
        .filter(|&i| !colonies[i].claim.admits(player) && known_colonies.is_some_and(|list| list.contains(&colony_id(&colonies[i].claim))))
        .collect();
    others.sort_by_key(|&i| dist2(claims::chunk(colonies[i].claim.heart()), claims::chunk(near)));
    let mut known: Vec<&Seen> = visited.get(&player).into_iter().flatten().collect();
    known.sort_by_key(|s| dist2(s.pos, [near[0], near[2]]));
    let mine = mine.into_iter().filter_map(|i| areas.areas[i].clone());
    let others = others.into_iter().filter_map(|i| areas.areas[i].clone()).map(|a| Area { discovered: true, ..a });
    let theirs = known.into_iter().filter_map(|s| faction_area(&areas.claims, roster, s));
    let mut chunks = 0;
    for area in mine.chain(others).chain(theirs) {
        let n = area.chunk_count();
        if out.areas.len() < MAX_AREAS && chunks + n <= MAX_CHUNKS as u64 && take(&mut room, &area) {
            chunks += n;
            out.areas.push(area);
        }
    }
    // Picked nearest first; sent in id order, so walking among the same marks resends nothing.
    out.marks.sort_by(|a, b| a.id.cmp(&b.id));
    out.areas.sort_by(|a, b| a.id.cmp(&b.id));
    out
}

fn json_len(item: &impl Serialize) -> usize {
    serde_json::to_string(item).map_or(usize::MAX, |s| s.len())
}

/// Spends the item's bytes (and its comma) from `room`, if they are there.
fn take(room: &mut usize, item: &impl Serialize) -> bool {
    let n = json_len(item).saturating_add(1);
    let fits = n <= *room;
    if fits {
        *room -= n;
    }
    fits
}

fn label(name: &str) -> String {
    name.chars().take(MAX_LABEL).collect()
}

/// The client's reading of the payload parts: anything over a cap is refused before it is expanded.
pub fn decode(parts: &[String]) -> Result<View, String> {
    if parts.iter().map(String::len).fold(0, usize::saturating_add) > MAX_BYTES {
        return Err("minimap view over its byte cap".into());
    }
    let view: View = serde_json::from_str(&parts.concat()).map_err(|e| e.to_string())?;
    let chunks = view.areas.iter().map(Area::chunk_count).fold(0, u64::saturating_add);
    if view.areas.len() > MAX_AREAS || view.marks.len() > MAX_MARKERS || chunks > MAX_CHUNKS as u64 {
        return Err("minimap view over its area, marker or chunk cap".into());
    }
    Ok(view)
}

/// The chunks each colony owns: the square of its claim, minus the chunks an earlier claim holds.
pub fn owned_chunks(claims: &[Claim]) -> Vec<Vec<[i32; 2]>> {
    claims
        .iter()
        .enumerate()
        .map(|(i, c)| {
            let h = claims::chunk(c.heart());
            let r = c.radius.max(0);
            let mut out = Vec::new();
            for z in h[1] - r..=h[1] + r {
                for x in h[0] - r..=h[0] + r {
                    if claims::claimed_by(claims, [x * 16, 0, z * 16]) == Some(i) {
                        out.push([x, z]);
                    }
                }
            }
            out
        })
        .collect()
}

/// Chunks as rows of runs `[z, x_from, x_to]`, sorted and without duplicates.
pub fn runs(chunks: &[[i32; 2]]) -> Vec<[i32; 3]> {
    let mut sorted = chunks.to_vec();
    sorted.sort_by_key(|c| (c[1], c[0]));
    sorted.dedup();
    let mut out: Vec<[i32; 3]> = Vec::new();
    for c in sorted {
        match out.last_mut() {
            Some(r) if r[0] == c[1] && r[2] + 1 == c[0] => r[2] = c[0],
            _ => out.push([c[1], c[0], c[0]]),
        }
    }
    out
}

/// The chunks of a run list, for the client's map and title calls.
pub fn expand(runs: &[[i32; 3]]) -> Vec<[i32; 2]> {
    runs.iter().flat_map(|r| (r[1]..=r[2]).map(move |x| [x, r[0]])).collect()
}

/// One "Entering <colony>" region, as Traveler's Titles takes it.
#[derive(Clone, Debug, PartialEq)]
pub struct TitleRegion {
    pub id: String,
    pub chunks: Vec<[i32; 2]>,
    pub title: String,
    pub subtitle: Option<String>,
    pub color: u32,
}

/// The title regions of the areas a player was sent; `entering` is the translated template with one `%s`.
pub fn title_regions(areas: &[Area], entering: &str) -> Vec<TitleRegion> {
    areas
        .iter()
        .filter(|a| !a.discovered)
        .map(|a| TitleRegion { id: a.id.clone(), chunks: expand(&a.runs), title: entering.replacen("%s", &a.label, 1), subtitle: a.faction.clone(), color: a.color })
        .collect()
}

pub fn colour_of(center: Pos) -> u32 {
    let k = (center[0].wrapping_mul(73_856_093) ^ center[2].wrapping_mul(19_349_663)).rem_euclid(PALETTE.len() as i32);
    PALETTE[k as usize]
}

fn dist2(a: [i32; 2], b: [i32; 2]) -> i64 {
    let (dx, dz) = (i64::from(a[0]) - i64::from(b[0]), i64::from(a[1]) - i64::from(b[1]));
    dx * dx + dz * dz
}
