# B-9 raids: MineColonies' night scheduler and size formula, from hostile factions

Rows: FEATURES 39 (threats), 79 (RC3 had no raids). Proposed new row **NEW-B4** "Raids: night-based scheduler, adaptive difficulty, faction raiders".
Research: `specs/research/B-people.md` 5.2 and 5.4.1 (now traced further: `getColonyRaidLevel`, `raidThisNight` and the config defaults were read for this spec). Conventions: `B-1-thoughts.md`. Lead decisions: O8 (MineColonies' night scheduler and raid-size formula with the adaptive 15%/5% rule); raids respect peaceful difficulty.
Source files (`MC/` = `com/minecolonies/`): `MC/core/colony/events/raid/RaidManager.java` (RM), `MC/api/configuration/ServerConfiguration.java` (SC), `MC/api/util/constant/Constants.java` (C), `MC/api/util/constant/ColonyConstants.java` (CC).

## Behaviour

### 1. Raid level of the colony (RM `getColonyRaidLevel`, line 823)
`level = floor( (S) x populationFactor )` with
* per **adult colonist**: `5 + skillSum / 100` (integer division). Foundry has no 20-skill sheet: `skillSum` = sum of the colonist's profession levels x 5 **[Foundry mapping; MC citizens carry a few hundred skill points, Foundry levels are 1-10]**;
* per **building with level > 0**: `5 + (level x level) / 5` (integer division; Foundry building tiers 1-5 as MC's levels);
* per **completed research**: `+3`;
* `populationFactor = min(1, colonists / max colonists)` (max = the camp cap).
Prisoners and guests do not count. `MIN_REQUIRED_RAIDLEVEL = 75` (RM:115): a lower level means no raid ("too small", the night passes and extra delay is cleared).

### 2. Raid size (RM `calculateRaiderAmount`, lines 706-720; `getRaidDifficultyModifier`, 931)
`amount = 1 + min(maxRaiders, floor( (level / 60) x diffMod x (1 + 0.05 x nearbyPlayers) x (0.85 + rand x 0.3) ))`
* `SPAWN_MODIFIER = 60` (RM:81); `INCREASE_PER_PLAYER = 0.05` per non-spectator player near the colony; `rand` uniform 0..1.
* `diffMod = (raidDifficulty / 10 + 0.2) x (configDifficulty / 5) x (worldDifficulty / 2) x spawnCountAdjusted`. `raidDifficulty` runs 1..14, starts at **7** (RM `INITIAL_RAID_DIFFICULTY`, `MIN_RAID_DIFFICULTY` 1, `MAX_RAID_DIFFICULTY` 14); `MIN_DIFFICULTY_MODIFIER = 0.2`; `configDifficulty` default 5 (C `DEFAULT_BARBARIAN_DIFFICULTY`, range 0..10) so its factor is 1; world difficulty id: easy 1 -> 0.5, normal 2 -> 1.0, hard 3 -> 1.5; `spawnCountAdjusted = amount / maxRaiders` when the cap was hit, else 1.
* `maxRaiders`: MC default **80**, MC range 6..400 (SC:174, C:24-25). **Foundry default 24, configurable 6..80 (lead decision: up to MineColonies' default 80, clamped there, not MC's 400)** (config `raids.max_raiders`) **[Foundry choice for TPS; the formula is MC's]**.
* Large raids split: `raidCount = max(1, amount / 20)` spawn points (CC `BIG_HORDE_SIZE = 20`), each gets `ceil(amount / points)`; up to 10 retries for a valid spawn point.

### 3. Schedule (RM `onNightFall`, `raidThisNight`, `determineRaidForNextDay`)
Evaluated once per night fall (`w.is_night()` false -> true edge, checked by the camp tick). State `RaidState { difficulty: u8 = 7, nights_since: u32, extra_days: u32, next: bool, history: Vec<RaidHistory> (cap 8), active: Option<ActiveRaid> }`, saved.
1. If a raid is not active: if `nights_since == 0` (a raid happened last night) apply the **adaptive step** to the last history entry: `lost_pct = lost / max colonists`; `> 0.15` -> `difficulty = max(1, difficulty - floor(lost_pct / 0.15))` and `extra_days = ceil(averageNights x 0.4)`; `< 0.05` -> `difficulty = min(14, difficulty + 1)` (RM `LOST_CITIZEN_DIFF_REDUCE_PCT = 0.15`, `..._INCREASE_PCT = 0.05`, `onNightFall`). Then `nights_since += 1`. If a raid is still active, `nights_since = 0`.
2. If `next` is set: run the raid now (below); on success or "too small" clear `next` and `extra_days`. Else decide for tomorrow: `can_raid && raid_this_night`.
3. `raid_this_night`: false if `nights_since < minNights + extra_days`; true if `nights_since > averageNights + 2`; else true with probability `1 / (averageNights - minNights)`. Config defaults: `averageNights = 14` (SC:176), `minNights = 10` (SC:177). (With defaults the first raid cannot come before night 10 and the chance is 1/4 per night after.)
4. **Lost counting** (RM `onLostCitizen`): during a raid, a lost guard adds 1, any other lost colonist adds 2 to `history.lost` (Foundry: `Work::Guard` colonists = guards). A raid whose losses exceed **50%** of max colonists ends at once (`Done`; raiders retreat via `raid_ai` flee).
5. **can_raid** (RM `canRaid`): `!w.peaceful()` **and** config `raids.enabled` (default true; `/foundry raids on|off`) **and** the camp's leader is online (`w.leader_pos(owner).is_some()`, MC "important colony players present"). Peaceful difficulty therefore never raids (lead decision).

### 4. Spawn points (RM `isValidSpawnPoint`, lines ~745-780)
A spawn point is valid when it is loaded and its 2D distance to every building with level > 0 is at least `35 + extra`, `extra` = guard tower `7 x level`, living (home/barracks/tavern) `4 x level`, town hall `8 x level`, any other `2 x level` (RM `MIN_BUILDING_SPAWN_DIST = 35`). Search: from the camp centre along a random direction in steps of 48 blocks up to 10 steps, requiring loaded ground (MC steps 16 x 3 per try); keep the first valid after 3 valid steps or step > 2.
`World::spawn_raid_party(at, &[(entity, n)]) -> Vec<u64>` spawns and returns handles (new method, B-downed adds the same declaration; one definition).

### 5. Composition by faction [Foundry choice; MC uses its own raider mobs]
The raid's faction is a random **hostile** faction (B-2; pirates always qualify; the rough union when it is hostile), weighted pirates 3 : rough union 1.
| Faction | Entities |
|---|---|
| Pirates | pillager 60%, vindicator 30%, evoker 10% (evokers only when `amount >= 10`) |
| Rough union | vindicator 60%, pillager 40% |
`prison::Kind::of_entity` already maps them, so downed ones are capturable (B-3) and their `Capture.faction` is the raid's faction.
Raid group: `raid_ai::register` (B-downed) with the handles, so flee, kidnap and loot apply. Forced raid for tests: `/foundry raid [amount]` ignores `can_raid` apart from peaceful, spawns once.

### 6. Safeguards
Peaceful = none; the first raid never before night 10 and level 75; `raids.enabled` toggle; `max_raiders` cap; spawns only in loaded chunks; raiders that wander 200+ blocks away or stay 1 in-game day after the raid ended despawn (`RaiderConstants.TICKS_TO_DESPAWN` is MC's analogue).

### 7. Not built
Ship raids (pirate/Norsemen ships), drowned pirates, desert/jungle/taiga raid mobs, `spies`. The colony sim's raid points and storyteller cycles are not used (O8).

## Data model
`Camp.raids: RaidState` (`#[serde(default)]`); `ActiveRaid { faction, amount, group: u32, started, lost }`; `RaidHistory { amount, at, lost }`; config `Rules.raids: { enabled, max_raiders, average_nights, min_nights, difficulty_factor }` (in the camp rules, `CFG-rules.md` owns `Rules`: **this lane adds its own fields through a `RaidRules` sub-struct inside `raids.rs` that `Rules` embeds; the one-line embed is an integrator hook**).

## UI / menus
Chat: "Raiders approach from the %s!" at spawn, "The raid is over" at the end. `/foundry raids [on|off]`, `/foundry raid [amount]`, `/foundry raids status` (level, difficulty, nights since, next) as integrator hooks in `engine/commands.rs`. Guide page entry (existing guide pages file, integrator).

## Owned files (exclusive)
- `src/core/raids.rs` (new), `src/core/tests/raids_tests.rs` (new)
- Integrator hooks: `mod.rs` (`pub mod raids;`, `World::spawn_raid_party`, `World::difficulty`), `tests.rs`, `camp.rs` (`raids` field, `raids::tick` call, lost-colonist notification), `engine/world.rs` (the two methods), `engine/commands.rs`, `CFG-rules` embed, lang.

## Unit tests (`raids_tests.rs`, seeded RNG, mock world)
1. `raid_level_formula`: 8 adult colonists with skill sums 0 and 4 buildings level 1/2/3/5 and 5 research -> `8x5 + (5+0)+(5+0)+(5+1)+(5+5) ... + 15` exactly, times `populationFactor`.
2. `below_75_is_too_small`: level 74 no raid, 75 raid.
3. `amount_formula`: level 120, diffMod 1, no players, rand 0 -> `1 + floor(2 x 0.85)` = 2; rand 1 -> `1 + floor(2 x 1.15)` = 3; easy halves, hard x1.5; each extra player +5%; cap respected and `spawnCountAdjusted` > 1 when capped.
4. `adaptive_step`: lost 20% -> difficulty 7 -> 6 and `extra_days = 6`; lost 40% -> 7 - 2 = 5; lost 3% -> 8; clamped at 1 and 14.
5. `raid_this_night`: nights 9 false; 10 with p 0.25 (seeded 10 000 samples near a quarter); 17 true.
6. `peaceful_never_raids`; `leader_offline_never_raids`; `toggle_off_never_raids`.
7. `lost_counting`: guard 1, other 2; > 50% ends the raid.
8. `spawn_point_distance`: a town hall level 2 forbids points within 35 + 16; a guard tower level 3 within 35 + 21.
9. `faction_composition`: pirates never vindicator-only; evokers only at amount >= 10; the rough union only when hostile.
10. `big_raid_splits_at_20`: amount 45 -> 2 points of 23.
11. `state_round_trip_and_old_save`.

## PC test step (mode `raids`, step P9; D1-D4 of B-downed use it)
Easy difficulty: `/foundry raids status` prints level and difficulty 7; `/foundry raid 4` spawns 4 pillagers at >= 35 blocks; guards fight; difficulty drops or rises at the next night by the 15%/5% rule (fast-forward two nights). Switch to peaceful: `/foundry raid` refuses ("peaceful"). Check TPS stays 20 with 24 raiders (`evidence/raids-p9.log`).

## Dependencies
B-2 (hostile factions), B-downed (raid groups: `raid_ai` first). Existing `World::spawn_raiders` stays for the refugee event until B-8 moves it.
