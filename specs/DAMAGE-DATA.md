# Damage profile data

Damage profiles are loaded from JSON objects under `data/<namespace>/foundry_damage_types/`. Keys are full namespaced profile IDs. Source rules in `foundry_damage_sources` map full source IDs to a profile or a special diffuse or instant result. Reloaded rows are validated before replacing shipped entries; invalid IDs and rows are rejected.

Each profile requires `armour` (`sharp`, `blunt`, or `heat`) and `injury` (`cut`, `stab`, `bullet`, `blunt`, `burn`, or `bite`). Armour category is metadata for later category-based armour; the current armour formula remains in use.

Optional `bleed` and `pain` are finite, nonnegative multipliers of the existing injury-specific bleeding and pain contributions, respectively. Omission preserves the existing formula. Pain is stored with each wound so it survives saving and datapack changes; older wounds use their original pain calculation. Bleeding is stored in the existing wound rate. Optional `organ_reach: false` prevents random selection of internal parts; `true` or omission uses the injury's existing internal-target chance. An explicitly targeted part remains explicit.

Source rules resolve the complete namespaced ID. Sources without a rule, and weapon-dependent melee sources, retain the existing classification fallback. Existing shipped profiles omit the optional fields, preserving their behavior and random sequence. Fire-specific colonist burns retain their separate burn path.

Parent-part spread is not implemented: the damage model request specifies that blunt damage spreads but gives no amount or formula. A spread formula and whether it conserves damage are needed before exposing a working setting. Category-based armour rolls remain future work.
