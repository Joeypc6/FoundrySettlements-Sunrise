# BN2-model: missing parts, prosthetics, bionics and relic on the citizen model; armour and clothing react

> **REVIEW 2026-12-06 (applied in the 2026-12-06 coverage pass below):** APV is merged (`Look.garments: Vec<WornGarment>`, `citizens::covers`, own 64x64 garment models). **Clothing and underwear use `Look.garments` / `covers(&look.garments, Coverage::...)` / `garment_parts(kind)`; never `Look.armour`** (`Look.armour` stays for equipment-slot armour only, section 3). Sections 3, 4 and 2c say so explicitly; C's `Look.pose` line in `looks()` is a separate hunk. `covers` is a private `fn` in `citizens.rs` today (line ~292): BN2 makes it `pub(crate)` (one-word hunk in BN2's owned part of the file).
>
> **COVERAGE PASS 2026-12-06 (owner check "missing limbs, eyes and bionics must show on the Sims; armour reacts to missing arms and legs"):** already covered here: missing arm/hand/leg/foot (section 2 table), eyes (missing, bionic, advanced, relic), ears, jaw, wooden/simple/bionic/advanced/relic limbs, armour reaction (section 3: chest arm pieces, leggings, boots, helmet over eye patch), clothing reaction (section 3 last paragraph), rules (section 4), both gore modes (section 2b and `GORE-setting.md`). **Added now:** section 2c (bionic heart/stomach/spine and the reserved nose have a visible cue; fingers/toes decided), the clothing rule rewritten on `Look.garments`, the eyes-covered-by-garment rule, and tests 13-15.
>
> **Icons:** the item icons are `specs/ART-part-icons.md` (gore set + censored set, switched by the same GORE setting); this spec only draws the model side.

Rows: FEATURES 65, 81, 82, 83 (BN2). Research: `specs/research/C-body.md` section 3 (BN2) and 4; art pipeline in `specs/research/D-apparel-visuals.md` section 7 and `specs/ART-part-icons.md`. Written 2026-12-06 against main 4f366eb.
**Order:** merges **after the apparel-visuals lane (APV)**. `src/engine/citizens.rs` is owned by APV until it merges; **after that merge BN2-model owns `src/engine/citizens.rs`** for the hunks listed under Owned files. Also after BN1-relic (tiers exist) and BP1-wiring (`body_armour.rs`).

## Lead decisions applied (2026-12-06)

* Missing parts show as **clean bandaged stumps / eyepatch, no gore, no blood, no flesh**. **GORE patch (2026-12-06, `specs/GORE-setting.md`):** this is now the **Gore = OFF** look; with the client option **ON (default)** every missing slot instead draws the raw variant in section 2b. Lengths (`Dims`) and all armour/clothing rules are identical in both modes; the mode only picks the overlay ids and atlas (`limbs.png` clean, `limbs_gore.png` gore) through `gore::limb_overlay`.
* Per-part per-tier models: simple (wood / iron) -> bionic (grey metal + light, **cyan** eye glow) -> relic (gold/white glow, **different** eye glow). Clothing layers over them. Unit tests per combination; PC shots.
* User addition: **armour reacts too** (vanilla and modded armour on colonists). Rules in sections 3 and 4.

## Behaviour

### 1. Limb slots and states
Thirteen slots, fixed order `LIMB_SLOTS`: `ArmR, ArmL, HandR, HandL, LegR, LegL, FootR, FootL, EyeR, EyeL, EarR, EarL, Jaw` (R/L = the person's side = `body::Side`; model parts `right_arm`..., x = -5 is the person's right).
`enum LimbState { Natural, Missing, Fitted(Tier) }`, derived from `Body` by `body_look::limb_states(&Body) -> [LimbState; 13]` (a part is `Missing` when `State::Missing` **or** any ancestor missing; `Fitted` from `State::Fitted{item}` via `bionics::def(item).tier`; fingers, toes, nose and the internal organs have no visual).
Wire: `Look.limbs: Vec<u8>` (13 bytes, `0` natural, `1` missing, `2` wooden, `3` simple, `4` bionic, `5` advanced, `6` relic) added to `Look` (`#[derive(Wire)]`), filled in `looks()` from `colonist.body`. If the Wire derive cannot do `Vec<u8>`, send a `String` of 13 hex chars (implementer's call; the decode fn `limbs_from_look` hides it). Empty vector = all natural (old clients, tests).

### 2. What is drawn (per slot and state)
Two trees are drawn for a colonist: the **base** skin tree (`bake`) and a new **limb overlay tree** (`limb_model`, texture `textures/entity/citizen/limbs.png`, 64x64; same pose copy mechanism as `armour_model`, drawn after the skin and before armour/garments). Both are baked per **signature** `LimbSig` (the 13 states), cached in a small LRU (`<= 64` entries); the base `layer()` takes the sig so limb cubes can be shortened.

`body_look::dims(sig) -> Dims` is pure and unit-tested:

| Slot / state | Base skin limb | Overlay (limbs.png) |
|---|---|---|
| Arm Natural | 4x12x4 | none |
| Arm Missing | **hidden** (with its job parts and held item) | **shoulder cap**: bandage disc 4x4x1 (cream) on the torso side at the arm joint, a 1 px darker tie line |
| Hand Missing (arm natural) | arm cube **9 px** long (hand gone) | **wrist cap**: bandage cuboid 4x1x4 at the cut end, plus tie line; no tool in hand |
| Hand Fitted Wooden (wooden hand) | arm cube 9 px | **wooden hand**: block 4x3x4, plain wood grain, a leather strap pixel line at the wrist |
| Arm Fitted Simple | arm cube kept (hidden under overlay) | **plate** full arm 4x12x4, grow 0.02: iron grey (#8E9096) shell, leather (#7A5230) wrist/elbow straps, dark rivet pixels; **no glow** |
| Arm Fitted Bionic | same | steel (#B9BEC8) with seams (#3A3D45) and one **light**: 1x1 px cyan (#4FE3FF), emissive, at the wrist |
| Arm Fitted Advanced | same | graphite (#4A4F5A) shell, gold trim (#D9A441) rings, **two** cyan lights |
| Arm Fitted Relic | same | warm white-gold (#F3E8B8) smooth shell with fine gold lines (#E0B040) and a **white-gold glow strip** (#FFF3C4) down the forearm, emissive |
| Leg Natural | 4x12x4 | none |
| Leg Missing | hidden | hip cap: bandage disc 4x4x1 on the pelvis side |
| Foot Missing (leg natural) | leg cube 10 px | ankle cap 4x1x4 bandage |
| Leg Fitted Wooden (peg leg) | leg cube **6 px** (thigh) | **peg**: wooden post 2x6x2 centred below the thigh, a leather cuff 4x1x4 at the join |
| Leg Fitted Simple | kept (hidden) | plate full leg 4x12x4, iron + leather, foot-shaped end |
| Leg Fitted Bionic / Advanced / Relic | kept | as the arm tiers (steel + cyan knee light; graphite + gold + two lights; white-gold + glow strip) |
| Eye Natural | none | none |
| Eye Missing | none | **eyepatch**: 3x3 dark leather (#2E2A28) quad over the eye + a 1 px strap (#3A3532) band around the head at eye height on the front and sides (inflate 0.25) |
| Both eyes Missing | none | two patches and a continuous strap |
| Eye Fitted Bionic | none | 2x2 steel ring with a **cyan** (#4FE3FF) emissive centre |
| Eye Fitted Advanced | none | gold ring (#D9A441), cyan centre, brighter |
| Eye Fitted Relic | none | gold-white ring with a **pale violet-white** (#E6D9FF) emissive centre (speccer choice: different from the cyan bionic glow and not the body gold) |
| Ear Missing | none | cream bandage patch 1x3 on the head side |
| Ear Fitted Simple (cochlear) | none | small steel disc 1x3x1 on the head side |
| Ear Fitted Bionic | none | steel disc with a 1 px cyan light |
| Jaw Missing | none | lower-face bandage quad (3 rows high over the mouth), cream, two stitch-free tie lines |
| Torso, heart, lung, liver, kidney, stomach, spine (incl. bionic ones) | none | none (internal) |

Colours are Foundry choices; nothing is copied from the colony sim art. **Glow:** overlay parts flagged `emissive` are drawn at full-bright light (the renderer's light-override if the API has it; otherwise their texels are baked bright and unaffected by darkness, which is the fallback, flagged for the integrator). `Advanced` has no sprite in the lead brief; speccer choice above.
Missing head = dead (no visual). Fingers and toes: no visual (a hand with a lost finger looks natural; **speccer choice**).
Peg leg gait: same swing as the natural leg (no extra animation).

### 2b. Gore = ON variants (client option, default ON; `GORE-setting.md`)

The same overlay slots, same size and position, different art in `limbs_gore.png` (64x64, procedural, `tools/make_limbs.py --gore`). Fitted tiers (wooden/simple/bionic/advanced/relic) are **unchanged** in both modes.

| Slot Missing | OFF (section 2 table) | ON id and look |
|---|---|---|
| Arm | `shoulder_cap_r|l` bandage disc | `stump_raw_arm_r|l`: 4x4x1 flesh-red (#B4443C) cap, darker rim (#6E1414), 1 bone-white (#E8E0CC) pixel centre, a dried-blood streak 1x3 down the torso side; 2 drip particles per 20 ticks the first Foundry day after the loss (client-side, from `Look.limbs` + a `Look.fresh` bit, 1 for 24000 ticks) |
| Hand | `wrist_cap_*` | `stump_raw_wrist_*`: 4x1x4 raw cap, same palette |
| Leg | `hip_cap_*` | `stump_raw_leg_*` |
| Foot | `ankle_cap_*` | `stump_raw_ankle_*` |
| Eye | `eyepatch_*` + `strap` | `socket_raw_*`: 3x3 dark red (#5A1010) socket quad with a 1 px lighter rim; **no strap** |
| Ear | cream patch 1x3 | `ear_raw_*`: red torn patch 1x3 |
| Jaw | `jaw_bandage` | `jaw_raw`: lower-face quad, dark red, 1 row of tooth-white pixels |

Wounds (ON only): `Look.wounds` (<= 6) and `Look.blood` add skin-layer decal quads `wound_<kind>_<n>` and `stain_<0..3>` on the part the wound belongs to; OFF draws none. Helmet layering for the eye socket is the same as the eyepatch (inflate 0.25 below the helmet's 1.0).

### 2c. Bionic organs, nose, digits: visible cues (added by the coverage pass; both gore modes identical)

The model never shows organs, but a **fitted bionic organ must be recognisable on the Sim** (owner: bionics show). Small overlay plates on the torso (`limbs.png` parts `chest_port`, `belly_port`, `spine_strip`; torso overlay, drawn with the limb overlay, **under garments and armour**; hidden when `covers(&look.garments, Coverage::TORSO)` or a chest armour piece (`Look.armour` slot 1) is worn; visible on a shirtless or underwear-only Sim):

| Fitted item | Cue (limbs.png, inflate 0.02 on the torso) |
|---|---|
| bionic_heart | `chest_port`: 3x3 steel plate on the front of the chest at the person's left (x = +2..+4 in model space, mirrored for the viewer as the torso is), one cyan (#4FE3FF) emissive pixel |
| bionic_stomach | `belly_port`: 4x2 steel plate on the front belly, one cyan pixel |
| bionic_spine | `spine_strip`: 2x10 steel strip down the back, three cyan pixels |
| cochlear / bionic ear, bionic eye | already in section 2 |

Natural and missing organs have no cue (kidney, liver, lung, heart, stomach natural or removed: the model does not change; their state is in Jade and the health line). Tiers: Bionic only (no organ has a Simple or Advanced item in `bionics::DEFS`). `LimbState` is extended for the three cues: `Look.limbs` gains 3 more bytes (`Heart`, `Stomach`, `Spine`, values `0` natural/missing, `4` bionic) so the wire length is 16; the `LIMB_SLOTS` array of 13 stays the limb list and a second const `ORGAN_SLOTS: [Kind; 3]` lists the organ cues (the 13-slot sig and the LRU key gain the 3 bytes; old clients: shorter vector = natural).
Gore ON adds nothing around these plates (Fitted parts stay clean in both modes, `GORE-setting.md` decision 2).

**Not drawn, by decision:** fingers and toes (a lost finger or toe changes nothing on the model, as before; Jade and the health line show it); **nose**: there is no `Kind::Nose` in `body.rs` on 38dd0215 although `FEATURES.md` row 81 lists it; if the owner adds the kind, reserved overlay ids are `nose_patch` (OFF: 2x2 cream bandage quad on the face) and `nose_raw` (ON: 2x2 raw red quad with a dark centre pixel), added to the 2b table and `gore::limb_overlay`; until then FEATURES row 81 should read "arm/hand, leg/foot, eyes, ears, jaw" (the lead edits FEATURES.md, not this spec).

**Garment over a missing eye.** A hat or helmet covers the eyepatch/socket as in section 3; a **visor-less hat** (`Coverage::HEAD` only on the top of the head) leaves the face open, so the patch stays visible. A glasses-type garment, if one is added, draws over the patch.

### 3. Armour (vanilla and mod armour) reacts
Armour is drawn by the existing `armour_model(slot)` from the worn pieces (`Look.armour`), and armour slots come from `Slot::of_armour` (names ending `_helmet`, `_chestplate`, `_leggings`, `_boots`, plus registered mod slots), so mod armour behaves the same. With `sig`:

| Piece part | Missing arm | Hand missing / wooden hand | Fitted arm (simple/bionic/adv/relic) |
|---|---|---|---|
| chestplate **arm piece** (the sleeve/shoulder cuboid of that side) | **not drawn** | drawn 9 px (short) | **drawn full size**, as on a normal arm |
| chestplate body | always | always | always |

| Piece part | Missing leg | Foot missing | Peg leg (Wooden) | Fitted leg (simple/bionic/adv/relic) |
|---|---|---|---|---|
| leggings **leg piece** | **not drawn** | drawn 10 px | drawn 6 px (thigh only) | **drawn full**, covers the plate |
| **boot** piece of that leg | **not drawn** | **not drawn** | **not drawn** (speccer choice: a peg has no foot to wear a boot) | **drawn** (the plate has a foot-shaped end; speccer choice) |
| helmet | n/a | n/a | n/a | n/a (always) |

* "Unless a part is designed to show": no tier is designed to poke through armour; **relic glow strips are covered like the rest** except the relic eye, which is a face overlay.
* **Missing eye under a helmet:** the eyepatch/strap overlay is inflated 0.25, the helmet 1.0 (vanilla armour inflation): the helmet draws over it, and the patch shows only where the helmet texture is transparent (a face opening). Normal Minecraft layering; no special code. A bionic/relic eye glow likewise.
* Chest slot without arms: the chestplate still draws on the body; its shoulder pieces are the arm pieces and are skipped as above.
* **Item of a missing arm's hand:** `Look.hand` and `meta` parts are hidden for a side where the arm or hand is Missing (right hand is the working hand); the left hand is not drawn today.

Clothing (AP visuals, garments and the underwear base of AP0) uses the **same** rule table through `body_look::visible_parts(sig, armour_slots, coverages)`. The engine feeds it from `Look.garments` (**not** `Look.armour`): each `WornGarment.kind` -> `kind_of()` -> `GarmentKind::coverage()` gives the `Coverage` set (`HEAD|TORSO|ARMS|LEGS`), `covers(&look.garments, ...)` answers "any garment covers X", and `garment_parts(kind)` (`"head"`, `"body"`, `"right_arm"/"left_arm"`, `"right_leg"/"left_leg"`) is the list of model parts the garment draws; `visible_parts` filters that list per side by `sig`: sleeves/shirt arms skip a missing arm, are short for a missing hand, full over fitted arms; trousers legs skip a missing leg, 6 px for a peg, 10 px for a missing foot; footwear garments only on legs that have a foot. Underwear arm/leg pieces follow the same dims. No garment is ever drawn on a missing limb. The skip applies in `garment_model` draws (one cuboid per part) in the same bake as the limb sig. Gore mode changes none of this (`Dims` equal in both modes).

### 4. Rules side (not just visuals)
* **Armour protection for a missing part does not count** (the colony sim: no coverage for missing parts): implemented by BP1-wiring's `body_armour::slot_for` (Missing -> None; a Wooden-tier peg leg never counts the Feet slot). BN2 adds the cross-checking tests and the strip rule below; it does not redo that code.
* **A colonist with no legs can't equip boots** (and no leggings): `body_look::can_wear(&Body, Slot) -> bool`: Head always; Chest always; Legs needs >= 1 leg not Missing; Feet needs >= 1 leg with a foot present and non-Wooden (natural, or a Simple+ fitted leg). `Camp::plan_gear` (camp.rs, ~2645) skips a slot when `!can_wear`, so no boots are fetched or equipped. When a leg is lost or fitted with a peg while boots/leggings are worn: new `Camp::strip_unwearable(i, w)` unequips the now-unwearable slot pieces (`World::equip(id, slot, None)`; item goes to cargo and then the stockpile via the existing deposit task). Called after `apply_hits` and after an `Operate` result.
* Clothing logistics (wardrobe wear): APV is merged, so `can_wear` is applied to **garments too**: the apparel planner (`Camp` apparel wear step, AP-player-recipes/AP2 hook) skips legwear and footwear garment kinds for a colonist whose `can_wear(Legs/Feet)` is false, and `strip_unwearable` also takes off worn garments whose coverage is now impossible (trousers on a legless colonist; boots on peg legs); sleeves for a one-armed colonist remain wearable (one sleeve is simply not drawn). Implementer finds the apparel wear call next to `worn_garments`' source (`c.apparel.worn()`); if it is not in `camp.rs::plan_gear`, the hunk goes there and is listed in Owned files.

### 5. Textures and credit
`tools/make_limbs.py` draws `limbs.png` procedurally (exact pixels, palette above, **no AI credits**); no external art. If a Higgsfield pass is later wanted for the *item icons* (cases), the budget and credit text are `specs/ART-part-icons.md`'s (this spec adds nothing to that budget). `NOTICE` needs no new line for `limbs.png`.
**GORE patch:** `make_limbs.py` writes two atlases, `limbs.png` (clean, Gore OFF) and `limbs_gore.png` (Gore ON); the bake cache key and the LRU signature gain the `GoreMode` (<= 64 entries per mode). A unit test scans the **clean** atlas palette: **no red-dominant pixel** (`r > 1.5 g` and `r > 1.5 b` with alpha > 0, except the explicit tan/gold allow list), so nothing can read as blood.

## Data model

```rust
// src/core/body_look.rs (pure, no engine types)
pub const LIMB_SLOTS: [(Kind, Side); 13];
pub enum LimbState { Natural, Missing, Fitted(Tier) }
pub struct LimbSig(pub [LimbState; 13]);
pub fn limb_states(b: &Body) -> LimbSig;
pub struct Dims { pub arm: [Len; 2], pub leg: [Len; 2], pub overlays: Vec<&'static str> } // Len::{Hidden, Px(u8)}
pub fn dims(sig: &LimbSig) -> Dims;
pub fn visible_parts(sig: &LimbSig, worn: &[Slot], covers: &[Coverage]) -> Vec<String>; // "chest.arm_r:hidden|px9|full", ...; `covers` = coverages from Look.garments via kind_of()+coverage(), `worn` = equipment-slot armour from Look.armour
pub const ORGAN_SLOTS: [Kind; 3] = [Kind::Heart, Kind::Stomach, Kind::Spine]; // 2c cues
pub fn can_wear(b: &Body, slot: Slot) -> bool;
pub fn encode(sig) -> Vec<u8>; pub fn decode(&[u8]) -> LimbSig;
```
Overlay part names (stable ids, used by the tests and the model): `shoulder_cap_r|l`, `wrist_cap_r|l`, `wooden_hand_r|l`, `plate_arm_<tier>_r|l`, `hip_cap_r|l`, `ankle_cap_r|l`, `peg_r|l`, `plate_leg_<tier>_r|l`, `eyepatch_r|l`, `eye_<tier>_r|l`, `strap`, `ear_patch_r|l`, `ear_<tier>_r|l`, `jaw_bandage`, `chest_port`, `belly_port`, `spine_strip` (2c); reserved `nose_patch`, `nose_raw`.

## Owned files (exclusive)

* `src/core/body_look.rs` (new), `src/core/tests/body_look_tests.rs` (new, `#[path]` inside body_look.rs); `mod body_look;` line in core/mod.rs added by the integrator
* `src/engine/citizens.rs` (**after APV merged**): `covers` -> `pub(crate)`, the 2c organ cues, `Look.limbs` field, `looks()` fill, `layer()` taking `&LimbSig`, `bake` cache key, new `limb_model`, `armour_model` limb-aware, the hand/meta hide rule, garment draw skip via `visible_parts`; APV owns every other hunk
* `src/core/camp.rs`, **only** `plan_gear` (the can_wear skip, ~2645) and new `strip_unwearable`
* `tools/make_limbs.py` (new), `assets/foundry_settlements/textures/entity/citizen/limbs.png` (generated), the gen test in `src/core/tests/body_look_tests.rs`
* **GORE hunks** (owner of these lines: GORE-setting; BN2 keeps the rest): `Look.wounds`/`Look.blood`/`Look.fresh` and their `looks()` fill; the overlay-id choice via `gore::limb_overlay`; `limbs_gore.png` and `--gore` in `make_limbs.py`.
* `src/engine/citizen_models.json`: **read only** (confirm limb parts have no child job parts; if some do, the hide-limb rule handles them and a test pins which)

## UI

None (visual). Colonist page health line unchanged; the Operations page (BP2) shows the preview of the model in its own render is **not** part of this spec.

## Assets

`limbs.png` only (procedural). Overlay atlas layout is documented as a comment block in `make_limbs.py` (UV per overlay part id); item icons and cases belong to `specs/ART-part-icons.md`.

## Unit tests (`body_look_tests.rs`, VM; no renderer needed)

1. `limb_states_from_body`: natural / missing arm / missing hand / hand fitted wooden / peg / bionic eye / jaw missing; ancestor-missing propagates (missing arm -> hand Missing).
2. `dims_table`: one assert per row of the table in section 2 (Hidden, Px(9), Px(10), Px(6), overlay ids).
3. **Model part list per combination** `parts_table`: for every arm state in {Natural, Missing, HandMissing, WoodenHand, Simple, Bionic, Advanced, Relic} x leg state in {Natural, Missing, FootMissing, Peg, Simple, Bionic, Advanced, Relic} (64 cases), the sorted list of overlay ids and limb lengths equals the table (generated expected values from a compact spec in the test, 64 cases not hand-written one by one).
4. **Per armour slot x missing part** `armour_part_list`: slots {Head, Chest, Legs, Feet} x states {arm missing, hand missing, wooden hand, bionic arm, leg missing, foot missing, peg, bionic leg, eye missing}: chest arm piece hidden/short/full; legs piece hidden/10/6/full; boot hidden/shown; helmet shown; eyepatch present and inflated below the helmet (grow 0.25 < 1.0).
5. **Clothing parts per combination**: shirt/jacket sleeves, trousers, boots garments against the same states.
6. `can_wear`: legless -> no Feet/Legs; one leg -> Legs and Feet ok; one peg + one natural leg -> Feet ok on the natural leg; two pegs -> Feet no; Head/Chest always.
7. `plan_gear_skips_boots_when_legless` (FakeWorld with boots in stock) and `strip_unwearable_removes_boots_after_leg_lost`.
8. `armour_cover_matches_visual`: `body_armour::slot_for(Kind::Leg, Missing)` is None exactly where the model hides the piece.
9. `encode_decode_roundtrip`; `empty_limbs_is_all_natural`; `look_wire_roundtrip`.
10. `lru_cache_bounded`; `held_item_hidden_when_arm_missing`.
11. `limbs_png_exists_64x64`, `every_overlay_uv_inside_atlas`, `no_red_dominant_pixels` (clean `limbs.png` only; `limbs_gore.png` is exempt, see GORE-setting test 10).
13. `organ_cue_parts`: bionic heart/stomach/spine each add exactly their torso cue id, natural/missing organs add none; cues are hidden when a chest garment (`covers(.., TORSO)`) or chest armour is worn and shown on a bare torso; `Dims` unchanged; wire length 16 and a 13-byte (old) vector decodes as natural.
14. `garments_use_look_garments_not_armour`: `visible_parts` is called with the coverages derived from `Look.garments` (a test with `armour` empty and a Shirt garment hides a missing arm's sleeve; with `garments` empty and a chestplate in `armour` the same result comes from the armour path); a grep test that `body_look.rs` never mentions `Look.armour` for clothing; `covers` is `pub(crate)`.
15. `can_wear_garments`: trousers/boots garments are not planned or worn for a legless colonist and are stripped after a leg loss; sleeves stay wearable with one arm.
12. **GORE:** `parts_table_per_mode`: the 64-case arm x leg table of test 3 and the eye/ear/jaw states run for `GoreMode::{On, Off}`; Off equals the section 2 ids, On equals the 2b ids, Fitted lists equal in both, `Dims` equal in both. `armour_part_list_same_in_both_modes` (test 4 run twice, results equal).

## PC test steps (screens; one set of front and back shots each)

1. **Iron-armoured colonist, missing right arm and a peg left leg**: iron helmet, chestplate, leggings, boots; front and back. Expect: no chestplate sleeve on the right, shoulder bandage cap visible, left leg thigh in iron leggings 6 px with a wooden peg below, no boot on it, boot on the right leg.
2. Missing arm (no armour, shirt only): front/back; wooden hand + peg leg; bionic arm + bionic eye (cyan glow); relic arm + eye (white-gold, violet-white glow); missing eye under an iron helmet and without one; missing jaw.
2b. **GORE:** repeat shots 1 and 2 with the option ON (default) and OFF (toggle on Options > Mods, no restart): raw stumps and sockets vs bandages and eyepatch; wound decals and stain on a colonist with 3 injuries.
3. Night (dark) shot to check the emissive lights and the fallback.
4. One close-up of the eyepatch to verify the strap and the helmet layering.

## Dependencies

APV (merged first; owns citizens.rs until then), BP1-wiring (`body_armour.rs`, `Body` in Colonist), BN1-bench-research and BN1-relic (tiers and items), BP2-operations (`Operate` result calls `strip_unwearable`). Renderer emissive support (fallback exists).
