# Recipe source #707: implementation and verification limits

**Status: Partial.** This page records source and pinned-SDK evidence. No in-game result is claimed. `FEATURES.md` keeps #707 Partial until the acceptance run below has been performed and recorded.

## Implemented path

`src/engine/recipes.rs` keeps a generation-numbered `RecipeGraph` snapshot. `src/lib.rs` invalidates it for `TagsUpdatedEvent` with cause `ServerDataLoad`; the next server tick calls `refresh`. Capture enumerates the registered IDs in `minecraft:recipe_type`, sorts/deduplicates them, and calls `ServerHost::recipes_of_type` per type. A failed registry visit leaves capture pending; a completed visit publishes the collected graph for that generation. Reload invalidation clears the old snapshot, and stale in-flight captures cannot publish over a newer generation. This is a server-side snapshot; the extractor takes `ServerHost`, not `ClientHost`.

The graph carries recipe ID and kind, optional inputs and outputs, optional station, cooking ticks, energy, and diagnostics. Mapped vanilla stations and extraction branches are:

| Serializer / kind | Captured data | Station |
| --- | --- | --- |
| `minecraft:crafting_shaped`, `minecraft:crafting_shapeless` | SDK parsed ingredients and fixed results | crafting table |
| `minecraft:smelting`, `minecraft:blasting`, `minecraft:smoking`, `minecraft:campfire_cooking` | SDK parsed ingredients and fixed results; cooking ticks when present | furnace, blast furnace, smoker, campfire respectively |
| `minecraft:stonecutting` rule | one input and fixed output | stonecutter |
| `minecraft:smithing_transform`, `minecraft:smithing_trim` rules | template/base/addition inputs where present; output remains unknown | smithing table |
| kind `powah:energizing` | JSON `ingredients` via SDK ingredient parser, JSON `result` via SDK result parser, JSON integer `energy` (minimum 1); inputs marked consumed with unknown amount | `powah:energizing_orb` |

Other kinds and serializers are still represented as recipe rows when the SDK returns them, but their input/output fields may be absent. The extractor records per-recipe diagnostics when it cannot provide fixed inputs or outputs, detects unknown input/output identities, and flags recipe JSON tags whose identity was lost while parsing. A generic graph diagnostic also says that the server API omits recipes it cannot represent.

## Generation, metadata, and debit

A captured graph is paired with an immutable item/fluid tag snapshot for the same generation. Tag resolution and debit require that generation; while capture is pending, or after a newer generation is published, requests using an old generation fail with a mismatch. Tag results distinguish members, missing tags, and unavailable data. A tag absent from the captured snapshot is unavailable, not proof that the tag is missing.

Station identifiers are block IDs. Item and fluid ingredients carry metadata as unknown, ID-only, or exact; exact metadata retains components and damage where available, including known absence. ID-only identifies the available constraint and does not establish exact stack metadata. The extractor preserves exact output metadata available through the SDK, while unsupported predicates remain unknown.

Debit is conservative and gross: a known consumed amount is charged without subtracting any output, including container returns; a known reusable requirement is reported separately. Unknown ingredient information, unavailable tag membership, unknown consumption, or unknown amount yields an unknown debit rather than a guessed cost. In particular, the Powah branch records an unknown consumed amount, so its debit remains unknown. These values describe captured recipe data, not verified live crafting behavior.

## API boundary and gaps

The pinned SDK is `.sunrise/sdk/api/crates/sunrise-mod-vocab/src/host/recipes.rs` (`RecipesHost::recipes_of_type`, `recipe_ingredient`, `recipe_result`) plus `src/item/crafting.rs` (`Recipe`). Its published contract says the server query reads the recipes in force after data-pack merge and load conditions, including overrides and removals, and that it can return vanilla and mod-owned registered recipe types. Recipes the SDK cannot represent are omitted from the returned list and logged at debug level with ID and reason. The current API does **not** return those omitted records or their reasons to this extractor: the generic diagnostic cannot identify or count them. Thus “all registered types were queried” does not prove “all loaded recipes appear in this graph.”

The recipe-type registry contract in `.sunrise/sdk/api/crates/sunrise-mod-vocab/src/host/keys.rs` says it includes vanilla and enabled mod recipe types, but excludes serializers unless registered as types themselves. The ingredient helper can expand item/tag candidates and retain standard shapes. `ingredient.item_keys` does not enumerate custom/component predicates (`NotEnumerable`); the extractor maps custom/rule ingredients or failed key lookup to `Unknown`. The client SDK’s recipe receipt path concerns types explicitly synchronized by a server mod; it does not provide this implementation a client-side authoritative world-datapack table. This feature currently captures on the server.

The local code has no verified AE2 serializer mapping or AE2 fixture result. AE2 recipe support and semantics are therefore **unknown**, not supported or rejected. Powah’s energizing branch is the only mod-specific recipe decoder here; no broader Powah recipe coverage is implied. For generic mod-owned recipes, JSON fields other than the named Powah schema are not interpreted as fixed semantics.

The graph is a snapshot of what the SDK exposes, not proof of recipe matching, crafting behavior, JEI/REI presentation, or client sync. Tag identity may be lost where the server API supplies resolved candidates rather than original tag references; the implementation attempts to report observed tag loss. No live tag reload, recipe reload, zero-client world datapack override/removal, or JEI exclusion fixture has been run for #707. Unit and source assertions are not presented as game verification.

## Acceptance run still required

Run this against the target game/Sunrise build and record the exact game, mod, datapack, and JEI versions, commands, observations, and logs. Do not mark the feature Done from source inspection alone.

1. Start a dedicated server with the target mod set, including Powah and JEI on the client. Connect a client with no recipe-source helper installed; confirm the server-side source works without a recipe-source client mod.
2. Add a world datapack defining a known vanilla recipe ID with a distinguishable input/output, plus a recipe of a type registered by an enabled mod. Reload and inspect the server graph: each effective recipe should occur once with the new fields, and the overridden vanilla value should replace the base value.
3. Remove/disable the overriding datapack recipe and reload. Confirm the old override disappears and the underlying recipe returns (or the recipe is absent if the datapack removes it without an underlying definition). Confirm the snapshot generation changes and no pre-reload row remains.
4. Change a tag used by a fixture recipe and reload. Confirm its captured ingredient candidates reflect the new tag contents, and check whether the original tag identity is retained or a diagnostic is emitted.
5. With Powah installed, inspect a known energizing recipe and compare its ingredient list, output, energy and energizing-orb station with the game’s recipe data. Record any fields the SDK cannot represent.
6. With AE2 installed, inspect representative AE2 recipes in game and in the graph. Record the exact serializers/types and whether they yield usable inputs/outputs; until then AE2 remains unknown.
7. With JEI enabled, compare recipe lookup/display against the authoritative post-reload server table for the fixtures. Verify removed/overridden entries are not shown as stale server recipes and that absence from the source is not misreported as verified JEI exclusion. Record any client-side divergence separately.

Acceptance requires observed reload replacement and removal behavior without a recipe-source client mod, tag-refresh behavior, correct Powah fixture fields, explicit AE2 findings, and JEI comparison evidence. Capture SDK-omission debug logs and any graph diagnostics so incomplete API coverage is visible. Until this evidence is recorded, status remains **Partial**.
