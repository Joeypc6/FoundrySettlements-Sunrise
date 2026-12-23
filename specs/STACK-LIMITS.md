# Stack limit overrides (#230)

Table: `data/foundry_settlements/foundry_stacks/default.json` (item id to max stack size).
Toggle: the mod setting `stack_overrides` (default on), read at startup; restart after changing it.

## Reference values

Recalled from the reference colony sim's stack limits, not re-checked against its files.

| Reference resource | Reference size | Items here | Applied |
|---|---|---|---|
| Silver | 500 | silver | 99 |
| Gold | 500 | gold ingot | 99 |
| Steel, plasteel, uranium, jade, cloth | 75 | the Foundry items | 75 |
| Other metals | 75 | iron, copper, netherite ingots | 75 |
| Wood | 75 | logs, stems, planks | 75 |
| Stone blocks | 75 | common stone blocks | 75 |

## Why overrides stop at 99

The `modify_default_components` notes (SDK `sunrise-mod-vocab/src/hooks/notes.rs:1735`) say a default above 99 is kept up to `i32::MAX`, and the item table does keep it. The stacks do not survive (engine source at SDK commit `206002f7`, unchanged on main `011d9cae`):

- Save and load: `crates/sunrise-items/src/item_nbt.rs:250-253` reads a saved `count` outside 1..=99 as **1**. Chests and other containers load through it (`item_nbt.rs:312`, `decode_items`), and so does a player's inventory (`crates/sunrise-sim/src/save/level.rs:557`). A 500 stack of silver would reload as one coin.
- Moves: `crates/sunrise-gameplay-common/src/game/blocks/machine_containers.rs:330` clamps a slot to 99, while `crates/sunrise-items/src/items.rs:4332` lets the item default through, so limits differ by path.
- Writes: `StackWriteError::InvalidMaximum` allows `max_stack_size` 1..=99 only (SDK `item_stack.rs:614`).

So silver stays at 99 until the engine keeps larger counts.

## Gaps in the pinned SDK

- Stacks above 99 are not saved (above).
- `modify_default_components` cannot read datapacks: no `data/<ns>/foundry_stacks/` overrides, only the bundled table.
- It cannot read item tags, so rows name items one by one; modded logs and ingots are not covered unless listed.
- It runs once at load: no reload, and client and server each read their own toggle, so set both alike.
- Not verified in game: save, load and container moves of the raised stacks.
