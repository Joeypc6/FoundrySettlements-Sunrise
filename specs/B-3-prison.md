# B-3 prison: carry-loss fix, break rule, faction-aware release/capture, prison thoughts, arrest

Rows: FEATURES 54 (RC1). Proposed new row **NEW-B13** "Prisoners: persistent capture, arrest, faction goodwill, prison thoughts" (integrator assigns).
Research: `specs/research/B-people.md` section 1 (all of it). Conventions: `B-1-thoughts.md`. Lead decisions: O2 (remove mood from break speed), prisoner carry loss fixed as sketched, release goodwill reaches the faction, execution guilt 6 days, O3 arrest in scope.
One owner works this lane in two stages: **3a** (no dependencies; start now) and **3b** (after B-1 and B-2).

## Behaviour

### 3a. Carry persistence and no-drop (data-loss bug)
* **Transit record.** Before `World::capture` is called the camp pushes `Transit { carrier: ColonistId, kind: Kind, faction: Option<u8>, cot: Pos, since: u64 }` onto `Camp.jail_save.transit` (saved). `World::capture` failing removes it; success keeps it until `add_prisoner` ran. Capture and record are therefore never apart.
* **On load / chunk load:** each transit whose carrier is alive resumes as `Duty::Carry { picked: true }` toward its cot; a transit whose carrier is dead, gone or left for 2 x `DUTY_TIMEOUT` locks the captive at the cot at once (the prisoner appears in the cell). Never dropped.
* **Failed `w.jail`:** `carry` no longer returns done after `2 x DUTY_TIMEOUT`. It keeps the transit, retries every 200 ticks, re-picks a free cot if the old one is gone or taken, and if no cell exists the carrier waits at the prison door with a chat line once per day ("%s still holds a captive: no free cell"). If the carrier dies and a cell exists, the transit is resolved on the next pass by locking the captive at the nearest free cot.
* **Carrier dies and no cell exists:** only in that case is the captive lost; chat line "A captive was lost" and a `JailEvent::Lost`. (There is no world "un-capture" API; adding one is not in scope.)
* **Pre-pickup spare.** `Camp::sparing` becomes stateless for downed hostile raiders: spare when `Kind::of_entity(kind).is_some() && w.downed(handle) && (a free cot exists || any Transit is open)`. `spared` stays as a runtime fast path; a restart no longer exposes downed raiders to guards.
* Source: this is the sketch in research B 1.4.2 (a)-(c); no wiki rule.

### 3a. O2: prison-break speed ignores mood
`prison::break_rate(warden_on_duty, mood, iron_door)` -> `break_rate(warden_on_duty, iron_door)`: x2 with no warden on duty, x0.5 behind an iron door, nothing else. Mood keeps its effect on resistance talks, recruit chance and (via B-7) mental breaks. Source: colony-sim wiki "Prisoner" ("mood does not change prison-break chance"). The base interval 2-4 days stays a tuning value **[unsourced; wiki has no base interval]**.
Spread (unchanged, wiki-matching): origin cell always joins; each other cell within 20 blocks 50% (all prisoners in a joined cell take part; Foundry cells hold one cot, so per cot 50%). No warden for a full day: all flee (`prison::flee`, Foundry rule).
Kept as is: resistance ranges by kind (Foundry kinds; the wiki's one example is Warrior 5-9), `TALK_EVERY` 3000 ticks **[unsourced interval]**, `mood_factor` must be piecewise through the wiki points (mood -100 -> 0.2, 0 -> 1.0, +100 -> 1.5; test it, fix if linear), opinion factor 0.5/1.0/1.5 at -100/0/+100, `social_factor` +5% per level **[Foundry choice]**, recruit chance `0.3 + mood/200 + min(colony,40)/100` clamped 5-95% **[unsourced, wiki has no formula]**, restraints speed -65% not applied (prisoners never walk except escape/release; **[engine has no speed attribute]**).

### 3a. Event queue
`JailRt.events: Vec<JailEvent>` (runtime, cleared at the start of the next `jail_tick`, read without draining by B-4/B-11 consumers in the same camp tick): `Captured{kind,faction}`, `Released{id,kind,faction,healthy,was_colonist}`, `Executed{id,kind,guilty}`, `Escaped{id,kind}`, `Sold{kind}`, `Recruited{id,by}`, `Lost`. B-3b stops writing `camp.guilt` (the guilt thoughts come from these events, B-4).

### 3b. Faction link
* `prison::Capture` and `Prisoner` get `faction: Option<u8>` (set from the raid's faction by B-9, the guest's faction by B-8, the slaver's captive: a civil faction). Raiders without a known faction: the pirates slot.
* `Outcome::Released { goodwill }` is replaced by `Released { faction, goodwill }`; `jail_tick` calls `factions.change(faction, +12 | +15, now)` (B-2 `release_table`), none for locked factions. The chat line shows the real change. Source: Prisoner/Factions pages.
* `Capture.angers_faction` is read: capturing a member of a **non-hostile** faction (an `Innocent` kind, a downed neutral/allied visitor) calls `factions.set_at_most(id, -76)` (Factions page "capture a neutral or allied member"); it fires a `message.foundry_settlements.faction_angered` chat line.

### 3b. Execution and prison thoughts (defs in `jail.rs`, values raw, shown x2)
| Thought | Raw | Days | Stack | Who | Source |
|---|---|---|---|---|---|
| Executed guilty prisoner | -2 | 6 | 1 | all colonists except Psychopath | colony-sim wiki "Prisoner" |
| Executed innocent prisoner | -5 | 6 | 1 | all colonists | same |
| Colonist executed | -5 | 6 | 1 | all | same |
| Prisoner sold | -3 | 4 | 1 | all | same |
| Prisoner released (healthy) | +2 | 6 | 1 | all | colony-sim wiki "Thoughts" |
| Was imprisoned | -6 | 12 | no stack | the released **colonist** (and a recruited ex-prisoner **[unsourced: wiki says released colonist; apply to recruits too, constant `IMPRISONED_ON_RECRUIT`]**) | Thoughts + Prisoner |
| Colonist prisoner escaped | -4 | 6 | 5, mult 0.75 | all | Thoughts |
| Traveler arrested | -12 | 10 | 5, mult 1 | all | Thoughts |
* Execution guilt lasts **6 days** (was 2): `GUILT_FOR` removed; `camp.guilt` no longer written.
* A prisoner is **guilty** when its kind is hostile (raider kinds, as now) or, for `Innocent`, when it harmed the colony within the last day (`Prisoner.guilty_until`, set when an arrested guest fights back). The colony sim's 24 h rule is Prisoner page "harmed the colony in the last 24 h"; static for raiders is kept (research B 1.4.5).
* Euthanasia -3 not built (no euthanasia order).

### 3b. Arrest (O3)
* `Camp::arrest(guest_uuid | colonist_id, arrester, now) -> Arrest` for visiting guests (wanderer, refugee, visitor, caravan members) and, as the last step of this lane, own colonists.
* Success chance `0.5 + 0.05 x social_level` clamped 0.5..0.95 **[unsourced; wiki: "depends on Social skill"]**. Failure: the target goes berserk (guest: attacks the arrester for 1 day; colonist: `Cause::Debug`-style berserk via B-7) and counts as guilty for a day.
* Success: the target becomes a prisoner (`Kind::Innocent`, faction = the guest's), takes the first free cot, "Traveler arrested" thought for all colonists, faction goodwill `set_at_most(-76)`. An arrested colonist keeps its record (`Prisoner.was_colonist`); released later it gets "Was imprisoned"; an escape gives "Colonist prisoner escaped".
* Command: `/foundry arrest <name>`; the warden desk menu lists arrestable guests (screen hook).

### 3b. Cell mood
`cell_mood(lit, decor, food)` placeholders replaced by: the cell room (`rooms.rs`, role prison cell) light and impressiveness thought `room_mood::impressiveness_mood(i, true)` raw (table from B-5, doubled) **[unsourced: the Thoughts page rows for prison cells were not readable]**; `lit` from the cell's light level when the `World` reports it, else true.

### 3b. Hooks other lanes use
* `Camp::start_jailbreak(&mut self, w, breaker, now) -> bool`: opens the nearest occupied cell's door and starts the escape for everyone in the cells it reaches (B-7 jailbreaker break).
* `prison::recruit_roll(.., forced: bool)`: `forced` skips the resistance and roll (B-10 inspired recruitment).
* `Camp::sell_prisoner(id, now) -> Option<Kind>` removes a prisoner for a sale and emits `Sold` (B-6 wires the trade act).

## Data model
`Camp.jail_save: JailSave { transit: Vec<Transit> }` (saved, `#[serde(default)]`); `Prisoner` gets `faction`, `guilty_until`, `was_colonist` (all `#[serde(default)]`). `Colonist.duty` stays unsaved (the transit record replaces it).

## UI / menus
Prison page (`Screen::Prison`) lists faction name and "Guilty/Innocent" per prisoner (screens.rs hook, integrator). Chat lines: `message.foundry_settlements.faction_angered`, `.captive_waiting`, `.captive_lost`, `.arrest_failed`, `.arrested`. Lang German by generator.

## Owned files (exclusive)
- `src/core/jail.rs`, `src/core/prison.rs`, `src/core/jail_tests.rs` (existing tests that expect `break_rate(.., mood, ..)`, `Released { goodwill }` or the 2-day guilt are updated in place)
- Integrator hooks: `camp.rs` (`jail_save` field, load-time transit resume, removal of the `guilt` term after B-4), `engine/commands.rs` (`/foundry arrest`), `screens.rs` (prison page lines), lang.

## Unit tests (`jail_tests.rs` + `prison.rs` tests)
1. `capture_writes_transit_first` and `failed_capture_removes_transit`.
2. `carry_survives_save_load`: save mid-carry, reload, captive ends in the cell.
3. `dead_carrier_locks_captive_on_load`.
4. `failed_lock_up_never_drops`: `w.jail` refuses for 10 000 ticks; the captive is still held; when it works the prisoner appears; no `Lost` event.
5. `carry_repicks_cot`: the target cot is taken meanwhile; another free cot is used.
6. `sparing_survives_restart`: after reload a downed raider with a free cot is still spared.
7. `break_rate_ignores_mood`: equal at mood -100 and +100; x2 without warden, x0.5 with iron door.
8. `mood_factor_points`: 0.2 / 1.0 / 1.5 at -100 / 0 / 100.
9. `release_reaches_faction`: civil prisoner +12 (or +15 toward natural); pirate prisoner 0.
10. `capture_of_neutral_angers`: faction goodwill <= -76 and status Hostile.
11. `execution_thoughts`: guilty -2 x2 for non-psychopaths for 6 days, none for a psychopath; innocent -5; at day 6 they expire.
12. `escape_and_sale_thoughts`: colonist prisoner escaped -4 (stack 5, 0.75); sold -3 for 4 days.
13. `arrest_success_and_failure`: seeded rolls both ways; success -> `Traveler arrested` -12 for all and faction <= -76; failure -> berserk flag.
14. `start_jailbreak_opens_cells`.
15. `old_save_loads` (no `jail_save`).

## PC test step (mode `prisoners`, step P3)
Prison with 2 cells. Spawn a pillager, hurt it to a third, a colonist carries it to a cell. While carried, save and quit to the menu and reload: the pillager is in the cell (`evidence/prisoners-p3a.png`). Release it: chat "+0 goodwill" for the pirates, then repeat with `/foundry captive civil` (an innocent of a civil faction): release shows +12 and `/foundry factions` agrees. Arrest a visiting wanderer via `/foundry arrest`.

## Dependencies
3a: none. 3b: B-1 (thought defs), B-2 (factions). B-9/B-8 supply `faction` at capture; B-6 wires `sell_prisoner`; B-10 uses `recruit_roll(forced)`.
