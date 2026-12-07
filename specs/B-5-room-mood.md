# B-5 room mood: finish RM2 on the thought engine

Rows: FEATURES 69 (RM2, now Partial), 70 (beauty need stays). Research: `specs/research/B-people.md` section 3 (written before `room_mood.rs` landed: the table, bedroom/dining/rec thoughts, own/shared/barracks/outside/ground and the beauty need already exist, see `src/core/room_mood.rs`). Conventions: `B-1-thoughts.md`; O1 is already followed there (`SCALE = 2`).
This lane is only what is **still missing** against the wiki.

## Behaviour (all raw values; the engine doubles)

1. **Barracks column.** The wiki gives barracks a table of its own, not a flat -1 (colony-sim wiki "Thoughts"):

| Impressiveness band | Awful | Dull | Mediocre | Decent | Slightly | Impressive | Very | Extremely | Unbelievably | Wondrously |
|---|---|---|---|---|---|---|---|---|---|---|
| Own bedroom (exists) | -2 | 0 | +1 | +2 | +3 | +4 | +5 | +6 | +7 | +8 |
| Barracks | -7 | -5 | -4 | -3 | -2 | -1 | +1 | +2 | +3 | +4 |
   * New `barracks_mood(i)`; band edges are the existing `impressiveness_mood` ones (<20, 20-30, 30-40, 40-50, 50-65, 65-85, 85-120, 120-170, 170-240, >=240; MINECOLONIES-PLAN RM2). The wiki table has 10 rows and the plan's bands give 9 own-bedroom values: the plan's "somewhat impressive 65-85 = +4" is the wiki's "Impressive +4". **Check the band names against `rooms.rs::impressiveness_name` and the colony sim's RoomStat when theme E finalises them.**
   * `Slept::Shared` (a bedroom with 2+ beds: own table -1, a Foundry invention) is removed: a shared bedroom uses the barracks column. `Slept::Barracks` stops being a flat -1.
2. **Outside / ground.** Wiki: slept outside -4, slept on the ground (no bed) -4 (was -3 / -4). `OUTSIDE = -4`.
3. **New sleep and meal thoughts** (each 1 day, colony-sim wiki "Thoughts"):

| Thought | Raw | Stack | Detector |
|---|---|---|---|
| Slept in the cold | -4 | 1 | needs theme E temperature (TS1): `RoomMood` reads `Camp::room_temp(bed)`; **until TS1 exists the detector is off** |
| Slept in the heat | -4 | 1 | same |
| Disturbed sleep | -1 | 3 | woken (asleep -> awake) with rest < 80 by damage or an alert **[unsourced trigger: the wiki table gives value only; trigger is a Foundry choice]** |
| Ate without a table | -3 | 1 | hunger rose and the colonist is not in a Dining room and no table block within 2 blocks |
| Ate raw food | -7 | 1 | the meal item is in `RAW_FOODS` (raw beef, porkchop, chicken, mutton, rabbit, cod, salmon, tropical fish, pufferfish, potato **[Foundry choice]**) |
   * Needs one hook: the eat code in `camp.rs` stores `Colonist.last_meal: Option<String>` (integrator). Without the hook raw food is not detected (the other thoughts work).
4. **Migration onto the engine.** `RoomMood.slept/dined/relaxed` and the private `Thought` struct become entries in `Colonist.thoughts` (keys `slept_own`, `slept_barracks`, `slept_outside`, `slept_ground`, `dined`, `relaxed`, `ate_no_table`, `ate_raw`, `disturbed`), added with `add_raw` (value from the room). The old fields stay readable (`#[serde(default, skip_serializing)]`) and are converted on the first pass of an old save. `RoomMood.mood` and `total()` keep only the beauty need; `room_mood::SCALE` re-exports `thoughts::SCALE`.
5. **Dining/rec/hospital/prison-cell tables (READ 2026-12-06 from colony-sim wiki "Thoughts", offsets 0-100000 and 100000-200000; replaces the old [unsourced] guess).** Raw values, doubled by the engine; no duration on the page (state thoughts, active while in the room: "N/A", stack 1):

| Impressiveness band (MC plan RM2 edges) | Dining room / rec room | Prison cell | Hospital | Prison barrack |
|---|---|---|---|---|
| < 20 awful | 0 | -2 | -4 | -4 |
| 20-30 dull | 0 | 0 | -2 | -2 |
| 30-40 mediocre | 0 | +1 | (no row) | (no row) |
| 40-50 decent | +2 | +2 | (no row) | (no row) |
| 50-65 slightly impressive | +3 | +3 | +1 | +1 |
| 65-85 somewhat impressive (the wiki's bedroom row calls it "impressive") | +4 | +4 | +2 | +2 |
| 85-120 very impressive | +5 | +5 | +3 | +3 |
| 120-170 extremely impressive | +6 | +6 | +4 | +4 |
| 170-240 unbelievably impressive | +7 | +7 | +5 | +5 |
| >= 240 wondrously impressive | +8 | +8 | +6 | +6 |

   * Dining and rec rooms start at Decent (+2) and have no negative row: **this confirms the earlier "bedroom table minus awful/mediocre" assumption** (code in `room_mood.rs` already does this; no change). Prison cell = the bedroom table exactly (own-cell table incl. awful -2, mediocre +1). Hospital and prison barrack use one table (awful -4, dull -2, then +1..+6 from slightly impressive; the wiki lists no mediocre/decent rows for them: Foundry gives 0 there). The wiki names "impressive" (65-85) in the bedroom/cell/barracks rows and "somewhat impressive" in dining/rec/hospital rows for the same band: same band, one value each. Barracks table (bedroom-sleeping shared) unchanged from item 1.
   * `room_mood::impressiveness_mood(i, kind)` gains `kind: RoomKind { Bedroom, Dining, Rec, Cell, Hospital, PrisonBarrack }`; tests `dining_rec_table`, `cell_table_equals_bedroom`, `hospital_and_barrack_table` pin these values (band edges as in item 1). B-3 `cell_mood` and RC4/B-3 barrack rooms call it. Hospital thoughts apply to a colonist lying in a hospital room (patients), prison thoughts to prisoners (`Colonist.prisoner`).

## Data model
No new saved structure beyond B-1's `thoughts`; `Colonist.last_meal` (`#[serde(default)]`, runtime meaning only; may be `skip`).

## UI / menus
The mood lore (B-1) shows each; the room info (theme E) already shows impressiveness. Lang: `thought.foundry_settlements.ate_no_table`, `.ate_raw`, `.disturbed`, `.slept_cold`, `.slept_heat` (others exist), German by generator.

## Owned files (exclusive)
- `src/core/room_mood.rs`, `src/core/tests/room_mood_tests.rs`
- Integrator hooks: `camp.rs` (`last_meal`, the pass already runs at the social pass), lang.

## Unit tests (`room_mood_tests.rs`; existing tests updated in place)
1. `barracks_table`: all ten values; band edges (19/20, 29/30, 39/40, 49/50, 64/65, 84/85, 119/120, 169/170, 239/240).
2. `shared_bedroom_uses_barracks_column`.
3. `outside_and_ground_are_minus_four`.
4. `ate_without_table` / `ate_at_table`: the thought only without a table or dining room.
5. `ate_raw_food` and `cooked_is_fine`.
6. `disturbed_sleep_stacks_to_three`.
7. `old_save_converts`: a JSON with `slept`/`dined` becomes thoughts and the old fields are not written again.
8. `thoughts_total_doubles`: bedroom +4 raw = +8 mood.

## PC test step (mode `people`, step P5)
Bedroom with art (impressiveness >= 65): sleep a night: the colonist info lore shows "Slept in a very impressive bedroom +10" (raw 5 x2). A second bed in the same room: next night shows the barracks value instead. An outdoor bed: "Slept outside -8". Eating a raw porkchop at a bare spot: "Ate raw food -14" (`evidence/people-p5.png`).

## Dependencies
B-1 (engine). Reads `rooms.rs` (theme E owns it). Cold/heat thoughts wait for TS1.
