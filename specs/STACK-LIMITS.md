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

## Gaps in the pinned SDK

- Foundry caps overrides at 99 because the pinned SDK documents this limit for stack writes and serialization. Larger defaults alone do not guarantee a 500-item stack survives a transfer or save.
- `modify_default_components` cannot read datapacks: no `data/<ns>/foundry_stacks/` overrides, only the bundled table.
- It cannot read item tags, so rows name items one by one; modded logs and ingots are not covered unless listed.
- It runs once at load: no reload, and client and server each read their own toggle, so set both alike.
- Not verified in game: save, load and container moves of the raised stacks.
