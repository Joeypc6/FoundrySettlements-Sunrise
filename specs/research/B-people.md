# Research B: people, mind, social, prisoners, trade, events

Docs only. Foundry Settlements main `d376ca06b0af1ba78fb74c343b1591a546b102e4`. Written 2026-12-06.
Sources: colony-sim wiki (rules and numbers only) `the colony-sim wiki/wiki/` Prisoner, Trade, Mental_break, Mood, Thoughts, Social, Events, Inspiration, Factions. MineColonies GPL-3.0 source at `<minecolonies-src>\src\main\java\com\minecolonies\` (written `MC/` below). Foundry paths are under `src/core/`.
Not covered (other researchers): buildings/management (A), body/medicine (C), apparel/visuals (D), rooms/beauty/temperature/storage (E).

**Wiki gaps.** Several wiki pages were truncated or leave numbers out. Every place where a number could not be sourced is marked **[unsourced]**. None were filled from memory.

## 0. Scale caveat (owner decision O1)

Foundry mood is -100..+100 (`people.rs::mood`). The colony sim mood is 0..100.
- Foundry already treats the colony sim points as **x2** for catharsis: 80/40/20 where the colony sim says +40 (`mind.rs::CATHARSIS`, `catharsis_total`).
- The thresholds are `-50/-71/-93` for the colony sim's 35/20/5%, which is a different mapping (35% of 0..100 would be -30 on a -100..100 scale). `traits.rs::break_threshold` says "the colony sim's threshold percentages as mood points" (base -50).
- `traits::mood_offset` uses raw trait points (Sanguine +12, Optimist +6).
- MINECOLONIES-PLAN RM2 says "exactly +2..+8" and does not say whether that is x1 or x2.

**O1:** pick ONE rule for every thought table. Recommendation: apply the colony sim values x2 and say so in the plan; that matches catharsis. Until O1 is decided, section 3 gives the colony sim's raw points.

## 1. RC1 Prisoners (FEATURES 54)

### 1.1 the colony sim rules (Prisoner page)
- **Capture.** Only downed pawns can be captured, with 100% success. Raiders, berserk pawns and escaped prisoners must be downed first. Raiders may die from pain when downed.
- **Arrest.** Arresting a colonist, guest or ally needs the arrester drafted. Success depends on Social skill; failure sends the target berserk. Capturing a neutral or allied faction's pawn turns the faction hostile.
- **Resistance.** Starts random by pawn kind (page example: Warrior 5-9). Each warden talk lowers it by `1.0 x opinion x mood x negotiation ability`:
  - Opinion of the warden: -100 gives x0.5, 0 gives x1.0, +100 gives x1.5.
  - Prisoner mood: 0% gives x0.2, 50% gives x1.0, 100% gives x1.5.
  - Negotiation ability scales with the warden's Social skill.
  - Conversations repeat "every several hours" **[unsourced: exact interval]**.
- **Recruit chance** at resistance 0 depends on recruitment difficulty, mood, faction, colony size and storyteller. The page gives **no formula** [unsourced].
- **Warden modes:** Recruit, Reduce Resistance, Release, Execute (Ideology/Biotech add more).
- **Release.** A colonist rejoins. For an enemy-faction prisoner, the prisoner must leave the map healthy: **+12 goodwill** (Factions page: +12, or +15 if it moves goodwill toward the faction's natural level). Pirates and savage tribes give none. Thought "Prisoner released (healthy)" +2 for 6 days (Thoughts). A released colonist gets "Was imprisoned" -6 for 12 days.
- **Execution.**
  - Guilty (harmed the colony in the last 24 h): -2 for non-psychopaths, 6 days.
  - Innocent: -5, 6 days.
  - Euthanasia: -3. Colonist executed: -5. Prisoner sold: -3, 4 days. Colonist prisoner escaped: -4, 6 days.
- **Needs and mood.** Prisoners have no recreation need but every other need. Mood boosters: separate room, light, table and chair, a decent bed, impressive rooms, good meals, drugs. Low mood raises berserk and mental-break risk and lowers recruit chance. **Mood does NOT change prison-break chance** (the wiki says so explicitly).
- **Prison breaks.**
  - A map exit is required.
  - Each prisoner rolls separately.
  - Security doors lengthen the interval; several doors shorten it.
  - 0% moving means never.
  - The break spreads within 20 tiles: the origin room always joins, other rooms 50%, and all prisoners in a joined room take part.
  - Escapees open doors and use weapons.
  - Daze breaks let prisoners stage a break (Mental_break).
  - The base interval is **[unsourced]**.
- **Restraints** cut move speed 65%.

### 1.2 MineColonies equivalent
None. There is no prison, capture or recruit-from-raider mechanic in the source. Raiders either die or despawn (`MC/core/colony/events/raid/RaidManager.java`, `RaiderConstants.TICKS_TO_DESPAWN`). RC1 is Foundry's own design from the colony-sim page, as MINECOLONIES-PLAN says.

### 1.3 What Foundry has now
`prison.rs` holds the rules and `jail.rs` the camp wiring.
- **Capture.** `prison::is_downed` = at or below 1/3 health. `Camp::sparing` stops guards hitting a downed raider. `jail_scan` picks the nearest free colonist (guards first, within 40 blocks). `carry` calls `World::capture` and then `lock_up` (`w.jail`).
- **Resistance.** `Kind::resistance_range`: Raider 5-8, Pillager 6-9, Barbarian 7-9, Innocent 5-7. `talk_reduction` = opinion(0.5-1.5) x `mood_factor` (0.2-1.5, linear over mood -100..100) x `social_factor` (+5% per warden level). One talk every 3000 ticks (`TALK_EVERY`).
- **Recruit.** `recruit_chance` = `0.3 + mood/200 + min(colony,40)/100`, clamped to 5-95%. This is a Foundry heuristic, since the wiki has no formula. `Outcome::Refused` sets resistance back to 1.0.
- **Orders.** Recruit, Reduce Resistance, Release, Execute.
- **Release and execute.**
  - `Outcome::Released { goodwill }` is 5 for guilty and 15 for innocent kinds. `jail_tick` only pushes a chat line "(+N goodwill)". **Nothing adds it to `trade.goodwill`** (`traders.rs` changes goodwill only at lines 586, 643, 666).
  - `Executed` pushes `(-2 | -5, now + GUILT_FOR)` on `camp.guilt`, with `GUILT_FOR` = 2 days. The colony sim says 6 days.
- **Break timer.** 2-4 days per prisoner. `break_rate` = x2 with no warden on duty, x(1.5 to 0.5) by mood, x0.5 behind an iron door. `escape` spreads to cots within 20 blocks at 50% each. `flee(idle >= DAY)` sends all prisoners out after a day with no warden. Escapees open doors, grab a stockpile weapon, walk out and are `dismiss`ed.
- **Prisoner mood.** `cell_mood(lit=true, decor=0, food)` is a placeholder: light and decor are hardcoded in `jail.rs::jail_prisoners`.
- **Prisoner breaks.** `mind.rs::prisoner_mind` shortens `break_in` (x0.9 minor, x0.7 major, 0 extreme).
- **Angered factions.** `Capture.angers_faction` is computed and **never read**.

### 1.4 Missing / wrong vs the colony sim
1. **No factions.** Release goodwill goes nowhere; `angers_faction` is unused; `Kind::Innocent` is only reachable through crash survivors and the slaver. Needs the model in section 7.
2. **Carry-restart loss** (the known bug):
   - `Colonist.duty` is `#[serde(skip)]` (`camp.rs:325`) and `JailRt.spared` is runtime only ("a restart restarts the clocks", `jail.rs`).
   - A carry in flight after `World::capture` has already removed the raider is lost: it is neither a threat nor a prisoner.
   - Before pickup, the raider (if its entity persists) is hit again because `spared` is empty.
   - If `lock_up`'s `w.jail` fails, `carry` retries until `2 x DUTY_TIMEOUT` and then **drops the captive** (returns done=true).
   - **Fix sketch:** (a) save `Duty::Carry` (target handle, kind, cot, picked) and `spared` in the camp JSON; (b) make the pickup atomic, so `capture` and `add_prisoner` happen in one step, or save a "captive in transit" record `{kind, cot, carrier}` on the camp the moment `capture` succeeds and re-lock it on load; (c) on a `w.jail` failure keep the record and retry, never drop.
3. **Prison-break mood rule.** Foundry's `break_rate` speeds breaks by LOW mood. The colony sim says mood does not affect it. **O2:** keep the Foundry tweak or remove it. Recommendation: remove, for 1:1, and keep mood's effect on mental breaks and recruit chance.
4. **Missing colonist thoughts:** "Prisoner released" +2 6 d, "Was imprisoned" -6 12 d for a released colonist, "Colonist prisoner escaped" -4 6 d, "Prisoner sold" -3 4 d. Execution thoughts last 6 days in the colony sim and 2 in Foundry. A guilty execution should be -2 only for non-psychopaths (`Trait::Psychopath` exists in `people.rs`).
5. **"Guilty" definition.** the colony sim: harmed the colony in the last 24 h. Foundry: `Kind::guilty()` is a static per-kind flag. Fine for raiders, but it needs a timestamp once innocents (arrested travellers) exist.
6. **Arrest of colonists, guests and allies** is not implemented (needs a Social-skill success chance, berserk on failure). **O3:** is arrest in scope? It is needed for the traveller -75 goodwill case.
7. **No restraints/slow movement.** No check that the prison is an RM1 room with the prison role (FEATURES 68 notes this wiring as still to do).
8. **Prison-break interval** has no wiki number, so Foundry's 2-4 days is an invention; flag it as a tuning value.

## 2. Mental breaks (FEATURES 66, 67)

### 2.1 the colony sim (Mental_break page)
- **Thresholds** 35/20/5% (major = 4/7 of minor, extreme = 1/7). The minor threshold is clamped to 1-50%.
- **Mean time between breaks** (MTB): minor 4 days, major 0.8 days, extreme 0.5 days.
- **Break types.** Each has a duration and a commonality weight. The wiki does not explain how the weights combine.

| Tier | Break | Recovery (ticks) | Weight | Condition |
|---|---|---|---|---|
| Minor | Food binge | 25-45k | 0.8 | >10 nutrition in stock |
| Minor | Sad wander | 40-60k | 0.5 | can be arrested |
| Minor | Hide in room | 40-60k | 0.5 | assigned bedroom |
| Minor | Insulting spree | 25-45k | 0.5 | 2+ other colonists |
| Minor | Targeted insulting spree | 25-45k | 0.5 | up to -33 mood on the victim at 10 stacked insults |
| Major | Social drug binge | 40-60k | 1 | has social drugs |
| Major | Daze | 70-90k | 1 | prisoners can stage a break |
| Major | Daze (short) | 2.5-90k | 1 | doubles daze chance with Daze |
| Major | Tantrum | 8-12k | 0.333 | damages structures |
| Major | Targeted tantrum | 40-60k | 0.333 | one structure or stack |
| Major | Bedroom tantrum | 40-60k | 0.333 | stops when the bedroom is unassigned |
| Major | Sadistic rage | ~40k | 1 | attacks prisoners (trait) |
| Major | Corpse obsession | 50-70k | 0.4 | needs a filled grave |
| Extreme | Berserk | 40-60k | 1 | melee on any living creature |
| Extreme | Fire starting spree | 6-10k | 1 | pyromaniacs; also random MTB 50 d |
| Extreme | Hard drug binge | 40-60k | 1 | |
| Extreme | Catatonic | 100-300k | 1 | |
| Extreme | Jailbreaker | 60k | 1 | leads to a prison break |
| Extreme | Slaughterer | 8-12k | 0.75 | kills tamed animals |
| Extreme | Murderous rage | 100k | 1 | scaled by population: 10x rarer at 2 colonists, normal at 7+ |
| Extreme | Run wild | indefinite | 0.5 | same population scaling |
| Extreme | Give up and leave | n/a | 1 | never at 7 or fewer colonists; weight 0.2 at 8 rising to 1 at 12+ |

- **Catharsis.** +40 for 3 days after most breaks, stacking up to 5 times with diminishing returns. None for fleeing fire.
- **Tortured artist** has a 50% chance of an inspiration after a break (not for run wild or catatonic).
- **Special non-mood breaks:** social fight (MTB 1200, min 420 ticks), confusion, fleeing in panic, fleeing fire, manhunter.

### 2.2 MineColonies equivalent
MineColonies has **no mental breaks**. Its happiness (`MC/api/util/constant/HappinessConstants.java`, `MC/core/entity/citizen/citizenhandlers/CitizenHappinessHandler.java`) is a 0-10 average of modifiers: homelessness, unemployment, health, idle at job, school, mystical site, security (guard ratio, `getGuardFactor`), social, damage, death, raid-without-death, slept tonight, quest, food (diversity and quality against home level, `getFoodFactor`), great food. Complaints appear after 7 days (`COMPLAIN_DAYS_*`) and demands after 14. Foundry's mind system is already beyond this. The one reusable idea is the complaint/demand day counters, for the RM4 request board.

### 2.3 What Foundry has now (`mind.rs`)
- **Thresholds** from `thresholds()`: -50/-71/-93 base, trait-shifted via `traits::break_threshold`, clamped -98..0.
- **MTB** is 4 / 0.8 / 0.5 days, and risk rises by +1x per day under the threshold up to `RISE_DAYS` = 4 (`risk_per_check`). The colony sim's MTB is constant while under threshold; the rise is a Foundry addition (**O4:** keep it, it is gentler).
- **13 types** (`BreakKind`): sad wander, food binge, hide, insulting spree; tantrum, daze, bender; berserk, run wild, fire starting, give up, murderous rage, catatonic. `BreakKind::duration` mostly matches the table. Exceptions: murderous rage 40k against 100k, tantrum 3.2-4.8k against 8-12k, fire 2.4-4k against 6-10k.
- **Availability** in `candidates()` (drinks, pyromaniac, others >= 2, `colony >= min_leave`).
- **Extras.** Catharsis (80/40/20/...), insult and attack reactions (-6 mood 1 day / opinion -8; -12 mood 2 days / opinion -25), leader rage with resentment (own design), prisoner breaks, visuals (`break_visual.rs`).

### 2.4 Missing vs the colony sim
1. **Break types absent:** targeted insulting spree; bedroom tantrum; targeted tantrum; social and hard drug binges (Foundry's "bender" is one drink-based version); sadistic rage; corpse obsession (needs graves); jailbreaker; slaughterer (tamed animals); short daze. **O5:** which to add. Recommendation: jailbreaker (ties to RC1), bedroom tantrum (ties to RM2 rooms), corpse obsession (uses the memorial); skip animal and drug ones until those systems exist.
2. **Population scaling.** Murderous rage and run wild are 10x rarer at 2 colonists, rising linearly to normal at 7+. Give up is blocked at 7 or fewer and ramps 0.2-1.0 over 8-12. Foundry has `min_leave` only. Add the ramp in `candidates` / `pick` (cheap).
3. **Weights.** `pick` is uniform over candidates; the colony sim weights by commonality (tantrum 0.333 against daze 1). Add a weight table.
4. **Durations** differ for 3 types (see 2.3). Match them or note them as tuning.
5. **Inspirations (not in Foundry at all).**
   - They roll only above mood 49% (0-100 scale). MTB = `410 - 400 x mood/100` days, so 50% gives about 210 d, 80% about 90 d, 100% about 10 d.
   - One inspiration at a time, weighted by passion in the related skill (none 1, minor 2.5, major 5; Creativity uses Artistic passion only).
   - Types, all lasting 8 days:

| Type | Effect | Needs |
|---|---|---|
| Go frenzy | move x1.4 | not Slowpoke |
| Shoot frenzy | +8 shooting accuracy | not Brawler or non-violent |
| Work frenzy | work speed x1.8 | none |
| Inspired creativity | next item +2 quality levels (or until finished) | Artistic, Crafting or Construction 3 |
| Inspired recruitment | next prisoner recruited regardless of resistance | Social 3 |
| Inspired surgery | doubles surgery success (98% cap) | Medical 3 |
| Inspired taming | next animal tamed | Animals 3 |
| Inspired trade | +18% trade price | Social 3 |

   - Tortured Artist: 50% chance of Inspired Creativity after a break ends. Foundry has `T::TorturedArtist` -8 mood but no payoff.
   - Foundry fit: work frenzy, creativity (sculptor quality, `sculpture.rs`), recruitment (warden) and trade (`traders::social_mult`) map onto existing systems. Surgery and taming hook onto body (C) and animals (not present).
   - **O6:** the mood cut-off for inspirations depends on O1 (wiki: above 49% of 0-100).
6. **Social fights.** the colony sim: a non-mood break (MTB 1200, min 420 ticks), started from an insult (4%) or slight (0.5%) with modifiers (malnutrition x1.5-3, Bloodlust x4, alcohol, withdrawal, aggressive genes). It lasts at least 420 ticks or until one is downed. Injuries are minor cuts and bruises, no weapons. A hit gives the victim "Harmed me" -15 opinion for 10 days. The aftermath is 50/50 cathartic (+38 opinion for 20 d) or angering (-22 opinion for 20 d). Foundry has insult/attack reactions only inside breaks and no fights between colonists. See section 6.
7. **Visible breaks (MB2).** Rules done in unit; start/end chat lines exist (`message.foundry_settlements.break_start/_end`). What remains is PC verification only.
8. **Mood-driven leave.** the colony sim's "low mood may eventually make colonists leave" is `GiveUp`, already present.

## 3. RM2 Room mood thoughts (FEATURES 69, state Todo)

Overlaps with researcher E (room stats). The people/mood part is the thought table and when each thought fires.

### 3.1 the colony sim values (Thoughts page, raw 0-100 points, each lasts 1 day)

| Impressiveness | Own bedroom | Barracks (shared) |
|---|---|---|
| Awful | -2 | -7 |
| Dull | none | -5 |
| Mediocre | +1 | -4 |
| Decent | +2 | -3 |
| Slightly impressive | +3 | -2 |
| Impressive | +4 | -1 |
| Very impressive | +5 | +1 |
| Extremely impressive | +6 | +2 |
| Unbelievably impressive | +7 | +3 |
| Wondrously impressive | +8 | +4 |

- Other sleep and eating thoughts, each 1 day: slept outside -4, slept on ground (no bed) -4, slept in the cold -4, slept in the heat -4, disturbed sleep -1 (stack 3), ate without a table -3, ate raw food -7.
- **Check against the plan.** The plan's RM2 row lists bands (<20 awful -2 ... >=240 wondrously impressive +8) that give 9 bedroom values. The wiki table has 10 rows including "Impressive +4". The plan's "somewhat impressive" 65-85 band maps to +4 and "slightly impressive" 50-65 to +3. The names differ from the wiki's, so check them against the colony sim's `RoomStat` band names when E finalises the bands. The barracks column is not in the plan at all.
- The dining-room and rec-room tables are on a part of the Thoughts page I could not read (the page was truncated at 100k of 210k characters). **[unsourced here: dining/rec/hospital/prison-cell rows.]**

### 3.2 MineColonies
No room-based mood. `HappinessConstants` has only homelessness (`COMPLAIN_DAYS_WITHOUT_HOUSE` 7, demands 14) and `SLEPTTONIGHT`. Nothing to port beyond "no bed for 7 days = complaint".

### 3.3 Foundry now
- `rooms.rs` (RM1) computes roles and stats and exposes `Camp::bedroom_of / dining_room_of / rec_room_of`. Mood is untouched.
- `camp.rs:2171` builds mood from `people::mood + traits::mood_offset + beauty + recreation + guilt + mind buffs + garments`. The `beauty` term is the old camp-wide "art lifts everyone up to +5" that RM2 replaces.
- `traits.rs::mood_offset` already has the no-bed traits (Ascetic +3, Greedy -8, Jealous -8) via `MoodCtx.has_bed`.
- `mind.rs::Buff` is a timed buff list. It can be reused for 1-day thoughts.

### 3.4 Missing
- The whole table, plus own/shared/barracks classification (barracks = a bedroom with 2+ sleepers; role scores are E's).
- Detectors for "slept outside / no bed", "ate without table", "ate raw food", "disturbed sleep". They need hooks in the sleep and eat code in `camp.rs`.
- A generic thought engine (name, value, duration, stack limit, stack multiplier, nullified-by traits). This is the real missing piece: build it once and RC1 thoughts, death thoughts and social thoughts all hang off it. **Proposed:** `src/core/thoughts.rs` with a saved `Thought {tag, value, until, stack}` list on `Mind`; mood sums `value x stack multipliers`.
- Death thoughts (Thoughts page): colonist died -3 6 d; witnessed ally death -5 2 d (stack 5); traveller died -12 10 d; friend died -10 20 d; rival died +10 10 d; family -8..-20 over 30 d. Foundry has `SawDeath` only as a memory event, with no mood effect. Psychopath and Bloodlust nullify some of them.

## 4. Traders (FEATURES 78, RC2)

### 4.1 the colony sim (Trade page)
- **Prices.** Colony sells at 60% and buys at 140% of market value. Negotiator Social skill improves both (the exact curve is **[unsourced]**). Settlements give a flat 2% discount. Item-class sell multipliers (sell only): furniture x0.7, sculptures x1.1, weapons x0.2, techprints x0.1.
- **Caravan schedule.** Five possible dates per 60-day year, at least 6 days apart, none in the first 5 days. The visit chance depends on how many of the 4 eligible factions are neutral or allied:

| Non-hostile factions | 0 | 1 | 2 | 3 | 4 |
|---|---|---|---|---|---|
| Visit chance | 0% | 60% | 73.3% | 86.7% | 100% |

- **Trader kinds:** bulk goods, combat supplier, exotic goods, shaman merchant, slaver, war merchant. Each accepts only its own categories. Orbital traders are out of scope for a medieval start.
- **Silver.** Traders carry limited silver; goods beyond it are given free. Faction bases hold 800-3000.
- **Goodwill.** Calling a friendly faction's caravan via comms costs 15 goodwill, once per faction per 4 days. Trading gives +1 goodwill per 500 silver traded (Factions page). Selling a prisoner gives colonists -3 mood.

### 4.2 MineColonies (Tavern visitors; no traders)
`MC/core/colony/buildings/modules/TavernBuildingModule.java`:
- A visitor spawns while the tavern has fewer than `3 x level` visitors.
- The spawn delay is `rand(0..3000) + (6000 / level) x citizens / maxCitizens` ticks, counted in steps of 500.
- Each visitor has a skill level and a recruit cost (an item stack). `RecruitmentItemsListener.getRandomRecruitCost` picks a rarity from a gaussian around `limit/2` where `limit = 3 x level + 1`, clamped 1..limit-1; the count gets +0..2.
- A story line `recruitstory1..MAX_STORY` comes with each visitor.
- Visitors walk in via the gate house if one exists.

### 4.3 Foundry now (`traders.rs`)
- **Prices and schedule:**
  - `SELL_MULT` 0.6, `BUY_MULT` 1.4.
  - `social_mult` is 1 + 3% per level from 1 to 10, so up to +27%.
  - `YEAR_DAYS` 60, `FIRST_DAY` 5, `MIN_GAP_DAYS` 6.
  - `arrival_day` adds 6 + roll%13 days per caravan, a mean gap of 12 days, so about 5 a 60-day year. This is a fair match, not a fixed five dates.
  - `friendly_chance(goodwill)` = 0.6 + 0.4 x goodwill/100, with **one** goodwill number 0..100 (default 50 in `TradeState`). It is not the wiki's 4-faction table.
  - Silver is emeralds. `Kind::purse`: bulk 80-139, combat 60-109, exotic 160-259, slaver 100-179.
- **Kinds:** bulk (weight 4), combat (3), exotic (2), slaver (2). The wiki's shaman and war merchant are missing.
- **Slaver** sells captives (`Captive`, `captives_step`); bought ones become prisoners (`prison::Kind`).
- **Goodwill** changes only in `traders.rs`: killing the trader -20 (line 586), +1 on a sale or purchase (643, 666). No decay, no factions.
- **Hirelings:** `events.rs::hireable` for a fee, free after a one-day Tavern stay (`stay_done`).

### 4.4 Missing
1. The 4-faction visit table and per-faction trader identity (section 7).
2. Goodwill from trade by value (+1 per 500 silver) instead of +1 per click, and a "call a caravan" action (-15, once per faction per 4 days).
3. Selling a prisoner: -3 mood for 4 days.
4. Item-class sell multipliers (furniture x0.7, sculptures x1.1, weapons x0.2). Check `traders::value()` for how classes are valued. Sculptures exist (RM5), so x1.1 matters.
5. The "accepts only its own categories" rule per trader kind. **[Verify in `trade_act`: I did not confirm whether traders buy anything with a `value()`.]**
6. MC-style Tavern scaling (cap `3 x level`, recruit cost by level). Foundry has one visitor at a time with a 4-day cooldown. **O7:** adopt MC's cap and cost-item model, keeping "stay a day, join free" as the alternative. Recommendation: yes, since the owner said to copy MineColonies tavern behaviour.
7. Inspired trade (+18%, see 2.4) and the Social-skill curve **[unsourced]**.

## 5. Events (FEATURES 79, RC3)

### 5.1 the colony sim (Events page)
- **Raid size** is "raid points". Weights (vanilla): raid 7.40, manhunter pack 2.0, mass insanity 1.3, infestation 2.7, defoliator/droner 2.0 each. Manhunter packs get +40% points. Mechanoids need 300 points; infestations 400+.
- **Arrival modes:** assault (map edge, may stage first), centre drop, scatter drop. Strategies: smart, sappers, breachers, siege. Tribal factions cannot use drop pods or siege.
- **Storyteller cycles:** OnDays/OffDays with a set number of major events (steady storytellers); a chaotic one fires them at random.
- **Hostile faction events** trigger when relations drop to -75 or worse.
- **Wanderer joins:** a random person forces their way in; you have 24 hours to accept or reject, and rejecting carries the same penalty as banishing a colonist.
- **Traders and visitors:** land traders come from non-hostile factions. Visitors carry fewer goods and fight mutual enemies.
- **Peace talks** move goodwill: triumph +100 to +110, success +60 to +70, backfire -10 to -20, disaster down to -50. Destroying a bandit camp gives +8 goodwill and 2000-3000 silver.
- **Refugee chased** and **ship chunk / pod crash** are named but **not detailed** in the part of the page I could read [unsourced]. Returning a rescued faction member healthy gives +16 (Factions page).

### 5.2 MineColonies (raids)
`MC/core/colony/events/raid/RaidManager.java`:
- `canRaid`: not peaceful, raids enabled in config, and a player present in the colony.
- Raid size: `1 + min(maxRaiders, (raidLevel / 60) x difficultyModifier x (1 + 0.05 x nearbyPlayers) x (0.85 + rand x 0.3))`, with `MIN_REQUIRED_RAIDLEVEL` = 75.
- Difficulty modifier: `(raidDifficulty / 10 + 0.2) x configDifficulty x worldDifficulty/2`. `raidDifficulty` runs 1..14 and starts at 7.
- Adaptive: at night fall, if the last raid killed more than 15% of the colony, difficulty drops by `lostPct / 0.15` and the next raid is delayed (40% of the average nights between raids); if fewer than 5% were lost, difficulty rises by 1.
- Raid kinds in `events/raid/`: barbarian, pirate (ground and ship), drowned pirate, norsemen, egyptian, amazon, horde.
- Raids happen at night; `nightsSinceLastRaid` drives frequency (config `averageNumberOfNightsBetweenRaids`). Spawn points keep at least 35 blocks from buildings; large raids split by `BIG_HORDE_SIZE`.
- `getColonyRaidLevel` itself (building-level weights) was not traced **[unsourced]**.

### 5.3 Foundry now (`events.rs`)
- Four events (`Kind`): Wanderer (3-day cooldown), Refugee (5), Crash (7), Visitor (4). The first can fire on day 3 (`FIRST_EVENT_DAY`); the next roll comes 1-3 days after the previous.
- **Wanderer.** `Role::Wanderer`; skill and level from `skills(seed)`; walks to the meeting spot; leaves after `STAY_MAX` 3 days. The colony sim gives 24 hours and a reject penalty; Foundry gives 3 days and no penalty.
- **Refugee.** Spawns 2-4 `World::spawn_raiders` behind them. `Role::Refugee { sheltered }` joins after `SHELTER_FOR` 1000 ticks in shelter and out of danger.
- **Crash.** Downed survivor with `DOWNED_FOR` 2 days to be rescued; rescue to a hospital bed (`Rescue::Resting`, heals for `HEAL_FOR` 6000) and they may join, or `/foundry survivor capture` sends them to a cell.
- **Visitor.** Tavern visitor, free after `TAVERN_STAY` one day.
- **No raids on the colony at all.** `spawn_raiders` is called only by the refugee event (`events.rs:311`). Hostile pressure comes only from vanilla mobs (`camp.rs:1224`). The colony sim's raid system and MC's `RaidManager` have no Foundry counterpart.

### 5.4 Missing
1. **Faction raids** (the main gap):
   - **Points.** A colony threat score from wealth (colonists, buildings, stock; E's wealth stat) with a minimum (MC uses 75).
   - **Size.** MC's formula above (GPL, and the owner has said to copy MineColonies).
   - **Scheduling.** Night-based with adaptive difficulty (MC 15%/5% rule) or the colony sim storyteller cycles. **O8:** pick one. Recommendation: MC's, since it exists, is simple and gives a feedback loop.
   - **Faction link.** A raid belongs to a hostile faction (section 7) and uses that faction's raiders: pirates use `pillager/vindicator/evoker`, tribes use barbarians. `prison::Kind::of_entity` already maps them.
   - **Strategies.** Assault first; siege/sapper later. Guards already fight via `threats`.
   - **Safeguards.** Peaceful difficulty = no raids (MC `canRaid`); a config toggle.
2. **Other the colony sim events** worth the scale: manhunter pack (vanilla mobs gone hostile), mass insanity (forces mental breaks on several colonists; low priority), peace talks and quests (goodwill table). Infestations do not fit a medieval start.
3. **Wanderer** needs the 24-hour answer window and the reject penalty if the owner wants 1:1 (**O9**: the current 3 days is gentler).
4. **Quests** such as destroying a bandit camp (+8 goodwill, 2000-3000 silver) need a camp structure. Parked.
5. **Killing guests.** Killing a visitor or refugee has no goodwill effect (the colony sim: -5 per allied visitor death, Factions page).

## 6. Social interactions and relationships (new gap)

### 6.1 the colony sim (Social page)
- **Random interactions:**

| Interaction | Opinion | Duration | Weight | Also |
|---|---|---|---|---|
| Chitchat | +0.66 | n/a | 1 | |
| Deep talk | +15 | 20 d | 0.075 x compatibility | |
| Kind words | +15 | 20 d | 0.01 | +5 mood 2 d, kind initiators only |
| Slight | -5 | 20 d | 0.02 | |
| Insult | -15 | 20 d | 0.007 | -5 mood 2 d |

  Stack limit 10 with x0.9 per stack.
- **Negative-interaction weights** are scaled by the initiator's opinion of the target (-100 x6, -50 x4, -25 x2, 0 x1, 50 x0.1, 100 x0), by compatibility (-2.5 x4 down to 3 x0.4) and by the Abrasive trait (x2.3).
- **Social fights:** see 2.4.6.
- **Event opinions:** Harmed me -15 (10 d), Botched surgery -20 (90 d), Rescued me +15 (stack 3) or +25 (30 d), Recruited me +20 (120 d), Crashed together +25 (20 d), Sold my loved one -10 (120 d).
- **Relationships:** friend at opinion 20..100, rival -100..-20. Spouse/fiancé +30, lover +35, ex -15, parent/child +30, sibling +20. Compatibility is hidden: `0.45 x (1 - min(2, ageDiff/10))` plus a per-pair random (mean 0.3).
- **Romance:** attempts once per 12 days for pawns over 16, with success from opinion, ages and looks. Thoughts: rebuffed -10 (5 stacks), failed romance -15, rejected proposal -30; honeymoon +40, lovin' +10 (3 stacks), broke up -50, affair -70. Lovers become fiancés (proposal), then spouses (ceremony).

### 6.2 MineColonies
Nothing of use. It has a `SOCIAL` happiness modifier (`HappinessConstants`) and `ReproductionManager.java` for children, but no opinions between citizens and no romance. I did not read the parent/partner data model **[unsourced]**.

### 6.3 Foundry now (`people.rs`, `camp.rs`)
- `Bonds` = per-colonist and per-player scores -100..100. `Standing`: rival (<= -40), cold, neutral, friendly (20-49), friend (50+). The colony sim counts friend from 20. **O10:** thresholds differ.
- `Camp::bond` changes a bond both ways, scaled by traits (Kind x2, Abrasive halves positives, two Abrasive flip the sign, Psychopath ignores positives, looks via `appeal`, `work_ethic_opinion`).
- `worked_beside`: colonists finishing work within 8 blocks and 200 ticks of each other get +1, or -3 with a 5% chance (times the quarrel multiplier). So every social event is work-adjacent rather than a timed chat.
- Bonds feed mood: `people::mood` adds `0.3 x average colonist bond` and `0.3 x player bond`. No per-interaction thoughts, no durations, no decay.
- `EventKind::Friend / Rival` are memory records only.

### 6.4 Missing
- Timed opinion modifiers ("Insulted -15 for 20 days") instead of a permanent score, and opinion decay. Needs the thought engine of 3.4 in an `opinion` flavour.
- A social interaction loop: pairs near each other roll chitchat / deep talk / kind words / slight / insult by the weights above. It also supplies the opinion that the warden talk uses (prison, 1.1) and starts social fights.
- Social fights as non-mood breaks.
- Romance, marriage and family. **O11:** recommend deferring; MC has none either. Keep only the death-of-loved-one thoughts for now.
- Opinion effects tied to RC1: "Recruited me" +20 120 d, "Rescued me" +25 30 d (a colonist carried to a bed), "Sold my loved one" (slaver).

## 7. Faction and goodwill model sized for Foundry (proposal)

Goals: small, saved per colony, tied to systems that exist (caravans, captives, prisoner release, raids), and 1:1 with the wiki numbers wherever the wiki gives them.

**Factions.** Each camp has 4 neighbouring NPC factions, seeded from the camp seed at founding (names from a list in `data/`).

| Slot | Kind | Start | Natural range | Behaviour |
|---|---|---|---|---|
| 1 | Civil settlement | 0 (neutral) | -50..+50 | traders; drifts toward range |
| 2 | Civil / guild | 0 | -50..+50 | traders |
| 3 | Rough union | -85 | -100..-80 | hostile start; can be improved to neutral at 0 |
| 4 | Pirates/raiders | -100, locked | n/a | permanently hostile; raids; release gives no goodwill |

Wiki: civil unions -50..50, fierce tribes -100..-80, pirates and savage tribes locked at -100.

**State** (replaces `TradeState.goodwill: i32`): `factions: Vec<Faction { id, name, kind, goodwill: i32, last_call: u64 }>` saved in the camp JSON with `#[serde(default)]`. Migrate old saves by writing the old value into the two civil slots.

**Status.** Hostile at -75 or worse; becomes neutral at 0 or above; ally at +75 or above and stays ally until it falls to 0 (Factions page).

**Natural drift per day.** Above the natural maximum it falls 0.4; below the natural minimum it rises 0.2 (Factions page).

**Goodwill table** (Factions, Prisoner and Trade pages):

| Event | Change |
|---|---|
| Release a healthy prisoner of faction F | +12 (+15 if it moves toward natural); none for pirates/savage (locked) |
| Fulfil a trade request | +12 |
| Trade | +1 per 500 silver traded (**O12:** emerald ratio; propose 1 goodwill per 50 emeralds) |
| Gift (below 0) | +1 per 40 silver |
| Gift (0..75) | diminishing |
| Gift (75+) | +1 per 160 silver |
| Return a rescued member healthy | +16 |
| Call a caravan | -15 (once per faction per 4 days) |
| Damage a member | ranged damage x1.5, melee damage x2 |
| Kill an ally visitor | -5 |
| Strip a downed member | -40 |
| Take organs/limbs without cause | -20 |
| Arrest a visiting member | set to -76 |
| Capture a neutral/allied member | hostile (-76 or worse) |
| Kill the lead trader | -20 now in Foundry (the wiki gives no number; keep) |

**Wiring.**
1. `traders::friendly_chance` becomes the 4-faction table (0/60/73.3/86.7/100%) over **non-hostile** factions, and the caravan comes from one of them. Kinds follow faction kind: pirates sell no goods, the rough union brings combat, civil settlements bring bulk, exotic and slaver. **O13:** can the player choose which faction's caravan to call?
2. `prison::Capture.angers_faction` and `Outcome::Released.goodwill` get a faction id. Raiders belong to the hostile faction that sent them, so release gives nothing (as in the colony sim). Innocents (crash survivors, slaver captives, arrested travellers) belong to a civil faction: capture is -76 and release is +12.
3. Raids (5.4.1) draw from hostile factions; peace-talk quests can come later with the wiki's outcome table.
4. UI: a "Neighbours" page in the town hall screen (`hall.rs`, `screens.rs`) with name, kind, goodwill bar, status and last call; `/foundry factions` for debug.
5. Tests: follow `trade_tests.rs`. The existing goodwill tests at lines 422-450 and 764-768 need updating.

Size estimate: `src/core/factions.rs` of about 250 lines plus tests; touch points in `traders.rs` (3 places), `jail.rs` (release/capture), `events.rs` (kill/arrest) and `hall.rs` (page).

## 8. RC4 Hospitals (people side only; body/surgery is C)

- **the colony sim:** the hospital is a room role (stats, E). Patient mood effects (bed, cleanliness) belong with E and C.
- **MineColonies:** `MC/core/colony/buildings/workerbuildings/BuildingHospital.java` has max level 5 and a `bedMap` (bed to patient id, 0 = empty). In `CitizenDiseaseHandler` a citizen can fall sick with a random chance (`DISEASE_FACTOR = 100000/3`, scaled by config and the citizen's modifier). A sick citizen goes to a hospital bed and a doctor cures with the disease's ingredients. `HospitalAssignmentModule` assigns patients to beds. Happiness `HEALTH` complains after `COMPLAIN_DAYS_SICK` 7 and demands at 14.
- **Foundry now:** `camp.rs::hospital_beds` (beds inside a finished Doctor workplace plot), `plan_sickbed` (a free hospital bed, else the own bed), `has_doctor`. The unit test `the_injured_lie_in_hospital_beds_where_doctors_treat_them` covers it. The crash survivor path uses the hospital (`Rescue::Resting`).
- **Missing on the people side:**
  - Complaint timers (sick 7 days = complaint, 14 = demand), feeding the RM4 request board.
  - The doctor's "Rescued me +25 opinion" thought.
  - Assignment by hospital level (MC's `HospitalAssignmentModule`; Foundry takes the first free bed).
  - Patient room thoughts (E) and disease onset and ingredients (C).

## 9. Owner decisions in one list

| # | Question | Recommendation |
|---|---|---|
| O1 | One scale rule for all the colony sim mood points (x1 or x2 on -100..100) | x2, stated in the plan; fix the trait numbers |
| O2 | Keep Foundry's "low mood speeds prison breaks" | Remove (wiki: mood does not change it) |
| O3 | Arrest of colonists/guests/travellers in scope | Yes, needed for the traveller case and goodwill -76 |
| O4 | Keep risk rising per day under threshold | Keep |
| O5 | Which extra break types | jailbreaker, bedroom tantrum, corpse obsession; skip animal/drug breaks |
| O6 | Inspiration mood cut-off | Decide after O1 (wiki: above 49% of 0-100) |
| O7 | Adopt MC Tavern model (cap 3 x level, cost items) | Yes |
| O8 | Raid scheduler | MC night-based with adaptive difficulty |
| O9 | Wanderer answer window 24 h (wiki) vs 3 days (Foundry) | 24 h for 1:1, or keep gentle |
| O10 | Friend threshold 20 (wiki) vs 50 (Foundry) | Move to 20 and remap |
| O11 | Romance/marriage/family | Defer |
| O12 | Emerald to silver ratio for goodwill | 1 goodwill per 50 emeralds |
| O13 | Player picks which faction's caravan to call | Yes, as the colony sim |

## 10. Suggested order of work
1. Fix the carry-restart loss (1.4.2). It is a data-loss bug and small.
2. Thought engine `thoughts.rs` (3.4). Sections 1, 3, 5 and 6 all need it.
3. `factions.rs` and the goodwill wiring (7). It unblocks release, capture, caravans and raids.
4. RM2 room thoughts (3), reading E's room stats.
5. Raids from hostile factions (5.4), using the MC size formula.
6. Break extras: population scaling and weights (2.4), then jailbreaker, bedroom tantrum, corpse obsession.
7. Inspirations (2.4.5).
8. Social interaction loop and fights (6), then complaint timers (8).

## Appendix: source gaps to close before building
- Thoughts page past 100k characters: dining room, rec room, hospital and prison-cell rows, and the "Ate without table" nullifiers.
- Events page last 21k characters, plus the Quests and Raid pages for refugee-chased and ship-chunk numbers.
- Prison-break base interval and recruit-chance formula (not on the wiki page).
- MC `getColonyRaidLevel` weights and the `averageNumberOfNightsBetweenRaids` default (config, not traced).
