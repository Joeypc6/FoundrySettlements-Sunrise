# B-8 events: wanderer window, factions on guests, Tavern the MineColonies way

Rows: FEATURES 79 (RC3). Proposed new row **NEW-B3** "Events: wanderer accept/reject window, guest factions, MineColonies Tavern visitors".
Research: `specs/research/B-people.md` 5.1, 5.3, 4.2 and 5.4 items 3 and 5. Conventions: `B-1-thoughts.md`. Lead decisions: O7 (adopt MineColonies' Tavern model, keep "stay a day, join free" as the alternative), O9 (take the doc's recommendation: 24 h window for 1:1), raids are B-9.

## Behaviour

### 1. Wanderer: answer window (colony-sim wiki "Events")
* The colony sim: a wanderer forces their way in; **24 hours** to accept or reject; rejecting carries the same penalty as banishing a colonist. Foundry: `ANSWER_WITHIN = DAY` (24 000 ticks, 24 Foundry hours) replaces `STAY_MAX = 3 days` for `Role::Wanderer`. The wanderer's chat line names the deadline.
* **Accept** (existing `join_guest`). **Reject** (new `events::reject_guest(uuid)`, reached by `/foundry reject <name>` or a button on the welcome menu): the wanderer leaves and every colonist gets "Colonist banished" **-3 raw, 6 days, stack 5, mult 0.75** (colony-sim wiki "Thoughts": "Colonist banished -3, 6 d"; the Events page says rejecting equals banishing). Letting the 24 h pass unanswered: the wanderer leaves with no thought **[unsourced: the wiki does not say what silence costs]**.
* Wanderers carry no faction.

### 2. Guests carry a faction
`Guest.faction: Option<u8>` (`#[serde(default)]`): visitors, refugees, crash survivors and caravan hirelings come from a **non-hostile** faction (B-2, equal weight); refugees' pursuers are the pirates or the rough union. B-3's `Capture.faction` and B-downed's ransom use this.
* **Kill an allied visitor:** `guest_lost` of a guest whose faction is `Ally` -> `factions.change(f, -5)` (Factions page). Other guests: no goodwill change **[the wiki number is for allied visitors only]**. The mood thought "Traveler died" is B-4.
* **Return a rescued member healthy:** a crash survivor or refugee who has been healed (`Rescue::Resting` done, health >= the heal threshold) and then **sent away** instead of joining (new `events::send_home(uuid)`, reached by `/foundry survivor release` or a menu button) -> `factions.change(f, +16)` (Factions page "Return a rescued member healthy +16"). Joining keeps the old behaviour.
* **Arrest** of a guest is B-3 (goodwill <= -76, "Traveler arrested").

### 3. Refugee pursuers register as a raid group
`begin_event(Kind::Refugee)` calls `spawn_raiders` (existing) and then `raid_ai::register` (B-downed) with the pursuers' handles: the 40-70% flee rule applies to them too. Needs `World::spawn_raid_party` returning handles (B-9); until it exists, `spawn_raiders` is unchanged and nothing registers.

### 4. Tavern visitors the MineColonies way (O7; `MC/core/colony/buildings/modules/TavernBuildingModule.java`, `MC/core/datalistener/RecruitmentItemsListener.java`)
* **Cap:** a Tavern holds at most `3 x level` visitors at once (MC `externalCitizens.size() < 3 * building.getBuildingLevel()`).
* **Spawn delay:** `noVisitorTime = rand(0..3000) + (6000 / level) x citizens / maxCitizens` ticks; it counts down 500 per Tavern pass (MC `noVisitorTime -= 500`). Foundry: `citizens` = colonists, `maxCitizens` = the camp cap; spawn only with the tavern open and a free spot (`Camp::tavern_spot`).
* **Recruit cost:** each visitor has a cost item stack: `limit = 3 x level + 1`; `rarity = trunc(gauss(limit/2, 2))` clamped to 1..limit-1; pick a random cost at that rarity (`RECRUIT_COSTS` table of 9 rarities of emerald-priced items: rarity 1 = 1-2 bread/wheat, ... rarity 9 = diamond blocks **[Foundry choice for the item table; MC loads it from data packs]**); the count gets +0..2. A visitor joins when the player pays (`/foundry hire` or the hire button) **or** after a one-day stay (`TAVERN_STAY`, existing free alternative, Foundry's own).
* **Story:** each visitor gets one of 10 short lines (`message.foundry_settlements.visitor_story_1..10`, **[Foundry choice]**, MC has `recruitstory1..MAX_STORY`).
* A visitor's skill and level come from `skills(seed)` as today; the Tavern level scales their level cap by `level` (MC: visitor skill bounded by building level) **[proposed]**.
* Replaces the single visitor with a 4-day cooldown: `Kind::Visitor` no longer uses `cooldown()`; the Tavern module spawns them. Without a Tavern no visitors come (as today).

### 5. Not changed here
Events stay four kinds (wanderer, refugee, crash, visitor); raids on the colony are B-9. Quests (bandit camps, +8 goodwill, 2000-3000 silver), manhunter packs, mass insanity and infestations are not built (research B 5.4 items 2, 4). The wiki's Quests numbers are not read **[unsourced]**.

### 6. Hook for kidnapping
`Role::Kidnapped { record: u32 }` (a captive held for rescue; index into `Camp.kidnapped`). The guest stays downed/frozen until its guards are dead, is carried like a survivor, and is restored as the original colonist (`B-downed.md` section 3). Added by this lane because `Role` is in `events.rs`.

## Data model
`Guest.faction: Option<u8>`, `Guest.deadline`; `Role::Kidnapped`. Reject and send-home are plain `events.rs` functions (not `Act` variants: `Act` lives in `traders.rs`, which B-6 owns). `TavernState { visitors: Vec<u128>, no_visitor_time: u32 }` saved in `EventState` (`#[serde(default)]`).

## UI / menus
Welcome menu for a wanderer gets "Accept" and "Reject" with the remaining hours; survivors get "Send home" next to hire/capture. Lang keys `message.foundry_settlements.wanderer_deadline`, `.wanderer_rejected`, `.sent_home`, `.visitor_story_1..10`, German by generator. Buttons are screen hooks (integrator, `screens.rs`).

## Owned files (exclusive)
- `src/core/events.rs`, `src/core/tests/events_tests.rs` (**created by B-6** with the event tests moved from `trade_tests.rs`; B-8 owns it afterwards and updates assertions for the changed constants)
- Integrator hooks: `camp.rs` (tavern tick call, `Guest` faction on spawn), `engine/commands.rs` (`reject`, `survivor release`), `screens.rs` (welcome menu buttons), lang.

## Unit tests (`events_tests.rs`)
1. `wanderer_answer_window_is_24_hours`; unanswered leaves silently; reject leaves and adds "Colonist banished" -3 x2 for 6 days to every colonist.
2. `guest_has_a_non_hostile_faction`.
3. `killing_allied_visitor_costs_five`; a neutral visitor costs nothing.
4. `send_home_healed_gives_sixteen`; joining gives nothing.
5. `tavern_cap_is_three_per_level`: level 2 -> 6 visitors, no 7th.
6. `tavern_delay_formula`: seeded `rand` fixed, level 1, 8/24 colonists -> `0..3000 + 6000 x 8/24`; level 3 halves the second term... (pins MC's integer maths).
7. `recruit_cost_rarity`: 10 000 seeded samples at level 1 (limit 4) stay in 1..3; level 3 (limit 10) mean near 5; counts +0..2.
8. `visitor_joins_when_paid_or_after_a_day`.
9. `refugee_pursuers_register_a_raid_group` (with the B-downed mock).
10. `kidnapped_guest_restores_record` (with B-downed).
11. `old_save_loads`.

## PC test step (mode `events`, step P8)
`/foundry event wanderer`: the chat shows "24 hours"; accept one, reject another (`-6 mood` appears in every sheet as -6, i.e. -3 raw x2, for 6 days). Tavern level 1: visitors arrive up to 3; `/foundry hire` pays the cost item; a visitor staying a day joins free (`evidence/events-p8.png`).

## Dependencies
B-2 (factions), B-4 (thought defs "Colonist banished", "Traveler died"), B-6 (creates `events_tests.rs`), B-downed (raid group, kidnapped), B-9 (`spawn_raid_party`).
