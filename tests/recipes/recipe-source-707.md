# Recipe source #707: implementation and verification limits

**Status: Partial.** This page describes what the code does. No in-game result is claimed; `FEATURES.md` keeps #707 Partial until the acceptance run below is performed and recorded.

## Implemented path

`src/engine/recipes.rs` keeps a generation-numbered `RecipeGraph` snapshot. `src/lib.rs` invalidates it on `TagsUpdatedEvent` with cause `ServerDataLoad`; the next server tick calls `refresh`, which enumerates `minecraft:recipe_type` and calls `recipes_of_type` for each type. A failed registry visit leaves capture pending, and a stale generation cannot publish. The source is server-side only: client recipe data (`RecipeView`, JEI) is never read. The operator command `/foundry recipes stats` (`src/engine/commands.rs`) prints counts by type and station and the diagnostic totals.

### Vanilla kinds

| Recipes | Inputs and outputs | Station |
| --- | --- | --- |
| Shaped and shapeless crafting | ingredients, keeping source tags; fixed results; crafting remainders as extra outputs | crafting table |
| Transmute rule (`crafting_transmute`) | input and material (amount known only if min = max), template output, remainders | crafting table |
| Other special crafting serializers | recipe row only, no fixed inputs or outputs | crafting table (mapped by kind) |
| Smelting, blasting, smoking, campfire | ingredient, result, cooking ticks | furnace, blast furnace, smoker, campfire |
| Stonecutting | ingredient, result | stonecutter |
| Smithing transform / trim | template, base, addition keeping source tags, all consumed; transform has an output, trim has none | smithing table |
| Brewing | 1 bottle + 1 reagent gives 1 potion, potion contents as metadata (in game one reagent brews up to 3 bottles); the reagent's item remainder (dragon's breath returns a glass bottle) as an extra output | brewing stand |

Remainders are the item's data remainder; the `crafting_remainder` hook may change them at runtime (noted in one diagnostic). If the accepted items of a slot leave different remainders, that output is unknown.

### Mod kinds

Mod recipes are read from the server JSON.

| Kind | Read from JSON | Station | Recorded as diagnostics or limits |
| --- | --- | --- | --- |
| `powah:energizing` | ingredients (one item each), result, energy | energizing orb | time depends on the rods |
| `ae2:inscriber` | slots, mode, result; `inscribe` keeps top and bottom (reusable) | inscriber | 117 ticks and 2020 AE without speed cards, from the port's code |
| `ae2:charger` | ingredient, result | charger | 1600 AE; 50 ticks on average (a random charge), from the port's code |
| `ae2:transform` | ingredients, result | none | in-world circumstance (fluid or explosion) |
| `ae2:entropy` | block or fluid in, block, fluid or drops out | none | in-world, uses the entropy manipulator, 1600 AE is set in code |
| `ae2:matter_cannon` | nothing | none | ammo table, no output |
| `advanced_ae:reaction` | item and fluid inputs, output, energy | reaction chamber | energy is AE, not FE; 100 ticks without cards |
| `bloodmagic:altar`, `alchemytable`, `arc`, `array`, `soulforge` | inputs with counts, output, time; table sigils and the ARC tool are reusable; ARC fluids and extra chances | the matching Blood Magic block | LP and demon will are notes only |
| `bloodmagic:flask_potion*` | catalysts plus any flask, time; output only for the flask transform | alchemy table | flask contents are worked out in code |
| `bloodmagic:livingdowngrade` | input item | none | not a craft |
| `sunnyevolution:fusion_crafting` | catalyst, ingredients (`consume: false` is reusable), result, energy, time by tier | fusion core | default config times |
| `ironfurnaces:generator_blasting` | fuel item, no product | none | FE made is a note |

Mod kinds other than Powah are decoded in `src/core/recipes/mod_decode.rs`; the shapes and times come from the Sunrise ports' code. Inscriber, charger and transform use amount 1 per input slot, matching the AE2 port taking one item per slot.

## Pack and optional mods

The 15 pack mods (guideme, foundry_settlements, carryon, travelerstitles, jade, frontier, chunksmith_bridge, sunnylyrics, holo_damage_indicator_sunrise, chatty, betterpingdisplay, rightclickharvest, smwyg, wayfarer_stones, sunnyquests) register no recipe type. This was checked in local source clones, which may be a few commits off the pack lock. AE2, Powah, Iron Furnaces, Blood Magic and Sunny Evolution are optional and not in the pack.

What only a client viewer shows is listed in [`specs/CRAFTING.md`](../../specs/CRAFTING.md), "Recipe graph gaps".

## Omissions and diagnostics

The SDK drops a recipe it cannot represent, with only a debug log. `refresh` compares the recipe files from `list_resources` (server data) with the listed ids and adds one diagnostic per missing id: rejected, filtered or condition-disabled. The reason is not available.

Other diagnostics cover recipes without fixed inputs or outputs, unknown item identities, and JSON tags whose identity was lost (those inputs become unknown).

## Where to observe

- `/foundry recipes stats` (op level 2): snapshot generation, recipe total, counts by type and by station, and diagnostic totals.
- Server log, info level, once per published generation: `foundry recipes: generation G published: N recipes, D diagnostics`, then `foundry recipes: diagnostic id=... kind=... serializer=...: reason` for the first 200 diagnostics (`-` where unknown), then `foundry recipes: ... and N more diagnostics`.

Per-recipe inputs, outputs, amounts, energy, time and station are not shown by either. Checking those needs a debug tool that is not in this PR.

## Generation, metadata and debit

A graph is paired with an item and fluid tag snapshot of the same generation; tag resolution and debit with another generation fail with a mismatch. Debit is gross: consumed amounts are charged without subtracting outputs or remainders, reusable requirements are reported separately, and any unknown ingredient, tag, consumption or amount makes the debit unknown.

## Known gaps

- `FakeHost` cannot serve recipes (sunrise#7746), so tests feed the `capture` seam and call `extract` directly.
- The outer `tags_updated` event cannot be constructed in tests.
- Nothing shows how these rows compare with matching or crafting in game.

## Unit tests

- `src/engine/recipes.rs`: `component_nbt_preserves_values_and_sorts_utf16_keys`, `compound_order_is_independent_of_sdk_insertion_history`, `reload_invalidates_and_rejects_stale_publication`, `mismatched_tag_generation_cannot_publish`, `gross_debit_requires_a_verified_serializer_and_kind`, `vanilla_source_slots_preserve_pattern_order_and_repeated_tags`, `shapeless_and_cooking_sources_preserve_each_occurrence`, `source_tags_without_enumeration_remain_unknown`, `reset_rejects_inflight_capture_even_after_another_invalidation`, `powah_takes_one_item_per_listed_ingredient`, `parsed_shapes_and_source_tags_survive_without_a_backend`, `tag_loss_diagnostic_only_flags_source_tags_missing_from_inputs`, `station_counts_distinguish_supported_recipes`, `reload_replaces_an_overridden_recipe`, `reload_drops_a_removed_recipe`, `capture_reads_only_the_server_listing`, `recipe_source_has_no_client_surface`, `repeated_tag_loss_marks_inputs_and_diagnoses`, `smithing_transform_keeps_tags_and_result`, `brewing_recipe_has_stand_inputs_and_output`, `brewing_reagent_returns_its_container`, `special_crafting_is_on_the_crafting_table`, `crafting_remainders_are_outputs_noted_once`, `mod_recipe_kinds_go_through_the_mod_decoder`.
- `src/core/recipes/mod_decode_tests.rs`: `inscriber_inscribe_keeps_the_press`, `inscriber_press_consumes_all_slots`, `charger`, `transform`, `entropy`, `matter_cannon_has_no_output`, `reaction_with_a_fluid_output`, `altar_time_is_cost_over_rate`, `alchemy_table_keeps_the_sigil_and_leaves_component_results_unknown`, `reaction_chamber_keeps_the_tool_and_reads_chances_and_fluids`, `alchemy_array_and_soulforge_slots_and_times`, `flask_recipes_take_the_flask_and_their_catalysts`, `fusion_reads_catalyst_kept_ingredients_energy_and_tier_time`, `generator_fuel_and_living_downgrade_make_no_item`, `unknown_kind_is_left_to_the_caller`, `malformed_json_gives_unknown_ingredients`.
- `src/core/recipes/vanilla_26_3_extraction_tests.rs`: `offline_vanilla_entries_route_station_and_cooking_fields`, `offline_vanilla_serializer_with_wrong_sdk_kind_keeps_station_but_no_inputs_or_outputs`.

## Missing API note (draft, not filed)

| Needed for | What is missing | Workaround now |
| --- | --- | --- |
| #707 recipe graph | `recipes_of_type` drops a recipe the API cannot represent with only a debug log; a mod gets neither its id nor the reason. Low priority (diagnostics only), not filed. | Compare `list_resources(ServerData, "recipe", ".json")` ids with the listed ids; the reason stays unknown |
| #707 tests | `testing::FakeHost` cannot answer `recipes_of_type`, `recipe_ingredient` or `recipe_result`: already sunrise#7746. | Pure capture seam fed with `Recipe::new` values |

## Acceptance run still required

Run against the target Sunrise build and record the game, mod, datapack and JEI versions, commands, observations and logs. Do not mark the feature Done from source inspection alone.

Steps marked **needs a debug tool** cannot be completed with this PR; record them as not run.

1. Start a dedicated server with the target mods (Powah, AE2) and a client with JEI. With no recipe-source mod on the client, run `/foundry recipes stats` and find the `generation ... published` line in the server log.
2. Without any client action, add a world datapack that overrides a vanilla recipe id and adds one recipe of a mod type. Reload: the new log line has a higher generation, the override leaves the type count unchanged and the added recipe raises its type count by one. That the override replaced the values **needs a debug tool**.
3. Remove the override and reload: the counts stay the same. Remove a recipe with no underlying definition: the generation rises and its type count drops by one.
4. Change a tag used by a fixture recipe and reload: look for a tag identity diagnostic naming that recipe id in the server log. That the captured tag members followed **needs a debug tool**.
5. For one recipe per vanilla station (including a crafting remainder, a transmute, a smithing transform and a brewing recipe), confirm the station appears in the stats. Comparing each row with the game **needs a debug tool**.
6. With Powah, confirm `powah:energizing` appears by type and the log has a timing diagnostic per energizing id. Ingredients, output and energy **need a debug tool**.
7. With AE2, confirm the inscriber, charger, transform, entropy, matter cannon and Advanced AE reaction types appear in the stats. Rows and amounts **need a debug tool**.
8. After a reload, compare the stats type counts with what JEI lists and record any difference; entry-by-entry comparison **needs a debug tool**. Save the server log's diagnostic lines (omitted-file lines are logged first, right after the generic note, so the 200-line cap cuts other diagnostics before them).
