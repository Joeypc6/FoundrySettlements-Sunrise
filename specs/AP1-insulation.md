# AP1-insulation: garment insulation (cold / heat) and quality multiplier

Rows: FEATURES 59 (layers, quality), feeds TS1 (temperature, theme E). Research: `specs/research/D-apparel-visuals.md` section 2.
Status of the gap: `Quality::factor` is documented as scaling insulation but no insulation exists in code.

## Behaviour

Insulation is in degrees C of comfort-range shift (the colony sim model: Insulation / Apparel / Clothing wiki pages, via research D section 2).

```
garment cold = material.cold_c  x kind.cold_factor  x quality.insulation()
garment heat = material.heat_c  x kind.heat_factor  x quality.insulation()
total        = sum over all worn garments (all layers stack, as in the colony sim)
comfort      = [ BASE_COMFORT_MIN - total.cold ,  BASE_COMFORT_MAX + total.heat ]   (BASE 16 .. 26 C, unclothed human, RW Insulation page)
```

Hit points do **not** change insulation (a worn-out garment still insulates; RW has no HP term). Tainted does not change it. Underwear
(`Apparel::starting`) is not a garment and adds 0 (a deliberate simplification: the bare body is the 16..26 baseline).

### Tables (all numbers Foundry-final, sources in the last column)

Quality multiplier, new `Quality::insulation()` (RW Apparel page column "insulation"); `Quality::factor()` is unchanged (HP, value, armour):

| Quality | insulation() | Source |
|---|---|---|
| Awful | 0.8 | RW Apparel page |
| Poor | 0.9 | RW |
| Normal | 1.0 | RW |
| Good | 1.1 | RW |
| Excellent | 1.2 | RW |
| Masterwork | 1.5 | RW |
| Legendary | 1.8 | RW |

Material base degrees (new `Material::insulation_c() -> (f32 cold, f32 heat)`):

| Material | cold C | heat C | Source |
|---|---|---|---|
| Cloth | 18 | 18 | RW Insulation page (cloth) |
| Wool | 28 | 12 | RW (heavy beast wool) |
| Leather | 30 | 12 | Foundry choice (RW "plain leather" value unverified; decision 2026-12-06) |

Kind factors (new `GarmentKind::insulation_factors() -> (f32 cold, f32 heat)`):

| Kind | cold | heat | Source |
|---|---|---|---|
| Thermals | 0.30 | 0.10 | Foundry choice (decision 2026-12-06; nearest RW: T-shirt 22%/10%) |
| Shirt | 0.26 | 0.10 | RW Clothing page (button-down shirt) |
| Trousers | 0.20 | 0.08 | RW (pants) |
| Jacket | 0.80 | 0.30 | RW (jacket) |
| Duster | 0.60 | 0.85 | RW (duster) |
| Parka | 2.00 | 0.00 | RW (parka) |
| Hat | 0.10 | 0.50 | RW (cowboy hat) |
| Cap | 0.50 | 0.00 | RW (tuque/flophat) |

Resulting normal-quality values (cold / heat, C), used verbatim as unit-test expectations:

| Kind | Cloth | Wool | Leather |
|---|---|---|---|
| Thermals | 5.40 / 1.80 | 8.40 / 1.20 | 9.00 / 1.20 |
| Shirt | 4.68 / 1.80 | 7.28 / 1.20 | 7.80 / 1.20 |
| Trousers | 3.60 / 1.44 | 5.60 / 0.96 | 6.00 / 0.96 |
| Jacket | 14.40 / 5.40 | 22.40 / 3.60 | 24.00 / 3.60 |
| Duster | 10.80 / 15.30 | 16.80 / 10.20 | 18.00 / 10.20 |
| Parka | 36.00 / 0 | 56.00 / 0 | 60.00 / 0 |
| Hat | 1.80 / 9.00 | 2.80 / 6.00 | 3.00 / 6.00 |
| Cap | 9.00 / 0 | 14.00 / 0 | 15.00 / 0 |

Example: wool parka, normal -> cold 56.0 -> comfort min 16 - 56 = -40 C. Legendary wool parka: 56 x 1.8 = 100.8. Awful: 44.8 (ratio legendary/awful 2.25).

The °C scale is **relative**. Whether TS1 maps biome temperature to a Minecraft-scaled 0-40 range or keeps RW degrees is theme E's decision; this
spec exposes degrees and the two base constants only. No conversion here.

## Data model

All in `src/core/garments.rs` (no new serialized fields; insulation is derived):

```rust
pub const BASE_COMFORT_MIN: f32 = 16.0;
pub const BASE_COMFORT_MAX: f32 = 26.0;
impl Quality  { pub fn insulation(self) -> f32; pub fn index(self) -> u8; pub fn from_index(i: i32) -> Quality /* made pub */ }
impl Material { pub fn insulation_c(self) -> (f32, f32) }
impl GarmentKind { pub fn insulation_factors(self) -> (f32, f32) }
impl Garment  { pub fn insulation(&self) -> (f32, f32) }
pub fn total_insulation(worn: &[Garment]) -> (f32, f32)
pub fn comfort_range(worn: &[Garment]) -> (f32, f32)   // (16 - cold, 26 + heat)
```

`Quality::index` / pub `from_index` (0 = Awful .. 6 = Legendary) are the shared prerequisite for AP-quality-stack (it must not edit garments.rs).

## Owned files (exclusive)

- `src/core/garments.rs` (additions only; no existing behaviour changes)
- `src/core/tests/insulation_tests.rs` (new) + `#[cfg(test)] #[path = "tests/insulation_tests.rs"] mod insulation_tests;` declared inside `garments.rs` (so `core/mod.rs` is not touched)

Not touched: wardrobe.rs, citizens.rs, modules.rs, lang. Tooltip/UI display of insulation is out of scope (TS1 owns the colonist-card line).

## UI / menus

None in this spec. Provide `Garment::insulation()` for TS1 and for the quality tooltip of AP-quality-stack, which shows one line
"Insulation: cold +X C / heat +Y C" using `Garment::new(..).insulation()` of the stack's kind/material/quality (lang key
`tooltip.foundry_settlements.insulation`, added by AP-quality-stack).

## Assets

None.

## Unit tests (`insulation_tests.rs`, VM)

1. `quality_insulation_column`: the 7 values 0.8/0.9/1.0/1.1/1.2/1.5/1.8; `factor()` unchanged (0.5..2.0).
2. `table_matches_spec`: every kind x material at Normal equals the 24-cell table above (epsilon 0.005).
3. `quality_scales_insulation_not_hp_curve`: wool parka Legendary / Awful = 2.25.
4. `worn_out_and_tainted_do_not_change_insulation`: set hp to 1, tainted = true: same result.
5. `total_sums_layers`: thermals+shirt+trousers+parka+cap (wool, normal) = cold 8.4+7.28+5.6+56+14 = 91.28, heat 1.2+1.2+0.96+0+0 = 3.36.
6. `comfort_range_bare_is_16_26` and `comfort_range_parka`: (-40, 26.0) for a single normal wool parka.
7. `index_roundtrip`: `from_index(q.index() as i32) == q`; out of range clamps.

## PC test step (the PC test script, mode `apparel`, step A1)

Give the player `foundry_settlements:wool_parka` with quality component 6 (legendary) via `/give` (component syntax of AP-quality-stack), hover it in the
inventory: the tooltip must contain "Insulation: cold +100.8 C / heat +0.0 C". Screenshot to `evidence/pparel-a1.png`. Pure maths is covered by VM tests 1-7; this
step only confirms the display wiring (it shares step Q1 of AP-quality-stack, run once). Insulation is consumed in game only after TS1, so the row stays Partial.

## Dependencies

None upstream. Downstream: AP-quality-stack (index/from_index, insulation line), TS1 (comfort range).
