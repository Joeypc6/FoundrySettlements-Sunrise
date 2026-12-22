//! Build previews (`core::preview`), as MineColonies' build tool shows them.
//!
//! - Client: while a hut block or a town hall is held and aimed at a block, the client asks the
//!   server what placing it there would order ([`Ask`], sent when the aim changes, at most every
//!   few ticks, and again now and then so the plot's colour follows new orders).
//! - Server: answers with the building's [`Ghost`] (its first level in the colony's style, turned as
//!   the block would face, and its plot, red where it may not go); every 40 ticks sends each player
//!   the damaged buildings near them (any colony) and their colony's unfinished orders, only the
//!   blocks not yet there.
//! - Client: draws the ghosts see-through in `submit_custom_geometry` (block state models, cached per
//!   state and dropped on a resource reload) with their plots outlined and labelled.

use super::state::with_state;
use super::{buildings, huts, DIMENSION};
use crate::core::claims::{self, Claim};
use crate::core::hall::Txt;
use crate::core::preview::{self, Ask, Ghost, Reply};
use mod_api::*;
use std::collections::{HashMap, HashSet};
use std::hash::{Hash, Hasher};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};

const NET_ASK: &str = "foundry_settlements:preview_ask";
const NET_HUT: &str = "foundry_settlements:preview_hut";
const NET_ORDERS: &str = "foundry_settlements:preview_orders";

/// Ticks between two asks while the aim keeps changing, and between repeats of the same ask.
const ASK_EVERY: u64 = 4;
const ASK_AGAIN: u64 = 40;
/// Ticks between two order updates (sent only when they changed, or every `RESEND` ticks).
const ORDERS_EVERY: u64 = 40;
const RESEND: u64 = 600;
/// How far from the player an ask may point (a hut block is placed within reach).
const ASK_REACH: f64 = 16.0;
/// Block copies drawn per frame at most, and new block models resolved per frame at most.
const MAX_DRAW: usize = 8000;
const MAX_RESOLVE: usize = 48;

static TO_SERVER: OnceLock<ToServer<String>> = OnceLock::new();
static HUT_TO_CLIENT: OnceLock<ToClient<Vec<String>>> = OnceLock::new();
static ORDERS_TO_CLIENT: OnceLock<ToClient<Vec<String>>> = OnceLock::new();

pub fn register(r: &mut dyn Registrar) {
    let mut payloads = r.payload_handlers();
    let mut reg = payloads.registrar("1");
    let ask = reg.play_to_server_typed::<String>(PayloadId(NET_ASK.into()), |json, cx| {
        let ask: Ask = ::serde_json::from_str(&json).map_err(|e| e.to_string())?;
        let player = cx.player().map_err(|e| format!("{e:?}"))?;
        let host = cx.server_host().map_err(|e| format!("{e:?}"))?;
        answer(host, player, ask);
        Ok(())
    });
    let hut = reg.play_to_client_typed::<Vec<String>>(PayloadId(NET_HUT.into()), |parts, cx| {
        let reply: Reply = ::serde_json::from_str(&parts.concat()).map_err(|e| e.to_string())?;
        let host = cx.client_host().map_err(|e| format!("{e:?}"))?;
        got_hut(host, reply);
        Ok(())
    });
    let orders = reg.play_to_client_typed::<Vec<String>>(PayloadId(NET_ORDERS.into()), |parts, cx| {
        let ghosts: Vec<Ghost> = ::serde_json::from_str(&parts.concat()).map_err(|e| e.to_string())?;
        let host = cx.client_host().map_err(|e| format!("{e:?}"))?;
        got_orders(host, ghosts);
        Ok(())
    });
    let _ = TO_SERVER.set(ask);
    let _ = HUT_TO_CLIENT.set(hut);
    let _ = ORDERS_TO_CLIENT.set(orders);
}

// ---- Server ------------------------------------------------------------------------------------------------------

fn send(host: &mut dyn ServerHost, player: PlayerRef, token: Option<&ToClient<Vec<String>>>, json: &str) {
    let Some(token) = token else { return };
    if let Err(e) = token.send(host, player, &super::chunks(json, 4000)) {
        log::warn!("foundry: a build preview wasn't sent: {e:?}");
    }
}

/// An ask: the building the held block would order there, and whether it may go there.
fn answer(host: &mut dyn ServerHost, player: PlayerRef, ask: Ask) {
    let near = player.body(&*host).and_then(|body| body.entity().position(&*host)).is_some_and(|p| {
        let d = [p[0] - ask.at[0] as f64 - 0.5, p[1] - ask.at[1] as f64, p[2] - ask.at[2] as f64 - 0.5];
        d[0] * d[0] + d[1] * d[1] + d[2] * d[2] <= ASK_REACH * ASK_REACH
    });
    let in_overworld = player.level(&*host).is_some() && player.level(&*host) == host.level(DIMENSION);
    let ghost = if near && in_overworld { ghost_for(&*host, player.uuid(), &ask) } else { None };
    let Ok(json) = ::serde_json::to_string(&Reply { ask, ghost }) else { return };
    send(host, player, HUT_TO_CLIENT.get(), &json);
}

fn ghost_for(host: &dyn ServerHost, uuid: u128, ask: &Ask) -> Option<Ghost> {
    let host: &dyn Host = host;
    let facing = (ask.facing % 4) as usize;
    let hall = ask.item == super::townhall::TOWN_HALL;
    let building = if hall { "townhall" } else { preview::hut_of(&ask.item)? };
    // The colony whose land it is (its style, mods and orders), if it lets the player in.
    with_state(|s| {
        let list: Vec<Claim> = s.camps.iter().map(Claim::of).collect();
        let verdict = hall.then(|| claims::founding(&list, uuid, ask.at, &s.rules));
        let own = claims::claimed_by(&list, ask.at).filter(|i| list[*i].admits(uuid));
        let camp = own.map(|i| (&s.camps[i], &list[i]));
        let others: Vec<&Claim> = list.iter().enumerate().filter(|(i, _)| Some(*i) != own).map(|(_, c)| c).collect();
        ghost_in(host, ask, building, hall, facing, verdict, camp, &others)
    })
}

fn ghost_in(host: &dyn Host, ask: &Ask, building: &str, hall: bool, facing: usize, verdict: Option<Result<claims::Founding, crate::core::Line>>, camp: Option<(&crate::core::camp::Camp, &Claim)>, others: &[&Claim]) -> Option<Ghost> {
    let style = camp.and_then(|(c, _)| c.style.clone()).unwrap_or_else(|| buildings::FALLBACK.to_owned());
    let bp = if hall {
        buildings::building(host, &style, building, 1).or_else(|| buildings::building(host, buildings::FALLBACK, building, 1))?
    } else {
        huts::first_level(host, &style, building)?
    };
    let bp = match camp {
        Some((c, _)) => bp.with_mods(|id| c.rt.mods.iter().any(|m| m == id)),
        None => bp,
    };
    let rot = huts::turn(&bp, facing);
    let levels = buildings::levels(host, &bp);
    let mut plot = preview::plot_of(&bp, ask.at, rot, &levels);
    if crate::core::mine_ask::is_mining_site(building) {
        plot = crate::core::mine_ask::site_plot(plot);
    }
    let mut g = preview::of_blueprint(&bp, ask.at, rot, plot);
    let title = crate::line!("preview.foundry_settlements.hut", "%s, level 1 (%s style)", bp.name.replace('_', " "), style.clone());
    let (a, b) = plot;
    let other_claim = [[a[0], a[2]], [a[0], b[2]], [b[0], a[2]], [b[0], b[2]]]
        .into_iter()
        .find_map(|[x, z]| others.iter().find(|c| c.holds([x, a[1], z])).copied());
    let verdict = match (hall, verdict, camp, other_claim) {
        (true, Some(Err(why)), _, _) => Err(why),
        (true, _, _, _) => Ok(()),
        (false, _, _, Some(other)) => Err(crate::line!("error.foundry_settlements.overlaps_claim", "reaches into %s's claim", other.name.clone())),
        (false, _, Some((c, claim)), None) => preview::check_plot(c, claim, plot),
        (false, _, None, None) => Err(crate::line!("error.foundry_settlements.preview_off_land", "not on your colony's land")),
    };
    g.ok = verdict.is_ok();
    g.label = match verdict {
        Ok(()) => Txt::from(title),
        Err(why) => Txt::from(crate::line!("preview.foundry_settlements.refused", "%s: %s", title, why)),
    };
    Some(g)
}

/// What was last sent to each player (a hash of the JSON) and when.
static SENT: Mutex<Option<HashMap<u128, (u64, u64)>>> = Mutex::new(None);

/// Every `ORDERS_EVERY` ticks: each player in the overworld gets the repairs near them and their
/// colony's unfinished orders (the blocks not yet there), when they changed.
pub fn sync(host: &mut dyn ServerHost, level: LevelRef, time: u64) {
    if time % ORDERS_EVERY != 0 || host.level(DIMENSION) != Some(level) {
        return;
    }
    let players = host.players().server_players();
    let mut out = Vec::new();
    for p in players {
        let at = if p.level(&*host) == Some(level) { p.body(&*host).and_then(|body| body.entity().position(&*host)) } else { None };
        let ghosts = match at {
            Some(at) => with_state(|s| {
                let own = super::camp_of(s, p.uuid(), Some(at));
                let h: &dyn Host = &*host;
                let placed = |pos: [i32; 3], want: &str| {
                    level
                        .block_state(h, pos)
                        .and_then(|st| st.block().id(h).map(|id| crate::core::blueprint::same_block(id, want)))
                        // Unloaded: shown as still to build.
                        .unwrap_or(false)
                };
                let mut ghosts = preview::visible(&s.camps, own, at, placed);
                preview::withhold_items(&s.camps, own, p.uuid(), &mut ghosts);
                ghosts
            }),
            None => Vec::new(),
        };
        let Ok(json) = ::serde_json::to_string(&ghosts) else { continue };
        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        json.hash(&mut hasher);
        let hash = hasher.finish();
        let due = {
            let mut sent = SENT.lock().unwrap_or_else(|e| e.into_inner());
            let sent = sent.get_or_insert_with(HashMap::new);
            let due = match sent.get(&p.uuid()) {
                Some((h, at)) => *h != hash || (!ghosts.is_empty() && (time >= at + RESEND || time < *at)),
                None => !ghosts.is_empty(),
            };
            if due {
                sent.insert(p.uuid(), (hash, time));
            }
            due
        };
        if due {
            out.push((p, json));
        }
    }
    for (p, json) in out {
        send(host, p, ORDERS_TO_CLIENT.get(), &json);
    }
}

/// The server stopped: players joining the next one get everything again.
pub fn reset() {
    *SENT.lock().unwrap_or_else(|e| e.into_inner()) = None;
}

// ---- Client ------------------------------------------------------------------------------------------------------

/// A ghost ready to draw: copies per block state, plot edges and label.
struct Drawn {
    centre: [f64; 3],
    /// Per palette entry: its state's key (for the model cache), the state, and the copies.
    batches: Vec<(String, Option<BlockState>, Vec<ModelInstance>, Vec<[i32; 3]>)>,
    lines: Vec<WorldLine>,
    label: Option<([f64; 3], Text)>,
    target: Option<(u32, [i32; 3], bool)>,
}

/// The ask in force (None: no hut block held), when it was last sent, and the tick count.
static WANT: Mutex<Option<(Ask, u64)>> = Mutex::new(None);
static TICKS: AtomicU64 = AtomicU64::new(0);
static HUT: Mutex<Option<Drawn>> = Mutex::new(None);
static BUILD_GHOST: Mutex<Option<Drawn>> = Mutex::new(None);
static ORDERS: Mutex<(Vec<Drawn>, Vec<Ghost>)> = Mutex::new((Vec::new(), Vec::new()));
static VISIBLE_BLOCKS: Mutex<Vec<GhostTarget>> = Mutex::new(Vec::new());

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct GhostTarget {
    pub order: u32,
    pub origin: [i32; 3],
    pub repair: bool,
    pub pos: [i32; 3],
}

/// The nearest ghost along the ray that `eligible` accepts; a skipped ghost (occupied cell, nothing
/// to give) never hides a fillable one behind it.
fn pick_ghost(
    blocks: &[GhostTarget],
    eye: [f64; 3],
    dir: [f64; 3],
    limit: f64,
    eligible: impl Fn(&GhostTarget) -> bool,
) -> Option<GhostTarget> {
    if !limit.is_finite() || limit <= 0.0 || eye.iter().chain(dir.iter()).any(|v| !v.is_finite()) {
        return None;
    }
    let direction = [dir[0] as f32, dir[1] as f32, dir[2] as f32];
    let mut best = None;
    let mut distance = limit as f32;
    for target in blocks {
        let min = std::array::from_fn(|i| (target.pos[i] as f64 - eye[i]) as f32);
        let max = std::array::from_fn(|i| min[i] + 1.0);
        if let Some(t) = crate::core::hitboxes::ray_aabb([0.0; 3], direction, min, max, distance) {
            // Asked only for cells on the ray that would become the nearest, never for every visible ghost.
            if t < distance && eligible(target) {
                distance = t;
                best = Some(*target);
            }
        }
    }
    best
}

/// The nearest order or repair block submitted by the latest frame along the interaction ray that
/// `eligible` accepts.
pub(crate) fn aimed_order_ghost(host: &dyn ClientHost, eligible: impl Fn(&GhostTarget) -> bool) -> Option<GhostTarget> {
    let player = host.local_player()?;
    let entity = player.body(host)?.entity();
    let eye = entity.eye_position(host)?;
    let [yaw, pitch] = entity.rotation(host)?;
    let (yaw, pitch) = ((yaw as f64).to_radians(), (pitch as f64).to_radians());
    let dir = [-yaw.sin() * pitch.cos(), -pitch.sin(), yaw.cos() * pitch.cos()];
    let mut limit = host.living(entity)?.attribute_value(host, "minecraft:block_interaction_range")?;
    if !limit.is_finite() || limit <= 0.0 { return None; }
    let end = std::array::from_fn(|i| eye[i] + dir[i] * limit);
    match player.level(host)?.clip(host, eye, end, ClipBlock::Outline, ClipFluid::None, CollisionContext::Entity(entity)).ok()? {
        ClipOutcome::Hit(hit) => {
            let point = hit.location;
            limit = limit.min(((point[0] - eye[0]).powi(2) + (point[1] - eye[1]).powi(2) + (point[2] - eye[2]).powi(2)).sqrt());
        }
        ClipOutcome::Miss => {}
        _ => return None,
    }
    // Copied out so `eligible` may read other client state (ORDERS) without holding this lock.
    let blocks = VISIBLE_BLOCKS.lock().unwrap_or_else(|e| e.into_inner()).clone();
    pick_ghost(&blocks, eye, dir, limit, eligible)
}

fn needed_in(ghosts: &[Ghost], target: GhostTarget) -> Option<&str> {
    ghosts.iter().find(|g| g.order == target.order && g.origin == target.origin && g.repair == target.repair)?.item_at(target.pos)
}

/// The item the aimed ghost block is placed from, as the server sent it.
pub(crate) fn needed_item(target: GhostTarget) -> Option<String> {
    needed_in(&ORDERS.lock().unwrap_or_else(|e| e.into_inner()).1, target).map(str::to_owned)
}

pub(crate) fn order_ghosts() -> Vec<Ghost> {
    ORDERS.lock().unwrap_or_else(|e| e.into_inner()).1.clone()
}
/// Block state models by state key; None where a state draws nothing.
static MODELS: Mutex<Option<HashMap<String, Option<ModelRef>>>> = Mutex::new(None);

/// Blocks whose neighbours' touching faces are hidden (whole cubes; a guess by name, it only saves
/// drawing faces nobody sees).
fn solid(id: &str) -> bool {
    const OPEN: [&str; 27] = [
        "torch", "door", "slab", "stairs", "fence", "pane", "glass", "sign", "banner", "carpet", "flower", "lantern", "button",
        "lever", "rail", "ladder", "bed", "chest", "wall", "leaves", "chain", "plate", "candle", "pot", "barrel", "hut_", "town_hall",
    ];
    !OPEN.iter().any(|w| id.contains(w)) && !id.ends_with("_bars") && !id.contains("grass") && !id.contains("water")
}

fn txt(t: &Txt) -> Text {
    if t.key.is_empty() {
        return Text::literal(t.render(&|_| None));
    }
    Text::translate_with_fallback(t.key.clone(), t.en.clone(), t.args.iter().map(txt).collect())
}

fn state_key(block: &str, props: &[(String, String)]) -> String {
    let mut k = block.to_owned();
    for (a, b) in props {
        k.push_str(&format!(";{a}={b}"));
    }
    k
}

/// Edges of a box from `a` to `b` (block corners inclusive).
fn box_lines(a: [i32; 3], b: [i32; 3], color: u32, depth: WorldDepth) -> Vec<WorldLine> {
    let lo = [a[0] as f64, a[1] as f64, a[2] as f64];
    let hi = [b[0] as f64 + 1.0, b[1] as f64 + 1.0, b[2] as f64 + 1.0];
    let c = |x: bool, y: bool, z: bool| [if x { hi[0] } else { lo[0] }, if y { hi[1] } else { lo[1] }, if z { hi[2] } else { lo[2] }];
    let mut out = Vec::with_capacity(12);
    for &(p, q) in &[
        ((false, false, false), (true, false, false)),
        ((false, false, true), (true, false, true)),
        ((false, true, false), (true, true, false)),
        ((false, true, true), (true, true, true)),
        ((false, false, false), (false, false, true)),
        ((true, false, false), (true, false, true)),
        ((false, true, false), (false, true, true)),
        ((true, true, false), (true, true, true)),
        ((false, false, false), (false, true, false)),
        ((true, false, false), (true, true, false)),
        ((false, false, true), (false, true, true)),
        ((true, false, true), (true, true, true)),
    ] {
        out.push(WorldLine::new(c(p.0, p.1, p.2), c(q.0, q.1, q.2), color, 2.0, depth));
    }
    out
}

/// A ghost made ready to draw: states looked up, copies placed, inner faces hidden.
fn prepare(host: &dyn ClientHost, g: &Ghost, color: u32, line: u32, depth: WorldDepth) -> Drawn {
    let meta = host.block_states().metadata();
    let states: Vec<(String, Option<BlockState>)> = g
        .palette
        .iter()
        .map(|(block, props)| {
            let st = meta.as_ref().and_then(|meta| {
                let mut st = meta.default_state(meta.key(block)?).ok()?;
                for (k, v) in props {
                    if let Ok(next) = meta.with(st, k, v) {
                        st = next;
                    }
                }
                Some(st)
            });
            (state_key(block, props), st)
        })
        .collect();
    let full: HashSet<[i32; 3]> = g.blocks().filter(|(_, i)| g.palette.get(*i).is_some_and(|(b, _)| solid(b))).map(|(p, _)| p).collect();
    let mut batches: Vec<(String, Option<BlockState>, Vec<ModelInstance>, Vec<[i32; 3]>)> = states.into_iter().map(|(k, s)| (k, s, Vec::new(), Vec::new())).collect();
    // down, up, north, south, west, east
    const SIDES: [[i32; 3]; 6] = [[0, -1, 0], [0, 1, 0], [0, 0, -1], [0, 0, 1], [-1, 0, 0], [1, 0, 0]];
    for (p, i) in g.blocks() {
        let Some(batch) = batches.get_mut(i) else { continue };
        let mut hidden = 0u8;
        for (bit, d) in SIDES.iter().enumerate() {
            if full.contains(&[p[0] + d[0], p[1] + d[1], p[2] + d[2]]) {
                hidden |= 1 << bit;
            }
        }
        let copy = ModelInstance::at([p[0] as f64, p[1] as f64, p[2] as f64], u32::MAX).with_color(color).with_hidden_faces(hidden);
        batch.2.push(copy);
        batch.3.push(p);
    }
    let (a, b) = g.plot;
    let centre = [(a[0] + b[0]) as f64 / 2.0 + 0.5, (a[1] + b[1]) as f64 / 2.0, (a[2] + b[2]) as f64 / 2.0 + 0.5];
    let label = (!g.label.en.is_empty()).then(|| (preview::label_pos(g.origin), txt(&g.label)));
    let mut lines = box_lines(a, b, line, depth);
    for s in &g.spots {
        lines.extend(box_lines(*s, *s, preview::SPOT_LINE, depth));
    }
    Drawn { centre, batches, lines, label, target: None }
}

fn got_hut(host: &mut dyn ClientHost, reply: Reply) {
    let current = WANT.lock().unwrap_or_else(|e| e.into_inner()).as_ref().map(|(a, _)| a.clone());
    if current.as_ref() != Some(&reply.ask) {
        return; // an answer to an older aim, or the block was put away
    }
    let drawn = reply.ghost.map(|g| {
        let (color, line) = preview::colors(g.ok);
        prepare(&*host, &g, color, line, WorldDepth::ThroughWalls)
    });
    *HUT.lock().unwrap_or_else(|e| e.into_inner()) = drawn;
}

fn got_orders(host: &mut dyn ClientHost, ghosts: Vec<Ghost>) {
    let drawn: Vec<Drawn> = ghosts
        .iter()
        .map(|g| {
            let (color, line) = preview::world_colors(g.repair);
            let mut drawn = prepare(&*host, g, color, line, WorldDepth::Tested);
            drawn.target = Some((g.order, g.origin, g.repair));
            drawn
        })
        .collect();
    *ORDERS.lock().unwrap_or_else(|e| e.into_inner()) = (drawn, ghosts);
    VISIBLE_BLOCKS.lock().unwrap_or_else(|e| e.into_inner()).clear();
}

/// The hut block or town hall the local player holds, if any.
fn held(host: &dyn ClientHost, player: PlayerRef) -> Option<String> {
    let h: &dyn Host = host;
    let living = h.living(player.body(h)?.entity())?;
    let stack = living.with_hand_item(h, Hand::Main, |v| v.project())??;
    let id = stack.item().id(h)?.to_owned();
    (id == super::townhall::TOWN_HALL || preview::hut_of(&id).is_some()).then_some(id)
}

pub(crate) fn set_build_ghost(host: &dyn ClientHost, ghost: Option<Ghost>) {
    let drawn = ghost.map(|g| {
        let (color, line) = preview::colors(g.ok);
        prepare(host, &g, color, line, WorldDepth::ThroughWalls)
    });
    *BUILD_GHOST.lock().unwrap_or_else(|e| e.into_inner()) = drawn;
}

pub(crate) fn clear_build_ghost() {
    *BUILD_GHOST.lock().unwrap_or_else(|e| e.into_inner()) = None;
}

/// Client tick: asks for the preview of the held hut block where it would be placed.
pub fn client_tick(host: &mut dyn ClientHost) {
    if host.local_player().is_none() {
        clear();
        return;
    }
    if super::placement::is_active() {
        let mut want = WANT.lock().unwrap_or_else(|e| e.into_inner());
        if want.take().is_some() {
            *HUT.lock().unwrap_or_else(|e| e.into_inner()) = None;
        }
        return;
    }
    let now = TICKS.fetch_add(1, Ordering::Relaxed);
    let ask = host.local_player().and_then(|p| {
        let item = held(&*host, p)?;
        let Some(CrosshairTarget::Block { pos, state, hit }) = host.crosshair_target() else { return None };
        let at = preview::placement_cell([pos.x, pos.y, pos.z], hit.face, host.block_states().replaceable(state) == Some(true));
        // The block faces the player: the opposite of the way they look. (`Entity.direction` is
        // server-only, so the client reads the yaw.)
        let yaw = p.body(&*host)?.entity().rotation(&*host)?[0];
        Some(Ask { item, at, facing: preview::facing_from_yaw(yaw) })
    });
    let mut want = WANT.lock().unwrap_or_else(|e| e.into_inner());
    let Some(ask) = ask else {
        if want.take().is_some() {
            *HUT.lock().unwrap_or_else(|e| e.into_inner()) = None;
        }
        return;
    };
    let due = match want.as_ref() {
        Some((a, at)) if *a == ask => now >= at + ASK_AGAIN,
        Some((_, at)) => now >= at + ASK_EVERY,
        None => true,
    };
    if !due {
        return;
    }
    if want.as_ref().is_some_and(|(a, _)| a.item != ask.item) {
        // Another building: the old one's preview goes at once.
        *HUT.lock().unwrap_or_else(|e| e.into_inner()) = None;
    }
    *want = Some((ask.clone(), now));
    drop(want);
    let (Some(token), Ok(json)) = (TO_SERVER.get(), ::serde_json::to_string(&ask)) else { return };
    if let Err(e) = token.send(host, &json) {
        log::warn!("foundry: the build preview ask wasn't sent: {e:?}");
    }
}

/// Resource packs changed: model handles are stale.
pub fn forget_models() {
    *MODELS.lock().unwrap_or_else(|e| e.into_inner()) = None;
}

/// Leaving a world: nothing of it stays drawn.
pub fn clear() {
    *HUT.lock().unwrap_or_else(|e| e.into_inner()) = None;
    *BUILD_GHOST.lock().unwrap_or_else(|e| e.into_inner()) = None;
    *ORDERS.lock().unwrap_or_else(|e| e.into_inner()) = (Vec::new(), Vec::new());
    VISIBLE_BLOCKS.lock().unwrap_or_else(|e| e.into_inner()).clear();
    *WANT.lock().unwrap_or_else(|e| e.into_inner()) = None;
}

fn draw_one(host: &dyn ClientHost, d: &Drawn, draw: &mut dyn WorldDrawContext, models: &mut HashMap<String, Option<ModelRef>>, budget: &mut usize, resolved: &mut usize, visible: &mut Vec<GhostTarget>) {
    let _ = draw.lines(&d.lines);
    if let Some((at, text)) = &d.label {
        let _ = draw.name_tag(*at, text, NameTagOptions::new(true, true, 0xF0));
    }
    for (key, state, copies, positions) in &d.batches {
        if *budget == 0 {
            return;
        }
        let Some(state) = state else { continue };
        let model = match models.get(key) {
            Some(m) => *m,
            None => {
                if *resolved >= MAX_RESOLVE {
                    continue; // next frame
                }
                *resolved += 1;
                let m = host.render_assets().block_state_model(*state).ok();
                models.insert(key.clone(), m);
                m
            }
        };
        let Some(model) = model else { continue };
        let n = copies.len().min(*budget);
        if draw.draw_model_instances(model, &copies[..n]).is_err() {
            // Stale after a reload that wasn't announced: look it up again next frame.
            models.remove(key);
            continue;
        }
        *budget -= n;
        if let Some((order, origin, repair)) = d.target {
            visible.extend(positions[..n].iter().map(|&pos| GhostTarget { order, origin, repair, pos }));
        }
    }
}

/// Draws the held hut block's preview and the nearby orders, nearest first, within the budget.
pub fn draw(host: &dyn ClientHost, view: &WorldRenderView<'_>, draw: &mut dyn WorldDrawContext) {
    let mut visible = Vec::new();
    let build = BUILD_GHOST.lock().unwrap_or_else(|e| e.into_inner());
    let hut = HUT.lock().unwrap_or_else(|e| e.into_inner());
    let orders = ORDERS.lock().unwrap_or_else(|e| e.into_inner());
    if build.is_none() && hut.is_none() && orders.0.is_empty() {
        VISIBLE_BLOCKS.lock().unwrap_or_else(|e| e.into_inner()).clear();
        return;
    }
    let cam = view.camera_position();
    let mut models = MODELS.lock().unwrap_or_else(|e| e.into_inner());
    let models = models.get_or_insert_with(HashMap::new);
    let mut budget = MAX_DRAW;
    let mut resolved = 0;
    if let Some(d) = build.as_ref() {
        draw_one(host, d, draw, models, &mut budget, &mut resolved, &mut visible);
    }
    if let Some(d) = hut.as_ref() {
        draw_one(host, d, draw, models, &mut budget, &mut resolved, &mut visible);
    }
    let range = (preview::RANGE + 32) as f64;
    let mut near: Vec<(f64, &Drawn)> = orders.0
        .iter()
        .map(|d| ((d.centre[0] - cam[0]).powi(2) + (d.centre[2] - cam[2]).powi(2), d))
        .filter(|(d2, _)| *d2 <= range * range)
        .collect();
    near.sort_by(|a, b| a.0.total_cmp(&b.0));
    for (_, d) in near {
        draw_one(host, d, draw, models, &mut budget, &mut resolved, &mut visible);
    }
    *VISIBLE_BLOCKS.lock().unwrap_or_else(|e| e.into_inner()) = visible;
}

#[cfg(test)]
mod targeting_tests {
    use super::{needed_in, pick_ghost, Ghost, GhostTarget};

    fn target(pos: [i32; 3], repair: bool) -> GhostTarget {
        GhostTarget { order: if repair { 0 } else { 7 }, origin: [12, 4, 8], repair, pos }
    }

    #[test]
    fn closest_visible_ghost_keeps_its_order_or_repair_identity() {
        let repair = target([2, 0, 0], true);
        let order = target([3, 0, 0], false);
        assert_eq!(pick_ghost(&[order, repair], [0.5, 0.5, 0.5], [1.0, 0.0, 0.0], 5.0, |_| true), Some(repair));
        assert_eq!(pick_ghost(&[order], [0.5, 0.5, 0.5], [1.0, 0.0, 0.0], 5.0, |_| true), Some(order));
    }

    #[test]
    fn a_skipped_ghost_does_not_hide_the_fillable_one_behind_it() {
        let near = target([2, 0, 0], true);
        let far = target([3, 0, 0], false);
        assert_eq!(pick_ghost(&[near, far], [0.5, 0.5, 0.5], [1.0, 0.0, 0.0], 5.0, |g| *g != near), Some(far));
        assert_eq!(pick_ghost(&[near, far], [0.5, 0.5, 0.5], [1.0, 0.0, 0.0], 5.0, |_| false), None);
    }

    #[test]
    fn ghosts_off_the_ray_are_never_asked_about() {
        let off = target([0, 0, 3], false);
        let on = target([3, 0, 0], false);
        let asked = std::cell::RefCell::new(Vec::new());
        let pick = pick_ghost(&[off, on], [0.5, 0.5, 0.5], [1.0, 0.0, 0.0], 5.0, |g| {
            asked.borrow_mut().push(*g);
            true
        });
        assert_eq!(pick, Some(on));
        assert_eq!(*asked.borrow(), vec![on]);
    }

    #[test]
    fn needed_item_comes_from_the_aimed_ghost() {
        let order = target([3, 0, 0], false);
        let ghost = |order_id: u32, item: &str| {
            let mut g = Ghost { order: order_id, origin: order.origin, ..Ghost::default() };
            g.push(order.pos, "minecraft:stone", Vec::new(), item);
            g
        };
        let ghosts = [ghost(6, "minecraft:dirt"), ghost(7, "minecraft:stone")];
        assert_eq!(needed_in(&ghosts, order), Some("minecraft:stone"));
        assert_eq!(needed_in(&ghosts, target([3, 0, 0], true)), None);
    }

    #[test]
    fn ray_miss_and_reach_or_obstruction_limit_exclude_ghosts() {
        let order = target([3, 0, 0], false);
        assert_eq!(pick_ghost(&[order], [0.5, 0.5, 0.5], [0.0, 0.0, 1.0], 5.0, |_| true), None);
        assert_eq!(pick_ghost(&[order], [0.5, 0.5, 0.5], [1.0, 0.0, 0.0], 2.5, |_| true), None);
        assert_eq!(pick_ghost(&[order], [0.5, 0.5, 0.5], [1.0, 0.0, 0.0], 2.0, |_| true), None);
    }
}
