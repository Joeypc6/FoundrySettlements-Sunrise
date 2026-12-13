# Offline vanilla 26.3 recipe fixtures

These files are raw vanilla recipe JSON entries extracted from Mojang's official 26.3 server bundler. They are packaged offline reference data. They are not a server registry capture, a live game observation, or evidence that a particular datapack load produced these recipes.

## Source artifacts

The local pinned metadata file was `C:\Users\joey_\AppData\Roaming\.minecraft\versions\26.3\26.3.json` (`id: 26.3`). It lists these official artifacts:

| Artifact | Metadata SHA1 | Downloaded SHA1 (verified) | SHA256 |
| --- | --- | --- | --- |
| Client `https://piston-data.mojang.com/v1/objects/e877b6a07acd633fb3bb475002175cec036e7b87/client.jar` | `e877b6a07acd633fb3bb475002175cec036e7b87` | `e877b6a07acd633fb3bb475002175cec036e7b87` | `4508d006323f24fa02876310c192d739af56516eb259000ac50f0909a68c9a2d` |
| Server bundler `https://piston-data.mojang.com/v1/objects/33680f5f2ac32864d6d7cf5e56a705fdb3e05f4c/server.jar` | `33680f5f2ac32864d6d7cf5e56a705fdb3e05f4c` | `33680f5f2ac32864d6d7cf5e56a705fdb3e05f4c` | `d052f14d7a173734fba553711e5b570162e2f2a313267ee31a21b975a679be64` |
| Embedded server JAR `META-INF/versions/26.3/server-26.3.jar` | — | — | `a362163eec5d1612d520772bc16e5b39c09e3b234fdc045f56bf544284ee8ae6` |

The client JAR has no raw recipe entries. The server bundler's embedded version JAR contains the vanilla datapack entries below.

## Extracted entries

Hashes are SHA256 of the exact uncompressed entry bytes and the committed fixture bytes.

| Recipe ID | Embedded JAR entry path | Bytes | SHA256 |
| --- | --- | ---: | --- |
| `minecraft:acacia_planks` | `data/minecraft/recipe/acacia_planks.json` | 215 | `7440d53a26e49a3fb2b2d0008a5ea87078513681c6f36a9deba71d65c0511084` |
| `minecraft:iron_ingot_from_smelting_raw_iron` | `data/minecraft/recipe/iron_ingot_from_smelting_raw_iron.json` | 192 | `8ad85fd9b5868d14a202ce2554ea26a6305b7c2f7aff4ffbfc131accaf46f52d` |
| `minecraft:brewing/potion_water_nether_wart` (fixture `brewing_potion_water_nether_wart.json`) | `data/minecraft/recipe/brewing/potion_water_nether_wart.json` | 363 | `e758b769678e5aeea054cd2c43fc1dd0e3fd45165a4617949d312ce383bbb978` |

The extraction tests exercise the private recipe extraction boundary's serializer/kind station routing and cooking-time mapping using these offline JSON values. `FakeHost` does not provide the game's item registry, so these tests do not claim item identity or output extraction coverage. Wire the sibling test module into `src/engine/recipes.rs` inside its existing `#[cfg(test)]` module:

```rust
#[path = "../core/recipes/vanilla_26_3_extraction_tests.rs"]
mod vanilla_26_3_extraction_tests;
```

That placement makes the private `extract` function visible to the tests. The recipe-source #707 live acceptance run remains separate and is still required for claims about loaded server recipes, datapack overrides/removals, reload behavior, tags, mods, or JEI.
