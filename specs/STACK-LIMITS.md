# Stack limit overrides (#230)

Table: `data/foundry_settlements/foundry_stacks/default.json` (item id to max stack size).
Toggle: the mod setting `stack_overrides` (default on), read at startup; restart after changing it.

## Data packs

A data pack adds rows in `data/<ns>/foundry_stacks/<name>.json`, in the same form. Replacing
`data/foundry_settlements/foundry_stacks/default.json` replaces the mod's table for colonists. The mod's
`default` file is read first and every other file over it, in namespace then name order. Read on world
load and `/reload`.

A data pack **can** lower how many of an item a colonist takes per slot (modded items too), since the
mod plans each trip itself. A row may name an item or an item tag (`"#minecraft:logs": 16`); when more
than one row fits an item, the lowest one counts. A row above the item's own limit changes nothing there.

A data pack **cannot** change the item's stack size in inventories, chests, hoppers or trade, or raise
any limit. The engine asks for item defaults once, before data packs are read, and `/reload` does not ask
again. Those places keep the bundled table. No stack is ever cut or removed.

A bad row (no namespace, size below 1, not a whole number) is logged and skipped; the rest of its file
still applies. A size above 99 is held to 99 and logged.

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
- `modify_default_components` cannot read datapacks, so a pack's rows reach only the colonists' trip planning (above).
- It cannot read item tags, so the bundled defaults name items one by one; modded logs and ingots are not covered unless listed (a data pack's tag rows reach only the colonists' trip planning).
- Item defaults are set once at load: no reload for them, and client and server each read their own toggle, so set both alike.
- In game (`tests/pc/stacks-230.ps1`, pinned SDK): 75 planks, ingots and logs and 99 silver and gold stayed whole through a shift-click, a hopper and Save and Quit. Not tried: trade, a dedicated server with other players.
