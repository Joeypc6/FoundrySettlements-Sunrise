# RM5-materials: one sculpture block per size x material (9 blocks)

Rows: FEATURES 72 (RM5 sculptures; "material shows"). Research: `E-environment.md` section 3 item 4. Conventions as in `RM1-dining.md`.

**Lead decision 2026-12-06 (D3):** show the material: **one block per size x material, 9 blocks** (not a blockstate property, not Jade-only).

## Behaviour

1. **Block ids** (exact): `foundry_settlements:sculpture_<size>_<material>` for size in `small|large|grand`, material in `wood|stone|metal`:

   | | wood | stone | metal |
   |---|---|---|---|
   | small | `sculpture_small_wood` | `sculpture_small_stone` | `sculpture_small_metal` |
   | large | `sculpture_large_wood` | `sculpture_large_stone` | `sculpture_large_metal` |
   | grand | `sculpture_grand_wood` | `sculpture_grand_stone` | `sculpture_grand_metal` |

   Geometry per size is the existing one (`SMALL_BOXES`, `LARGE_BOXES`, `GRAND_BOXES` and the element lists in `tools/make_sculptures.py`): a plinth, a standing figure, a raised arm; only textures differ per material.
2. **Legacy ids stay registered**: `sculpture_small`, `sculpture_large`, `sculpture_grand` keep existing (saved worlds, existing blocks, `beauty_tests`, `/give`). They are treated as **stone** (`Material::of_block`) and removed from the creative tab (speccer choice). Their beauty stays 50 / 100 / 400 (unchanged; a test pins it).
3. **Beauty per block id** (so `rooms.rs` via `beauty::beauty_of(id, quality)` equals `sculpture::beauty(size, material, quality)` to rounding; wiki base 50/100/400 [wiki Beauty]; material factors 1.0 / 1.1 / 1.0 are the existing coded `Material::beauty_factor`, colony-sim-style "stone blocks 1.0 to 1.1" [unverified], kept):

   | block | base | block | base | block | base |
   |---|---|---|---|---|---|
   | small_wood | 50 | small_stone | 55 | small_metal | 50 |
   | large_wood | 100 | large_stone | 110 | large_metal | 100 |
   | grand_wood | 400 | grand_stone | 440 | grand_metal | 400 |

   Multiplied by `Quality::multiplier` in `beauty_of`; items > 100 round down to a multiple of 5 [wiki]. Example: small stone Good = 55 x 2 = 110 (matches `tools/scenario_sculpture.md` step 5).
4. **Carving and placing**: `/foundry sculpt <who> <size> <material>` and the Art job now place `Size::block_of(material)`. `Placed.material` stays the source of truth for title/description; the block id carries the same fact so a missing record still renders and scores correctly.
5. **Break/pickup**: a broken block drops itself (loot table, existing pattern); picking one up and placing it elsewhere does not carry quality (quality lives in `Placed`); a placed block with no `Placed` record scores as `Quality::Normal`. (Same as today.)
6. **Crafting recipes** (creative convenience, as for the existing three; speccer choice): wood = planks in the existing size patterns (2 / 7 / 9 planks), stone = stone (2 / 7 / 9), metal = iron ingots (2 / 7 / 9). Colonists use the Art job, not the recipe.
7. **Lazy migration** of existing worlds: when the Studio passes over a `Placed` whose block at `pos` is a legacy id and `material != Stone`, replace it by the new id (keeping `facing`), at most 2 per Studio pass, only when the chunk is loaded. Stone ones are left (legacy = stone is already right); optional.
8. **Hardness / tool** (speccer choice): wood 1.5 axe, stone 1.5 / 2.0 / 3.0 pickaxe (existing), metal 3.0 / 4.0 / 5.0 pickaxe; sounds wood `oak_planks`, stone `stone`, metal `iron_block`.

## Data model

```rust
// core/sculpture.rs: additions only
impl Size {
    pub fn block_of(self, m: Material) -> &'static str;       // the 9 ids (static strs via a const table)
    pub fn of_block_full(id: &str) -> Option<(Size, Material)>; // new ids and legacy ids (legacy = stone)
}
impl Material { pub fn of_block(id: &str) -> Option<Material>; }
pub const BLOCKS_9: [(&str, Size, Material); 9];
pub fn legacy(id: &str) -> bool;
```
`Size::block()` stays (legacy id) for compatibility but is no longer used by placement; every call site is switched to `block_of`. `Placed` unchanged (no saved-format change). `core/beauty.rs::EXACT` gains the 9 rows of rule 3 (additions only; legacy rows untouched).

## Owned files

- `tools/make_sculpture_materials.py` (new; imports the geometry from `make_sculptures.py`, writes the 9 block/model/blockstate/item/loot/recipe JSONs, 9 textures, tags, creative tab, lang en/de; idempotent like the existing script). `make_sculptures.py` is not edited.
- `src/core/sculpture.rs` (additions + switching `Size::block()` uses inside the file to `block_of`; the carve/place call sites are in this file).
- `src/core/beauty.rs`: 9 `EXACT` rows (the hunk right under the existing sculpture rows).
- `src/core/tests/sculpture_materials_tests.rs` (new), declared in `sculpture.rs`.
- `tools/tests/test_sculpture_materials.py` (new): generator output.
- Not owned / not touched: `rooms.rs` (RM3-wiring reads quality via `Studio::placed_at`), `engine/*` except a one-line `sculpture::jade_lines` use in `Camp::block_lines` (integration hunk shared with RM3-room-screen).

## UI / menus

- **Jade line** (new, `sculpture::jade_lines(studio, pos) -> Vec<Line>`): when looking at a sculpture block with a `Placed` record: `"<title>"` (existing `Placed::title`), `"<Quality> <material> sculpture, beauty <n>"`, `"By <sculptor>"`. Keys `message.foundry_settlements.jade_sculpture`, `...jade_sculpture_by`. Without a record: only `"<material> sculpture"`.
- Item tooltip: block name carries the material ("Large Stone Sculpture").

## Assets

9 block textures sets (plinth/figure/dark) generated by script art, then optionally upgraded:
- wood: warm oak planks palette (figure 150,118,82; plinth 104,70,44; dark 70,46,28);
- stone: existing grey palette (reuse `sculpture_plinth/figure/dark`);
- metal: iron blue-grey (figure 196,200,206 with a lighter 2-px highlight line; plinth 90,92,98; dark 52,54,60).
Lang: `block.foundry_settlements.sculpture_<size>_<material>` en "Small Wooden Sculpture"/"Small Stone Sculpture"/"Small Metal Sculpture"... and de ("Kleine Holzskulptur", "Kleine Steinskulptur", "Kleine Metallskulptur", "Große ...", "Monumental... " as the existing `Monumentalskulptur`). 9 models share the three geometries (the model JSON is per block because textures differ). 9 item defs, 9 loot tables.

## Unit tests (`sculpture_materials_tests.rs`, VM)

1. `nine_ids_unique_and_roundtrip`: `block_of` gives 9 distinct ids; `of_block_full(block_of(s,m)) == Some((s,m))`; legacy ids give `(s, Stone)`.
2. `beauty_parity`: for all 9 ids x 7 qualities, `beauty::beauty_of(id, Some(q))` equals `sculpture::beauty(size, material, q) as f32` (stone 110 = 55 x 2 etc.; the >100 rounding rule holds).
3. `legacy_beauty_pinned`: legacy small = 50, large 100, grand 400.
4. `carve_places_material_block`: the existing mock carve test, now asserting the placed block is `sculpture_small_wood` for wood.
5. `migration_replaces_legacy_non_stone`: a `Placed{material: Wood}` over a legacy block yields one replace action; Stone yields none; 3 pending give 2 actions per pass.
6. `unknown_block_scores_normal`: id without record -> `Quality::Normal` in `beauty_of(..., None)`.
7. Python: `test_sculpture_materials.py`: 9 block JSON + 9 blockstate + 9 model files exist after `main()`, the script is idempotent (second run diffs nothing), lang has 9 en + 9 de keys.

## PC test step (`the PC test script`, mode `sculpt`, step S1)

Per `tools/scenario_sculpture.md` steps 4-5, carve one of each of the 9 combos (chest stocked with 40 planks, 40 stone, 40 iron ingots; `/foundry sculpt camp <size> <material>` x 9 or `/give` for placement). Expect nine visibly distinct blocks (screenshot `evidence/ps1-grid.png`, three rows by size, three columns by material), Jade shows title/quality/material/sculptor on one of them, and `/foundry rooms` beauty for a room containing a Good small stone sculpture rises by 110/`weighted`. Reload the world: all 9 remain, list unchanged.

## Dependencies

RM3-wiring (`Studio::placed_at`, room scan reads the block id). No upstream blocker for the blocks themselves. Art step is script-drawn; Higgsfield only if the shared credit cap allows.

## SDK gaps

None. (Hiding legacy ids from the creative tab = removing them from `creative_tab/main.json`, already generated JSON.)
