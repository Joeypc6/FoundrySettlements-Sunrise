# Damage profile data

Damage profiles are loaded from JSON objects under `data/<namespace>/foundry_damage_types/`. Keys are full namespaced profile IDs. Source rules in `foundry_damage_sources` map full source IDs to a profile or a special diffuse or instant result. Reloaded rows are validated before replacing shipped entries; invalid IDs and rows are rejected.

Each profile requires `armour` (`sharp`, `blunt`, or `heat`) and `injury` (`cut`, `stab`, `bullet`, `blunt`, `burn`, `bite`, `scratch`, `frostbite`, `bomb`, or `electric`). Armour category selects the rating a hit is rolled against (see Armour roll).

Optional `bleed` and `pain` are finite, nonnegative multipliers of the existing injury-specific bleeding and pain contributions, respectively. Omission preserves the existing formula. Pain is stored with each wound so it survives saving and datapack changes; older wounds use their original pain calculation. Bleeding is stored in the existing wound rate. Optional `organ_reach: false` prevents random selection of internal parts; `true` or omission uses the injury's existing internal-target chance. An explicitly targeted part remains explicit.

Source rules resolve the complete namespaced ID. Sources without a rule, and weapon-dependent melee sources, retain the existing classification fallback. Existing shipped profiles omit the optional fields, preserving their behavior and random sequence. Fire-specific colonist burns retain their separate burn path.

Optional `spread` is a fraction from 0 through 0.5, defaulting to 0. The shipped blunt profile uses 0.2. After armour, that fraction goes to the direct parent as a nonbleeding blunt injury, without recursion or another target roll; the remainder goes to the struck part. No spread occurs if the parent is absent or missing, or the accepted share is below 1 post-armour HP (before the body damage scale). The parent's capacity limits its share, and any refused amount remains on the struck part. Ordinary body-part damage caps still apply.

## Destroy and crack

Optional `destroy` is a chance from 0 through 1, defaulting to 0. A blow of at least 40% of the struck natural part's health rolls it after armour: an arm, hand, finger, leg, foot, toe, eye, ear, jaw or nose is torn off; any other part, and any part under a blunt blow, takes a cracked wound, which hurts 1.5 times as much and heals half as fast. A blow that already destroyed the part rolls nothing. Shipped chances: blunt 0.1, frostbite 0.25, bomb 0.35, all others 0.

Optional `mechanical` multiplies the damage a golem body plan takes (default 1; electric ships 2).

## Extra damage types

| Type | Armour | Bleeding | Organs | Vanilla source |
|---|---|---|---|---|
| scratch | sharp | light | never | none shipped |
| frostbite | heat | none | never, picks hands, feet, digits, ears, nose | `freeze` |
| bomb | sharp | heavy | sometimes | `explosion`, `player_explosion`; spreads 0.3 |
| electric | heat | none | never | `lightning_bolt` |

## Where a blow lands by height

A blow with no contact point is weighted by the attacker's top against the victim's height (1.0 is level and the same size, kept within 0.25 to 1.75). Head and neck parts weigh its square; legs and feet weigh the square of 2 minus it; everything else is unchanged. A colonist lying down is not weighted. Animals follow the same weights on their own part names.

## Raid units' bodies

Raiders, faction people (the residents of faction colonies too) and turned raiders carry a colonist's body (parts, wounds, bleeding, pain, limp), saved on the entity. Without a contact point an NPC attacker picks the part by its aim skill, as against colonists. A blow lands on it (falls, fire and blasts too; not drowning, starving or a kill) with the damage that got past armour, scaled so that the unit's maximum health stands for a colonist's 20.

**Vanilla health owns death.** The body never takes vanilla health, so no blow counts twice. A body that is past standing (a fatal wound, pain or blood loss, no leg to walk on) only puts its unit down: in a raid the downed rules (fate roll, bleed-out, capture, rescue) take it from there; outside a raid it lies until its body lets it up, and a fatal wound ends it after the same bleed-out time.

An arrow that is on fire also burns the part it struck (2 vanilla damage), on colonists, raid units and animals. A colonist's or a raid unit's struck part comes from the contact point.

## Armour data

Armour and clothing ratings are loaded from JSON objects under `data/<namespace>/foundry_armour/`. Keys are full namespaced item IDs. Each entry requires `sharp`, `blunt`, and `heat` (finite fractions in `0..=2.0`) and a non-empty `coverage` list of body regions (`head`, `torso`, `arms`, `legs`, `feet`). Shipped entries cover all 29 vanilla armour pieces (`vanilla.json`) and all 34 Foundry wearable pieces (`foundry.json`: 24 Tailor garments, 2 prisoner uniform pieces, and 8 pirate pieces). Tailor garments (`core::garments::Garment::armour`) scale their base ratings by `Quality::factor()` (capped at `2.0`).

Datapack files are validated per row and layered on top of shipped entries; a datapack entry always wins over both shipped data and modded estimation, and invalid rows warn without discarding valid entries. Unlisted modded armour pieces are estimated from their `minecraft:attribute_modifiers` (`armor` and `armor_toughness`) and `minecraft:equippable` slot (falling back to vanilla naming via `Slot::of_armour`), normalized per slot and logged once per reload.

## Armour roll

Each layer covering the struck part rolls in turn, armour pieces first, then garments from the outer layer in. Penetration (0..=1) is subtracted from the layer's rating for the hit's category. A roll under half of what is left deflects the blow, a roll under it halves the damage (a sharp blow becomes a blunt injury, checked as blunt by the layers below), and anything above passes. Missing parts, peg feet, hands and the neck are unguarded. Colonists take this roll instead of vanilla's armour value; sources vanilla lets bypass armour are not rolled, and fire contact rolls `heat`. Penetration comes from the bound weapon or natural-attack profile; `native` and unbound values are 0.

## Unlisted modded weapons

A weapon no data binds takes its class from its item tags (sword or axe: cut; mace: blunt; spear or trident: stab) and its damage from its vanilla attack damage times 23/6. Cooldown, range and accuracy come from the class reference (longsword, mace, spear), and penetration is the reference penetration times the damage ratio, at most 1. Each item is logged once, and a datapack row or binding wins.
