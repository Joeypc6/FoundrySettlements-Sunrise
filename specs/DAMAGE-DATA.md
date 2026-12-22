# Damage profile data

Damage profiles are loaded from JSON objects under `data/<namespace>/foundry_damage_types/`. Keys are full namespaced profile IDs. Source rules in `foundry_damage_sources` map full source IDs to a profile or a special diffuse or instant result. Reloaded rows are validated before replacing shipped entries; invalid IDs and rows are rejected.

Each profile requires `armour` (`sharp`, `blunt`, or `heat`) and `injury` (`cut`, `stab`, `bullet`, `blunt`, `burn`, or `bite`). Armour category is metadata for later category-based armour; the current armour formula remains in use.

Optional `bleed` and `pain` are finite, nonnegative multipliers of the existing injury-specific bleeding and pain contributions, respectively. Omission preserves the existing formula. Pain is stored with each wound so it survives saving and datapack changes; older wounds use their original pain calculation. Bleeding is stored in the existing wound rate. Optional `organ_reach: false` prevents random selection of internal parts; `true` or omission uses the injury's existing internal-target chance. An explicitly targeted part remains explicit.

Source rules resolve the complete namespaced ID. Sources without a rule, and weapon-dependent melee sources, retain the existing classification fallback. Existing shipped profiles omit the optional fields, preserving their behavior and random sequence. Fire-specific colonist burns retain their separate burn path.

Optional `spread` is a fraction from 0 through 0.5, defaulting to 0. The shipped blunt profile uses 0.2. After armour, that fraction goes to the direct parent as a nonbleeding blunt injury, without recursion or another target roll; the remainder goes to the struck part. No spread occurs if the parent is absent or missing, or the accepted share is below 1 post-armour HP (before the body damage scale). The parent's capacity limits its share, and any refused amount remains on the struck part. Ordinary body-part damage caps still apply. Category-based armour rolls remain future work.

## Armour data

Armour and clothing ratings are loaded from JSON objects under `data/<namespace>/foundry_armour/`. Keys are full namespaced item IDs. Each entry requires `sharp`, `blunt`, and `heat` (finite fractions in `0..=2.0`) and a non-empty `coverage` list of body regions (`head`, `torso`, `arms`, `legs`, `feet`). Shipped entries cover all 29 vanilla armour pieces (`vanilla.json`) and all 34 Foundry wearable pieces (`foundry.json`: 24 Tailor garments, 2 prisoner uniform pieces, and 8 pirate pieces). Tailor garments (`core::garments::Garment::armour`) scale their base ratings by `Quality::factor()` (capped at `2.0`).

Datapack files are validated per row and layered on top of shipped entries; a datapack entry always wins over both shipped data and modded estimation, and invalid rows warn without discarding valid entries. Unlisted modded armour pieces are estimated from their `minecraft:attribute_modifiers` (`armor` and `armor_toughness`) and `minecraft:equippable` slot (falling back to vanilla naming via `Slot::of_armour`), normalized per slot and logged once per reload. Category-based armour rolls replacing the legacy single-number formula remain #428 (DMG5).
