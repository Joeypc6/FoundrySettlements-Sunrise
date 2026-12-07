# B-downed: downed-or-dead rolls, raider morale and flight, kidnapping, rescue, corpse events

Rows (proposals, integrator numbers them): **NEW-B7** "Downed or dead is a percentage roll (population intent, difficulty, weapon tier)"; **NEW-B8** "Raiders flee at 40-70% losses or after 10-15 h"; **NEW-B9** "Kidnapping of downed colonists, ransom or rescue"; **NEW-B10** "Downed hostile shown: frozen, lying, Jade 'Downed'"; **NEW-B11** "Death events for the corpse spec". Touches existing rows 54 (capture), 79 (events), 39 (threats).
Research: `specs/research/B-people.md` 1 and 5; wiki pages read 2026-12-06 (cited per number). Conventions (scale, time, sources, integrator hooks): `B-1-thoughts.md`. Colonist side (downed from body capacities, rescue to a bed, lying pose, citizen screen): **`C-downed-colonists.md`**, not repeated here; this lane supplies the roll its section 2 calls and the kidnapping its section 2 declares (`Camp::colonist_taken`).
Corpses and graves belong to another spec writer; this lane only emits `CorpseEvent`s (section 6).

## 1. The downed-or-dead roll (the colony sim numbers first, [proposed] where the colony sim has none)

**When a roll happens.** **Every non-colonist humanlike** that a hit batch has just downed (raiders, and also neutral/allied guests, traders, visitors, refugees, wanderers and prisoners: everything `prison::Kind::of_entity` maps, except roster colonists) rolls once, at the moment it is first seen downed (`prison::is_downed`: health <= 1/3, Foundry's threshold for vanilla mobs, **[Foundry choice]**; the colony sim's pain shock is 80% pain, 30% for a Wimp: colony-sim wiki "Pain"; colonists use C's body capacities). **Lead decision (final, user's words): the roll applies to ALL non-colonist humanlikes.** the colony sim's wiki rolls only for enemy pawns; Foundry deliberately goes wider, so a downed guest or prisoner can die from the hit (the killer takes the usual consequences: B-3 `angers_faction` for a neutral/allied member, B-4 thoughts). Source for when: colony-sim wiki "Downed" - enemy pawns can die instead of being downed from pain shock, damage dropping Moving below 15%, heatstroke/hypothermia, toxic buildup and lung rot; downing by blood loss or by an ailment never triggers it. In Foundry only the hit-caused downing rolls; the bleed-out below is separate.

**Chance.** `p_die = clamp(base(pop) x difficulty x weapon_k x damage_k, 0, 1)`:
* `base(pop)` - the colony sim's table "Enemy death on downed chance by PopulationIntent" (colony-sim wiki "Population_intent"): intent -1 -> 0.8667, 0 -> 0.8, 1 -> 0.5657, 2 -> 0.5, 8 -> 0.2632 (smaller colony or a longer time since a colonist joined means more downs, fewer deaths). The intent formula is not published; Foundry maps **effective population** (colonists + 0.5 x prisoners; the half weight is the Difficulty page's "prisoners count as half a colonist") to the same chances by linear interpolation through (3, 0.2632), (5, 0.5), (7, 0.5657), (10, 0.8), (15, 0.8667) and flat outside **[proposed breakpoints; the chances are sourced]**. "Time since last colonist joined" is ignored **[unsourced]**.
* `difficulty` - the Difficulty page's "enemy death on downed" per setting (colony-sim wiki "Difficulty"): Peaceful 50%, Community builder 90%, Adventure story / Strive to survive / Blood and dust / Losing is fun 100%. Read as a **multiplier on the base** (the 100% rows leave the table unchanged) **[interpretation]**. Foundry vanilla difficulty: peaceful: no raids (B-9); easy 0.9, normal 1.0, hard 1.0 **[proposed mapping]**; `World::difficulty()` (B-9 hook).
* `weapon_k` - the colony sim has no weapon-tier term, so this is **[proposed]**: the damage-weighted average tier of the last `HIT_WINDOW = 3` hits (`HitCtx{weapon, amount, kind}` from `World::recent_hits(handle)`; when the engine cannot say, the attacking colonist's equipped weapon, known to the camp, else the player's main hand):

| Tier | Minecraft items [proposed] | k |
|---|---|---|
| Low | bare hands, stick, wooden_*, stone_*, shovels, hoes, snowball | 0.5 |
| Mid | iron_*, golden_*, copper_*, bow | 1.0 |
| High | diamond_*, netherite_*, trident, crossbow, mace (an enchanted weapon counts one tier up) | 1.5 |
* `damage_k` - Blunt 0.5, Burn 0.75, Cut/Stab/Bullet 1.0 **[proposed]**. The colony sim numbers that exist: pain per HP of damage is 0.0125 for cut and 0.01875 for burn (Pain page, "30 cut damage = 37.5% pain"); no blunt figure is published, so blunt is **[unsourced]** and set by the proposal above (it downs by the same health rule and kills less).
* Combined `weapon_k x damage_k` is clamped to [0.25, 1.5]. Examples (normal difficulty): bare fists (Low 0.5, Blunt 0.5, product 0.25) on a raider in a 5-colonist camp: 0.5 x 0.25 = 12.5% die; an iron sword (Mid 1.0, Cut 1.0) at 5 colonists: 50%; a diamond sword (High 1.5, Cut 1.0) at 10 colonists: 0.8 x 1.5 = 1.2, clamped to 100%.
**Constants** `MIN_K 0.25`, `MAX_K 1.5`, `HIT_WINDOW 3`, the breakpoints and the tier lists are `pub const`s so tuning needs no logic change.

**API (matches `C-downed-colonists.md` section 2 exactly):** in the new `src/core/downed_fate.rs`
`pub fn downed_roll(amount: f32, kind: Damage, max_hp_frac: f32, rng: &mut Rng) -> bool` - used when an already-downed **colonist** is hit again: `p = clamp(damage_k(kind) x (amount / 20.0) x (1.0 - max_hp_frac + 0.25), 0, 1)` **[proposed; the colony sim has no number: a downed colonist dies from the hit's own damage, by body rules in theme C; this keeps colonists from dying to a stray scratch]** (`Damage` and `Rng` are the types `body.rs` already has). Richer form for raiders: `pub fn roll_death(ctx: &RollCtx, rng: &mut Rng) -> Fate` with `Fate { Downed, Dies }`, `RollCtx { pop: f32, difficulty: u8, hits: &[HitCtx] }`, and the pure `pub fn p_die(ctx) -> f32` that tests pin. C's stub in `downed.rs` is replaced by `pub use downed_fate::downed_roll;` (a one-line integrator edit, C owns that file).

**On Dies:** `World::kill_creature(handle)` (new method, default false); `CorpseEvent` (section 6); no loot beyond vanilla drops. **On Downed:** the creature is frozen and posed (section 4), `Downed { handle, since, bleed_until }` is recorded in `Camp.rt.downed_hostile` (runtime). The roll is made once per handle (`rolled: HashSet<u64>`, runtime; a reloaded downed raider rolls again on first sight, same chance, accepted).

**Bleed-out.** the colony sim: a downed pawn bleeds out unless tended; blood-loss death never uses the roll (Downed page). Foundry: an untended downed hostile dies `BLEED_OUT = 8000` ticks (8 Foundry hours) after going down **[proposed; the colony sim's time depends on wounds]**; being picked up (capture, `World::capture` removes it) or carried by a fleeing ally stops it. Tending a hostile in place is not built.

**Capture and anger (kept).** Capture of a downed hostile is as in B-3 (`jail_scan`; `sparing`); capturing a downed **neutral or allied** member (visitor, trader, `Kind::Innocent`) sets that faction to <= -76 (B-3 `angers_faction`, Factions page "capture a neutral or allied member"). The death roll DOES apply to them (lead decision: all non-colonist humanlikes); a neutral or allied member that dies from it is a `CorpseKind::Guest` death and the faction penalty above still applies.

## 2. Raider morale and flight (the colony sim rule, colony-sim wiki "Raider" and Events pages)

* **Flee threshold:** human raiders cease the attack and flee once **40% to 70%** of their group is downed or killed; the value is rolled **once per raid group** at spawn, and each group counts only its own downed/killed members (Raider page, read via search 2026-12-06; the Events page adds "or if enough damage to your colony has been done" with **no number [unsourced]**).
* **Flee timer:** human raiders also flee after attacking for about **10 to 15 hours** (Raider page). Hours are the colony sim in-game hours; one Foundry hour is 1000 ticks, so `FLEE_AFTER = 10_000..15_000` ticks, rolled per group.
* **Group:** `RaidGroup { id, faction: u8, members: Vec<u64 handles>, start_len, flee_at: f32 (0.40..0.70), flee_after: u64, started: u64, fleeing: bool, loot: Vec<(String,u32)> }` saved in `Camp.raid_ai` (handles are runtime: on load, members are re-resolved from `rt.threats` by proximity and kind; a group with no live member is dropped).
* `RaidAi::register(w, group_id, faction, handles, now, seed)` is called by B-9 after a raid spawn and by B-8 for the refugee's pursuers (they are a group too, flee threshold applies).
* **Trigger:** `lost = downed + dead` among `members`; `lost / start_len >= flee_at` or `now - started >= flee_after` sets `fleeing`. Pure fn `flee_now(group, downed, dead, now) -> bool` (pinned by tests).
* **Fleeing behaviour (per raider, each AI tick every 20 ticks):**
  1. If a downed ally of the group lies within 12 blocks and the raider is not carrying one: pick it up (the ally is removed with `World::despawn`, kept in `carrying`; if the carrier dies first the ally is lost with it **[proposed simplification]**). This is the colony sim's "fleeing raiders carry off their own downed" (Raider page; no number).
  2. Loot: a fleeing raider within 20 blocks of a stockpile container takes up to `LOOT_STACKS = 2` stacks (`World::take_from_container`, existing) **[proposed]**; killed carrying loot it drops it (`World::drop_items`, new, default no-op: the loot is then lost, logged).
  3. Walk to `Camp::edge_spot(w, salt)` (`World::order_goto`, new); within 3 blocks or 160 blocks from the camp: `World::despawn`.
  4. A fleeing raider that is attacked fights back (vanilla AI) until out of reach; the order is re-issued each pass.
* **End:** the group is `Done` when no member is left; `JailEvent`s/captures of its downed members stay valid (B-3).

## 3. Kidnapping a downed colonist (the colony sim: "human enemies may attempt to kidnap downed colonists; when kidnapping they may disengage from combat and attempt to flee the map", Raider page; **no chances or distances published**, so all numbers below are [proposed])

* **Designation.** At `register`, each raider is a kidnapper with `KIDNAP_CHANCE = 0.25` (roll per raider); a kidnapper never carries more than one.
* **Seek.** While not fleeing (or while fleeing, if it is on the way out) a kidnapper looks every 20 ticks for a colonist for whom `Camp::colonist_downed(id)` (C: capacities, fallback health <= 1/3) holds within `KIDNAP_SEEK = 40` blocks of it and with **no non-downed colonist or guard within 6 blocks** of the target (defenders protect their own). It `order_goto`s the target.
* **Pickup.** At <= 2 blocks: `Camp::colonist_taken(id)` (declared by C) removes the colonist entity (like `World::capture`) and stores `Kidnapped { record: Colonist (full saved record), faction, by_kind, since, ransom, state }` in `Camp.kidnapped: Vec<Kidnapped>` (saved). The kidnapper becomes `fleeing` for itself only (`order_goto` the edge, then `despawn`), disengaging from the fight. A thought for the camp: "Colonist lost" (B-4 `on_colonist_lost`) is added **when the window below expires**, not at pickup.
* **Carrier killed before leaving:** the captive falls back at the carrier's position as a downed colonist (`World::restore_colonist(record, pos)`, new; mirrors C's carry/lie), no thought; the death roll for the carrier is the normal one (it is a hostile). Chat "%s was freed".
* **Peaceful / no raids:** nothing happens (B-9 never spawns; kidnappers exist only in raid groups).
* **Prisoners** (wardens' captives) are never kidnapped; guests either.

### The later event: ransom or rescue (window `KIDNAP_WINDOW = 4 days` [proposed])
After `KIDNAP_DEMAND_AFTER = 1 day` the faction's message arrives ("%s's captors offer to sell them back for %s emeralds, or you can find them"). **Lead decision (final): ransom AND rescue site are both offered, the player chooses either**; the rescue camp is placed at the same moment the message arrives and ransom stays payable while the camp stands.
* **Ransom:** `ransom = 60 + 10 x level` emeralds **[proposed]**; `/foundry ransom pay <name>` (and the button on the hall page, integrator hook) takes it from the stockpile (`World::take_from_container`) and `World::restore_colonist(record, edge_spot)` brings the colonist back, healed to the downed threshold and still at 1/3 health; they get "Rescued" +18 raw 30 days (B-4 def, Thoughts page "Rescued"); faction goodwill unchanged.
* **Rescue:** with `rescue_site = true` (default) a camp of `2 + level/4` pillagers of the faction is placed 60-120 blocks from the camp (`World::spawn_raid_party`, B-9) around the captive, who is a `Guest` with `Role::Kidnapped { record: u32 }` (new variant, added by **B-8** in `events.rs`; this lane constructs the `Guest` in `downed_fate.rs`). The captive is downed/frozen until the site's guards are dead or have fled; a colonist then carries them (the existing downed-survivor carry code, `Camp::carry_downed`, C) to the camp, where `Role::Kidnapped` restores the original record (name, skills, bonds) instead of recruiting a stranger, with "Rescued" +18. The guards are a `RaidGroup` (flee rule applies).
* **Expiry:** at `kidnap_window`'s end with neither done: the record is dropped, `on_colonist_lost` thoughts (B-4: Colonist lost -6 6 d x5/0.75; My friend lost -10 20 d; My rival lost +10 10 d) fire; the captive is gone for good.

## 4. Downed visuals (hostiles; colonists are C's section 4)
* A downed hostile is **frozen** (`World::freeze(handle, true)`: no AI, no attack, no movement) and lying (`World::set_downed_pose(handle, true)`, best effort: the engine uses the sleeping/swimming-flat pose where the entity supports it; where not, frozen is the visible state). Both new `World` methods default to no-ops; `Camp.rt.downed_hostile` drives them.
* **Jade/tooltip:** `Camp::downed_lines(handle) -> Vec<Line>`: "Downed", and "Bleeding out in N min" (`bleed_until - now`), via a Jade provider for threats in `engine/jade.rs` (integrator hook) and the hover tooltip; the **citizen screen** shows the same for captured prisoners (they are colonist entities, their line "Downed" while in transit is C's).
* Lang keys `status.foundry_settlements.downed`, `.downed_bleeding` (German by generator).

## 5. Data model
`downed_fate.rs`: `Fate`, `RollCtx`, `HitCtx`, constants, `p_die`, `roll_death`, `downed_roll`, `Kidnapped`, `Downed` (runtime), `CorpseEvent`. `raid_ai.rs`: `RaidGroup`, `RaidAi`, `flee_now`, kidnapper logic. Saved: `Camp.raid_ai: RaidAi`, `Camp.kidnapped: Vec<Kidnapped>` (both `#[serde(default)]`). New `World` methods (each with a no-op default; integrator adds the engine side in `engine/world.rs`): `kill_creature`, `despawn`, `order_goto`, `freeze`, `set_downed_pose`, `recent_hits`, `drop_items`, `restore_colonist`, `difficulty` (B-9 also needs it; one definition).

## 6. Corpse hook (for the separate corpse spec)
Every death path pushes one `CorpseEvent { id: u64, kind: CorpseKind { Colonist, Hostile, Guest, Prisoner, Animal }, name: String, ty: String /*entity type id*/, human: bool, uuid: Option<u128>, pos: Pos, at: u64, faction: Option<u8>, cause: DeathCause { Blood, VitalPart, DownedRoll, BleedOut, Execution, Combat, Other }, wearing: Vec<String>, killer: Option<ColonistId> }` onto `Camp.rt.corpse_events` via `Camp::push_corpse_event`. The corpse spec drains it. Producers: C's `kill_colonist`, this lane (`DownedRoll`, `BleedOut`, hostile killed in combat when `rt.threats` loses a member that was not despawned), B-3 execution, B-8 guest death. The queue is runtime, drained every tick by whoever subscribes; **nothing consumes it in this theme** (a full queue is capped at 64 and the oldest dropped).

## Owned files (exclusive)
- `src/core/downed_fate.rs` (new), `src/core/raid_ai.rs` (new)
- `src/core/tests/downed_fate_tests.rs` (new), `src/core/tests/raid_ai_tests.rs` (new)
- Integrator hooks: `mod.rs` (two `pub mod` lines and the `World` methods above), `tests.rs`, `camp.rs` (`raid_ai`, `kidnapped`, `rt.downed_hostile`, `rt.corpse_events` fields; one `downed_fate::tick` and one `raid_ai::tick` call before `jail_tick`; `colonist_taken` body), `engine/world.rs` (the nine methods), `engine/jade.rs`, `engine/commands.rs` (`/foundry ransom`, `/foundry down <entity>` debug), `downed.rs` (C: `pub use`), `events.rs` (B-8: `Role::Kidnapped`), lang.

## Unit tests
`downed_fate_tests.rs`
1. `base_chance_table`: pop 3/5/7/10/15 -> 0.2632/0.5/0.5657/0.8/0.8667; between points interpolated; flat outside.
2. `difficulty_factor`: easy x0.9, normal x1.0.
3. `weapon_tier_shifts_death`: same pop and damage type: fists < iron sword < diamond sword (k 0.5, 1.0, 1.5); exact `p_die` values pinned; hits averaged by damage over the last 3.
4. `blunt_kills_less_than_sharp`: Blunt 0.5 x vs Cut 1.0 at equal tier.
5. `clamp_extremes`: result never < 0 or > 1; k clamp 0.25..1.5.
6. `roll_is_percentage_not_flat`: 10 000 seeded rolls at p 0.5 land within 2% of half; at p 0.1 near a tenth; never always or never.
7. `blood_loss_and_ailment_never_roll`: a bleed-out down uses `BleedOut`, no roll.
8. `neutral_guest_and_prisoner_roll_too`: a downed guest, trader and prisoner each roll with the same `p_die`; a roster colonist never uses `roll_death` (it uses `downed_roll` on a repeat hit).
9. `downed_roll_signature_matches_c`: compile-level call with `(f32, Damage, f32, &mut Rng)`; a stray scratch (amount 1, fine health) almost never kills; a big blunt/sharp hit at low health kills more often, sharp more than blunt.
10. `bleed_out_after_8000_ticks` unless captured; `capture_stops_timer`.
11. `corpse_event_per_death_path` (each path pushes exactly one; queue cap 64).
12. `kidnap_pickup`: a kidnapper reaches a downed colonist with no defender within 6 blocks -> `colonist_taken` called, `Kidnapped` saved, kidnapper flees; with a defender within 6 blocks it does not pick up.
13. `carrier_killed_frees_captive`.
14. `ransom_restores_colonist` (cost 60+10 x level, thoughts "Rescued" +18 x2 for 30 days); `expiry_after_window_loses_them` (Colonist lost thoughts for all, friend/rival variants by standing).
15. `old_save_loads`.
`raid_ai_tests.rs`
16. `flee_threshold_in_range`: every seeded group rolls 0.40..=0.70 and 10 000..=15 000 ticks.
17. `flee_on_losses`: 10 raiders, threshold 0.5: 4 lost -> not fleeing, 5 lost -> fleeing (downed and dead both count); a second group's losses do not count.
18. `flee_on_timer`: at `flee_after` even with no losses.
19. `fleeing_picks_up_own_downed_within_12` and `loots_up_to_two_stacks` and `despawns_at_edge`.
20. `group_dropped_when_empty`; `save_round_trip`.

## PC test steps (the PC test script, mode `raids`; steps D1-D4; B-9's `/foundry raid` and C's downed colonists must have landed)
* **D1 down and capture:** `/foundry down` a pillager to a third health with a bare-hands attack: roll shown in `/foundry mind`-style debug log ("death roll 0.13 -> downed"); it lies frozen, Jade says "Downed - bleeding out in 8 min"; a colonist carries it to a cell (`evidence/raids-d1.png`). Repeat 10 times with a diamond sword in a 10-colonist camp: most die (log counts).
* **D2 flee after losses:** `/foundry raid 10`: kill or down raiders until the group's threshold (logged, e.g. 0.55): the rest walk to the edge and vanish, one carries a downed ally, a screenshot of the flee (`raids-d2.png`).
* **D3 kidnap:** `/foundry raid 8` with one kidnapper forced (`/foundry raid kidnap`): leave a colonist downed (C) with no one near: a raider picks them up and walks off; the roster loses them; the ransom message arrives after a day (fast-forward); `/foundry ransom pay` returns them (`raids-d3.png`).
* **D4 rescue site:** one day after the kidnapping (the message arrives) a camp of pillagers with the captive appears; clear it, carry the captive home: the original colonist (same name) is back with "Rescued" in the info sheet.

## Dependencies
B-1 (thoughts), B-2 (faction for goodwill/ransom), B-3 (capture, `sparing`, prisoner kinds), B-4 (lost/rescued defs), B-8 (`Role::Kidnapped`), B-9 (raid groups register here; `difficulty`, `spawn_raid_party`), C-downed-colonists (colonist downed, `colonist_taken` declaration, lying pose). Order: this lane's pure files first (before B-9), the wiring after B-8 and B-9.
