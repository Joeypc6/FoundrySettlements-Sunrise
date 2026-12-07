# H1-stable: the stable hut in medievaloak (and every style without one)

Rows: FEATURES 56 (stable part).
Sources: `specs/research/A-buildings.md` section 2 ("medievaloak has no `stable` blueprint; 11 other styles do").

## Header: stale rows, correct state (verified 2026-12-06)

- FEATURES 56 states "no stable blueprint in the style" which is right, but its consequence is also current: `core/building.rs:32` has
  `("stable", Work::Ranch, "Stable")`, `NEW` has `"stable": "stable"`, and `engine/huts.rs` `first_level` returns `None` with the line
  "No stable building in the medievaloak style". A stable hut block currently builds nothing.
- Styles with a source `stable1..5` (checked in research A and by directory listing today): acacia, ancientathens, birch, colonial, fortress,
  jungle, nordic, original, sandstone, shire, spacewars. Their imported JSON does **not** contain stable yet (`ls <style> | grep stable` is
  empty for all 11), because the importer wrote only medievaloak's H1 set.

## Decision (lead decision 2026-12-06)

Medievaloak's stable is **borrowed from the closest wooden style's stable**.

## Behaviour

1. New tool `tools/import_stable.py`:
   - candidates = the 11 styles above, restricted to the wooden ones: acacia, birch, jungle, nordic, original (spruce/oak/birch/acacia/jungle
     timber; the others are stone/sand/fortress). Final wooden filter is a hard-coded list in the tool, not a guess at run time.
   - For each candidate read its `military/stable1.blueprint` palette (block ids without properties) and compute Jaccard overlap with
     medievaloak's `ranch1` palette plus `haul1` palette (both already imported, same style family: wood and cobble).
     The candidate with the highest overlap is the "closest wooden style". The tool prints all five scores and the winner.
   - Import the winner's `stable1..5` as `foundry_blueprints/medievaloak/stable{1..5}.json`, converting like `import_blueprints.py`
     (same code path; the tool imports its `convert()`), with **no palette remap** (borrowed as is; the look differs a little from oak, which
     is the decision). The `anchor` is the source anchor.
2. The stable work: `Work::Ranch` (existing), the hut block id `foundry_settlements:stable_hut` already exists via `NEW` / `import_huts.py`
   (verify; if the block is absent, `import_huts.py` is run for `stable` only).
3. Every other style with its own stable: imported by H1-styles.md (they carry `stable` in `NEW`). A style with no stable (the other 11 non-oak
   styles) falls back to medievaloak's borrowed one through `styled()`.
4. `engine/huts.rs` no longer says "No stable building in the medievaloak style": the string path is only for a truly missing id now. Keep it.
5. Level numbers 1-5 as in the source. Workers: `workers(tier)` is decided in H2-worker-counts.md (cavalry = `level`, from MineColonies
   `BuildingModules.java:566`, but Foundry's stable runs the Ranch work, so it uses the rancher count there).

## Data model

No new type. `styles.json` medievaloak entry gains `"stable":[1,2,3,4,5]` (owned by this spec for that one key; H1-styles.md owns the file
otherwise: **merge rule, H1-styles first, then this spec edits only that key**).

## Owned files

- `tools/import_stable.py` (new).
- `data/foundry_settlements/foundry_blueprints/medievaloak/stable1.json` .. `stable5.json` (new).
- Test in `src/core/tests/h1_stable.rs` (new).
- Edit of `NOTICE`: add "stable" to the hut list sentence (one word, owned here; H1-styles edits a different sentence).

## UI / menus

None. The stable appears in the hut picker automatically once its blueprint exists.

## Assets

None new. (The `stable_hut` hut block's model/texture come from `import_huts.py`; check it exists.)

## Unit tests

- `medievaloak_has_a_stable_at_every_level` : `buildings::styled("medievaloak","stable",n)` returns a blueprint for 1..=5.
- `the_stable_blueprint_has_a_hut_block_and_fences_and_hay_or_beds` (anchor is a hut block; palette contains at least one fence or hay/bale entry:
  the real content decides; assert the anchor only if the palette check is uncertain).
- `styled_stable_prefers_the_style_own_one`: nordic's stable (after H1-styles) is not the medievaloak copy.
- `first_level_no_longer_says_missing_for_stable`.

## PC test step (the PC test script)

`/give` the stable hut block, place it in profile `the test profile` with style medievaloak, let a builder finish level 1, `/foundry order <id>`
must show the order done; screenshot the result and confirm it contains fences/hay (stable look). Then upgrade to level 2 and confirm
the same footprint grows (no overlap error: see T2-plots.md).

## Dependencies

H1-styles.md (for `styles.json` ownership order). Independent of H2 specs.
