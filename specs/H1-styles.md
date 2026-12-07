# H1-styles: the H1 huts in every style (FEATURES 56)

Rows: FEATURES 56 (H1, Partial), MINECOLONIES-PLAN H1 / B2.
Sources: `specs/research/A-buildings.md` sections 2 and 4. MineColonies at `b7c26b7`, Foundry at `4f366eb`.

## Header: stale rows, correct state (verified 2026-12-06)

- FEATURES 56 says "in the medieval oak style ... (29 buildings; no stable blueprint)". Correct: 31 ids in `import_blueprints.py` `NEW`
  (the 28 the importer wrote for medievaloak plus stable and two without a source in oak); medievaloak holds **249** blueprint files
  (51 buildings x 5 levels, minus gaps). Every other style holds 100 files (20 buildings x 5), except colonial/ancientathens 70,
  sandstone 65, shire 65 (they lack base huts; the styles.json listing proves it).
- Measured raw size of `data/foundry_settlements/foundry_blueprints/`: 27.7 MB (medievaloak 3.2 MB, the other styles 0.44-1.58 MB each).
  The 149 medievaloak H1 files added about 2.0 MB raw, which took the .smod to 12.5 MB (FEATURES 56 evidence).

## Decision (lead decision 2026-12-06)

Import the H1 huts for **all** styles, keep the `.smod` **under 40 MB**. If the import goes over, keep the 6 most complete styles
plus `medievaloak` and let the rest fall back to medievaloak per building (the existing `styled()` fallback, `engine/buildings.rs:64`).

## Behaviour

1. `tools/import_blueprints.py` gets a mode `--h1-all`: for every style S in `styles.json` (23), for every id in `NEW` that has a
   source blueprint `<S>/**/<id><level>.blueprint` for levels 1-5, write `foundry_blueprints/<S>/<id><level>.json`. An id without a
   source in S writes nothing (that building stays a fallback to medievaloak, as today).
   Only the `NEW` ids are written; the original 20 per style are not rewritten (no churn in existing files).
2. `styles.json` lists the new ids and levels per style (`"<id>": [1,2,3,4,5]`), including `stable` only where the style has a source stable
   (see H1-stable.md; medievaloak's stable is added by that spec, not here).
3. **Size gate.** After the import run `tools/pack.*` (the script that builds the .smod; use whichever `STATUS.md` names) and measure
   the file. The importer also prints `raw MB per style`.
   - Expected: +2.0 MB raw per style x 22 minus missing ids = about +40 MB raw. At the observed ratio (37 MB data to 12.5 MB .smod = 0.34)
     that is +13.5 MB, so a full import is expected near 26 MB (**estimate, not measured**; the gate decides).
   - If the .smod is larger than 40 MB (40 000 000 bytes): drop styles until it fits. Keep order:
     1. medievaloak (always),
     2. the 6 styles with the most source hut stems among {base 20 + `NEW` 31} (count distinct `<hut>` stems that have all levels 1-5).
        Measured counts in research A: original 96 stems total, colonial 107, fortress 95, jungle 92, truedwarven 43, birch 53; the importer
        recomputes the ranking and prints it. The 6 are the top 6 by that printed count.
     3. everything else is dropped from `styles.json` H1 listings (the files are deleted, not shipped); those styles keep their 20 base
        buildings and fall back to medievaloak for the H1 ones.
   - The decision (all vs 6+oak) and the final .smod size are written to `STATUS.md` by the person running the import.
4. Credit: `NOTICE` "Other huts" paragraph already names the hut list; add the sentence "in all styles listed in styles.json
   (authors in each style's pack.json: see data/.../styles.json `authors`)" (owned by H1-styles). `styles.json` gains per style
   `authors`, `desc`, `icon` and `item` (the style's most frequent non-air block id as the menu icon, read by B2-style-picker.md) copied from the style's `pack.json` (research A section 4: medievaloak `Carlansor`; nordic `Luna`,
   `John Reiher`). Icons are copied to `assets/foundry_settlements/textures/style/<style>.png` (read by B2-style-picker.md).

## Data model

`styles.json` per style: `{ "build":[1..5], ..., "authors":[..], "desc":"..", "icon":"style/<style>.png", "h1":true|false }`.
`h1` = whether the style's NEW ids were imported (false after a size-gate drop). No Rust struct change: `engine/buildings.rs` already
reads the per-building level list and falls back when an id/level is missing.

## Owned files

- `tools/import_blueprints.py` (add `--h1-all`, size report, ranking). Not touched by any other spec.
- `data/foundry_settlements/foundry_blueprints/<style>/<id><level>.json` for the 22 non-oak styles (new files).
- `data/foundry_settlements/foundry_blueprints/styles.json` (owner; H1-stable and B2-style-picker only read it).
- `assets/foundry_settlements/textures/style/*.png` (new).
- `NOTICE` (one sentence).
- Test file: `src/core/tests/h1_styles.rs` (new; add `mod h1_styles;` to `src/core/tests/mod.rs` if it exists, else owned include line in `core/mod.rs` as noted in INDEX.md).

## UI / menus

None (B2-style-picker.md shows the result).

## Assets

Style icons only (23 PNGs from the `pack.json` `icon`, copied unchanged, GPL).

## Unit tests (`cargo test --lib`, VM)

- `every_style_with_h1_true_resolves_each_new_id_it_lists` : for each style with `h1`, each listed id/level loads via `buildings::styled`.
- `an_id_missing_in_a_style_falls_back_to_medievaloak` (e.g. a style without `netherworker`).
- `styles_json_has_authors_desc_icon_for_every_style` (23 entries, no empty author list).
- `no_h1_file_is_orphaned`: every `foundry_blueprints/<style>/*.json` is listed in `styles.json`.
- A `.smod` size assertion is not a unit test; it is the gate in step 3.

## PC test step (the PC test script)

Profile `the test profile`: `/foundry style nordic`, give and place the hut block of three H1 ids that nordic got (`baker`, `kitchen`, `university`),
confirm each order's blueprint is nordic's (`/foundry order <id>` report shows the blueprint name and style `nordic`) and **not** medievaloak (compare the
palette blocks of the first placed part: a nordic spruce block vs oak). One id that nordic lacks (if any) must report the fallback style.
Evidence: screenshot + the order report text in `evidence/`.

## Dependencies

None before it. B2-style-picker.md and H1-stable.md read `styles.json` after this lands. Merge order: H1-styles, then H1-stable.
