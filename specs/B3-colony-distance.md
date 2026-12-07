# B3-colony-distance: distance between colonies, MineColonies defaults

Rows: MINECOLONIES-PLAN B3 (colony distance), FEATURES: part of row 91's rules (CFG-rules.md); add row 92 (colony spacing).
Sources: MineColonies `core/colony/ColonyManager.java:311-326` (`isFarEnoughFromColonies`), `api/configuration/ServerConfiguration.java:164-166`, `api/util/BlockPosUtil.java:453-460` (`getDistance`);
Foundry `core/claims.rs:75-100` (`founding`).

## Header: stale rows, correct state (verified 2026-12-06)

- Research A section 5 item 6 and section 11 item 9 treat this as "does Foundry match MineColonies' defaults?". Answer (computed from the code above):
  - MineColonies refuses a new colony when **(a)** the 3D Euclidean distance `sqrt(dx^2+dy^2+dz^2)` from the new hall position to the **closest colony's centre** is `< max(minColonyDistance=8, initialColonySize=4) << 4 = 128` blocks, **or (b)**
    `ChunkDataHelper.canClaimChunksInRange(pos, initialColonySize=4)` is false (a chunk within 4 chunks of the position is already claimed by a colony; the function was not read line by line).
  - Foundry refuses when another colony's hall chunk is within `2 x CLAIM_RADIUS = 8` chunks (Chebyshev) of the new position's chunk (`claims.rs:93`), which is rule (b) for radius 4 on both sides, plus nothing like (a).
  - Result: Foundry is equal to (b) and **never weaker** than (a) in the horizontal plane (Chebyshev <= 8 chunks refuses everything within 128 blocks); (a)'s vertical term is never reached in practice. So the defaults already match;
    what is missing is that the numbers are constants and (a) is not literally implemented.
- `MAX_SITES = 3` per owner is not a MineColonies rule (CFG-rules.md).

## Decision (lead decision 2026-12-06)

Colony distance rules copy MineColonies defaults: `minColonyDistance 8`, `initialColonySize 4`, `maxColonySize 20`.

## Behaviour

`claims::founding(claims, player, p, rules)` gains the `Rules` parameter (CFG-rules.md) and refuses with the existing/new lines when:
1. **Within another colony's claim** (existing; `claimed_by`) unless it is the player's own colony missing its hall (existing).
2. **(a) Distance:** `dist3(p, closest.heart) < (max(min_colony_distance, initial_colony_size) << 4)` = 128 blocks at defaults, with `dist3` = Euclidean 3D (as `BlockPosUtil.getDistance`). New line key
   `error.foundry_settlements.colony_too_close_blocks`: "too close to %s (%s blocks; at least %s needed)".
3. **(b) Claim range:** any claimed chunk of another colony within `initial_colony_size` chunks of `chunk(p)` (new claim radius) — Foundry form: `within(chunk(c.heart), chunk(p), c.radius + initial_colony_size)` with
   `c.radius` the other claim's stored radius (default 4): at defaults this is exactly today's `2 x CLAIM_RADIUS`. Existing line `claim_too_close` kept.
4. `max_sites_per_owner` replaces `MAX_SITES` (default 3).
   **`/foundry found` has its own checks** (`engine/commands.rs:245-257`): `mine.len() >= MAX_SITES` and 'closer than 64 blocks to one of your own sites' (Chebyshev < 64, a Foundry rule with no MineColonies source). After this spec the command calls `colony_distance::check` and the 64-block own-site rule is **removed** (own sites obey the same 128-block rule as everyone: stricter than today; lead decision 'copy MineColonies defaults'). The name-taken check stays.
5. `max_colony_size` is stored, not yet used (claim radius does not grow).
Claims store their radius: `Claim.radius: i32` (default 4 for old saves), set to `initial_colony_size` at founding.
`Claim::holds` uses `self.radius` instead of the const (the const stays as the default).

## Data model

`Claim { ..., radius: i32 }` (`serde(default = 4)`). No other type. A helper `claims::dist3(a, b) -> f64`.

## Owned files

- `src/core/claims.rs`: the `founding` function body and `Claim.radius` plus `holds` — **claims.rs is owned by H2-permissions.md**: this spec's edits are the "shared edit" in INDEX.md, applied by the permissions implementer in the same PR **or** by this spec after permissions merges
  (no concurrent edits). To avoid blocking, new logic lives in `src/core/colony_distance.rs` (new: `fn check(claims, p, rules) -> Result<(), Line>` returning the lines above) and `founding` calls it in one line.
- `src/core/colony_distance.rs`, `src/core/colony_distance_tests.rs` (new).
- `src/engine/commands.rs`: only the `foundry found` arm's distance/MAX_SITES lines (245-257), in the region marked `// B3-colony-distance`.

## UI / menus

None. Chat lines on refusal; the placement preview marks the town hall red when refused (existing preview path calls `founding`).

## Assets

None.

## Unit tests (`colony_distance_tests.rs`)

- `defaults_are_128_blocks_and_eight_chunks`.
- `euclidean_distance_refuses_just_under_128_and_allows_128` (x = 127 vs 128 at same y/z, in a different chunk range case via config `initial_colony_size 1`, where (b) alone would allow).
- `claim_range_matches_today_at_defaults` (property: for random positions, new rule refuses exactly when old `founding` refused).
- `larger_other_radius_extends_the_refusal`.
- `max_sites_comes_from_rules`.
- `old_claims_without_radius_load_as_four`.

## PC test step (the PC test script)

Found colony A at the world spawn; try to place a town hall at 120 blocks east: refused with the distance line; at 150 blocks east in the same Y: allowed. Evidence: chat lines.
(Set `initial_colony_size` to 1 and `min_colony_distance` to 4 via CFG to confirm the 64-block case: refused at 60, allowed at 70.)

## Dependencies

CFG-rules.md (Rules), H2-permissions.md (owns claims.rs; merge order).
