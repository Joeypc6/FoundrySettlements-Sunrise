# CFG-rules: the camp/world rules (config) the other specs read

Rows: new FEATURES row 91 (rules/config).
Sources: MineColonies `api/configuration/ServerConfiguration.java:65-67,164-166` (`maxColonySize`, `minColonyDistance`, `initialColonySize`), `core/colony/ColonyManager.java:311`;
Foundry: `core/claims.rs` (`CLAIM_RADIUS = 4`), `core/camp.rs:46` (`MAX_SITES = 3`).

## Header: stale rows, correct state (verified 2026-12-06)

- Research A says "Foundry `claims::founding` (`core/claims.rs:75`) with `MAX_SITES` (per owner)": correct: `MAX_SITES = 3` colonies per owner (`camp.rs:46`), **a Foundry rule with no MineColonies source** (the config has no per-player cap:
  grep of `ServerConfiguration.java` finds only `maxColonySize`, `minColonyDistance`, `initialColonySize`).
- No config/rules mechanism exists in Foundry (constants only; I found no config load in `src/engine/state.rs`); each spec needing a switch (abandonment, distance, research debug speed) would otherwise invent its own.
  This spec owns the one mechanism.

## Behaviour

`Rules` is saved per world (in the `State` that holds camps) and read with `Rules::get()` in core (a pure struct passed in, not a global, in tests). Ops (permission level 2) change it with
`/foundry config <key> [value]`; players see it read-only in the Overview's Settings tab (M1-townhall-overview.md). Keys (defaults; source):

| Key | Default | Meaning / source |
|---|---|---|
| `min_colony_distance` | 8 | chunks; MineColonies `minColonyDistance` 8 (range 1-200) |
| `initial_colony_size` | 4 | chunks claimed around the hall = `CLAIM_RADIUS`; MineColonies `initialColonySize` 4 (range 1-15) |
| `max_colony_size` | 20 | upper bound for a claim radius (chunks); MineColonies `maxColonySize` 20 (range 1-250). **Not used yet**: Foundry's radius does not grow with hall level (the growth rule is not read); the key is stored for later |
| `max_sites_per_owner` | 3 | Foundry rule = `MAX_SITES` (not MineColonies) |
| `abandon_after_hours` | 0 (off) | lead decision 2026-12-06 (W1-abandoned.md) |
| `abandon_clear_officers` | false | W1-abandoned.md |
| `research_speed` | 100 (percent) | **debug**: research progress multiplier; 100 = real MineColonies time (H2-research-tree.md). Ops only |
| `debug_away_speed` | 1 | **debug**: multiplier on the away timer (W1-abandoned.md) |
| `op_bypass_level` | 2 | MineColonies `permissioneventbypassminpermlevel` 2 (range 0-4): ops in creative use the OP rank (H2-permissions.md) |
| `creative_research_completion` | false | MineColonies `researchCreativeCompletion` (research A 8e) |
| `road_speed_percent` | 150 | walking speed on a `#foundry_settlements:road` block, range 100-300 (#240) |
| `road_preference` | true | colonist paths prefer roads (#240) |
| `road_speed_players` | false | players get the road speed too (#240) |

Validation: each key has a range (above); out of range refused with the range in the message. Changing `initial_colony_size` affects only **new** colonies (existing claims keep their radius, saved on the camp).
`max_sites_per_owner` replaces the const (the const remains as the default).

## Data model

`core/rules.rs` (new): `pub struct Rules { ... }` (`serde(default)` per field), `impl Default`, `fn set(&mut self, key: &str, value: &str) -> Result<Line, Line>`, `fn list(&self) -> Vec<(String, String, String /*default*/)>`.
`State.rules: Rules` in `engine/state.rs`; `Camp::tick` receives `&Rules` via its existing context struct (one new parameter or a field on the `World` wrapper; the implementer picks the smaller change and states it).

## Owned files

- `src/core/rules.rs`, `src/core/rules_tests.rs` (new). `src/engine/state.rs`: the `rules` field and its save (marked block).
- `src/engine/commands.rs`: the `config` subcommand arm (new function `cmd_config`, marked block).
- `src/core/claims.rs` constants `CLAIM_RADIUS`/`MAX_SITES` stay as defaults (claims.rs is owned by H2-permissions.md; this spec only asks for `founding(.., &Rules)`; B3-colony-distance.md performs that edit).

## UI / menus

`Screen::Rules` page: one icon per key (name, value, default, range in lore); left click on a boolean/toggles, numeric keys edit by command only (no text input in chest UIs). Ops only edit.

## Assets

None.

## Unit tests (`rules_tests.rs`)

- `defaults_match_the_table`.
- `set_validates_the_range_and_names_it_in_the_error`.
- `round_trip_json_with_missing_fields_uses_defaults`.
- `initial_colony_size_changes_apply_to_new_claims_only`.
- `unknown_key_is_refused`.

## PC test step (the PC test script)

`/foundry config abandon_after_hours 1` returns "abandon_after_hours = 1"; `/foundry config abandon_after_hours 9999999` is refused naming the range; restart the world and the value persists. Evidence: chat lines.

## Dependencies

None to start; it is the first spec to merge (W1, H2-research, B3-colony-distance depend on it).
