# MAP: optional Frontier minimap integration (colony areas, event markers, knowledge gate)

Owner order (2026-12-07): "Use the API for markers and etc for the minimap to show chunk borders for a settlements and events with markers."
Base: main `635105c3`, Sunrise pin `814d486a` (`sunrise-mod.toml`). Frontier: `Joeypc6:marker-api` `8ccead3`, pinned to Sunrise `ba1f24e`.

## 0. Hard rules

1. **Optional.** Foundry builds and runs unchanged without Frontier. The compass and the locator bar stay as the fallback.
2. **The server decides.** Each player is sent only what the server says they may know. The client only forwards that set to Frontier. Nothing outside the set reaches a client.
3. **Recompute on change only.** Areas are rebuilt when a claim changes, never per tick. Markers are rebuilt on their own change points, never per tick.
4. **One adapter.** Every Frontier call lives in `src/engine/frontier.rs`. A signature change touches that file only.

## 1. Optional linking (checked against SDK 814d486)

- `sunrise-mod.toml` gets `frontier = { version = "^1.0.4", optional = true }` under `[dependencies]`. Not in `Cargo.toml`.
- The SDK (`docs/modding/src/concepts/dependencies.md`) gives an optional native dependency a Cargo feature named exactly as its mod id: `frontier`. The feature is on only when the library is supplied (`--with`). An optional declaration alone never fetches it.
- Guard calls with `mod_api::if_installed!(host, frontier, { ... })` and `#[cfg(feature = "frontier")]`, as Jade does (`src/engine/mod.rs:210`, `src/engine/jade.rs`).
- **Open (question to owner, §8):** Frontier is `side = "client"`, Foundry is `side = "both"`. A supplied library adds a path dependency on the root crate for the whole native build, server half included.
- **Base:** Frontier is pinned to `ba1f24e`. The SDK needs a `uses` list for a library pinned to another build. Owner will arrange a matching-base build for the PC run. No PC run in this slice.

## 2. The knowledge gate (server, the only place it is decided)

For each online player the server builds one `MapView` from these inputs. Nothing else is read.

| Shown | Who may see it | Server data that decides it |
|---|---|---|
| Colony area (player colony) | Players who `Claim::admits` (ACCESS_HUTS) the colony | `Camp.owner`, `Camp.permissions`, `Camp.center`, `Camp.hall`, `Camp.claim_radius` (via `Claim::of`) |
| Colony area (faction colony or camp) | Players who have visited that site | the player's saved `Visited` list (`core/map.rs`); see below |
| Raid incoming or active | Players who admit the targeted camp | that camp's raid state (`RaidState`, `raids.rs`); no camp link is in `Active` yet, so R2 adds it |
| Fire | Players who admit the claim holding the fire | `FireBook.fires` (`Fire.at`, `size`) and `claims::claimed_by` |
| Kidnap prison camp | Players who admit the captive's camp, and only once `Reveal` is set | `Camp` quest `reveal` (K7a); empty until built |
| Rescue or ransom spot | Players who admit the captive's camp, while the demand is open | `Kidnapped` ransom window and `Reveal.pos` (K6, K7a); empty until built |
| Abandoned colony | Players who have come within 256 blocks of it | ownerless town hall (`owner_name(pos).is_empty()`, `engine/townhall.rs`); the 256-block memory per player is new (question §8) |

Faction sites (built 2026-12-07, root order):
- Candidates and owners follow FACTIONS-EVO 5.1 and 5.2 (`core/sites.rs`). An abandoned colony is not a faction colony and is not drawn.
- "Visited": the player, in the overworld, comes within 96 blocks (claim radius 4 chunks plus 32) of the candidate chunk's middle. There is no separate "met the faction": knowing one site reveals no other.
- The server confirms the structure with `find_nearest_structure` at radius 0 (`#foundry_settlements:<set>`), at most once per player every 5 s, never for a site the player knows; results are kept in memory for everyone.
- Each player keeps at most 128 sites (oldest forgotten), saved in the level attachment under `visited`; older saves have none.
- `factions_enabled = false` stops discovery and hides faction areas. A site whose middle a player colony claims is not drawn.

Rules the gate must keep:
- A non-member gets no colony area, no fire, no raid and no unrevealed camp. Tests check this (§5).
- Positions of hidden things are never sent in a label, an id or a payload field for a player who may not know them.
- The payload lists only what the player may know. The client never filters, so it cannot leak what it was not sent.

## 3. Colony areas

- A colony's area is the chunks it owns: a chunk belongs to a colony only if `claims::claimed_by` resolves to that camp (first holder wins, as in the game). Overlaps go to the first holder.
- The payload sends the real owned chunk list, encoded compactly as rows of runs `[z, x_from, x_to]`. It stays within the chunk caps (§5).
- Player colonies: colour from a fixed palette of 8, picked by camp id, so neighbouring colonies differ. Label = colony name, no fill.
- Faction colonies: the faction's dye colour, label = faction name (world roster), no fill; the 9x9 chunks around the site (see §2).
- Frontier's area API (final, from the owner): `Area::chunks(id, dimension, chunks)` with `.color`, `.fill`, `.label`; `set_area`, `replace_areas`, `remove_area`, `clear`. Chunks are `[chunk_x, chunk_z]`, the same as `claims::chunk`. Duplicate chunks are ignored, and a hole's edge is outlined. The label shows on the world map only. An area that does not fit, or has no chunks, is refused whole. Areas have no expiry, so Foundry removes its own.
- **Recompute:** the server keeps the last claims snapshot (`Vec<Claim>`, compared by `PartialEq`) and rebuilds the areas only when it differs (`core::map::refresh`, counted by the test `areas_are_rebuilt_only_when_the_claims_change`). The check runs every 20 ticks and costs no area work when nothing moved. Each player is sent their view only when it changed. (Built this way instead of a claims epoch: no mutation site had to be wired.)

## 4. Event markers

Point markers, each with its own letter and colour, expiring when their event ends:

| Event | Letter | Colour | Lives while |
|---|---|---|---|
| Raid incoming or active | `R` | `0xE74C3C` | the raid is announced to the camp (incoming warning) or active; position = the announced spawn or rally point. Never from the scheduler's plan |
| Fire | `F` | `0xFF7A1A` | the fire record exists |
| Prison camp (revealed) | `K` | `0x8E44AD` | the reveal is open |
| Rescue spot | `S` | `0x2ECC71` | the demand is open |
| Ransom | `$` | `0xF1C40F` | the demand is open |
| Abandoned colony | `A` | `0x95A5A6` | no expiry (until claimed) |

- Expiry: the view is replaced as a whole. A marker is in the view while its event lasts and is gone from the next view once it ends. The client replaces the source's markers with the new list, so no per-marker clock is needed. (Built this way: no `remaining_ms` on the wire.)
- Ids: `raid-<camp>`, `fire-<x>-<y>-<z>`, `kidnap-<camp>`, `rescue-<camp>`, `abandoned-<x>-<z>`. The source is `foundry_settlements`.
- Labels: sent as lang key + args. The client resolves them with the same path as Jade lines, so a de_de player sees German.

## 5. Payload, caps and sending

- Server to client, `play_to_client_typed::<Vec<String>>`, JSON, in parts of at most 4000 bytes (`engine/hall.rs` pattern). Id: `foundry_settlements:map`.
- Caps (constants in `core/map.rs`, enforced when built):
  - Frontier: 256 markers per source (an area counts 1 toward it), 4096 chunks per source (about 16384 in all, value pending). Foundry stays under both.
  - Per player: at most 32 areas and 2048 chunks in all, so a radius-4 colony (81 chunks) fits 25 times. The sender adds colonies nearest first; a colony that does not fit is left out whole, not cut.
  - At most 128 markers per player.
  - A payload of at most 16 KB across all parts.
  - Labels are cut to 48 characters. The view fits by construction: raids are added first, then fires, then own colony areas, then faction areas, each nearest first, and what no longer fits the bytes is left out. A view is never skipped.
  - The client refuses a payload over the byte, area, marker or chunk cap before it expands any run.
  - A fire goes only to players who admit the claim that holds it (first holder); a fire on unclaimed ground goes to nobody.
  - A join or leave forgets what the player was sent, and a closed world forgets everything.
- The client calls `frontier::api::replace_all("foundry_settlements", markers)` for point markers and `replace_areas("foundry_settlements", areas)` for areas. Foundry expires its own areas and markers: areas when the claims change, markers when their event ends (both by replacing the view).
- Sent on join, on each view change, and at most once per second per player.
- No Frontier present: the client drops the payload and keeps the compass and locator bar.

## 6. Code layout

- `src/core/map.rs`: the pure gate and view builder (`fn view_for(player, world) -> MapView`), the area and marker types, the caps, the epoch. No engine types.
- `src/core/map_tests.rs`: unit tests (§7).
- `src/engine/map.rs`: the server send and the client receive. Sends the payload, calls the adapter.
- `src/engine/frontier.rs`: the only Frontier calls, behind `#[cfg(feature = "frontier")]`. Without the feature it is a no-op that builds.

## 7. Tests (unit, no PC)

- Knowledge gate: `non_member_sees_no_colony_area`, `non_member_sees_no_unrevealed_camp`, `member_sees_own_colony_area`, `hidden_positions_never_in_payload`, `lower_rank_member_without_access_huts_sees_no_area`, `scheduled_but_unannounced_raid_sends_nothing`.
- Claim change: `area_recomputes_only_when_claims_epoch_moves` (count rebuilds across ticks with no change: zero).
- Marker expiry: `expired_marker_is_not_sent`, `marker_expires_with_its_event`.
- Caps: `payload_stays_under_caps_with_many_colonies_and_markers`, `colony_that_does_not_fit_is_left_out_whole`, `chunk_budget_is_2048_per_player`.
- Frontier absent: `view_builds_without_frontier_feature` (the build itself, `cargo test --lib` and `sunrise-mod check`).

## 8. Questions for the owner (answers needed before code)

1. **Faction colonies and met factions.** Neither exists yet (FACTIONS-EVO S1 and `Camp.known`, 5.7). Ship player colonies, markers and the gate now, with the faction path empty until S1? (My default: yes.)
2. **Abandoned colonies.** Shown to a player who came within 256 blocks, memory kept per player on the server. OK, or only once claimed? (My default: the 256-block rule.)
3. **Fires outside claims.** Not shown to anyone. OK? (My default: yes.)
4. **Frontier is client-only, Foundry is `both`.** Does a `frontier` optional library on the server half of a `both` mod matter to you? I will check with `cargo sunrise-mod check --with` on the matching-base build, and not guess the answer. (My default: adapter client-only at runtime; the build question goes to the SDK check.)
5. **Area API.** Answered by the owner: the final shape is in §3. Areas are wired through the adapter once the code is approved.
6. **Caps.** 32 areas, 2048 chunks, 128 markers, 16 KB per player, inside Frontier's 4096 chunks per source. OK?

**Owner answers (2026-12-07, approved with changes):** §3 chunk lists and palette, §4 raid rule and two tests above; §8: (1) yes, faction path empty until S1, with a TODO in `specs/FACTIONS-EVO.md` S1; (2) yes, the 256-block rule, memory per player on the server; (3) yes; (4) Frontier calls run client-only at runtime, the build check uses the SDK optional path, and a server-half build failure goes back to the owner before any workaround; (5) yes; (6) caps OK.
