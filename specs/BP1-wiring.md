# BP1-wiring: the Body drives colonist health, work, movement and death

Rows: FEATURES 62 (BP1). Research: `specs/research/C-body.md` sections 1, 3 (BP1). Written 2026-12-06 against main 4f366eb.
Status: `src/core/body.rs` is a complete, tested pure model; nothing outside `core` calls it. This spec wires it in and aligns its numbers to the colony sim.

**Merge order for the whole body theme (mandatory, files collide otherwise):**
`BP1-wiring` -> `RC4-medical` -> `C-downed-colonists` -> `BP1-infection` -> `BP2-operations` -> `BN1-bench-research` -> `BN1-relic`; `BN2-model` after the apparel-visuals lane (APV) has merged.
`ILL-illness-stub` is docs only. `ART-part-icons` (separate spec) is independent.

## Lead decisions applied (2026-12-06)

* **lead decision 2026-12-06 D1:** engine damage events map to `Body::damage` by damage type; the entity's health = `body.health_fraction() x max health`.
* **lead decision 2026-12-06 D2:** the colony sim wound infection now (BP1-infection); MineColonies illness is a later stub (ILL-illness-stub).
* **lead decision 2026-12-06 D7:** part items carry hp and age in an item data component (BP2-operations defines it).
* **lead decision 2026-12-06:** where Foundry's numbers differ from the colony sim, ALIGN to the colony sim (table below).

## Behaviour

### 1. Storage
`Colonist` (camp.rs:258) gets `#[serde(default)] pub body: body::Body` and `#[serde(default = "...")] pub body_rng: body::Rng` (seeded from `uuid as u64 ^ 0x5eed` when the colonist is created or when the field is default). Old saves: `Body::default()` is a healthy body. Prisoners are colonists, so they carry bodies too. `Body`, `Part`, `Injury` are already `Serialize/Deserialize`; save size grows ~2 KB per colonist (accepted).

### 2. Damage in (D1)
New core trait method `World::drain_hits(&mut self, id: ColonistId) -> Vec<Hit>` (default body `Vec::new()`), `pub struct Hit { pub raw: f32, pub fin: f32, pub source: String, pub weapon: Option<String> }`:
`raw` = damage before armour, `fin` = vanilla damage after armour (what the entity would lose), `source` = vanilla damage-type id (`minecraft:mob_attack`), `weapon` = attacker's main-hand item id if any.
Engine: implemented from the entity hurt event (a Sunrise hook, to be listed in MISSING-APIS.md by the integrator if absent). **Fallback until the hook exists:** poll every 20 ticks, `fin` = drop in entity health since the last poll, `raw = fin`, `source = "minecraft:generic"`. Both paths feed the same function.

`Camp::apply_hits(i, hits)`: for each hit
1. `kind = body::damage_kind(&hit.source, hit.weapon.as_deref())` (table below).
2. Per-part armour: `idx = body.pick(rng, kind)`, then the landing part after walking up from missing parts (the loop at the top of `Body::hurt`); `slot = body_armour::slot_for(part.kind, &part.state)` -> `Option<Slot>`; amount = `body_armour::reduce(hit.raw, armour[slot])` where `armour: [(points, toughness); 4]` comes from `World::armour(id)` (sum of worn piece defence and toughness per slot) and `reduce` is Minecraft's own formula `raw x (1 - clamp(max(p/5, p - raw/(2 + t/4)), 0, 20)/25)`; `slot_for` = None (no protection) when the landing part is Missing. If the engine cannot give `armour(id)`, use `hit.fin` unchanged (no per-part armour) - the unit tests cover both.
3. `body.hurt(idx, amount x DAMAGE_SCALE, kind)`.
4. Death is **not** the entity reaching 0: colonists go **downed** first (`C-downed-colonists.md`); only blood loss, a destroyed vital part or the downed roll kill (that spec owns `kill_colonist` and the entity death protection). After all hits: `World::set_health(id, body.health_fraction() x max)`; if `body.death()` is Some: `World::kill(id, cause_line)` (new, default Err) and the death message uses `Death::name()` ("died of heart failure").

`DAMAGE_SCALE = 3.0` (speccer choice): vanilla 20 HP -> 60 body load = zero (`LOAD_FOR_ZERO = 60`, was 120 in `health_fraction`), so a 6-damage iron-sword hit = 18 body HP (the colony sim melee 8-15). The old denominator 120 is replaced; `health_fraction` tests are updated.

**Damage-type table** (`body::damage_kind`, speccer choice, all ids are vanilla damage types):

| source | Damage |
|---|---|
| `mob_attack`, `player_attack`, `mob_attack_no_aggro`: weapon axe/sword | Cut |
| same, weapon pickaxe/trident/spear/shovel | Stab |
| same, no weapon or any other item (fists, claws of zombies and skeletons) | Blunt |
| `arrow`, `trident`, `thrown`, `spit`, `mob_projectile`, `fireball`(impact part) | Stab |
| `in_fire`, `on_fire`, `lava`, `hot_floor`, `lightning_bolt`, `fireball`/`unattributed_fireball`(burn part), `campfire` | Burn |
| `explosion`, `player_explosion`, `fall`, `fly_into_wall`, `falling_block`, `falling_anvil`, `cactus`, `sweet_berry_bush`, `thorns`, `stalagmite`, `cramming` | Blunt |
| animal bites (`mob_attack` whose attacker type is wolf, spider, cave_spider, fox, polar_bear, bee...) | Bite (new variant, infection 30%, bleeds like Cut) |
| `drown`, `starve`, `freeze`, `magic`, `wither`, `dragon_breath`, `indirect_magic`, `sonic_boom` | Blunt, but `Body::damage_diffuse` (spread over `pick`ed parts in 3 pieces; no bleeding) |
| `generic_kill`, `out_of_world`, `outside_border` | not a wound: instant death (`Death::Other`) |

Bleeding multiplier (the colony sim): `Kind::bleed_mult()`: Heart 5.0, others 1.0 (no neck in Foundry's 18 kinds).

### 3. Health out
`Camp::social` (camp.rs ~2166): `c.health = Some((frac x max, max))` where `frac = c.body.health_fraction()`; `people::mood(.., frac, ..)` already takes the pair. `Work::plan_doctoring` (work.rs:335) tests `body.needing_tend()` non-empty OR `health_fraction < INJURED` (RC4-medical owns that edit).

### 4. Time
`Camp::tick` calls `body.tick(rng, hours, rest)` once per game hour (every 1000 ticks, per colonist; use an accumulator `body_hours: f32` in the camp, serde skip). `rest: Rest` (replaces the f32): `Active 0`, `Ground 4`, `Bed 8`, `Hospital 14` (HP per day, the colony sim).

### 5. Capacities
* `Camp::step` multiplies job progress by `body.work_speed_for(class)`; class by `Work`: Doctor, Smith, Cook, Tailor, Craft, Art, Research = Careful; Haul, Mine, Lumber = Hauling; others = General.
* `is_downed()` (consciousness < 0.3): drops its task, is carried to a bed by the existing downed-survivor code (`events.rs:500`, generalised: `Camp::rescue_downed(i)` is added in camp.rs near `plan_sickbed`).
* Walk speed: `World::set_move_speed(id, move_speed_factor())` each social pass (needs an attribute hook, MISSING-APIS entry; absent = no walk change, work speed still applies).

### 6. The colony sim alignment (every change, all in body.rs unless noted)

| # | Topic | Foundry before | the colony sim (source) | Foundry after |
|---|---|---|---|---|
| a | Part HP liver | 50 | 20 (Body parts page) | 20 |
| b | Part HP stomach | 25 | 20 | 20 |
| c | Part HP spine | 20 | 25 | 25 |
| d | Healing | `6 x rest x (0.6 untended / 1+q)` per day | base 8/day; +4 ground, +8 bed, +14 hospital bed; tended +4 at q=0 up to +12 at q=1 (+8 per q) (Injury page; examples 16 / 23.2 / 34 HP per day) | `per_day = 8 + rest_bonus + (if tended {4 + 8 x min(q,1)} else 0)` per injury; check 34.0 for hospital + q=1 |
| e | Tend quality | `(0.3 + 0.07 s) x factor x (0.8..1.2)`, clamp 0.05..1.5 | skill 20% at 0 .. 110% at 10, x medicine potency, random 0.75-1.25, +0.1 hospital bed, +0.07 vitals monitor, self-tend x0.7, clamp to medicine max (none/herbal 0.7, medicine 1.0, glitter 1.3) (Surgery page) | `q = clamp((0.2 + 0.09 s) x potency x rand(0.75..1.25) x (0.7 if self) + bed_bonus, 0.0, medicine.max_q())` |
| f | Medicine potency | none .6, herbal .8, medicine 1, glitter 1.3 | none .3, herbal .6, medicine 1.0, glitter 1.6 | the RW values; new `Medicine::potency()` and `max_q()` (0.7, 0.7, 1.0, 1.3); `factor()` removed (all callers listed: body.rs `tend`, surgery.rs, work.rs) |
| g | Scars | any wound >= 30% of max HP, chance 0.3, scar 0.05 | chance = 2% x clamp((HP lost - 4)/10, 0, 1); none under 5 HP; cap 2% at 14 HP; brain damage always scars; artificial parts never | `scar_chance(original)`; scar effect stays 0.05 efficiency (not on the wiki, unverified); brain: always |
| h | Bleeding | no organ multiplier | heart x5 | `Kind::bleed_mult()` |
| i | Healing needs tending timer | tended is permanent | tending stops bleeding at once; infection needs retend (BP1-infection) | unchanged here |
| j | Pain | `hp x 0.01`, halved when tended | damage x 1.25, shock at 80% | **not changed**: RW constants unverified on the fetched pages (listed so nobody assumes it was aligned) |

Surgery numbers (success formula, mood, floors) are aligned in BP2-operations; efficiencies of prosthetics in BN1-bench-research. Both reference this table's rows e and f.

## Data model

* `Colonist.body`, `Colonist.body_rng` (above); `body::Rest`; `body::Hit`-side types in camp (`Hit` lives in `core/mod.rs` next to `World`); `body::TendCtx { bed_bonus: f32, self_tend: bool }` and the new `Body::tend(rng, part, injury, skill, medicine, ctx)` / `tend_all(rng, skill, medicine, ctx)` signatures (callers: RC4).
* `body::Damage` gets `Bite`; `body::Death` gets `Other`; `Kind::bleed_mult`.
* `World` additions (all with default bodies so `FakeWorld` keeps compiling): `drain_hits`, `armour`, `set_health`, `set_move_speed`, `kill`.
* New `src/core/body_armour.rs`: `slot_for(kind: Kind, state: &State) -> Option<Slot>` (Head/Brain/Eye/Ear/Jaw -> Head; Torso/Heart/Lung/Liver/Kidney/Stomach/Spine/Arm -> Chest; Leg -> Legs; Foot/Toe -> Feet; Hand/Finger -> None; any Missing -> None; a `Fitted` Wooden-tier Leg -> Legs only, never Feet; BN2 adds `can_wear` in its own file), `reduce(raw, (points, toughness)) -> f32`.

## Owned files (exclusive)

* `src/core/body.rs` (first owner; BP1-infection owns the later infection hunks, BP2-operations only the final `pub mod surgery` hunk, see their specs)
* `src/core/body_tests.rs` (all non-surgery tests; BP2 owns the hunks of tests that call `surgery::` or `success_chance`)
* `src/core/body_sheet.rs` (new, first owner), `src/core/screens.rs`: only the one `colonist_page` call hunk
* `src/core/body_armour.rs` (new), `src/core/tests/body_wiring_tests.rs` (new, declared by `#[path]` inside body.rs)
* `src/core/camp.rs`, **only** these items: `struct Colonist` (two fields), `Camp::tick` (hour accumulator), `Camp::social`, new `apply_hits`, new `rescue_downed`, `Camp::step` progress multiplier
* `src/core/mod.rs`, **only** the `pub trait World` block (five methods with defaults) plus `mod body_armour;`
* `src/core/tests.rs` `FakeWorld` (record `drain_hits` queue, `set_health`, `kill`)
* `src/engine/world.rs` (implements the five methods)

Not touched: work.rs / jobs.rs (RC4-medical), surgery (BP2), citizens.rs (BN2), lang JSON by hand (generated).

## UI

Colonist page health line already shows `Health h/m` (screens.rs:208, live). This spec creates `src/core/body_sheet.rs` (`pub fn lines(camp, c) -> Vec<Line>`, with `pain_lines`: "Pain N%", "Consciousness N%") and edits `colonist_page` **once** to append `body_sheet::lines`; RC4, C-downed and BP1-infection each add their own fn and one call line in that file only.

## Assets

None.

## Unit tests (`body_wiring_tests.rs`, VM, `FakeWorld`)

1. `hit_maps_damage_type`: table rows above -> `Damage`.
2. `hit_lowers_health_fraction_and_entity`: 6-dmg Cut hit -> `set_health` called with `frac x max`.
3. `missing_arm_no_armour_credit`: left arm Missing, hit lands on torso via walk-up -> `slot_for` gives Chest for torso, never for the missing arm; `reduce` with 0 points = raw.
4. `capacity_slows_work`: missing leg -> `Careful` factor lower than healthy; downed -> 0.
5. `death_kills_entity`: `Death::Heart` -> `kill` called once with the cause line.
6. Alignment: `healing_hospital_tended_34`, `healing_bed_untended_16`, `healing_bed_tended40_23_2`, `tend_quality_clamped_to_medicine_max`, `scar_chance_is_zero_under_5hp_and_2pct_at_14`, `liver_hp_is_20`.
7. `old_save_loads` (a serialized Colonist without `body`).

## PC test step

Spawn a colonist, `/foundry body hit <name> sword 6` (debug command, engine/commands.rs owned by RC4-medical to add), read the health line drop and the walk speed; give a zombie fight and check the colonist limps after a leg hit. One screenshot of the colonist page.

## Dependencies

None before it. Needs the Sunrise hurt hook (fallback exists), `armour(id)`, attribute hook for walk speed.
