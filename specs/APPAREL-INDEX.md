# Apparel and parts specs: index and ownership matrix (2026-12-06)

> **Cross-theme (REVIEW 2026-12-06):** the combined merge order, file-collision table and final FEATURES numbering are in the spec review; where this index says "no two specs edit the same lines", read it per function (line numbers are stale, main is `a49bf9a5`), and lanes edit their own hook lines in shared files.

| Spec | Gap | Owned files (exclusive) |
|---|---|---|
| `AP1-insulation.md` | insulation numbers, `Quality::insulation` | `src/core/garments.rs`, `src/core/tests/insulation_tests.rs` |
| `AP-quality-stack.md` | `foundry_settlements:quality` stack component, tooltips | `src/core/wardrobe.rs`, `src/core/quality_stack.rs`, `World` trait block in `src/core/mod.rs`, `src/engine/world.rs`, `src/engine/stack_quality.rs`, `src/core/tests.rs` (one mock fn), tests file |
| `AP-player-recipes.md` | hand-craft recipes + cloth bolt | `tools/make_garments.py`, `data/foundry_settlements/recipe/*`, `cloth_bolt` assets, tests file |
| `AP3-tailor-stock.md` | per-kind "keep N in stock" | `src/core/modules.rs`, `src/core/tailor_stock.rs`, `src/core/chores.rs`, `src/core/screens.rs`, tests file |
| `APV-model-layers.md` | garments on the model (**merged `7ba905ac`; the spec is superseded where it differs, see its banner**) | `src/engine/citizens.rs` |
| `APV-textures.md` | 8 greyscale layer textures, equipment jsons | `tools/make_garment_layers.py`, `assets/.../equipment/garment_*.json`, 16 PNGs, `tests/garment_layer_assets.rs` |
| `ART-part-icons.md` | 29 part/bionic icons via Higgsfield | `tools/ai_textures.py`, `art/higgsfield/*`, 29 item PNGs, `NOTICE`, `tests/part_icon_assets.rs` |

Integrator-only edits (one line each, no spec owns them): `mod` lines in `src/core/mod.rs` / `src/core/tests.rs`, `engine::register` call for `stack_quality`, `cloth_bolt` registration, lang regeneration (never hand-edit `assets/.../lang/*.json`).

Merge order: AP1 -> AP-quality-stack; APV-textures with APV-model-layers; AP3, AP-player-recipes, ART-part-icons independent.
Shared PC mode `apparel` steps (the PC test script): A1 (insulation tooltip) = Q1 (quality tooltip), R1 recipes, T1 tailor stock, V1/V2 model + textures; mode `parts` step I1.
