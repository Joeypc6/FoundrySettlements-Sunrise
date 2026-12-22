# Roads (#240): in-game proof

Scratch world, `/time set day`, `/gamerule advance_time false`, peaceful, one colony with one colonist.

## Datapack (a block put in the road tag through data)

In `<world>/datapacks/road-test/`, with a `pack.mcmeta` for the running version, then `/reload`:

- `data/foundry_settlements/tags/block/road.json`: `{"replace":false,"values":["minecraft:blue_wool"]}`
- `data/foundry_settlements/data_maps/block/road.json`: `{"values":{"minecraft:blue_wool":{"speed_percent":200}}}`

Blue wool stands in for a modded block: it is in no road list the mod ships.

## Checks

Read the modifier with `/attribute @e[type=foundry_settlements:colonist,limit=1] minecraft:movement_speed modifier value get foundry_settlements:road`.

- a. Colonist on dirt path: `0.5`. Stepped off onto grass: no such modifier.
- b. Colonist on blue wool: `1.0`.
- c. `/foundry config road_speed_percent 300`, on dirt path: `2.0`. Then set it back to 150.
- d. A dirt path lane 3 blocks beside the straight way of a 20 block walk: the colonist walks the lane and leaves it at the target.
- e. `/foundry config road_preference off`, same walk: straight.
- f. A herd animal, then a saddled colony horse under a rider, on dirt path: `0.5` (change the selector).
- g. A caravan pack animal on dirt path: `0.5`.
- h. A player on dirt path: no such modifier; after `/foundry config road_speed_players on`: `0.5`.

Report a-h as PASS/FAIL with the replies. No error in the log naming `road`.
