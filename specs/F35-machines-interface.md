# F35-machines-interface: mod machine blocks stay decoration until M5 (interface only)

Rows: FEATURES 35 (Partial), 36, MINECOLONIES-PLAN M5.
Sources: research A section 1; Foundry `core/blueprint.rs:293-340` (`ModBlock`, `MOD_BLOCKS` 14 rows, `acts_as`), `Blueprint::with_mods` (`blueprint.rs:97`), `Camp::place_order` (`camp.rs:936`), `station_block` (`blueprint.rs:255`).
MineColonies has nothing comparable (research A section 1).

## Header: stale rows, correct state (verified 2026-12-06)

- Research A says job detection "depends on `Work`'s station: `station_block` is checked against the world" and asks for a test that a doctor still finds the station at tier 3 with Blood Magic. **Wrong premise** (grep of `station_block`):
  it is called only at `blueprint.rs:88` and `blueprint.rs:369`, both **generating the vanilla hut blueprint**; nothing checks the world for the station block. A colonist's workplace is a workplace record, not a world scan. So there is no
  detection to break; swapping the station for a mod block (`MOD_BLOCKS`, e.g. brewing stand -> `bloodmagic:altar`) cannot unemploy a doctor. The risk that remains: a hut whose swapped block stands where the **job reads the block**: `camp.rs:1295` uses
  `acts_as(&id)` to map furnaces/chests/crafting tables for smith/cook/haul jobs, and `rooms.rs:80` for room roles. `acts_as` has entries only for Iron Furnaces, Iron Chests and the Tinkers station. Powah, Ender IO, GregTech, AE2,
  Blood Magic, Sunny Evolution and Storage Drawers blocks map to themselves (`acts_as(id) == id`).
- Row 35 evidence: unit only (`mod_buildings_load_only_with_their_mod`); no PC run with those mods installed. FEATURES 34 (Done) covers Iron Furnaces + Iron Chests + Storage Drawers on the PC (the haul hut's drawers: `storagedrawers:oak_full_drawers_4` at tier 2).

## Decision (lead decision 2026-12-06)

Mod machine blocks (row 35) stay **decoration until M5**; this spec fixes only the **interface** M5 will use.

## Behaviour now (no change in play)

- The 14 `MOD_BLOCKS` rows keep swapping a vanilla block for the mod block when the mod is installed and the hut is at or above the tier. Colonists do not operate them. Row 26 (Machine Operator via **declared faces**, row 36) is the only machine work.
- Evidence step only: the PC run with each mod installed (see PC test step), turning row 35 from Partial to Done **as decoration** (row text changes to "Mod blocks swapped in by tier; decoration only; M5 adds roles").

## The M5 interface (specified, **not implemented**)

A future "machine role" lets a hut's swapped block do work. It is a trait + data, no behaviour now:
```
pub struct MachineRole { pub block: &'static str /* mod block id */, pub kind: RoleKind, pub face: Face, pub input: Option<ItemOrFluidOrEnergy>, pub output: Option<..>, pub rate: f32 /* per second */ }
pub enum RoleKind { Smelt, Generate, Store, Craft, Charge, Brew }
pub trait MachineBridge { fn roles(&self, block: &str) -> &'static [MachineRole]; fn operate(&mut self, world: &mut dyn World, camp: &mut Camp, wp: u32, pos: Pos, role: &MachineRole) -> Result<(), Reason>; }
```
- The existing **declared faces** (row 36) are the bridge: a role is a *preset declaration* of the same `input/output` faces (authorisation unchanged: the player still authorises each machine for the operator).
- `acts_as` stays the vanilla alias map; M5 adds a **second** table `roles_of(block)` so the alias (job treats it as a furnace) and the role (the mod's own function) are separate.
- Roles are looked up only for blocks whose mod is installed (same gate as `with_mods`).
- No GregTech/AE2 multiblock parts are placed (research A: single blocks): M5's rule is that a role may use only a **single-block** machine; multiblocks stay decoration.
- Interface shipped now as **documentation + empty module**: `src/core/machine_roles.rs` with the types above, `roles()` returning `&[]`, and a unit test that `roles()` is empty and every `MOD_BLOCKS` row has a placeholder row in a **doc table** (to track which mod blocks M5 will cover). Nothing in `camp.rs` calls it.

## Data model

As above; no saved state.

## Owned files

- `src/core/machine_roles.rs`, `src/core/machine_roles_tests.rs` (new). `mod machine_roles;` line in `core/mod.rs` (INDEX.md).
- `FEATURES.md` row 35 text (lead's edit) — no code file shared with other specs. `src/core/blueprint.rs` **is not edited** (acts_as unchanged).

## UI / menus

None.

## Assets

None.

## Unit tests

- `roles_are_empty_until_m5`.
- `every_mod_block_row_has_a_placeholder_entry` (a const list of the 14 block ids; a mismatch with `MOD_BLOCKS` fails the test so M5 does not forget a row).
- `acts_as_is_unchanged_for_the_three_known_and_identity_otherwise`.
- `a_doctor_hut_built_with_the_bloodmagic_altar_keeps_its_workplace` (builds the tier-3 doctor blueprint with the mod installed via `with_mods`; `workplace` creation is unaffected: asserts the workplace record exists and the blueprint's anchor is the hut block, **not** the altar).

## PC test step (the PC test script)

Profile with Powah installed (one mod at a time; three at once max per the PC test rule): `/foundry` give the operate hut block, build tier 2 in medievaloak: after completion the block read at the swapped position (`game_block` tool or `/data get block`) shows
`powah:energy_cell_basic`; repeat for AE2 (tier 5) and Blood Magic (doctor tier 3), each in its own run. Evidence per mod: screenshot + block id text. The row stays Partial if any mod is not run; Done when all seven are.

## Dependencies

None. Independent of all other specs. M5 itself is out of this batch.
