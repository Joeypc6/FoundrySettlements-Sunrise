# RM3-room-screen: room info screen, rooms list, Jade room line

Row: FEATURES 70 (RM3 "room stats in Jade and a room info screen"). Research: `E-environment.md` section 3 item 3. Conventions as in `RM1-dining.md`.

**Lead decision 2026-12-06:** room info = a Room screen (opened from `/foundry rooms` and from the colonist page) + a Jade line.

## Behaviour

### A. Room key
A room has no stable id (rescans rebuild `Room`). Key = `RoomKey { building: u32, min: Pos }` (the building's build-order id and the room's lowest corner; both are stable while the room's walls stay). Resolved each time by `RoomBook::find(key) -> Option<&Room>`; if the room changed shape and the key no longer matches, the screen shows the nearest room of the same building, else closes with chat "That room is gone." (**speccer choice**).

### B. Screens (chest menus, existing `core/screens.rs` pattern: `Page`, `Icon`, `Click`)
- `Screen::Rooms` (list): camp page gets a "Rooms" icon (slot in the bottom row, next to Requests). Lists up to 28 rooms, sorted by distance to the colony centre, 2 slots reserved for paging; one icon per room: item by role (bed = bedroom/barracks, chest = storeroom, furnace = kitchen/workshop, crafting_table = workshop, `foundry_settlements:dining_table` = dining, note_block = rec, white_bed red = hospital, iron_bars = prison cell), name = role + owner(s) (e.g. "Ada's bedroom"), lore = impressiveness name + number, area, temperature (once TS1 exists). Click -> `Screen::Room(key)`.
- `Screen::Room(RoomKey)` (detail, 54 slots):
  | Slot | Content |
  |---|---|
  | 4 | role icon; name "Dining room" etc.; lore: area in cells, doors, building name |
  | 10 | Impressiveness: icon by band (coal / iron_ingot / gold_ingot / diamond / nether_star); name = `impressiveness_name` + "(47.3)"; lore: the RM2 mood effect for this room ("Bedroom: +3", "Dining room: +4") and which colonists feel it |
  | 11 | Wealth: gold_ingot, lore `value` and the 4 inputs normalised (curve outputs) |
  | 12 | Beauty: poppy icon, lore number and band label (`thought_label`) |
  | 13 | Space: ladder icon; number; "cramped/ok/roomy" label (space < 25 / < 100 / >= 100, **speccer choice**) |
  | 14 | Cleanliness: `cleanliness_label` ("Spotless".."Filthy"), number; lore: filth count in the room |
  | 15 | Temperature: thermometer-like icon (`campfire` if >= 26, `snowball` if < 16, `lime_dye` comfy), "21.4 C" and "stable/warming/cooling" (needs TS1; absent line until then); lore lists active heaters/coolers |
  | 19-27 | Furniture counts: beds, tables, chairs, rec, cooking, work, shelves (one icon each, count = number) |
  | 28-36 | Owners: the colonists whose bed is in the room (`has_bed`), heads as icons, click -> `Screen::Colonist(id)` |
  | 45 | Back (to `Rooms` or the colonist page that opened it); 53 close |
  Slots without content stay empty (`Icon` absent) per the existing pages.
- Colonist page (`core/screens.rs::colonist_page`): add 3 icons "Bedroom", "Dining room", "Rec room" (existing `Camp::bedroom_of/dining_room_of/rec_room_of`), lore = role impressiveness + current thought; click -> `Screen::Room(key)`. Absent room -> grey `barrier` icon "No bedroom".

### C. Commands
- `/foundry rooms` (existing text report) unchanged. New `/foundry rooms open` and `/foundry room` (alias): open `Screen::Rooms`; `/foundry room here` opens the room at the player's feet (`RoomBook::room_at(player pos)`) or says "You are not in a room." (outdoors).

### D. Jade
Server provider in `engine/jade.rs::block_lines` already collects `camp.block_lines(pos)`; add `core/room_info.rs::room_lines(camp, pos) -> Vec<Line>` and one call in `Camp::block_lines`. Lookup order for the looked-at block position P: `room_at(P)`, else `room_at(P+up)`, else any of the 4 horizontal neighbours (so a floor, wall, table or door shows the room it bounds). Output (up to 3 lines, only when the camp has a scanned room there):
1. `"Dining room: very impressive (92)"` (key `message.foundry_settlements.jade_room`).
2. `"Beauty 3.4 - Space 61 - Clean: Clean"` (key `...jade_room_stats`).
3. `"21.4 C"` when TS1 is present (key `...jade_room_temp`), else omitted. Jade client lines use the existing `marker()` translation path (no hard-coded English).
Sending cost: lookup is a linear scan over the camp's rooms; with <= 80 rooms per camp this is negligible; early-out by building bounds `min/max`.

## Data model

```rust
// core/room_info.rs (new, pure)
pub struct RoomKey { pub building: u32, pub min: Pos }
pub fn key_of(r: &Room) -> RoomKey;
pub fn rooms_page(camp: &Camp, live: &Live) -> Page;
pub fn room_page(camp: &Camp, key: RoomKey, live: &Live) -> Option<Page>;
pub fn room_lines(camp: &Camp, pos: Pos) -> Vec<Line>;
pub fn space_label(space: f32) -> &'static str;
// RoomBook: pub fn find(&self, key: RoomKey) -> Option<&Room>
```
`Screen` gains `Rooms` and `Room(RoomKey)` (Copy: `RoomKey` is `Copy`). No saved state.

## Owned files

New: `src/core/room_info.rs`, `src/core/tests/room_info_tests.rs` (declared in `room_info.rs`).
Shared hunks (integration commit, order after RM3-wiring): `src/core/screens.rs` (Screen enum +2 variants; `page()` match arms +2; `colonist_page` +3 icons; camp page +1 icon; `apply()` arms for the new `Click::Open`), `src/core/rooms.rs` (`RoomBook::find`, 5 lines), `src/core/camp.rs` (`block_lines` one call), `src/engine/commands.rs` (`rooms open`, `room`, `room here` subcommands), `src/engine/screens.rs` (title strings for the two screens only), `src/engine/lang.rs` or the lang json (keys below), `src/core/mod.rs` (`pub mod room_info;`).

## UI / menus

As section B. Titles: "Rooms" / "<Role> - <owner>". All text through `line!` keys so German exists; lang keys: `screen.foundry_settlements.rooms`, `.room`, `message.foundry_settlements.jade_room`, `.jade_room_stats`, `.jade_room_temp`, `room.foundry_settlements.cramped|ok|roomy`, `room.foundry_settlements.no_bedroom|no_dining|no_rec`, `message.foundry_settlements.room_gone`, `.not_in_room`.

## Assets

No new art. Uses vanilla item icons (listed in B); `foundry_settlements:dining_table` icon from RM1-dining.

## Unit tests (`room_info_tests.rs`, VM)

1. `rooms_page_lists_sorted_by_distance` (3 mock rooms, order and click targets).
2. `room_page_slots`: the impressiveness icon lore contains the `impressiveness_name`; wealth/beauty/space/cleanliness lore carry the numbers from `Stats`; owners appear for rooms with beds that belong to colonists.
3. `room_key_stable_over_rescan`: rescan the same building (same walls): `find(key)` returns the rebuilt room; after removing a wall (room merges) `find` falls back to nearest-same-building or None.
4. `colonist_page_room_icons`: bedroom/dining/rec icons present and clicking opens the right key; barrier icon when none.
5. `jade_lines_floor_wall_door`: positions on the floor, a boundary wall and a door of a room give the room's lines; a position in open air outside gives none.
6. `space_label_thresholds`: 24.9 cramped, 25 ok, 100 roomy.
7. `apply_back_returns_to_origin`: Back from `Room` opened from `Colonist(id)` returns `Colonist(id)`.

## PC test step (`the PC test script`, mode `rooms`, step R3)

In the R1/R2 test room: run `/foundry room here`: the chest menu opens with correct role, impressiveness name, area, beauty, cleanliness label; click an owner head -> colonist page; click Back. Look at a table and a door with Jade installed: the 2 room lines show. Screenshots `evidence/pr3-screen.png` and `evidence/pr3-jade.png`.

## Dependencies

RM1-dining (rooms with tables), RM3-wiring (real numbers). TS1-temperature adds the temperature slot and Jade line later (both are no-ops until `Room.t_c` exists; slot 15 is rendered only when `Room.temperature.is_some()`).

## SDK gaps

None (Jade provider and chest menus already used). Optional: Jade `Request` carries only a position, no face (that is why neighbours are probed).
