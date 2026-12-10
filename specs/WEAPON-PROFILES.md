# Weapon family mapping and integration seam

These are configured reference profiles, not live combat behavior. Each file name under `data/<namespace>/foundry_weapons` supplies its namespaced family ID. A future data loader should load and validate all profile rows with `Registry::insert_json`, passing `|id| damage_types.get(id).is_some()`, then apply explicit item-to-family bindings with `bind`. Publish only after the complete reload succeeds. `for_item` returns `None` for missing or unmapped items; existing melee and ranged callers must keep their current path in that case. Material modifiers require a separate later item/material binding design; this mapping uses the baseline family as-is and does not imply equal material performance. No item is registered here. The table is a proposed integration mapping, not a live loader input.

The reference values use a single representative primary attack, normal quality and baseline material; real reference melee weapons have multiple attacks and material modifiers. Damage is in the reference health scale, AP is a fraction, cooldown is seconds times 20 ticks, and range is blocks. Melee reach of 2 is a provisional local integration value. Accuracy uses reference probabilities at 3, 12, 25 and 40 blocks; points beyond range define the curve but do not extend firing range. Bow cooldown includes aim plus recovery. Axe and club are provisional analogues, and vanilla bindings are class analogues rather than claims about current item stats. Crossbow-to-greatbow is provisional, not a mechanical equivalence. These values must be reviewed alongside the eventual damage scaling and material implementation.

Sources: [weapon formulas](https://rimworldwiki.com/wiki/Weapon), [knife](https://rimworldwiki.com/wiki/Knife), [ikwa](https://rimworldwiki.com/wiki/Ikwa), [longsword](https://rimworldwiki.com/wiki/Longsword), [mace](https://rimworldwiki.com/wiki/Mace), [warhammer](https://rimworldwiki.com/wiki/Warhammer), [breach axe](https://rimworldwiki.com/wiki/Breach_axe), [short bow](https://rimworldwiki.com/wiki/Short_bow), [recurve bow](https://rimworldwiki.com/wiki/Recurve_bow), [greatbow](https://rimworldwiki.com/wiki/Greatbow). The other melee rows are provisional estimates pending equivalent-specific research.

Native behavior today: `camp::is_weapon` recognizes swords and axes; `gear_matches` also accepts bow, crossbow, trident and mace. `ranged::ShotSpec` uses bow 15 blocks/30 ticks and crossbow 18 blocks/45 ticks, with skill-based angular spread. `engine::weapon_stats::melee_pace` reads actual equipped stack attack-speed modifiers and falls back through its caller; it does not use these profiles. `raid_fate::damage_of` currently classifies names separately. Future integration must reconcile damage scaling, equipment components, hands, projectile handling, and these separate call sites; do not overwrite native behavior until it does.

| Item ID | Family ID |
| --- | --- |
| `foundry_settlements:steel_knife` | `foundry_settlements:knife` |
| `foundry_settlements:plasteel_knife` | `foundry_settlements:knife` |
| `foundry_settlements:uranium_knife` | `foundry_settlements:knife` |
| `foundry_settlements:jade_knife` | `foundry_settlements:knife` |
| `foundry_settlements:gold_knife` | `foundry_settlements:knife` |
| `foundry_settlements:steel_gladius` | `foundry_settlements:gladius` |
| `foundry_settlements:plasteel_gladius` | `foundry_settlements:gladius` |
| `foundry_settlements:uranium_gladius` | `foundry_settlements:gladius` |
| `foundry_settlements:jade_gladius` | `foundry_settlements:gladius` |
| `foundry_settlements:gold_gladius` | `foundry_settlements:gladius` |
| `foundry_settlements:steel_longsword` | `foundry_settlements:longsword` |
| `foundry_settlements:plasteel_longsword` | `foundry_settlements:longsword` |
| `foundry_settlements:uranium_longsword` | `foundry_settlements:longsword` |
| `foundry_settlements:jade_longsword` | `foundry_settlements:longsword` |
| `foundry_settlements:gold_longsword` | `foundry_settlements:longsword` |
| `foundry_settlements:steel_ikwa` | `foundry_settlements:ikwa` |
| `foundry_settlements:plasteel_ikwa` | `foundry_settlements:ikwa` |
| `foundry_settlements:uranium_ikwa` | `foundry_settlements:ikwa` |
| `foundry_settlements:jade_ikwa` | `foundry_settlements:ikwa` |
| `foundry_settlements:gold_ikwa` | `foundry_settlements:ikwa` |
| `foundry_settlements:steel_spear` | `foundry_settlements:spear` |
| `foundry_settlements:plasteel_spear` | `foundry_settlements:spear` |
| `foundry_settlements:uranium_spear` | `foundry_settlements:spear` |
| `foundry_settlements:jade_spear` | `foundry_settlements:spear` |
| `foundry_settlements:gold_spear` | `foundry_settlements:spear` |
| `foundry_settlements:steel_axe` | `foundry_settlements:axe` |
| `foundry_settlements:plasteel_axe` | `foundry_settlements:axe` |
| `foundry_settlements:uranium_axe` | `foundry_settlements:axe` |
| `foundry_settlements:jade_axe` | `foundry_settlements:axe` |
| `foundry_settlements:gold_axe` | `foundry_settlements:axe` |
| `foundry_settlements:steel_breach_axe` | `foundry_settlements:breach_axe` |
| `foundry_settlements:plasteel_breach_axe` | `foundry_settlements:breach_axe` |
| `foundry_settlements:uranium_breach_axe` | `foundry_settlements:breach_axe` |
| `foundry_settlements:jade_breach_axe` | `foundry_settlements:breach_axe` |
| `foundry_settlements:gold_breach_axe` | `foundry_settlements:breach_axe` |
| `foundry_settlements:steel_club` | `foundry_settlements:club` |
| `foundry_settlements:plasteel_club` | `foundry_settlements:club` |
| `foundry_settlements:uranium_club` | `foundry_settlements:club` |
| `foundry_settlements:jade_club` | `foundry_settlements:club` |
| `foundry_settlements:gold_club` | `foundry_settlements:club` |
| `foundry_settlements:steel_mace` | `foundry_settlements:mace` |
| `foundry_settlements:plasteel_mace` | `foundry_settlements:mace` |
| `foundry_settlements:uranium_mace` | `foundry_settlements:mace` |
| `foundry_settlements:jade_mace` | `foundry_settlements:mace` |
| `foundry_settlements:gold_mace` | `foundry_settlements:mace` |
| `foundry_settlements:steel_warhammer` | `foundry_settlements:warhammer` |
| `foundry_settlements:plasteel_warhammer` | `foundry_settlements:warhammer` |
| `foundry_settlements:uranium_warhammer` | `foundry_settlements:warhammer` |
| `foundry_settlements:jade_warhammer` | `foundry_settlements:warhammer` |
| `foundry_settlements:gold_warhammer` | `foundry_settlements:warhammer` |
| `foundry_settlements:short_bow` | `foundry_settlements:short_bow` |
| `foundry_settlements:recurve_bow` | `foundry_settlements:recurve_bow` |
| `foundry_settlements:greatbow` | `foundry_settlements:greatbow` |
| `minecraft:wooden_sword` | `foundry_settlements:gladius` |
| `minecraft:wooden_axe` | `foundry_settlements:axe` |
| `minecraft:stone_sword` | `foundry_settlements:gladius` |
| `minecraft:stone_axe` | `foundry_settlements:axe` |
| `minecraft:iron_sword` | `foundry_settlements:gladius` |
| `minecraft:iron_axe` | `foundry_settlements:axe` |
| `minecraft:golden_sword` | `foundry_settlements:gladius` |
| `minecraft:golden_axe` | `foundry_settlements:axe` |
| `minecraft:diamond_sword` | `foundry_settlements:gladius` |
| `minecraft:diamond_axe` | `foundry_settlements:axe` |
| `minecraft:netherite_sword` | `foundry_settlements:gladius` |
| `minecraft:netherite_axe` | `foundry_settlements:axe` |
| `minecraft:trident` | `foundry_settlements:spear` |
| `minecraft:mace` | `foundry_settlements:warhammer` |
| `minecraft:bow` | `foundry_settlements:short_bow` |
| `minecraft:crossbow` | `foundry_settlements:greatbow` |
