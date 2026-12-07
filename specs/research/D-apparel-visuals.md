# D: Apparel and what colonists look like

Research only (no code changed). Foundry main d376ca0. Sources: our `src/core/{apparel,garments,wardrobe}.rs`,
`src/engine/citizens.rs`, `tools/{make_garments,ai_textures}.py`, `art/higgsfield/PROMPTS.md`, MINECOLONIES-PLAN.md
(AP0-AP3, BN2, TS1); MineColonies (`core/client/render/CitizenArmorLayer.java`, `RenderBipedCitizen.java`);
colony-sim wiki Apparel / Clothing / Insulation (numbers only).

## 0. Where we are

| Piece | State | Where |
|---|---|---|
| Underwear always drawn, never removable | built, unit-tested, PC pending (row 58) | `Apparel::starting`, `names()` -> `none_<sex>` + `underwear_<sex>_<skin>.png` |
| Garment rules (layers, 7 qualities, wear, taint, policies, 24 tailor recipes) | built, unit-tested (rows 59-61) | `garments.rs`, `wardrobe.rs` |
| 24 garment item icons + item models | **drawn procedurally** from ASCII silhouettes, no AI art | `tools/make_garments.py` |
| Garments drawn on the citizen | **NOT DONE.** `Look` carries only `outfit: bool` (legacy job outfit) and `armour: Vec<Worn>` read from real equipment slots (`worn()`); `Apparel.garments` never reaches the client | `citizens.rs` `Look`, `looks()` |
| Insulation per garment | **does not exist.** `Quality::factor` is documented "scales hit points, insulation, armour and value" but no insulation field/fn exists | `garments.rs` |
| Quality on item stacks | **does not exist.** Quality is on the `Garment` struct in the wardrobe; an item id is `<material>_<kind>` only, quality is "rolled on crafting" (`craft_quality`) | `garments.rs` |
| Player crafting recipes for garments | none (tailor recipes are colony-internal `tailor_recipes()`) | - |
| Body-part / bionic item icons | 29 items (14 natural `part_*` from `body::natural_part_items`, 15 `bionics::DEFS`); no icons in `textures/item` | `body.rs`, `bionics.rs` |

## 1. MineColonies' approach (what we copy, what it lacks)

* MineColonies has **no clothing layers.** The "clothes" are the job texture: `RenderBipedCitizen.getTextureLocation` picks
  `textures/entity/citizen/<style>/<job><variant>_<suffix>.png`. Our `names()` copies this (job model + variant + skin suffix).
* Worn items draw only through `CitizenArmorLayer extends HumanoidArmorLayer` (inner/outer `PLAYER_INNER_ARMOR`/`OUTER_ARMOR`
  models from the citizen's *inventory* armour slots; plus a head skull for custom-texture citizens). We copy this in `draw_armour`/`armour_model`
  (inner 0.5 leggings, outer 1.0 others; 64x32).
* So garment drawing is **our own design**, built on MineColonies' mechanism: extra armour-layer-style boxes, textured from equipment-asset layers. No MineColonies file to copy for it.
* GPL-3 permits copying the armour layer code (already done); textures we add are ours (or Higgsfield, credited in NOTICE).

## 2. Insulation (theme E consumes this): numbers

The colony sim model (Insulation page): insulation(°C) = material °C × apparel factor × quality multiplier; summed over worn pieces;
comfort range = [16 - total cold, 26 + total heat]; unclothed human 16..26 °C. Cloth material 18 cold / 18 heat; heavy beast wool 28 / 12;
leather (the colony sim "plain/fine leather" ~ cold 30 / heat 12; **not on the fetched pages, treat as our choice**).

**the colony sim quality multipliers (Apparel page)** differ from our `Quality::factor`:

| Quality | RW insulation | RW armour | RW value | RW HP | Ours (`factor`, all four) |
|---|---|---|---|---|---|
| Awful | 0.8 | 0.6 | 0.5 | none | 0.5 |
| Poor | 0.9 | 0.8 | 0.75 | none | 0.75 |
| Normal | 1.0 | 1.0 | 1.0 | none | 1.0 |
| Good | 1.1 | 1.15 | 1.25 | none | 1.15 |
| Excellent | 1.2 | 1.3 | 1.5 | none | 1.3 |
| Masterwork | 1.5 | 1.45 | 2.5 | none | 1.6 |
| Legendary | 1.8 | 1.8 | 5 | none | 2.0 |

The colony sim also lowers the deterioration rate with quality (2/1.5/1/0.8/0.6/0.3/0.1); ours scales HP instead (equivalent in effect, keep).
**Recommendation:** add `Quality::insulation()` with the RW column 0.8/0.9/1/1.1/1.2/1.5/1.8 (and keep `factor` for HP/value). Using 0.5x for awful would
make a legendary parka 4x an awful one; RW's is 2.25x.

**Per-garment factors (RW Clothing page, base insulation fractions of the material's °C):**

| Our kind | RW analogue | Cold | Heat | RW HP | Ours base_hp | Proposed Foundry (cold / heat factor) |
|---|---|---|---|---|---|---|
| Thermals | none in RW (skin underlayer; T-shirt 22%/10% closest) | - | - | - | 50 | **0.30 / 0.10**, skin layer, covers torso+arms+legs (our choice) |
| Shirt | button-down shirt | 26% | 10% | 100 | 60 | **0.26 / 0.10** |
| Trousers | pants | 20% | 8% | 100 | 60 | **0.20 / 0.08** |
| Jacket | jacket | 80% | 30% | 160 | 90 | **0.80 / 0.30** |
| Duster | duster | 60% | 85% | 200 | 110 | **0.60 / 0.85** (a heat-blocking coat) |
| Parka | parka | 200% | 0% | 140 | 120 | **2.00 / 0.00** |
| Hat | cowboy hat | 10% | 50% | 80 | 40 | **0.10 / 0.50** (sun hat) |
| Cap | tuque / flophat | 50% | 0% | 80 | 30 | **0.50 / 0.00** (warm cap) |

Material °C (cold / heat): **cloth 18/18, wool 28/12, leather 30/12** (cloth/wool from RW; leather ours). Example normal wool parka:
28 x 2.0 = 56 °C cold -> comfort min drops 16 -> -40 °C; normal wool shirt: 28 x 0.26 = 7.3 °C. Stacking applies across layers (RW sums all).
Our HP numbers are about 0.5-0.9 of RW; keep (HP tuning is ours, not insulation).
**Foundry scale option:** RW's -40 °C worlds do not exist in Minecraft. Theme E should decide whether to convert (e.g. biome temp maps to a 0-40 °C
colony scale) or keep °C-equivalents; the table above is valid either way (it is relative).

Concrete API to add in `garments.rs` (no code written): `fn insulation(&self) -> (f32 cold, f32 heat)` on `Garment` =
material °C x kind factor x `Quality::insulation()` x hp-condition factor (RW: none; recommend none, worn-out pieces still insulate);
`fn total_insulation(worn: &[Garment]) -> (f32, f32)`; both unit-testable. Tainted/worn-out do not change insulation.

## 3. Apparel visuals on the model (FEATURES 58-61 "garments not drawn")

**Design.** Add `garments: Vec<GarmentLook>` to `Look` (`kind: u8, material: u8, quality: u8, tainted: bool`, <=8 entries) filled in `looks()` from
`c.apparel.worn()`. Client draws each garment like `draw_armour` draws armour, via a second model set (`garment_model(kind)`), not through vanilla equipment slots
(garments are not equipment; the server stores them in the wardrobe).

| Kind | Layer | Boxes (grow vs body/inner 0 / armour-inner 0.5 / armour-outer 1.0) | Texture |
|---|---|---|---|
| Thermals | skin | body+arms+legs at grow 0.05 (under everything; replaces the underwear-top look, underwear stays under it) | `garment/thermals.png` 64x32 |
| Shirt | middle | body + arms at 0.15 | `garment/shirt.png` |
| Trousers | middle | legs (+ lower body) at 0.15 | `garment/trousers.png` |
| Jacket | outer | body + arms at 0.3 | `garment/jacket.png` |
| Duster | outer | jacket boxes + legs at 0.3 + body hem box (down to knees) | `garment/duster.png` |
| Parka | outer | body + arms + legs at 0.35, hood box on head (0.4) | `garment/parka.png` |
| Hat | head | brim box (flat 10x1x10) + crown (0.45) | `garment/hat.png` |
| Cap | head | head box at 0.4, no brim | `garment/cap.png` |

Order drawn: underwear (the body texture) -> thermals -> middle -> outer -> headgear -> real armour (armour on top, as now). Real armour in a slot hides
the clashing garment (chest armour hides jacket/duster/parka boxes; helmet hides hat/cap; legs armour hides trousers; copy `apply_rules`' `wear_*` logic).
Skirt parts already hide when legs armour is on; hide them as well under trousers/duster/parka.

**Textures: tint, do not multiply.** 8 greyscale kind textures (64x32 each, generated by a script like `make_underwear.py`, no AI) are tinted at draw time with
`draw_sprite(..., color)` (the dye path already exists): colour = material base (cloth (206,196,166), wool (226,224,214), leather (148,96,56) from `make_garments.py`)
x quality and tainted tints. This avoids 24 textures and keeps one atlas entry per kind.
* **Quality look:** awful = x0.80 brightness and a darker rag overlay; normal = base; good/excellent = x1.05/1.10 plus a thin trim line; masterwork/legendary = x1.12 plus a gold trim and, for legendary, a faint sheen. Quality on the model is optional polish: draw it as a per-kind second texture row `*_trim.png` (owner decision, see section 8).
* **Tainted look (RW reuse of the Apparel page):** tint x (0.78, 0.70, 0.70) (dusty brown-red) plus a darker blotch overlay (generated, no gore); worn-out (<=25% hp): add a ragged-edge/patch overlay.
* Hat and cap: draw Cap in the same material colours; Hat gets a darker brim (second tint).

**Equipment-asset alternative (cheaper to wire, less control):** register 8 `equipment/<kind>.json` assets + layer textures like the prisoner uniform
(`textures/entity/equipment/humanoid/prisoner_uniform.png`) and feed `Worn{asset,color}`. That only works if garments are real equipment items on the colonist, which they are not
(wardrobe model); reuse of the `draw_armour` code path with synthetic `Worn` entries (asset = `foundry_settlements:garment_<kind>`, color = tint, slot by layer) is possible: **recommended**, because it reuses
`read_asset`, `draw_sprite` and the hurt flash; add equipment json files in `assets/foundry_settlements/equipment/` and the 64x32 layer textures. Slots: Head (hat/cap), Chest (shirt/jacket/duster/parka/thermals-top), Legs (trousers/thermals-legs). Needs a new slot only where two garments share one (shirt+jacket both chest): extend `Worn.slot` with 4 = middle-chest, 5 = outer-chest, 6 = thermals, and make `armour_model` produce larger grows for outer layers.

Gaps and tests to add (VM-testable, PC pending): the `looks()` mapping (garment list -> GarmentLook), `names()` unchanged, per-kind box visibility rules with real armour, tint maths (pure fn), and 24-recipe/texture existence test (like the underwear test at citizens.rs:1044).

## 4. Auto-sewn gaps: thermals / duster / parka / hat

`tailor_recipes()` already covers all 8 kinds x 3 materials (24 recipes), so the gap is that the tailor **job logic** (bench job, policy field/picker: FEATURES row 61 "pending") does not auto-sew them. The Tailor should make, in priority order driven by need:
1. nothing worn on a layer (new colonists) -> shirt, trousers (cloth);
2. cold: biome/room temp below comfort (theme E) -> thermals, jacket, parka (wool); hot -> hat (RW cowboy hat 0.5 heat), duster;
3. worn-out replacement, and soldier policy -> leather.
Stock target per kind = number of colonists wearing it < 1 spare. RW's tailor works down a "make until count" bill; use a per-kind "keep N in stock" the owner can set on the bench (decision).

## 5. Quality on item stacks

Today quality exists only on `Garment`; stacks of `<material>_<kind>` carry none, so the Tailor's `craft_quality` roll is lost when the item is taken out of the colony, and a player-held garment cannot be a stack with quality. Proposal: a custom component `foundry_settlements:quality` (Int 0..6) on the item stack (via the sunrise `components` data; item stays stack-size 16 but stacks only with equal quality), with name tooltip line "Quality: normal" (lang). `wardrobe.rs` already has a stack conversion (`parse_item_id`); extend it to read/write the component and map missing component = Normal. This also lets the player craft: the recipe below yields Normal (or skill-less roll 0 = poor? RW makes quality from skill; the player has no skill, so craft gives Normal unless a Tailor made it). Owner decision on component name/behaviour (stack separation, tooltip).

## 6. Player crafting recipes (vanilla crafting table)

Mirror `tailor_recipes()` counts (`n = parts*2 (+2 outer)`; cloth x2, wool/leather halved) as shaped/shapeless data recipes (`data/foundry_settlements/recipe/<material>_<kind>.json`), generated by a script from `tailor_recipes()` so the numbers stay in sync (`tools/make_garments.py` is the natural home). Examples with the current formula: cloth shirt = 8 string... (check: parts(torso+arms)=2 -> n=4 -> cloth 8 string; wool shirt = 2 wool; leather shirt = 2 leather; parka (3 parts) = n=8 -> 16 string / 4 wool / 4 leather). Player-crafted = Normal quality. Recipes also appear in JEI/recipe book. Owner decision: whether the player should be able to hand-craft at all, or only the colony tailor (RW: only craftsmen; Minecraft players expect a table).

## 7. Art pipeline: item icons and the Higgsfield cap

Existing method: `tools/ai_textures.py` — `cells()` splits a 2K 1:1 sheet into N gutter-separated cells (currently hard-coded 4x4, `splits` uses `range(1,4)`), `down()` box-downscales + median-cut quantizes to 14 colours, patterned parts are redrawn in the sheet's colours (`striped_icon`). Prompt shape: "Exact NxN grid sprite sheet of Minecraft-style 16x16 pixel-art item icons, each cell a perfect square separated by a thin dark gutter, flat front view, no perspective, no text, no labels, limited palette, crisp pixels, vanilla Minecraft look, ... Row 1: ...".
Budget: ~6 jobs / 42 credits for everything incl. clothing textures (BN2). Higgsfield GPT Image 2, High, 2K, 1:1 = 7 cr.

**Plan (6 jobs, 42 cr):**

| Job | Sheet | Cells | Content |
|---|---|---|---|
| H1 | garment-sheet-1 | 5x5 = 25 (use 24) | 24 garment icons: rows = kind (thermals, shirt, trousers, jacket, duster, parka, hat, cap) x cols material (cloth, wool, leather); 5th row/col spare = tainted-shirt overlay icon if wanted. **Requires generalising `cells()` to N** (splits k in range(1,N); and 8 cells x 3 colourways can instead be 8 greyscale-base cells tinted by script: then 1 job of 4x4=16 covers 8 kinds x 2 variants; owner decision) |
| H2 | parts-sheet-1 | 4x4 = 16 (use 14) | 14 natural parts as the BN2 case: same closed rounded two-layer flat case, 3/4 angle, dark outline; organs sand/tan, limbs warm brown, senses sage grey-green, tiny clean symbol on lid. Order = `Kind` order for the 14 `part_*` items in `body::natural_part_items()` |
| H3 | bionics-sheet-1 | 4x4 = 16 (use 15) | 15 `bionics::DEFS`: same case in grey/steel, small blue light; peg_leg and wooden_hand = plain wooden rod (hand: rod with a small block), simple prosthetics = steel-grey plain, bionic = + blue light, advanced = + gold edge/blue light |
| H4 | retry for H1 | - | reserve (grid misalignments / style drift happen: 2 of 3 earlier sheets were fixed by hand) |
| H5 | retry for H2/H3 | - | reserve |
| H6 | model textures reference | optional | one 4x4 sheet of the 8 greyscale layer textures as references for the model boxes (64x32 UV is poor with AI; **recommend drawing these in Python instead** and spending H6 only if H1-H3 land first try) |

Total ~3 required jobs (21 cr) + 3 reserve (21 cr) = 42 cr. Confirm sheet uses only the colours in the prompt: AI cells have <=14 colours after `down()`.

**Pipeline additions (no code written):** `tools/ai_textures.py`: `cells(im, n)`; new `garments()` (cells -> `textures/item/<material>_<kind>.png`; fall back to existing procedural icon if a cell fails), `parts()` (-> `textures/item/part_<kind>.png`, `bionics()` -> `.../<id>.png`); item model/definition files for the 29 part/bionic items (the 24 garment ones exist via `make_garments.py`; the 29 do not appear to have model files in `textures/item`); lang entries; NOTICE credit for Higgsfield GPT Image 2 (same wording as the prison sheet). Keep `make_garments.py` icons as the fallback (they exist, are valid, and ship today).

**Honest value check:** garment icons already exist (24 procedural). The AI sheet is an upgrade, not a gap; I'd prioritise H2/H3 (29 items have no icons) and treat H1 as optional (owner decision).

## 8. Owner decisions to flag

1. Insulation numbers: adopt RW multipliers via a new `Quality::insulation()` (0.8..1.8) and the per-kind table; leather and thermals values are our choice. Temperature scale for theme E (RW °C vs a Minecraft-scaled range).
2. Draw garments as synthetic `Worn` entries through `draw_armour` (recommended) vs a separate garment renderer; new slots for middle/outer/skin.
3. Quality visuals on the model: tint only (cheap) vs extra trim overlays (more textures).
4. Quality on stacks: a `foundry_settlements:quality` component (stack separation, tooltip) or keep quality colony-internal.
5. Player hand-crafting of garments at all; recipe counts as the tailor's formula.
6. Spend Higgsfield on garment icons (H1) or keep the procedural ones and spend all 6 jobs on parts/bionics (+ retries). Whether the 8 greyscale model layer textures are drawn in Python (recommended) or AI.
7. Tailor stock policy: per-kind "keep N" editable on the bench vs automatic need-based.
