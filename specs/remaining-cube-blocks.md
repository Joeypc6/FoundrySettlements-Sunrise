# Remaining full-cube block models

These blocks keep full-cube geometry because their identity is a solid material or a continuous surface. The battery buffers, lamps, alarm lights, smith hut and barracks use shaped models.

| Group | Blocks | Why the full cube remains appropriate |
|---|---|---|
| Ore blocks | `jade_ore`, `silver_ore`, `uranium_ore`, `deepslate_jade_ore`, `deepslate_silver_ore`, `deepslate_uranium_ore` | Mineral-bearing stone should occupy a full mining block. |
| Storage metals | `compacted_steel`, `compacted_plasteel`, `deepslate_compacted_steel`, `deepslate_compacted_plasteel` | Solid compressed material blocks are construction/storage cubes. |
| Building surfaces | `sterile_tile`, `silver_tile`, `timber_frame`, `shingles`, and the walls and floors of steel, plasteel, gold, jade and uranium (`steel_wall`, `steel_floor`, ...) | These are continuous flooring or wall/roof materials intended to tile without gaps. |
| Cable | `infrastructure_cable` | A solid block meant to be buried in walls and floors. |

This inventory covers every model still using `minecraft:block/cube_all` after the shaped buffer, lamp and boss remains models are generated.
