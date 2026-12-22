# KIDNAP: captivity, kinship, the Social tab and getting people back

Spec only (2026-12-07; reviewed, see `KIDNAP.review.md`). Follows `RAIDS.md` section 6 (R6) and `FACTIONS-EVO.md`.
Config follows `CFG-rules.md`. Sunrise pin `814d486`. `[F]` = Foundry choice, no source.

**Gates.** K1-K6 start after RAIDS R6 is merged. K10 also needs RAIDS R1, R2 and R4; K7 needs K10, RAIDS R1 and FACTIONS-EVO S1 (so F1's beliefs).

## 0. Sources and current state

* MineColonies (`<minecolonies-src>`, `MC/` = `src/main/java/com/minecolonies/`, GPL-3.0): kin fields (`MC/core/colony/CitizenData.java:280-295, 803`), births (`MC/core/colony/managers/ReproductionManager.java:90-200`), growing up (`MC/core/entity/ai/minimal/EntityAICitizenChild.java:279-297`), the family window (`resources/assets/minecolonies/gui/citizen/family.xml`) and its tab icon (`resources/assets/minecolonies/textures/gui/modules/family.png`). MineColonies has **no kidnapping**.
* The owner's linked the colony sim mod (Steam Workshop 1573104354) is for ideas only: the owner read it and sent the rumour letter, the guarded outpost, the turned rescuee and the spy (section 6). No code, text or assets from it.
* `specs/research/FRONTIER-markers.md`: Frontier has no marker API today.
* Foundry has: `people::Bonds` (-100..100) and `standing()` (friend side >= 20, rival <= -40); `downed_fate::{Kidnapped, ransom_cost}`; `Camp::colonist_taken`; thoughts `COLONIST_LOST`, `MY_FRIEND_LOST`, `MY_RIVAL_LOST`, `RESCUED`, `WITNESSED_FAMILY_DEATH` (unused); the body sheet with six side tabs (`core/ui/body.rs`, `core/ui/paper.rs`). **No family, lovers, births or children** (`B-index.md` O11 deferred them; this order supersedes O11).

### 0.1 What this changes in RAIDS R6 (R6 is built to this directly)
| R6 as first written | Here |
|---|---|
| "Colonist lost" thoughts at `colonist_taken` | Kidnapped thoughts (section 4). "Lost" stays for walk-offs. R6 replaces test `a_kidnapped_colonist_is_lost` |
| Demand after 1 day, window 4 days, record dropped at expiry | Demand open about one day; the record lives on (6.1) |
| Rescue site 60-120 blocks out, offered with the demand | Not built. A guarded outpost made known by a rumour letter (6.2, built in K7) |
| `ransom_cost`, `/foundry ransom pay <name>`, carry and free rules | unchanged |

R6 builds: pickup, carry and free; the saved record (`info`, `colonist`, section 1); the colonist, friend and rival thoughts of 4.1 and 4.2 (lover and family tiers come with K2); a demand 1 day after the pickup, open 1 day, on game time. K1 and K6 move time onto the captive clock.

## 1. The captive record

`Camp.kidnapped: Vec<KidnappedRecord>` is R6's field (all new fields `serde(default)`). It sits on the **camp**, tagged with the captor faction, so that leaving the roster and entering captivity are one save. **Deleting a camp deletes its captives** (and its quests). "Captives of faction f" is a filter over camps.

```
KidnappedRecord {
  info: Kidnapped,          // R6: record_id, name, faction, by_kind, since, ransom, demanded
  colonist: Colonist,       // stored slim
  look: u128,               // the entity UUID when taken: sex, skin and suffix stay
  state: Held | Escorted { player } | Escaping { arrives, safe } | Turned { raids: u8 } | Betrayed { entity } | Dead { cause },
  state_hour: u32,          // captive hour the state last changed
  hours: u32, rem: u16,     // captive time: whole Foundry hours (1000 ticks) and the rest
  done: u32,                // captive hours already simulated (body and rolls)
  seen_at: u64,             // game time of the last social pass over this record
  news: News { what: Alive | Dead | Joined, hour: u32 },   // what the colony KNOWS
  demand: Option<Demand { amount, until }>,                // `until` in captive hours
  rumour: Option<Rumour { due: u32 }>,                     // a letter waiting to be delivered
  reveal: Option<Reveal { pos, until, named: bool, guards: u8, built: bool, sleeper: bool, spied: bool }>,
  flags: u8,                // demand made, rumour used
}
```
* **Slim:** task, order, intent, bed, sickbed, hired, workplace, ops, duty, thoughts and any active mental break are cleared. Skills, priorities, traits, perks, memory, bonds, apparel, body and `body_rng` stay.
* **Their things stay behind.** Before the entity is discarded, carried cargo, the held part, the hand stack and worn equipment are dropped at the pickup spot.
* `faction` is the raid's faction; if the raid has none (before FACTIONS-EVO F1), the culture's (FACTIONS-EVO 3.4 map).
* `record_id` is the old `ColonistId`. A returning captive **gets the same id** (`next_id` never reuses one), so bonds and kin ties still point at them. The entity UUID is new, so `Colonist.look_uuid: Option<u128>` (set from `look` on return) replaces the UUID in `people::female` and the skin variant and suffix (`engine/citizens.rs`).
* A return ignores the population cap. If the edge is not loaded or the spawn fails, it is retried each social pass.
* A captive takes no population slot, is in no raid level and no mood list. Captives' names are skipped by `traders::pick_name`, `/foundry recruit` and the traveller (`engine/mod.rs::visitors`), because commands address captives by name.
* At `captive_max_records` open records (section 8; colonists being carried count), raiders do not pick anyone up. Lowering the setting deletes nothing.
* Prisoners and children are never taken.

## 2. FATE (`core/captivity.rs`, pure)

### 2.1 Time
* **Only the camp's 200-tick social pass adds time.** It adds `(now - seen_at) x debug_captive_speed` ticks to `hours`/`rem` when the owner or an officer is online, then sets `seen_at = now`. Offline it only sets `seen_at` [F: nobody's colonist dies while they are away]. Camps tick whoever is online, so this gate is explicit: `World::managers_online(&Permissions, owner)`.
* `Camp.captive_clock: u64` advances under the same gate and speed; quests and stranger camps use it.
* `advance(record, rules, seed)` then runs the steps from `done` up to `hours`. It runs from the pass (and after `captive age`), never from a window or command read. Nothing about a captive runs per tick.
* Every roll is `Rng::new(mix(world seed, camp seed, record_id, info.since, purpose, step))` (`body::Rng`, not a std hasher). The body uses the colonist's saved `body_rng`. The world seed comes through a `World` method.
* Steps are fixed (one hour each up to hour 72, then 24 hours each; a day step waits until all 24 are due), so advancing in two parts equals advancing once, and a record costs at most about 170 steps.

### 2.2 The body
Each step calls `Body::tick(body_rng, step_hours, Rest::Ground)`. At hour 6 the captors tend all open wounds once with chance `captive_tend_percent` (skill 3, no medicine; factions 2 and 5 add `captive_tend_kind_bonus`) [F]. `Body::death()` after any step gives `Dead { Wounds }`.

### 2.3 Daily roll (from captive day 2) [F]
One d100 a captive day, in cumulative bands: escape, execution (from day 3), recruitment (from day 4).

| Captor | Escape | Execution | Recruitment |
|---|---|---|---|
| Permanent enemies (3, 6, 7, 8) | `captive_escape_percent` | `captive_execute_enemy_percent` | `captive_turn_enemy_percent` |
| All others (2, 5, ...) | `captive_escape_percent` | `captive_execute_other_percent` | `captive_turn_other_percent` |

* Escape needs moving >= 50% and consciousness >= 30%.
* The recruitment band is scaled (percent keys): `captive_turn_loyal_scale` for `IronWilled`/`Steadfast`, `captive_turn_weak_scale` for `Nervous`/`Volatile`/`Psychopath`, `captive_turn_tied_scale` with a lover or family still in the colony.
* **No daily roll at all while a demand is open, a rumour is waiting or an outpost is open** (wounds still kill). The rolls resume when it ends. The rumour roll (6.2) comes after this roll on the same day step.
* At day `captive_max_days` an unresolved captive is recruited or executed (50/50); an open demand, rumour or outpost delays this until it ends.

### 2.4 Escape and other walks home
`Escaping { arrives, safe }`: arrives after 24 captive hours. When not `safe`, `captive_walk_death_percent` die on the way [F] (the colony does not learn). On arrival the colonist appears at the colony edge with their body as it is, is restored (4.2) and the colony is told "%s came home" (escape: "%s escaped and walked home").

### 2.5 Turned captives come back as raiders (K10)
`Turned` records join the **next raid by that faction on that camp**, at least 48 captive hours after `state_hour`. One horde unit is replaced (the raid is not bigger).
* Entity `foundry_settlements:turned_raider`: drawn with the colonist model, `look` and `body_look` (same missing limbs and prosthetics), faction colour, name always shown. Raider AI, goals, stats from `RAIDS.md` 2.4; ranged if their best combat skill is hunting; move speed and damage scaled by their body capacities. It is in the raid roster, so it is never duplicated; `prison::Kind::of_entity` maps it.
* First sight within 24 blocks of a colonist or player sets `news = Joined` and sends "%s is fighting for %s!".
* **Killed:** corpse with their name, memorial, mourning (4.3), record closed.
* **Downed and captured:** a prisoner built from the stored `Colonist`, **keeping the id** (skills, bonds, kin); the record closes and the turned thoughts are removed. The warden's recruit order brings them home (4.2 without `RESCUED`). This is the second way back.
* **Flees or the raid ends:** stays `Turned`; after 3 raids or 40 captive days the record closes.

## 3. What the colony knows
`news` is the only thing shown to players (except op debug). The truth (`state`) never leaks into a window, command, tooltip, message or marker.

| Shown | When |
|---|---|
| Kidnapped by <faction> (alive) | taken (they were seen carried off), or news of life in the last 72 captive hours |
| Kidnapped by <faction> (unknown) | no news for 72 captive hours, or an outpost's deadline passed |
| Dead | learned |
| Fighting for <faction> | learned |

The colony learns by: a demand (alive); paying for a dead captive (dead, nothing taken); a rumour letter (alive); reaching the outpost (truth); a spy (loyalty); the captive arriving home; seeing a turned raider; and, for a death, a captors' message 24 captive hours later with chance `captive_death_news_percent` [F].

## 4. MOOD (`core/captive_thoughts.rs`)
Raw the colony sim-scale values (the book doubles them); all [F] except the existing defs. Each observer gets **one** thought per captive: the strongest tie of lover > family > friend (`Friend`/`Friendly`) > rival > colonist. `source = record_id`. Removal is by **this section's keys plus that source** (`source` alone is shared with other thoughts). The raw value of every new def is a rule key `mood_<key>` (section 9), passed to `ThoughtBook::add_def`.

### 4.1 Taken
| Key | Raw | Lasts |
|---|---|---|
| `kidnapped_colonist` | -3 | while held, 6 captive days at most |
| `kidnapped_friend` | -8 | while held |
| `kidnapped_family` | -12 | while held |
| `kidnapped_lover` | -14 | while held |
| rival | `MY_RIVAL_LOST` (+10, 10 d) | as today |

"While held": span 2 days; the social pass extends `until` in place while the record is open and `news` is not Dead or Joined. Stack limit 5, x0.75. Psychopaths ignore them.

### 4.2 Home again (ransom, rescue, escape)
Remove the kidnapped thoughts of that source. The returnee gets `RESCUED` (+18, 30 d, existing). Others, 6 days: `home_colonist` +4, `home_friend` +10, `home_family` +12, `home_lover` +15.
**Rescued from an outpost** (6.2): the returnee gets the personal `rescued_from_captivity` "Rescued from captivity" (+18, 30 d) instead of `RESCUED`, and shares the colony's cheer (`home_colonist`) on top.

### 4.3 Confirmed death (learned, not merely happened)
Remove the kidnapped thoughts, add a memorial ("died in captivity", no corpse) and apply `on_colonist_died`'s mourning without the witness thought. New `my_lover_died` -20 (30 d) and `my_family_died` -14 (30 d) replace the friend or rival thought for those ties; they also apply to **every** colonist death, and a nearby relative gets `WITNESSED_FAMILY_DEATH` instead of the ally one.

### 4.4 Learned they joined the enemy
`turned_colonist` -3, `turned_friend` -8, `turned_family` -12, `turned_lover` -12, 10 days; replaces the kidnapped thoughts.

## 5. Relationships and the SOCIAL TAB

### 5.1 Relationships
* **Opinion** is the existing `bonds` score (-100..100), growing by work side by side and quarrels. If B-11 is built, show its effective opinion instead. Friend/rival keep `people::standing`.
* **Kin** (`core/kinship.rs`): `Camp.kin: Vec<Tie { a, b, kind: Lover | ParentOf | Sibling }>`, 256 at most. At most one `Lover` tie per colonist.
* **Ties at founding and recruitment** (no births needed) [F]: when a colonist joins as a non-prisoner (founding recruit, traveller, hireling, survivor, recruited prisoner; not a returning captive), one deterministic roll: `join_couple_percent` they are the lover of one free adult (both bonds at least 40), else `join_family_percent` they are a sibling of one adult and of that adult's siblings (bonds at least 20). Old saves get no ties retroactively. Parent ties come only from births (K4) and `foundry kin`.
* **Lovers** (`romance_enabled`) [F]: once a day, any two free adults who are not kin and rate each other >= `romance_min_opinion` become lovers with `romance_percent` per pair (sorted by ids, at most one new couple a day). A couple gains +1 bond a day. If either falls below 0 they part (`broke_up` -8, 10 d, both). A captive stays someone's lover. Death ends the tie after the mourning is applied.

### 5.2 The tab
A seventh body-sheet side tab, MineColonies' family tab, drawn in the parchment window (**no chest menu**). Copy the `family.png` icon (NOTICE) and add it to `paper::tabs(Paper::Body)`. `body::TABS = 7`, `CONFIRM = 7`; the strip fits seven (the colony sheet already has seven). `foundry menu <who> social` opens it (update the tab list message). The mood tab's Bonds list moves here. Row height 24.

Rows (existing `Row` kinds, so no wire change), in order, empty sections omitted, 64 rows at most:
1. **Taken** (the camp's open captives, then `past` ones, on everyone's tab): name; status from section 3; a tie word and this colonist's opinion. Under a captive with an open demand a `Button` "Pay %s emeralds (%s h left)" (`Click::PayRansom { record }`, `ManageHuts`); under one with an open outpost a `Button` "Read the letter (%s days left)".
2. **Partner and family**: lover, parents, children, siblings.
3. **Friends**, 4. **Rivals**, 5. **Others** (8 strongest).

A present colonist is `Item { title: "<name>  +34", sub: "Lover - at home", act: true }`, tone good/bad by opinion, and opens their Social tab. Rows that do nothing (captives, the dead) are `Pair` rows: an inactive `Item` shows the "no rights" tooltip. The server resolves clicks from its own `Targets` and re-checks the right and the record when pressed.

## 6. GETTING THEM BACK

### 6.1 Ransom
* One demand per captive, only while `Held` with no rumour waiting and no outpost open, at a rolled captive hour `captive_demand_from_hour`..`captive_demand_to_hour`. Message: faction, name, amount `ransom_cost(colonist level)` = `60 + 10 x level` emeralds, hours left.
* Open for `captive_ransom_hours` (24, one in-game day), counted in captive time.
* `/foundry ransom pay <name>` or the tab button (both `ManageHuts`) only **queue** the payment; the next camp tick checks that the demand is still open, takes the emeralds from the stockpile (`traders::EMERALD`) and clears the demand in one step, so two presses pay once. Too few: refused, still open. Captive already dead: nothing taken, the colony learns it.
* Paid: `Escaping { arrives: +6 h, safe: true }`.
* Not paid: "%s's captors stopped waiting." No second demand.

### 6.2 The rumour and the outpost (K7)

**The rumour.** From captive hour `captive_rumour_from_hour` (48), once a captive day, a `Held` captive has `captive_rumour_percent` (35) of being heard of, once ever. It waits while a demand is open or the camp already has 2 rumours or outposts. None starts on peaceful.
* **Expected frequency** at the defaults, for a captive nobody ransoms: about 8 in 10 get a letter, half of those by captive day 3, and about 3 in 4 of all unransomed captives within a week (wound deaths not counted). One Minecraft day is 20 minutes of play.
* **Carrier:** the caravan's lead trader or the traveller (`camp.visitor`) shows a **"?"** over their head. A right-click by a player with `AccessHuts` delivers the letter (the traveller can still be welcomed afterwards). If no carrier is at the camp for `captive_rumour_wait_hours` (24), a messenger walks in the same way (travellers only come while there is room, and caravans are about 15 days apart). A letter still unread 24 captive hours after a carrier first showed it is delivered anyway, with a chat line. A carrier who leaves unread passes it on. The "?" is drawn by the colonist client layer (a mark field in the look sync, which then also covers carriers); if that cannot be done, a visible custom name starting "?".
* **Delivery** picks the spot, sets the deadline, the guard count and the hidden loyalty (below), sends the chat line, the marker (section 7) and a chronicle entry, and sets `news = Alive`. Nothing of the outpost exists before.

**The letter** (our own words; lang, one sentence a row so both languages fit):
> A rumour says %colonist%, taken from you, is alive.
> The %faction% hold %colonist% at an outpost at %x% %z%, %distance% blocks %direction%.
> About %N% of their people stand guard there.
> They move on in %D% days.
> Miss this and you may never hear of %colonist% again.

It is a drawn parchment window (`Screen::Letter { record }`, no side tabs; **no chest menu**), opened by the carrier, the Social tab, or `/foundry captive letter <name>`. `D` = `captive_rumour_days` (9) Minecraft days of captive time (the idea's 23 the colony sim days x the 0.4 day ratio `thoughts::RW_TICKS`). The window shows the days left.

**Spy offer** (on the letter, while the outpost is open, once, `ManageHuts`): "Pay %s emeralds" (`captive_spy_emeralds`, 20, from the stockpile) or "Ask %faction% (-%s goodwill)" (`captive_spy_goodwill`, 10). The faction asked is the non-hostile faction with the highest goodwill that is not the captor and has at least the cost; the button is disabled when there is none. Queued and applied like 6.1, charged once. The answer is exact and immediate: "%s is still one of ours" or "%s has been turned". It is saved (`spied`) and shown on the letter and the Social tab.

**Loyalty (the turned rescuee).** At delivery `sleeper` is rolled once:
`p = (captive_sleeper_base_percent + captive_sleeper_day_percent x captive days) x belief scales x trait scales`, at most `captive_sleeper_max_percent`. Belief scales are the captor's two precepts (FACTIONS-EVO 3.1): Warlike, Proud or Vindictive each `captive_sleeper_zealous_scale`; Forgiving or Mercantile each `captive_sleeper_lenient_scale`; others 100. Trait scales are the three `captive_turn_*_scale` keys of 2.3. At the defaults, day 3 gives about 16% (24% with one zealous precept). Only this outpost rescue can produce a sleeper; ransom, escape and strangers never do. The truth is never shown without the spy.
* **Unspied or spied loyal:** they come home as a colonist. A sleeper carries `Colonist.sleeper: Option<Sleeper { faction, due }>` and, `captive_sleeper_delay_days` (2) later, while a manager is online and they are loaded, **turns**: "%s has turned on you!". They leave the roster into a `Betrayed` record (turned thoughts, 4.4; the pickup cap does not apply) and become a `turned_raider` (2.5) where they stand, keeping their gear.
  * Downed: captured as in 2.5; the warden's recruit order makes them loyal for good. Killed: as in 2.5. Not stopped within one day, or 160 blocks out: the record becomes `Turned`.
* **Spied as turned:** with a free prison cot they come home as a prisoner (same id; recruiting clears `sleeper`). With none they arrive as a colonist and turn as above.

**The outpost** (`core/prison_camp.rs`).
* Spot: 200..400 blocks from the town hall, overworld, outside every claim. Bearing toward the nearest S1 seed candidate owned by the captor within 2048 blocks, else rolled. Candidates are not probed: Foundry places its **own** outpost.
* **Built when a player is within 128 blocks** on loaded ground (surface found; water or a slope over 4 turns the bearing by 30 degrees, 12 tries; the marker and letter follow the final spot): campfire, fence palisade with one opening, a watch post, cage of iron bars with a fence gate, two tents. Only air, leaves, replaceable natural blocks and natural ground are replaced (never a block entity); ground in the fence line, up to the slope limit above it, is dug out. Replaced states are recorded.
* Guards: `N = captive_outpost_guards + level/4` (level as in 6.1), at most 16, of the captor's culture with `raid_mods` gear. `Reveal.guards` counts the living ones; guards are tagged like the captive, so a reload neither revives nor duplicates them. Switching to peaceful removes them and sets `guards = 0`.
* The captive is a `foundry_settlements:colonist` entity drawn from the record (`look`, body; add records to the `citizens.rs` look sync), standing or lying in the cage, without AI or trading, tagged with camp and record. A tagged entity that matches no record with an open outpost or `Escorted` state is discarded when it joins (restart, deleted camp, stale chunk). Its death sets `Dead`, learned.
* **Rescue:** a player with `AccessHuts` (not a spectator) right-clicks the captive with `guards == 0`: `Escorted { player }`. Entering the claim restores them. If they fall 48 blocks behind, unload, are downed, or the player leaves or logs out, they travel unseen: `Escaping { arrives: 1 h per 50 blocks, safe: true }`. `sleeper`, `spied` and the outpost rescue stay on the record until they are home. Killed on the way: Dead, learned. A dead captive found at the outpost is learned on arrival.
* A turned captive is not at an outpost and gets no rumour.
* Deadline passed without anyone arriving: the outpost disappears, "The captors moved %s.", status unknown, and the captive's daily fate rolls resume. No second letter. A reached outpost does not expire while a player is within 128.
* **Cleanup:** the restore list moves to `Camp.ruins` (4 sites, 256 blocks each) and is applied when the chunks are loaded, only where the placed block is still there.
* Guards killed count for the evolution kill input (when FACTIONS-EVO WS exists). The outpost is not a faction `Site`.

### 6.3 Quests (`core/captive_quests.rs`)
Foundry has no quest system; this is the smallest one. `Camp.quests: Vec<CaptiveQuest { kind, record: Option<u32>, stranger: Option<StrangerCaptive { seed, faction }>, reveal: Option<Reveal>, until }>`, at most 1 rescue and 1 stranger quest, shown on the Social tab and `/foundry captives`. Times are `captive_clock`.
* **Rescue quest:** offered by the captive's closest tie (lover, family, friend) 12 h after the capture while no rumour has been made: "Find %s". `/foundry quest accept <name>` or its button (`ManageHuts`) takes 8 emeralds and 8 bread from the stockpile (queued and applied like 6.1) and the scouts bring the letter (6.2, no carrier needed) 12 h later. Lapses after 48 h.
* **Unknown person:** each captive-clock day `captive_stranger_percent`: "Someone is being held at x z", no name, 48 h, the same outpost (no letter, no spy). If the camp has a `Held` captive whose status is unknown, it is them with `captive_stranger_known_percent`; else a stranger (name and skills as a wanderer's) who joins when brought home, if there is room (else leaves with thanks). The name appears when a player comes within 16 blocks. Strangers have no fate simulation.

## 7. MAP MARKERS (`core/markers.rs`, `engine/markers.rs`)
Core yields the list a player may see: `markers(camp) -> Vec<MapMarker { id, pos, dimension, label, colour, hours_left }>`: outposts from a delivered letter and quest spots only; the label never names an unnamed stranger. The engine delivers them through

```rust
trait MarkerSink {
    /// The player's whole list; called only when it changed.
    fn sync(&mut self, host: &mut dyn ServerHost, player: u128, markers: &[MapMarker]);
}
```
Sent only to the camp's players with `AccessHuts`.

**Fallback sink (ships first, always on):**
1. Coordinates, dimension, distance and direction in the event message and `/foundry captives` (`AccessHuts`).
2. A lodestone compass (`lodestone_tracker`, `tracked:false`, named "Camp of %s") to the leader when online with a free slot, once per outpost; `/foundry captive compass <name>` (`ManageHuts`) gives another.
3. Locator bar, only if RAIDS R1's locator probe passed: once the camp is built, the captive entity gets `waypoint_transmit_range` 512. It only shows near a built camp, and every player in range sees it. The SDK has no call to add a waypoint at a bare position, and no chunk is force-loaded for one.

**Frontier sink (later):** the lead drives an additive marker-API PR to Frontier (research section 3; owner OK). Then: optional dependency `frontier`, `if_installed!`, `#[cfg(feature = "frontier")]`, a play-to-client payload and `frontier::api::replace_all("foundry_settlements", ..)`. Needs a Frontier release **on Foundry's Sunrise build**. It is in the final proof only if that release exists by then.

## 8. Saves stay bounded
| Data | Cap |
|---|---|
| Open records (`Held`, `Escorted`, `Escaping`, `Turned`, `Betrayed`, unlearned `Dead`) | `captive_max_records` per camp (new pickups only) |
| Unlearned dead | closed after `captive_max_days`, news stays unknown |
| Closed records | the `Colonist` is dropped; `Camp.past: Vec<Past { id, name, faction, news, day }>`, newest 16 |
| Kin ties | 256; removed when either id is no longer on the roster, a record or `past` |
| Bonds to an id gone from `past` | removed |
| Quests / rumours and outposts / restore sites | 2 / 2 plus 1 stranger / 4 of 256 blocks |

Old saves load with R6's records: `state = Held`, `hours = 0`, `news = Alive`, `look` = the stored colonist's `uuid`. A demand already made by R6 gets a fresh deadline.

## 9. Engine rules, settings and commands

**Engine rules.** The server decides everything; a client sends only a row press, a command or a right-click, and each is re-checked. `STATE` is not re-entrant: every new hook (`entity_interact`, `entity_join_level`, `living_death`, damage, block break) uses `state::try_with_state` and defers when it is held. `spawn_mob`, `discard`, `set_block` and gives made from a tick or command fire hooks synchronously under the lock, so a join check that finds the state held must queue, never treat the entity as stale. Screen clicks and commands that move items or spawn queue the work for the camp tick. Commands accept `_` for spaces in names.

**Settings.** Flat `Rules` fields, `serde(default)`, added to `KEYS` (update its length); the camp gets a copy each tick, as `research_speed` does. Kidnapping itself stays `raid_kidnapping`. All odds and mood values are keys, tuned after play.

| Key | Default | Range |
|---|---|---|
| `captive_max_records` | 8 | 1..32 |
| `captive_max_days` | 20 | 5..100 |
| `captive_tend_percent`, `captive_tend_kind_bonus` | 50, 20 | 0..100 |
| `captive_escape_percent` | 2 | 0..100 |
| `captive_execute_enemy_percent`, `captive_execute_other_percent` | 4, 2 | 0..100 |
| `captive_turn_enemy_percent`, `captive_turn_other_percent` | 6, 8 | 0..100 |
| `captive_turn_loyal_scale`, `captive_turn_weak_scale`, `captive_turn_tied_scale` | 50, 150, 50 | 0..1000 |
| `captive_walk_death_percent` | 10 | 0..100 |
| `captive_death_news_percent` | 40 | 0..100 |
| `captive_demand_from_hour`, `captive_demand_to_hour` | 12, 48 | 1..240 |
| `captive_ransom_hours` | 24 | 1..240 |
| `captive_rumour_percent` | 35 | 0..100 |
| `captive_rumour_from_hour`, `captive_rumour_wait_hours` | 48, 24 | 1..480 |
| `captive_rumour_days` | 9 | 1..60 |
| `captive_outpost_guards` | 2 | 1..16 |
| `captive_sleeper_base_percent`, `captive_sleeper_day_percent`, `captive_sleeper_max_percent` | 10, 2, 60 | 0..100 |
| `captive_sleeper_zealous_scale`, `captive_sleeper_lenient_scale` | 150, 75 | 0..1000 |
| `captive_sleeper_delay_days` | 2 | 0..20 |
| `captive_spy_emeralds`, `captive_spy_goodwill` | 20, 10 | 0..1000 |
| `captive_stranger_percent`, `captive_stranger_known_percent` | 5, 50 | 0..100 |
| `debug_captive_speed` | 1 | 1..1000 |
| `join_couple_percent`, `join_family_percent` | 10, 15 | 0..100 |
| `romance_enabled` | true | bool |
| `romance_percent`, `romance_min_opinion` | 5, 40 | 0..100 |
| `mood_<key>` for the 16 new defs of 4 and 5.1 | the table values | -50..50 |
| `children_enabled` (K4) | true | bool |
| `birth_days`, `birth_percent`, `child_days` (K4) | 3, 50, 3 | 1..100 |

A `from` above its `to` is read as `to`.

Player commands: `foundry captives` (known facts only), `foundry ransom pay <name:word>`, `foundry quest accept <name:word>`, `foundry captive compass <name:word>`, `foundry captive letter <name:word>`.

Debug, **op 2**, no optional arguments (each form is its own usage):
`foundry captive take <colonist:word> <faction:integer(0,8)>`, `foundry captive truth`, `foundry captive age <name:word> <hours:integer(1,10000)>`, `foundry captive fate <name:word> <what:word>` (die, execute, turn, escape; betray for a returned sleeper), `foundry captive demand <name:word>`, `foundry captive reveal <name:word>` (delivers a letter now; closes an open demand), `foundry captive rumour <name:word>` (makes one wait for a carrier), `foundry captive sleeper <name:word> <value:integer(0,1)>`, `foundry captive stranger`, `foundry kin <a:word> <b:word> <tie:word>` (lover, parent, sibling, none), `foundry birth` (K4).

**Lang:** every message, thought, status, tie word, tab label, button, config text and compass name in `en_us.json` and `de_de.json` (`thought.`, `screen.`, `message.`, `ui.foundry_settlements.*`); each slice adds its own keys and passes `lang_tests`. One guide page "Captives and family".

## 10. Slices
K1 merges first and creates the stub modules, `Rules` keys, camp hooks and `World` methods; shared files get marked blocks (`camp.rs`, `mod.rs`, `tests.rs`, `lib.rs`, `engine/mod.rs`, `engine/world.rs`, `commands.rs`, lang). Each slice adds the commands of section 9 that its PC proof uses. **Order: K1-K3, K5, K6, K10, K7a, K7b, K8, K9, K11, then K4 last.**

| # | Slice | Size | Owns | Needs | FEATURES |
|---|---|---|---|---|---|
| K1 | Record, captive clock, body, fate, knowledge, pruning, escape home, look; `take`, `age`, `truth`, `fate` | M | `core/captivity.rs`, `core/kidnap.rs` (record), `core/tests/captivity_tests.rs`; stubs, `rules.rs`, `engine/citizens.rs` (look), name pickers | R6 | NEW-K1 |
| K2 | Mood: taken, home, death, turned | S | `core/captive_thoughts.rs`, `core/death_thoughts.rs`, `thoughts::KNOWN`, tests | K1, K3 | NEW-K2 |
| K3 | Kin ties, join ties, lovers; `foundry kin` | S | `core/kinship.rs`, tests | K1 | NEW-K3 |
| K5 | Social tab | M | `core/ui/social.rs`, `ui/body.rs`, `ui/paper.rs`, `ui/mod.rs`, texture, UI tests | K1, K3 | NEW-K5 |
| K6 | Ransom on captive time, queued payment | S | `core/ransom.rs`, tests | K1 | NEW-K6 |
| K7a | Outpost, guards, captive entity, rescue, expiry, restore (`captive reveal` places it) | L | `core/prison_camp.rs`, `engine/prison_camp_world.rs`, tests | K1, K2, K10, RAIDS R1, FACTIONS-EVO S1 | NEW-K7 |
| K7b | Rumour, carrier "?", messenger, letter window, spy, sleeper | M | `core/rumour.rs`, `core/ui/letter.rs`, `engine/rumour_world.rs`, marked blocks in `events.rs`, `citizens.rs`, tests | K7a, K5, K6 | NEW-K7 |
| K8 | Markers (trait and fallback) | S | `core/markers.rs`, `engine/markers.rs`, tests | K7a | NEW-K8 |
| K9 | Rescue and unknown-person quests | M | `core/captive_quests.rs`, tests | K7b | NEW-K9 |
| K10 | Turned raiders | M | `core/turned.rs`, `engine/turned.rs`, hook lines in `core/raid_run.rs`, `raider_render.rs`, `prison.rs`, tests | K1, K2, RAIDS R1, R2, R4 | NEW-K10 |
| K11 | Command check, guide, German check, final PC proof | S | marked block in `engine/commands.rs`, `guide_pages.rs`, test script | K1-K3, K5-K10 | - |
| K4 | Births and children; own commands, lang, guide paragraph | M | `core/births.rs`, `engine/children.rs`, tests | K3, K11 | NEW-K4 |

### K4: births and children (built last)
* **Births** (`children_enabled`), MineColonies adapted: needs 2+ adults, a free home bed and room under the cap. Every `birth_days` days, `birth_percent` [F: MC's integer timer fires almost continuously below the cap], one **lover couple of a man and a woman** (`people::female`) with a free bed in or near their home (50 blocks, MC) has a child. [F: MC pairs two residents on the spot]. The child gets `ParentOf` ties from both and `Sibling` ties to their other children; skills average the parents' +-2 levels (MC).
* **Children**: `Colonist.child_until: Option<u64>`; scale 0.5, no work, no jobs, no combat (shelter in raids), eats and sleeps, counts against the cap, not in the raid level, never kidnapped, never a lover. Grows up after `child_days` (MC: at most about 70000 ticks).

### Tests and PC proof per slice
PC steps run on the Windows PC (`the PC test script`, own profile, op, healed, peaceful only where no raiders are needed; screenshots in `evidence/`).

| # | Unit tests | PC proof |
|---|---|---|
| K1 | `advance_is_composable`, `same_seed_same_fate`, `untended_stump_kills`, `no_roll_while_demand_or_reveal_open`, `offline_time_does_not_count`, `max_days_resolves`, `caps_and_pruning`, `old_r6_save_loads`, `returnee_keeps_id_bonds_and_look`, `taken_drops_carried_things`, `news_never_leaks_truth` | `captive take`, `captive age`, `captive truth` shows the body; save, reload, same; `fate escape` then `age 24`: walks in |
| K2 | `one_thought_by_strongest_tie`, `held_thought_extends_without_stacking`, `home_removes_by_key_and_source`, `death_only_when_learned`, `lover_and_family_death`, `mood_keys_apply` | Mood tab of lover and of a stranger after take, then after return |
| K3 | `join_ties_deterministic`, `one_lover_each`, `lovers_need_40_both_ways`, `never_kin`, `one_couple_a_day`, `break_up_below_zero`, `ties_survive_save` | `foundry kin`, then `captive truth` or a thought shows it |
| K5 | `sections_and_order`, `status_follows_news`, `row_cap`, `pay_button_needs_demand_and_right`, `forged_id_refused`, `fits_the_page` | `foundry menu A social`: family, friends, taken with each status |
| K6 | `demand_time_rolled_once`, `deadline_in_captive_time`, `too_few_emeralds`, `two_presses_pay_once`, `dead_captive_costs_nothing`, `paid_returns` | Demand message, pay from stockpile, walks home |
| K7a | `spot_outside_claims_and_deterministic`, `expiry_moves_them`, `guarded_cannot_free`, `guards_stay_dead_after_reload`, `only_members_free`, `stale_entity_discarded`, `arrival_restores_once`, `lag_travels_unseen`, `blocks_restored_only_if_unchanged`, `peaceful_clears_guards`, plus a `reentry_tests` case for the join and death hooks | `captive reveal`, fight, free, walk home |
| K7b | `rumour_rolls_once_from_day_two`, `no_roll_or_demand_while_waiting`, `messenger_after_wait`, `unread_letter_delivers`, `deadline_in_days`, `letter_fits_both_languages`, `spy_charges_once_and_is_exact`, `sleeper_chance_by_days_beliefs_traits`, `ransom_and_escape_never_sleeper`, `sleeper_turns_and_can_be_won_back`, `spied_sleeper_arrives_jailed` | `foundry caravan`, `captive rumour`: "?", letter, spy; `captive sleeper B 1`, rescue, `captive fate B betray` |
| K8 | `markers_only_what_is_known`, `sent_on_change_only`, `removed_on_end` | Message and compass agree; the compass points at the camp |
| K9 | `one_of_each`, `scouts_take_goods_once`, `stranger_name_hidden`, `stranger_joins_with_room` | Accept a quest; unknown-person quest to a join |
| K10 | `replaces_one_unit`, `same_name_and_body`, `capture_keeps_id`, `three_raids_then_closed` | `fate turn`, `age 48`, forced raid: named raider with a missing arm; capture and recruit |
| K11 | `no_usage_has_two_optionals`, `debug_commands_need_op`, `lang_complete` | final proof below |
| K4 | `birth_needs_couple_bed_cap`, `siblings_and_parents_recorded`, `child_takes_no_job`, `grows_up`, `child_never_kidnapped` | `foundry birth`: small child, grows after `child_days` 1 |

### Final PC proof (step `kidnap`)
Setup: normal difficulty, player in creative; a camp with **at least 6 home beds** (so losing B stays under the 50% mercy rule), colonists A, B and others, **no guards**; `foundry kin A B lover`; `foundry config captive_tend_percent 100` (so B does not bleed out in captivity).
1. **A real kidnap** (not `captive take`): `/foundry raid barbarian 10` (forced: no level needed); `foundry move B` to the side the raiders come from, away from the others, then `foundry body down B`; wait for the carrier to leave the map. If B is freed or dies, repeat with a healed or new colonist. `/foundry raid end`.
2. `foundry menu A social`: B "Kidnapped by <faction> (alive)"; `foundry menu A mood`: "kidnapped lover" -28 (`kidnap-1-social.png`, `kidnap-2-mood.png`).
3. `foundry caravan`, then `foundry captive rumour B`: a "?" over the trader; right-click: the letter with B's name, the faction, N guards, 9 days and `x z` (`kidnap-3-letter.png`). The same coordinates in `foundry captives`; the compass in the inventory. Pay the spy (stock 20 emeralds): the answer shows. Then `foundry captive sleeper B 0` so this run is loyal (K7b's own proof covers the turn). With a Frontier release on our build: also the marker on its map.
4. Teleport to within 100 blocks of those coordinates: the camp is there (`kidnap-4-camp.png`). Beat the guards, right-click B, walk home; or teleport home and set `debug_captive_speed 20` until B arrives.
5. **A's mood tab shows the rescue boost** "home lover" +30, B's shows "Rescued from captivity" +36 and the colony's cheer +8; A's Social tab shows B as partner at home (`kidnap-5-home.png`).
6. Save and reload: one B, no duplicate captive, guards or blocks; `captive truth` is empty; TPS 20 throughout.

## 11. FEATURES.md row proposals (integrator numbers them)
| Tag | Area | Feature |
|---|---|---|
| NEW-K1 | Captives | Captive records with lazy body and fate: wounds, execution, recruitment, self-escape home |
| NEW-K2 | Mood | Kidnapped, home again, confirmed death and turned thoughts by tie |
| NEW-K3 | Social | Family ties and lovers |
| NEW-K4 | People | Births and children (MineColonies) |
| NEW-K5 | UI | Social tab in the citizen window with relations, opinion and captive status |
| NEW-K6 | Captives | Ransom demand with a one-day deadline |
| NEW-K7 | Captives | Rumour letter, guarded outpost with deadline, spy, rescue, turned rescuees |
| NEW-K8 | Map | Captive markers: coordinates, compass, locator bar; marker trait for map mods |
| NEW-K9 | Quests | Rescue and unknown-person quests |
| NEW-K10 | Raids | Recruited captives return as named raiders and can be won back |

Row 86: its raider-taken half becomes the kidnapped thoughts (evidence from the final proof); "lost" covers walk-offs only.

## 12. Not built
Torture, organ taking by captors, selling captives on to a third faction, ransoming our prisoners for theirs, marriage ceremonies, MineColonies' general quest system and dialogue windows, the Frontier sink (until its API ships on our build).

## 13. Decisions (lead, 2026-12-07)
1. Births and children (K4) are built last, after K11. Family ties until then come from founding, recruitment and pairs.
2. Any two adults may be lovers; a child needs a man and a woman (MineColonies).
3. Captive fate and deadlines advance only while the owner or an officer is online.
4. Captive records are saved on the camp; deleting the camp deletes them.
5. R6 is built to section 0.1 directly (the reveal itself is K7's rumour and outpost).
6. The lead drives the Frontier marker-API PR (owner OK). The proof uses the fallback, plus Frontier only if a release on our build exists.
7. All odds and values are config keys, tuned after play.
8. Owner (2026-12-07), from the Steam mod, as ideas: the rumour letter, the guarded outpost with a deadline, the turned rescuee and spy offer, the "Rescued from captivity" buff, and a base chance that makes the event appear in normal play (6.2).
