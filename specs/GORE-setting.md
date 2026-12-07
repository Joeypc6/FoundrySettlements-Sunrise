# GORE-setting: a client-side "Gore" visual option (default ON)

Rows: new proposal **NEW-GORE** (below; the lead numbers it after the B-corpses extension rows 125+). Written 2026-12-06 against main `776abf12`.
Requirement (user): a GORE setting, client-side, on the mod's settings screen, **default ON**. **Gameplay is identical in both modes; only visuals change.**
Supersedes the "no gore, no blood" lead decision of BN2-model (2026-12-06): that decision is now exactly the **OFF** mode. **Patched 2026-12-06 (owner):** part item icons are mode-dependent: gore ON = vanilla-style raw part silhouettes, OFF = the sealed clean cases (`specs/ART-part-icons.md`, selected by the `foundry_settlements:gore` item-model property).
B-corpses.md is edited by another writer who has the gore instructions; this spec only gives that writer the shared interface (`gore.rs`, section 4) and does not edit the file.

## 1. The two modes

| Visual | ON (default) | OFF (today's clean look) |
|---|---|---|
| Hit on a Sim or hostile humanlike | blood particles (red dust burst, size by damage) | none (the vanilla hurt flash only) |
| Bleeding downed Sim | drip particles every 20 ticks per bleeding wound; a blood pool/trail of `foundry_settlements:blood` decals on the ground | none; the same decal blocks (they are gameplay, section 3) look like a grey-brown dirt smudge |
| Wounds on the citizen model | wound decals on the skin layer per injury (cut/bite/burn/bruise, up to 6 visible), a dark blood stain that grows with `blood` loss | none |
| Missing limb | **raw stump**: flesh-red cap with a darker blood rim and a bone-white dot, a few drip particles for the first day | **bandaged stump cap** (BN2 table, unchanged) |
| Missing eye / ear / jaw | dark red empty socket (eye), torn ear patch, open red jaw wound | eyepatch + strap, cream ear patch, jaw bandage (BN2 table, unchanged) |
| Fitted prosthetic/bionic/relic | unchanged in both modes (clean machined parts; **no blood at the join**, speccer choice) | unchanged |
| Butchering, corpse processing (butcher table, B-corpses) | raw meat chunks and bone on the table model, dark red dust and `minecraft:item` meat-chip particles while working | a clean chop poof (`minecraft:poof`) and no chunks on the table |
| Corpse (lying) | blood pool beneath, **rot stages**: fresh, bloated greenish, rotting (green-brown tint, flies/`minecraft:smoke` greenish dust), desiccated skeleton | shown plainly: the lying model with a plain cloth sheet over it at every stage; no tint, no flies, no skeleton (stage still visible only in Jade text and the mood line) |
| Part item icons (29 body parts and bionics) | raw part silhouettes in vanilla item style (steel for bionics) | clean sealed cases (`_clean` set); peg leg and wooden hand identical in both |
| Hut/UI icons | unchanged | unchanged |

Not gore in either mode, unchanged: MB2 break visuals (section 5), red eyes of berserk/rage, fire, smoke.

## 2. Storage (client-side) and reading it

Verified in the SDK copy at `ironfurnaces-fork/.sunrise/sdk/api/crates/sunrise-mod-vocab/src` (the pinned dev base; re-check against Foundry's own `.sunrise` at implementation):
* `content/mod_settings.rs`: `Registrar::register_setting(SettingSpec)` (`parts/settings.rs`) with `SettingKind::Toggle { default: bool }`. The game draws the row on **Options > Mods** (this is "the mod's settings screen") and keeps the value on the player's side.
* `host/config.rs`: `ConfigClientHost::setting_bool(key) -> Option<bool>` reads it typed on the client.
* `hooks/setting_changed.rs`: `setting_changed(mod_id, key)` client hook fires after a change (rebuild caches).

Plan:
* Register in the mod's `register`: `SettingSpec { key: "gore", label: "setting.foundry_settlements.gore" ("Gore"), tooltip: Some("setting.foundry_settlements.gore.tip" "Show blood, wounds, raw stumps and rotting corpses. Gameplay is the same either way."), kind: Toggle { default: true } }`. Lang en + de (generator).
* `engine/gore_client.rs` (new, client-only): `fn gore(host) -> GoreMode` reads `setting_bool("gore").unwrap_or(true)` and caches it in a client static; the `setting_changed` handler for key `gore` clears the cache, bumps the **model bake epoch** (citizen model cache, section 4) and requests a reload of the swapped textures (section 3).
* The **server never reads it** (multiplayer: each player sees their own mode; `Look`, saves and wire formats are mode-free).
* **Fallback A** (if `register_setting` is missing in the Foundry build): `ConfigFiles` (`exports/config_files.rs`) one text file `config/foundry-settlements-client.txt` with `gore = true`, read at client init and re-read by `/foundry gore on|off` (client command; if the SDK has no client commands, the file is edited by hand and read on world join). **Fallback B**: a per-client mod data file under `native_data_dir` through `ConfigHost::setting(mod_id, key)` (raw string `"true"`/`"false"`). Default ON in all three.

## 3. What the server sends (mode-free) and what the client decides

Principle: the server sends **facts**; the client turns facts into pictures per mode. No wire field says "gore".

* `Look.limbs` (BN2) already carries missing/fitted state. New `Look.wounds: Vec<u8>` (<= 6 entries: `kind << 4 | severity` with kind 0 cut, 1 bite, 2 burn, 3 bruise, severity 1..15) and `Look.blood: u8` (0 full .. 3 critical, from `Body.blood`), and `Look.fresh: bool` (a limb was lost in the last 24000 ticks: drip particles), all derived in `looks()`. Empty = unhurt (old clients, tests). `Look.wounds` is wire data only; it carries no gameplay.
* Particles on hit: the existing hit path (BP1-wiring `World::drain_hits`) already knows `amount`/`kind`; add a **client-side** effect: the engine's hurt hook on the client (if the SDK gives one; otherwise the same broadcast the break fx uses, `World::spawn_fx`) plays `gore::hit_fx(amount, kind)` when `GoreMode::On` and nothing when Off. **Missing API candidate** if no client hurt/entity-event hook exists: the break-fx path (`engine/citizens.rs` near `brk.fx()`) is the fallback: the server sends a one-tick `Look.hurt: u8` pulse and the client plays the burst on the rising edge.
* Blood decals are **real blocks** (RM3-wiring item 6: `blood`, `vomit`, `filth`, cleaned by breaking, beauty -30/-40/-5, `rt.litter`). They are gameplay (beauty, cleaning work) and are placed identically in both modes. Only their appearance differs per client: texture swap on `setting_changed` through `client/dynamic_texture.rs` / the client reload listener (`client_reload.rs`): ON uses `blood.png` (dark red splatter), OFF swaps the sprite with `blood_clean.png` (a grey-brown smudge, same silhouette as `filth.png`). `BlockTintSource` cannot be used: it gets no `Host` and so cannot read the setting. **Missing API candidate:** if a dynamic sprite swap is not possible for block atlas sprites, owner decision (section 9): ship OFF look for all (loses default ON for pools) or add the "client sprite override" API.
* Corpses (B-corpses): gameplay data is unchanged (rot clock, beauty -50, mood -4/-6). The corpse presentation reads `gore::corpse_look(stage, mode) -> CorpseLook` (section 4).

## 4. Pure module `src/core/gore.rs` (new; no engine types; the one place both modes are defined)

```rust
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)] pub enum GoreMode { #[default] On, Off }
pub fn hit_fx(mode: GoreMode, amount: f32, kind: Damage) -> Vec<Fx>;       // Off -> empty
pub fn bleed_fx(mode: GoreMode, bleeding_wounds: usize) -> Vec<Fx>;        // Off -> empty
pub fn limb_overlay(mode: GoreMode, slot: LimbSlot, state: LimbState) -> Vec<&'static str>; // overlay part ids
pub fn wound_overlay(mode: GoreMode, wounds: &[u8], blood: u8) -> Vec<&'static str>;        // Off -> empty
pub fn decal_sprite(mode: GoreMode, id: &str) -> &'static str;             // blood -> blood | blood_clean
pub enum CorpseStage { Fresh, Bloated, Rotting, Desiccated }
pub struct CorpseLook { pub cover: bool, pub tint: Option<[f32;3]>, pub fx: Vec<Fx>, pub skeleton: bool }
pub fn corpse_look(mode: GoreMode, stage: CorpseStage) -> CorpseLook;
pub fn butcher_look(mode: GoreMode) -> ButcherLook { chunks: bool, fx: Vec<Fx> }
```
* `Fx` is `break_visual::Fx` (reused). Particle ids: `minecraft:dust` with tint `[0.55, 0.02, 0.02, 1.0]` (blood), `minecraft:item` of `minecraft:redstone`-coloured chips only if the item particle takes a state; rot flies `minecraft:smoke`/`minecraft:dust` `[0.35, 0.45, 0.15, 0.8]`. Counts: `hit_fx` = `clamp(amount / 2, 3, 14)` dust, `bleed_fx` = 1 drip per wound every 20 ticks, max 4. Foundry choices (no wiki source).
* Overlay ids are the BN2 stable ids with a `_raw` suffix in ON (`shoulder_cap_r` -> `stump_raw_arm_r`, `wrist_cap_*` -> `stump_raw_wrist_*`, `hip_cap_*` -> `stump_raw_leg_*`, `ankle_cap_*` -> `stump_raw_ankle_*`, `eyepatch_*` -> `socket_raw_*`, `ear_patch_*` -> `ear_raw_*`, `jaw_bandage` -> `jaw_raw`, `strap` omitted in ON); wounds `wound_cut_<n>`, `wound_bite_<n>`, `wound_burn_<n>`, `wound_bruise_<n>`, `stain_<0..3>`.
* **Rule: limb/part *lengths* (`Dims`) are identical in both modes** (a stump is the same size, only its cap texture differs), so hit boxes, armour fit and BN2's armour rules do not change.

## 5. The MB2 break visuals: not gory (checked)

`src/core/break_visual.rs`: `fx()` uses `cloud`, `falling_water`, `angry_villager`, `flame`, `large_smoke`, `dust` (grey), `smoke`; `red_eyes()` for Berserk/Rage; poses only. No blood, flesh or wound. **No change, no mode gate.** Test `break_fx_has_no_blood_particle` pins this: no `Fx.tint` in `BreakVisual::ALL` has `r > 1.5 g && r > 1.5 b` (the red-eyes flag is not a particle). Berserk/rage red eyes stay in both modes (a mood signal, not gore; owner may disagree: decision 3).

## Owned files (exclusive)

* `src/core/gore.rs` (new), `src/core/tests/gore_tests.rs` (new, `#[path]` in gore.rs); `mod gore;` line (integrator).
* `src/engine/gore_client.rs` (new, client-only): setting read/cache, `setting_changed` handler, texture swap, hit/bleed/corpse effects.
* `src/engine/mod.rs`: **only** the `register_setting` call in `register` (marked block) and the `gore_client` handler registration.
* `src/engine/citizens.rs`: **only** the hunks marked GORE: `Look.wounds`, `Look.blood`, their fill in `looks()` (one hunk each), and the overlay-selection call `gore::limb_overlay` in `limb_model`/`bake` where BN2 picks overlay ids (bake cache key gains `GoreMode`). BN2 owns every other hunk of the file (see BN2 patch).
* `tools/make_limbs.py`: **extended** with a `--gore` output `limbs_gore.png` (BN2 owns the script; this adds a function and a second output only). New `tools/make_filth.py` additions: `blood_clean.png` (RM3-wiring owns the script; one function).
* `assets/foundry_settlements/textures/entity/citizen/limbs_gore.png`, `textures/block/blood_clean.png` (generated), lang keys.
* `specs/*`: patches to BN2-model, C-downed-colonists, RM3-wiring, (B-corpses: not touched) made with this spec.

## UI

One toggle on Options > Mods > Foundry Settlements ("Gore", on). No in-game page. The Overview Settings tab (M1) may show "Gore: your client option" read-only; not required.

## Assets

`limbs_gore.png` 64x64 (procedural, palette: flesh `#B4443C`, rim `#6E1414`, bone `#E8E0CC`, stain `#4A0C0C`), `blood_clean.png` 16x16, particle tints only (no new particle assets). No AI art. NOTICE unchanged.

## Unit tests (`gore_tests.rs`, VM, no renderer)

1. `mode_default_is_on`; `setting_missing_reads_on` (`unwrap_or(true)`); `fallback_file_parse` (`gore = false`/`true`/garbage -> On).
2. `hit_fx_on_nonempty_off_empty`: counts per amount (3, 3, 7, 14 cap), Off always `[]`; `bleed_fx` per wound, cap 4.
3. **`limb_overlay_part_list`**: for every `LimbSlot` x state {Missing, Fitted(each tier)} x mode: ON missing -> `stump_raw_*`/`socket_raw_*`, OFF missing -> the BN2 cap/eyepatch ids exactly; Fitted -> identical lists in both modes. 13 slots x states generated from a compact table.
4. **`visual_part_list_per_mode`**: a body with wounds `[cut 3, bite 5, burn 2]`, blood 2: ON -> `wound_cut_3, wound_bite_5, wound_burn_2, stain_2`; OFF -> `[]`; unhurt -> `[]` in both.
5. `dims_equal_in_both_modes`: `body_look::dims(sig)` (lengths and Hidden/Px) does not depend on the mode (gameplay/fit invariant).
6. `decal_sprite_swaps_only_blood`: ON blood -> `blood`, OFF -> `blood_clean`; vomit/filth unchanged.
7. `corpse_look_per_stage`: ON: Fresh blood-pool, Bloated greenish tint, Rotting green fx, Desiccated skeleton; OFF: `cover = true`, `tint = None`, `fx = []`, `skeleton = false` at every stage. `butcher_look` ON has chunks and red dust, OFF poof only.
8. `gameplay_unchanged_by_mode`: run the same `Camp` scenario (hit, bleed, blood decal placed, corpse rotted, butchered) through the camp code and assert equal `rt.litter`, beauty, mood, and item results; the mode is not a parameter of any `Camp` method (compile-level: `GoreMode` appears nowhere under `src/core/camp.rs`, a grep test).
9. `break_fx_has_no_blood_particle`; `part_icon_set_per_mode` (the `foundry_settlements:gore` property returns 1.0 for On and 0.0 for Off; the item definitions of ART-part-icons test 6 pick the gore and `_clean` models; the censored set keeps `no_gore_colours`).
10. `limbs_png_clean_has_no_red_dominant` (BN2 test 11, **applies to `limbs.png` only**); `limbs_gore_png_exists_64x64`, `every_gore_uv_inside_atlas`, `gore_atlas_has_red_in_stump_regions` (flesh pixel present where the ON overlay maps).
11. `look_wire_roundtrip_with_wounds`; `old_look_without_wounds_is_unhurt`.

## PC test steps (both modes, same scenes; screenshots into the evidence folder)

Script: world, day, peaceful off for the test scene (spawn scripted hits), `the PC test script`.
1. Gore ON (default on a fresh profile; verify the Options > Mods row says on): colonist with missing right arm and a missing eye + two cut wounds: front, back, close-up of the stump and socket. Hit it with `/foundry body hit <name> sword 20`: screenshot the particle burst. Downed and bleeding: the pool/trail from the blood decals and the drips.
2. Corpse: place one at each rot stage (`/foundry corpse stage <n>` debug or advance the clock): four screenshots; butcher-table working shot.
3. Flip the option to OFF **without restarting** (`setting_changed`): the same scenes: bandaged stump, eyepatch, no wounds, no particles, grey smudges instead of blood, corpse under a sheet, butcher poof. Pass = the two sets differ exactly as the table in section 1, nothing else.
4. Gameplay probe in both modes: `/foundry rooms` beauty and `rt.litter` count identical; cleaning a decal works in both; Jade lines identical.
5. Multiplayer: two clients with different settings see their own mode on the same colonist (LAN, `game_lan`); server log has no gore field.

## Dependencies

BN2-model (overlay ids, `limbs.png`), BP1-wiring (`drain_hits`, `Body.blood`), C-downed-colonists (downed pose), RM3-wiring (blood/vomit/filth blocks), B-corpses (consumes `gore::corpse_look`/`butcher_look`), MB2 (unchanged). SDK: `register_setting`, `setting_bool`, `setting_changed` (all present in the checked SDK copy); **missing/unconfirmed:** client hurt event for the burst, dynamic block-sprite swap (section 3). The consuming session must confirm each gap before any upload request.

## FEATURES row (proposal)

| # | Area | Feature | Status | Evidence |
|---|---|---|---|---|
| NEW-GORE | Visual | Client-side "Gore" option on Options > Mods, default ON: blood particles/pools, wounds, raw stumps, butchering and rot visuals; OFF = clean bandages, no blood, covered corpses. Gameplay identical; part icons clean in both modes | Todo | |

## Decisions for the owner

1. If block-sprite swapping per client is impossible, ship decals OFF-look-only (pools in ON mode become particles and wound decals only), or request the API? (Recommend: ship without pools first, request the API.)
2. Fitted parts stay clean in ON (no blood at the join): speccer choice; say if you want a blood ring for the first day.
3. Berserk/rage red eyes are not gore (both modes); say if OFF should hide them.
4. Server text (Jade/chat) is identical in both modes ("bleeding", "wound"): lang is resolved on the client but the wording is the same neutral text; say if OFF should soften the wording.
