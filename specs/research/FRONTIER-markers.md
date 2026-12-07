# Frontier markers: can Foundry Settlements show on Frontier's map?

Research only (2026-12-07). Frontier = https://github.com/Zekrenlight/frontier at `1902e81` (release 1.0.4, MIT).
SDK = Sunrise `814d486` (Foundry's pin). Frontier paths below are in its repo; SDK paths are in the Sunrise repo.
Nothing here has been built or run in game.

## 1. Verdict: no marker API

| Possible route | Result |
|---|---|
| Rust API | None. `src/lib.rs:19-35` makes modules `pub` (`waypoints`, `world`, ...), but the live list is in the private `struct State` (`lib.rs:94`) behind the private `struct Frontier { s: Arc<Mutex<State>> }` (`lib.rs:76-77`). No public static reaches it. |
| Mod event | None. Frontier posts no `mod_api::Event` and listens to none. |
| Network payload / registry | None. Frontier is `side = "client"` and registers no channel. Its `capabilities = ["registries"]` is for reading. |
| Vanilla locator-bar waypoints | Not read. Frontier never calls `client_session().client_waypoints()`. |
| Shared file | A file exists, but it is private storage, not an API (below). |

### The waypoint file

- Path: `<instance>/sunrise-mod-data/frontier/waypoints/<world>/<dimension>.txt`
  (`src/world.rs:57-64` `disk()`, `world.rs:202-204` `waypoint_file()`).
- `<world>` is `local~<save folder>`, `server~<address without :25565>` or `world~<name>` (`world.rs:68-83`).
  `<dimension>` goes through `store::path_part` (`minecraft:overworld` -> `minecraft~3aoverworld`).
- Format (`src/waypoints.rs:1-5`, `encode` :82, `decode` :102): one waypoint a line,
  `x y z colour shown kind name`; `colour` 0-11 into `COLORS`, `shown` 0/1, `kind` `point`|`death`, name last (32 chars).
- Types: `pub struct Waypoint { name: String, pos: [i32; 3], color: usize, shown: bool, kind: Kind }`
  (`waypoints.rs:47`), `enum Kind { Normal, Death }` (:39).

Why not write it: Frontier reads it only when the world or dimension is opened (`lib.rs:340-367` `follow_world`,
`world.rs:99-102`), keeps the list in memory, and rewrites the whole file whenever it is dirty (`world.rs:161-170`).
Lines added while the player is in the world are not shown and are lost on the next save. Our markers would also
mix into the player's own list, with no way to tell them apart or to expire them. **Do not use it.**

## 2. Soft dependency mechanics (SDK)

`docs/modding/src/concepts/dependencies.md`:

- A mod's root crate may expose `pub` functions and statics; a dependent mod calls them directly.
- Declare in `sunrise-mod.toml` only, as Foundry does for Jade:
  `frontier = { version = "^1.1", optional = true, side = "client" }`.
- The build adds a path dependency aliased to the mod id and a Cargo feature of the same name, on only when the
  library is supplied (installed, or `--with <path|.smod>`). Never write the feature or dependency in `Cargo.toml`.
- Guard calls with `mod_api::if_installed!(host, frontier, { ... })` (as `src/engine/mod.rs:194` does for Jade),
  and put items that name `frontier::` types under `#[cfg(feature = "frontier")]` with an empty stub otherwise
  (the `src/engine/jade.rs` shape).
- Mod events are the other route (`crates/sunrise-mod-vocab/src/mod_events.rs`: `trait Event`, `host.post`;
  `parts/mod_events.rs:87` `add_listener`). The library declares the event and posts it; dependents listen.

Without Frontier the feature is off, so nothing is compiled in and nothing happens.

**Build-pin blocker.** Frontier 1.0.4 is pinned to Sunrise `ba1f24e` (an ancestor of our `814d486`) and has
`[[native.module]]` rows, which the registry judges `exact` on any other build
(`docs/modding/src/reference/registry-index.md`, "Fit on Stable and Nightly"). Frontier's README says the same:
a mod with native hooks works only on the build it was made for. So today the two likely cannot share an
instance. Any integration needs a Frontier release on the same build as Foundry's.

## 3. Proposed addition to Frontier: a marker API (PR plan)

Generic and mod-agnostic: nothing about Foundry in Frontier. Markers are client-side, memory-only, owned by a
source mod, and separate from the player's waypoints (never saved, never in the list editor, never deletable
as the player's own). A direct function call is smaller than an event and needs no per-frame posting.

### New file `src/api.rs` (`pub mod api;` in `lib.rs`)

```rust
//! Markers other mods put on Frontier's maps. Client side, kept in memory only.
use std::time::Instant;

#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub struct Marker {
    pub id: String,                // unique within the source
    pub pos: [i32; 3],
    pub dimension: String,         // "minecraft:overworld"
    pub label: String,             // already translated; cut to 48 chars
    pub color: u32,                // 0xRRGGBB
    pub icon: MarkerIcon,
    pub expires: Option<Instant>,  // dropped from the maps after this
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
#[non_exhaustive]
pub enum MarkerIcon { #[default] Diamond, Square, Cross, Letter(char) }

impl Marker {
    pub fn new(id: impl Into<String>, pos: [i32; 3], dimension: impl Into<String>, label: impl Into<String>) -> Self;
    // builders: .color(rgb), .icon(i), .expires_in(Duration)
}

pub fn set(source: &str, marker: Marker);              // add or replace by (source, id)
pub fn replace_all(source: &str, markers: Vec<Marker>); // the source's whole list
pub fn remove(source: &str, id: &str);
pub fn clear(source: &str);
pub(crate) fn visible(dimension: &str) -> Vec<Marker>;  // drops expired ones
pub(crate) fn clear_all();                              // on logout
```

Storage: one `static Mutex<BTreeMap<String, BTreeMap<String, Marker>>>`. Caps: 256 markers a source,
2048 in all; extra ones are ignored. The mutex is never held across a draw or a `State` lock.
Fields stay `pub` for reading; `#[non_exhaustive]` plus `new` and builders lets the type grow.

### Edits

| Where | Change |
|---|---|
| `src/lib.rs` minimap, after :1389-1398 | draw `api::visible(dim)` with `view::clamp_to_map` like waypoints |
| `src/lib.rs` world map, after :1519-1540 | same, with the label on hover or at close zoom |
| `src/lib.rs` in-world beacons and labels (:2925 on) | include markers, sharing the 24 nearest and `label_range` |
| `src/lib.rs:2999` `client_player_logging_out` | `api::clear_all()` |
| `src/config.rs` + `src/native/card.rs:23` + `en_us.json` | one toggle "Markers from other mods", default on |
| `README.md`, `CHANGELOG.md`, versions | document the API with the soft-dependency snippet; 1.1.0 |

Optional later (not in the first PR): a row in the right-click menu to copy a marker's coordinates or keep it as
a waypoint.

### Tests (in `api.rs`, run with `cargo test --lib`)

Replace by id; sources do not touch each other; expiry drops; dimension filter; caps; `clear_all`.
In game (Windows PC): a throwaway test mod sets three markers; check both maps, beacons, the toggle, expiry,
and that `waypoints/*.txt` is unchanged.

### Repo rules, build, tests

- No `CONTRIBUTING.md`, `AGENTS.md`, `CLAUDE.md`, PR template, rustfmt or clippy config in the repo.
- DCO: not written down, but the maintainer's release and code commits carry `Signed-off-by`. Use `git commit -s`.
- License MIT; the contribution is MIT.
- Build (`README.md` "Building", :206-221): `cargo sunrise-mod` (fetches the pinned SDK into `.sunrise/`),
  `cargo sunrise-mod check`, `cargo test --lib`, `cargo sunrise-mod build` -> `target/sunrise-mod/frontier.smod`.
  Newer SDK: `cargo sunrise-mod update --sunrise <build>`.
- Release is tag-driven (`.github/workflows/sunrise-release.yml`, tags `v*`) and is the maintainer's step.
  No CI runs on pull requests.
- Activity: one maintainer; one PR open since 2026-11-24 (`#1`, release workflow, by `arismoko`). No issue asks
  for an API. A merge and release may take time, so the fallback below must ship on its own.
- Keep the PR on Frontier's current pin; do not bundle an SDK bump. Ask in the PR whether the maintainer plans
  to move to a newer build, because Foundry needs that (section 2).

### PR outline

Title: `Add a marker API for other mods`. Body: what it is for (any mod can show places on the maps),
the five functions, that markers are memory-only and apart from player waypoints, the soft-dependency snippet,
the caps and the toggle, and what was tested.

### Foundry side, once released

1. Server sends each player only what they may see (own colonies, known faction colonies, live events, a
   *revealed* kidnap camp with its deadline) in one play-to-client payload, on change, as `src/engine/hall.rs:33` does.
2. New `src/engine/frontier.rs`, under `#[cfg(feature = "frontier")]`: the client handler calls
   `frontier::api::replace_all("foundry_settlements", markers)`.
3. Deadline: set `expires`, and refresh the label ("Kidnap camp, 1 day left") when the shown value changes.

## 4. Fallback without Frontier (needed in any case)

| Option | SDK support | Note |
|---|---|---|
| Coordinates in the event message | Always works | Do this first: name, `x z`, dimension, distance, deadline. |
| Lodestone compass | Vanilla `minecraft:lodestone_tracker` component with `tracked:false`; Sunrise supports it (`crates/sunrise-assets/src/item_model.rs:2383`) | Points anywhere, including unloaded chunks. Hand out for the kidnap camp (for example `run_command` with `give <player> compass[lodestone_tracker={target:{dimension:"minecraft:overworld",pos:[I;x,y,z]},tracked:false}]`). Not a map marker. |
| Locator bar | **No call to add a waypoint at a position.** Only `living_set_waypoint_style`/`_color` (`host/living.rs:672,679`) and the client read `ClientWaypoints` (`client/client_session.rs:209`) | See below. |
| Own world label or HUD arrow | Client drawing hooks (`name_tag`, `lines`, as Frontier uses) | Our own code; same payload as section 3. |

Locator bar detail: a living entity transmits when `minecraft:waypoint_transmit_range` > 0, which
`living_set_attribute_base` (`host/living.rs:531`) can set, and Sunrise tracks mobs that way
(`crates/sunrise-gameplay/src/game/administration/commands/extra_server.rs:497`). The marker entity must stay
loaded, so a distant camp would need a force-loaded chunk with a hidden entity. Unproven, and every nearby
player's bar gets it. Not recommended; use the message and the compass.
