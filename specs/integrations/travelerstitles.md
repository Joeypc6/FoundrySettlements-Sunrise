# Traveler's Titles integration: "Entering <colony>" titles

Spec only. No code, fork or branch exists yet. Plan: a Joeypc6 fork with an additive generic API; the maintainer
contacts the host. We open no PR and post no comment on the upstream repo.

## 1. Upstream

| Item | Value |
|---|---|
| Repo | https://github.com/arismoko/sunrise-ports, folder `travelerstitles/` (monorepo) |
| Local clone | `<deps>/travelerstitles-src` |
| Read at | `main` `51beab623ed91f01ab347dd9cdee61196d4a240f` |
| Registry | project `eBmsOKMa`, `registry/repositories/1468300372.toml`, owner `arismoko` |
| Pin on `main` | Sunrise `1427a62e9c59ac8f4e593d5339b42f83ea16d967` (main commit; no `sdk-` release seen for it) |
| Latest release | 0.5.5, built for `dev-2026-11-26-ba1f24e`. `main` still says 0.5.5 |
| Side | `client` |
| Licence | **LGPL-3.0-only** (original by YUNG, same licence). Forks and PRs are allowed |

Licence duties for the fork: stay LGPL-3.0-only, add a dated "modified" line to `travelerstitles/NOTICE`. Foundry
(GPL-3.0-only) may link it. With no region registered the mod must behave as before (LGPL §2a; also our rule).

Repo rules: no CONTRIBUTING file. The maintainer signs commits off, so use `git commit -s`. No Claude footer in the
PR body. One open PR on 2026-12-07 (#47, Trinkets), none touching this folder.

## 2. How titles work today (paths in `travelerstitles/`)

- **All client side.** `client_tick_post` (`src/lib.rs:331`) calls `player_tick` (:145), which calls `collect` (:179).
  Timers count down in `client_tick_pre` (:320). Drawing is `render_gui_post` (:355) and `draw_title` (:276).
- **Dimension title** (:218-234): once per dimension type until left; blacklist; optional surface-only rule.
- **Biome title** (:236-271): `level.client_biome` at the player's block; surface-only rule with underground
  exceptions (:240); cooldown 80 ticks; 5 recent biomes; blacklist; not repeated if the text is unchanged (:258).
  Recents are cleared on a dimension change (:205-216).
- **Text** comes from language keys (`biome_title` :97, `dimension_title` :115). One line only, **no subtitle**.
- **Look** is per kind: `Style` (`src/titles.rs:8`), defaults `src/config.rs:104`. Settings `src/config.rs:166`.
- **No leaving title.** None in the port, and its listed differences from the original name none.
- **Mod surface:** only `TitleDisplayEvent` (`src/lib.rs:37-63`), which lets a listener edit or cancel a title.
  No way to add a title or a region.
- Sounds: `play_entry_sound` (:130); the dimension sound replaces the biome one (:163-173).
- Logout: only `last_dimension` is reset (:338).

## 3. Design

A client-side region registry shaped like Frontier's `api.rs` (Zekrenlight/frontier#2): a mod gives chunk sets with
a title; Traveler's Titles checks the player's chunk and shows the title with its own look.

- **Membership is evaluated on the client**, by Traveler's Titles (it is client-only and works on any server).
- **Knowledge stays on the server.** Foundry sends only the areas a player may know; the registry holds only those.
- Chunk sets, not callbacks: plain data, `std` types only, no SDK types in signatures, any thread.
- No leaving title (the mod has none). `Region` is `non_exhaustive`, so one can be added later without a break.

### 3.1 API: `travelerstitles::api` (new `src/api.rs`, `pub mod api;`)

```rust
pub const MAX_REGIONS_PER_SOURCE: usize = 64;
pub const MAX_CHUNKS_PER_SOURCE: usize = 4096;
pub const MAX_CHUNKS_TOTAL: usize = 16384;
pub const MAX_ID_CHARS: usize = 64;    // source and region id
pub const MAX_TEXT_CHARS: usize = 64;  // title and subtitle are cut to this

#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct Region {
    pub id: String,              // unique within its source
    pub dimension: String,       // "minecraft:overworld"; "minecraft:" may be left out
    pub chunks: Vec<[i32; 2]>,   // [chunk_x, chunk_z], repeats ignored
    pub title: String,           // shown as given: pass it translated
    pub subtitle: String,        // smaller second line; empty for none
    pub color: Option<u32>,      // 0xRRGGBB; None = the biome title colour setting
}

impl Region {
    pub fn chunks(id: impl Into<String>, dimension: impl Into<String>,
                  chunks: Vec<[i32; 2]>, title: impl Into<String>) -> Self;
    pub fn subtitle(self, text: impl Into<String>) -> Self;
    pub fn color(self, rgb: u32) -> Self;
}

/// Makes `regions` the whole of `source`'s list; answers how many were kept. A region with an empty or
/// too long id, no chunks, or no room for all its chunks is left out whole. Memory only; dropped on logout.
pub fn replace(source: &str, regions: Vec<Region>) -> usize;
/// Removes all of `source`'s regions and its biome title suppression.
pub fn clear(source: &str);
/// While any source has it on, biome titles and their sound are hidden whatever the player's setting
/// says; dimension and region titles still show. Dropped on logout. (0.7.0, #335)
pub fn suppress_biomes(source: &str, on: bool);

// crate only
pub(crate) struct Hit { pub source: String, pub id: String, pub title: String, pub subtitle: String, pub color: Option<u32> }
/// First match by source name, then list order.
pub(crate) fn at(dimension: &str, chunk: [i32; 2]) -> Option<Hit>;
pub(crate) fn clear_all();
```

### 3.2 Behaviour

- `src/titles.rs` gets a pure tracker:

```rust
pub const REENTRY_TICKS: u32 = 200; // outside this long before the same region is announced again

#[derive(Default)]
pub struct RegionTracker { current: Option<(String, String)>, away: BTreeMap<(String, String), u32> }

impl RegionTracker {
    /// Once a tick with the (source, id) the player is in. True when its title should start.
    pub fn tick(&mut self, now: Option<(&str, &str)>) -> bool;
    pub fn clear(&mut self);
}

/// Top-left of the subtitle: centred like the title (or left aligned), 13 title pixels below it.
pub fn subtitle_origin(style: &Style, width: f32, size: f32, screen: [f32; 2]) -> [f32; 2];
```

- It is keyed on `(source, id)`, so resending the same list never re-announces. Border walking cannot spam.
- A region title has its own slot (`State.region: Title`, `State.subtitle`) and uses the **biome** style (timing,
  size, position, shadow, backdrop, sound). Subtitle size is `style.size * 0.6`.
- While it shows, a showing biome title is stopped and biome rules are skipped (its cooldown and recents are left
  alone, so the biome can be announced afterwards). The surface-only rule and blacklists do not apply to regions.
- Dimension titles are unchanged; their sound still replaces the other one.
- `TitleKind::Region` is added (the enum is `non_exhaustive`). The event's `id` is `source:region_id`; listeners may
  edit or cancel the title as before. The subtitle is not in the event.
- One new toggle `regions_enabled` ("Titles from other mods"), default on, independent of the biome toggle.
- Logout: `api::clear_all()` and `RegionTracker::clear()`.

## 4. Fork lanes

Fork `Joeypc6/sunrise-ports`, branch `travelerstitles-region-api` off upstream `main` (re-fetch first). Only
`travelerstitles/` changes. No pin move and no version bump in the PR commits.

| Lane | Owns | Work | Tests |
|---|---|---|---|
| T0 seam (first) | `src/api.rs`, `pub mod api;` at `src/lib.rs:6` | §3.1 | replace swaps one source only; caps; whole-region refusal; dimension with and without `minecraft:`; negative chunks; overlap order; `clear`, `clear_all` |
| T1 rules (parallel with T2) | `src/titles.rs` | tracker, `subtitle_origin`; tests beside :173 | enter announces once; same list again does not; short exit and return is silent; return after 200 ticks announces; region to region |
| T2 wiring (parallel with T1) | `src/lib.rs`, `src/config.rs`, `assets/travelerstitles/lang/en_us.json`, `README.md`, `NOTICE` | `TitleKind::Region` :29; `State` :75; `Pending.id`/subtitle :66; in `collect` before the dimension block (:218) compute the chunk with `pos` `div_euclid(16)`; `player_tick` match arms :153-170; `draw_title` call :365-372 (region instead of biome while showing); logout :343; setting in `register_settings` `src/config.rs:166` | `setting_keys_are_valid_and_unique` and the category test (`src/config.rs:419-430`) cover the new key |

`/tt_reload` (`src/commands.rs:51`) should also reset the tracker; put that one line in T2.

## 5. Foundry side

Stacks on the MAP slice, **not on main yet**: branch `t3/foundry-frontier-map-review-fixes`, `a0e38984`
(`specs/MAP.md`). Check whether it has merged or moved before starting.

### 5.1 Anchors

| What | Where |
|---|---|
| Claim data (name, hall, centre, radius) | `src/core/claims.rs:18-36`, `Claim::of`; radius `CLAIM_RADIUS` :15 |
| Chunk of a block | `src/core/claims.rs:73` (`div_euclid(16)`, same as §4 T2) |
| Who owns a chunk (first claim wins) | `src/core/claims.rs:82`; `owned_chunks` in `src/core/map.rs:127` (MAP) |
| Colony name | `Camp.name` `src/core/camp.rs:738`; sent as `Area.label` `src/core/map.rs:77` (MAP) |
| Faction name | `Faction.name` `src/core/factions.rs:459` (per-camp goodwill row; names come from the world roster) |
| Knowledge gate | `map::view` `src/core/map.rs:95-108` (MAP): only `Claim::admits` (`src/core/claims.rs:49`, ACCESS_HUTS) |
| Per-player send | `src/engine/map.rs:42-72` (MAP); client handler :24-29 |
| Optional mod pattern | `src/engine/jade.rs`, `src/engine/mod.rs:210`, `sunrise-mod.toml` `[dependencies]`; `src/engine/frontier.rs` (MAP) |
| Client hooks | `src/lib.rs:193` `client_tick_post`, `:242` `client_resources_reloaded`, `:347` `server_stopped` |

**Faction colonies do not exist yet** (`specs/FACTIONS-EVO.md` §5; `Camp.known` §5.7 is unbuilt). So only player
colonies get titles at first. When S1 adds faction areas to `map::view`, it sets `Area.faction` and the subtitle
appears with no further Traveler's Titles work.

### 5.2 Code

New `src/engine/titles.rs`, the only caller of `travelerstitles::api`:

```rust
pub const SOURCE: &str = "foundry_settlements";
pub fn show(areas: &[crate::core::map::Area]);   // payload handler: store, mark dirty
pub fn hide_biome_titles(host: &mut dyn ClientHost); // client_tick_pre: api::suppress_biomes(SOURCE, true)
pub fn client_tick(host: &mut dyn ClientHost);   // if dirty: translate and api::replace
pub fn invalidate();                             // resources reloaded (language change)
pub fn clear();                                  // client left the world
```

Without `#[cfg(feature = "travelerstitles")]` these are no-ops. Guard the API call with
`mod_api::if_installed!(host, travelerstitles, { ... })`.

Each area becomes `Region::chunks(a.id, DIMENSION, map::expand(&a.runs), title).color(a.color)`, plus
`.subtitle(faction)` when set. `title` is `host.translate("title.foundry_settlements.entering")`
(fallback `"Entering %s"`) with `%s` replaced by `a.label`. Translation happens on the client, so de_de reads German.

| Lane | Owns | Work | Tests |
|---|---|---|---|
| F1 core (parallel) | `src/core/map.rs`, `src/core/map_tests.rs` | `Area` gets `#[serde(default)] pub faction: Option<String>`, `None` at :77 | old JSON without the field parses; the existing non-member tests still pass (they are the title gate) |
| F2 adapter (parallel) | `src/engine/titles.rs`, `src/engine/map.rs`, `src/engine/mod.rs`, `src/lib.rs`, `sunrise-mod.toml`, both lang files | call `titles::show(&view.areas)` beside `frontier::show` (`src/engine/map.rs:27`); hooks above; add a client logging-out hook calling `titles::clear()` (Foundry has none today) | build with and without `--with` |

The stored areas must be cleared on logout, or one server's colony names would be offered on the next.

Found in the MAP slice (record, fix with its owner, not part of this task): `AREAS` and `SENT`
(`src/engine/map.rs:18-19`) are not reset in `server_stopped`. A second world in the same game session could be
sent nothing if its view equals the last one. Titles would be missing too, because they use the same payload.

### 5.3 Manifest, and a release hazard

```toml
travelerstitles = { version = "^0.7", optional = true, side = "client" }
```

- The requirement must exclude 0.5.5: with it installed, the feature would turn on and the build would not find `api`.
- An optional dependency that is installed must match its range. So a Foundry release with this line **refuses to
  load beside Traveler's Titles 0.5.5**. Merge it into a release only after upstream publishes the API.
- 0.6 assumes the maintainer numbers it so; change it to their number.
- Not verified: whether a client-only library linked into a `side = "both"` mod builds for a dedicated server
  (same open point as `specs/MAP.md` §8.4). Check it before release; do not work around a failure without the owner.

### 5.4 Biome titles are off (#335, owner decision 2026-12-09)

With Foundry installed Traveler's Titles shows no biome title, anywhere. Colony, faction and dimension titles stay.
Foundry asks for this every client tick, before Traveler's Titles reads it, because a logout drops the request.
There is no rule to turn biome titles back on (`titles.biome` is gone; old saves load). Traveler's Titles says which
mod hides them in the reply to `/biometitle` and `/tt_reload`, and in the tooltip of **Biome Titles: Enabled**:
its settings page takes no line that changes while the game runs. Needs Traveler's Titles 0.7.0.

## 6. Build and test

PC build slot rule: `mkdir <build>/tmp/pc-build.lock` first, `rmdir` after
(`<build>/frontier-pr/build.sh` is a ready model). Source `<build>/sunrise-env.sh`, use
an own `CARGO_TARGET_DIR`.

Upstream's documented commands, in `travelerstitles/`:

```sh
cargo sunrise-mod check
cargo sunrise-mod build
CARGO_TARGET_DIR=target cargo test
cargo clippy --all-targets -- -D warnings
```

**On its own pin `1427a62e`:** this needs an SDK for that commit and none was seen published. A local one would be a
new developer base (a copy of `build-846.sh`). Nothing was built in this spec pass.

**Local copy on Foundry's base** (`846e8b1944`, a descendant of `1427a62e`), never pushed:

1. `git worktree add <build>/tt-846 travelerstitles-region-api` from the fork clone, detached.
2. There only: set `[native] sunrise = "846e8b1944d5bfce2578a65685952165eb133aee"` and `version = "0.6.0"`.
   Compile fixes for API changes between the two commits (not measured) stay in this copy too.
3. `bash <build>/devtool-846.sh check`, then `build`, then `cargo test` and clippy.
4. In `foundry-settlements/`:
   `bash <build>/devtool-846.sh check --with <build>/tt-846/travelerstitles`
   (same for `build`), plus plain `check` and `cargo test --lib` without it.

The library and Foundry must share the base: a library pinned elsewhere needs a `uses` list. Foundry's pin may have
moved by then; use its current one.

**In game (PC only, 10 minutes, day, peaceful, `advance_time false`, healed):** found a colony, walk out and back
(title once, silent on a quick return, again after 10 s outside); a player without access sees none; relog inside;
second world in the same session; German; toggle off; no biome title anywhere, also after a relog; with Traveler's Titles
absent Foundry loads and behaves as before.

## 7. Open decisions (defaults chosen; owner may change)

1. **No leaving title** (default): the mod has none. Alternative: a later `farewell` field on `Region`.
2. **PR keeps pin `1427a62e`** (default), checked on `846e8b1944` locally, and the draft says the pin itself was not
   built. Alternative: build a developer SDK for `1427a62e` first (about one more full base build).
3. **Foundry's side waits for the upstream release before it ships** (default), see §5.3.
