# Damage profile data

The initial equipment profiles are in `data/foundry_settlements/foundry_damage_types/profiles.json`. Each key is a full namespaced profile ID. Each value has two required fields:

- `armour`: `sharp`, `blunt`, or `heat`. This is metadata for a future category-based armour calculation; current armour still uses vanilla points and toughness.
- `injury`: `cut`, `stab`, `bullet`, `blunt`, `burn`, or `bite`. These select the existing body `Damage` variants, including their existing bleeding, clotting, pain and other wound behavior. They are injury representations, not profile IDs; several IDs may share one injury.

Equipment can reference `foundry_settlements:cut`, `:stab`, `:bullet`, `:blunt`, `:burn`, and `:bite` (with the full namespace in each reference). Other namespaces can add an ID by loading its JSON value through `Registry::insert_json`; `Registry::get` looks up the complete ID without registering it in Rust. Invalid IDs or rows return an error and do not replace an existing profile. This slice does not wire a datapack loader.

For integration, expose `core::damage_types` and have the equipment path resolve an explicit profile ID using `Registry::get`. When the ID is absent, invalid, or unknown, retain the existing `body::damage_kind(source, weapon, attacker)` path and its vanilla behavior. On a resolved profile, use its `injury` where a wound kind is required; do not infer a type by matching the profile ID. The current hit path is unchanged by this slice.

Vanilla source mapping, independent bleeding or pain values, spread, organ reach, armour rolls and live data reload are not implemented here. Existing saves and their injury representations are unchanged.
