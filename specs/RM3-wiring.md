# RM3-wiring: real beauty, wealth and cleanliness in room stats; filth blocks; the clean-up feed

Rows: FEATURES 70 (RM3 beauty), 71 (RM4 decor wants read these numbers), 72 (sculpture quality in room beauty). Research: `E-environment.md` section 3. Conventions as in `RM1-dining.md` (**[wiki]**, **[unverified]**, **lead decision**, **speccer choice**; 1 day = 24000 ticks).

## Findings (current code, main 4f366eb)

- `core/beauty.rs` already holds the wiki numbers and **needs no value change**: `EXACT` has blood -30, vomit -40, dirty floor `foundry_settlements:filth` -5, dirt -1 (naked ground), `polished_*`/`smooth_stone` +2 (smoothed wall/floor), sculptures 50/100/400, rubble -8; need bands and mood table are exactly the wiki's. So the "beauty.rs fix" the lead asked for is *only*: `rooms.rs` ignores it (its private placeholder `beauty()` / `value()` / `clean()` at L121-170 feed `Stats`). Wiki cross-check [wiki Beauty page, verified 2026-12-06]: dirty floor tiles -5, blood -30, vomit -40, naked rough stone/soil floor -1, items naked on the floor -5 (a shelf absorbs it), smoothed walls +2, marble walls +1, jade walls +10, sculpture base 50/100/400, items above 100 round to a multiple of 5, bed base 1, need bands 6 -> +15 ... -4 -> -15 (as `beauty.rs::BANDS`). **Not on the wiki page:** values for corpses, rubble, trash, flowers (ours -25/-8/-10/3..5 stay **speccer choice / unverified**), and the **need rise/fall rates** (ours 120/60 per day, `RISE_PER_TICK`/`FALL_PER_TICK`, **[unverified]**, wiki only says "rises much faster than it falls").
- `room_mood.rs::perceived_beauty` already uses `beauty::beauty_of` outdoors (radius 8) but returns `r.stats.beauty` (the placeholder) indoors, so the whole indoor mood chain inherits the placeholder until this spec lands.
- `cleanliness_of` (-2 vomit, -1.5 blood...) is the separate *cleanliness* stat and stays; do **not** feed wiki beauty numbers into it.

## Behaviour

1. **Room beauty** (the colony sim: average over the room's cells of the beauty of everything in the cell, floor included). In `rooms.rs::build`, replace the three placeholders by `beauty::beauty_of(id, quality)`:
   - per room cell: the furnishing at the cell (if `Cls::Furn`) + the floor block below (counted when it is a solid block, as today);
   - boundary (walls) and doors: still counted as today, using `beauty::beauty_of` (so polished stone walls give +2, wiki-verified);
   - sculptures: quality comes from the camp's `Studio` (`Placed.quality`), see rule 5; everything else `None`;
   - divisor stays `weighted` (the existing the colony sim-like `20 + floor/2` for rooms <= 40 cells, `floor` above) **[speccer choice, already coded]**.
2. **Cell stacking**: a cell with several items sums them (the colony sim). `beauty::area_beauty_stacked` exists; use it for the colonist's perceived view too (`perceived_beauty` outdoors: already sums feet + ground).
3. **Wealth** replaces `value()` by a small market-value table in a new `core/wealth.rs` (the colony sim wealth = market value of everything in the room). **Speccer choice, unverified against RW values** (documented as approximate, per the research): bed 60, cot 20, table 40, chair 15, rec 150, cooking/work 60, shelf 30, decor 4, door 10, gold/diamond/emerald block 400, iron/quartz/polished/brick 8, planks/logs/wool/glass 4, other 2 (identical to today's placeholder so no test result moves) **plus** `sculpture_small/large/grand` = 150 / 600 / 2400 x quality factor (`Quality::factor`) and `dining_table` 40. Rules in one function `wealth::value(id, quality)`.
4. **Cleanliness** replaces `clean()` by `beauty::cleanliness_of` on the floor block and on filth blocks (rule 6), averaged over `floor` as today. Floor-type values (`dirt` -1, `mud` -2, `quartz` +0.2) from `clean()` are folded into `cleanliness_of` as floor tiers, **unchanged numbers** (`clean()` -> `wealth.rs`-free `beauty::floor_cleanliness(id)`).
5. **Sculpture quality at scan time**: add a defaulted method to the `Space` trait: `fn quality_at(&self, _p: Pos) -> Option<Quality> { None }`. `Camp::update_rooms` builds a wrapper `struct WithArt<'a>{ w: &'a dyn World, art: &'a sculpture::Studio }` implementing `Space` (block via `Of(w)`, quality via `Studio::placed_at(pos)`), so `scan` signature and every existing test are unchanged. `Studio::placed_at` is a new 3-line accessor.
6. **Filth blocks** (so cleaning has something to clean): three decal blocks, 1/16 high, no collision, not mineable by hand (breaking = clean it): `foundry_settlements:blood`, `foundry_settlements:vomit`, `foundry_settlements:filth` (all three ids already have beauty values). They are placed by: wounds that bleed on the ground (`body.rs` bleed events -> engine places `blood` at the colonist's feet when a bleed pass crosses 3 HP lost, max 1 per cell), vomiting (`vomit`, from food poisoning in TS2-rot-ledger, `Need: poisoned`), and colonists walking in from outdoors onto a `Role::Hospital|Kitchen` floor in rain/mud (`filth`, max 1 per cell per day). All three are registered in `rt.litter` so the existing cleaner chore (`hut_clean`) treats them as litter; `is_filth` already returns true for blood/vomit/filth. No chore change is needed except adding the three ids to the litter scan list in `camp.rs` (one hunk, see owned files).
7. **Mood input**: `RoomMood.beauty_need` already ticks from `perceived_beauty` (RM2). No new mood code; this spec only makes the number real. Thresholds: unchanged wiki bands.
8. **RM4 hook** (data only, requests are theme A): expose `beauty::cheapest_fix(current: f32, want: f32, stock: &Counts) -> Option<(&'static str, f32)>` for the decor-request generator; it picks the item with the best `base_beauty / cost` from a fixed candidate list (carpet 2, flower pot 4, potted plant 3, painting 8, lantern 2, small sculpture 50). A colonist wants decor when `beauty_need < 35` for one whole day (**speccer choice**, matches the research proposal).

## Data model

```rust
// core/wealth.rs (new)
pub fn value(id: &str, quality: Option<Quality>) -> f32;
// core/beauty.rs: additions only
pub fn floor_cleanliness(id: &str) -> f32;           // the old rooms.rs::clean()
pub fn cheapest_fix(current: f32, want: f32, stock: &Counts) -> Option<(&'static str, f32)>;
// core/rooms.rs
pub trait Space { fn block(&self, p: Pos) -> BlockView; fn quality_at(&self, _p: Pos) -> Option<Quality> { None } }
// core/sculpture.rs
impl Studio { pub fn placed_at(&self, p: Pos) -> Option<&Placed>; }
```
Saved state: none new. Filth blocks are real blocks in the world.

## Owned files

New: `src/core/wealth.rs`, `src/core/tests/wiring_tests.rs` (declared in `wealth.rs`), `tools/make_filth.py` (3 decal blocks, 3 textures), `foundry-settlements/specs/..` none.
Edits (exact hunks, integration order RM1-dining -> RM3-wiring -> TS1-temperature): `src/core/rooms.rs` (Space trait L36-38; delete `value`/`beauty`/`clean` L121-170 and call the new functions in `build` L467-523; **not** `classify`), `src/core/beauty.rs` (additions at the end of the cleanliness section, no value edits), `src/core/sculpture.rs` (`Studio::placed_at`, 3 lines), `src/core/camp.rs` (the `WithArt` wrapper in `update_rooms`/`rescan_rooms` L661-680, and the litter list for the 3 ids), `src/core/mod.rs` (`pub mod wealth;`).

## UI / menus

None here (RM3-room-screen shows the numbers; `/foundry rooms` prints them already).

## Assets

Textures `blood.png` (dark red splatter, transparent), `vomit.png`, `filth.png` (grey-brown smudge) 16x16, one decal model `models/block/decal_filth.json` (1/16 plate), 3 blockstates, lang en/de ("Blood", "Vomit", "Dirt"), loot table none. Script art via `make_filth.py`; no Higgsfield needed.

## GORE patch (`GORE-setting.md`): the filth/blood blocks in both modes

The three decal blocks are **gameplay** (beauty -30/-40/-5, cleanliness, `rt.litter`, breaking = cleaning) and are placed, counted and cleaned **identically in both modes**; only the look differs, chosen on the client from the `Gore` option (default ON):

| Block | Gore ON | Gore OFF |
|---|---|---|
| `foundry_settlements:blood` | `blood.png`: dark red splatter, transparent | `blood_clean.png`: grey-brown smudge, same silhouette and size as `filth.png` (reads as dirt) |
| `foundry_settlements:vomit` | `vomit.png` (unchanged) | unchanged (not gore) |
| `foundry_settlements:filth` | `filth.png` (unchanged) | unchanged |

* Implementation: sprite swap on `setting_changed` (GORE-setting section 3; `BlockTintSource` cannot read the setting). `tools/make_filth.py` gains `blood_clean.png` (one function; GORE owns that hunk, this spec the rest). Block id, item, lang name ("Blood"), loot table (none) and model are the same in both modes; Jade shows the same name.
* Tests added: `blood_block_same_gameplay_both_modes` (beauty -30, `is_filth`, litter list, break-to-clean equal; `GoreMode` is not a parameter of `beauty`/`rooms`), `blood_decal_sprite_per_mode` (`gore::decal_sprite`: On `blood`, Off `blood_clean`; vomit/filth unchanged), `blood_clean_png_not_red_dominant`.
* PC: the existing blood-block step, once with the option ON (red) and once OFF (grey-brown), beauty value identical in `/foundry rooms`.

## Unit tests (`wiring_tests.rs`, VM)

1. `wiki_values_unchanged`: blood -30, vomit -40, filth -5, dirt -1, `polished_andesite` 2, sculptures 50/100/400, items >100 round to 5 (guards against accidental edits).
2. `room_beauty_uses_real_table`: 5x5 room, polished-stone floor, carpet, 2 flower pots: room beauty equals the hand sum / `weighted`; the same room with a `blood` cell is lower by 30/weighted.
3. `sculpture_quality_enters_beauty`: a `sculpture_small` with `quality_at = Good` gives 50 x Good multiplier; with no quality, base 50.
4. `wealth_sculpture_scales_with_quality`.
5. `cleanliness_floor_tiers_unchanged`: dirt -1, mud -2, quartz +0.2 per old `clean()`; blood cell adds -1.5.
6. `filth_is_litter`: `is_filth` true for the 3 ids, `camp.rt.litter` lists them after a scan of a room containing one.
7. `impressiveness_with_real_values`: a hand-built "decent" bedroom (wealth, beauty, space known) lands in `impressiveness_name == "decent"`.
8. `cheapest_fix_prefers_ratio`: with a stock of 4 carpets and 1 flower pot, `cheapest_fix(0, 4, stock)` returns a carpet-based answer; with a stone chest only, `None`.
Existing `rooms` tests that depended on placeholder values are updated to the new expected numbers in the same commit (list them in the commit message).

## PC test step (`the PC test script`, mode `rooms`, step R2)

In the R1 room add polished stone floor + carpets: `/foundry rooms` beauty rises by the hand-computed amount; place a `foundry_settlements:blood` block and a `sculpture_small` (via `/foundry sculpt`): beauty drops/rises as computed; break the `blood` block (cleaner or by hand): beauty returns. Screenshot `evidence/pr2.png` with the `/foundry rooms` chat output.

## Dependencies

Upstream: RM1-dining (same file, earlier hunk). Downstream: RM3-room-screen (shows the stats), RM2 (nothing to change), RM4 (decor wants), TS2-rot-ledger (vomit), body.rs bleed events (blood placement; a read-only hook, no edit of body.rs by this spec: the engine layer places the block from the existing `Blow`/bleed state).

## SDK gaps

None. (Placing a decal block is a normal `set_block`; `World::place` exists.)
