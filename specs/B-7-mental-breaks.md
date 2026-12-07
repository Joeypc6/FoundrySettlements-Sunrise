# B-7 mental breaks: thresholds on the new scale, commonality weights, population ramps, six more break types

Rows: FEATURES 66 (MB1), 67 (MB2 visuals for the new types). Proposed new row **NEW-B2** "Break weights, population ramps and extra break types". Inspirations are lane B-10.
Research: `specs/research/B-people.md` section 2. Conventions: `B-1-thoughts.md`. Lead decisions: O1 (x2 scale), O4 keep the rising risk, O5 (jailbreaker, bedroom tantrum, corpse obsession), "add the colony-sim weights, the population ramps and the missing types".

## Behaviour

### 1. Thresholds (O1)
Level = `2 x percent - 100` (B-1). The colony sim's minor threshold is 35% (colony-sim wiki "Mental_break"), major 4/7 of it (20%), extreme 1/7 (5%), the minor clamped to 1-50%. Foundry: **-30 / -60 / -90** (`2 x 35 - 100`, `2 x 20 - 100`, `2 x 5 - 100`). Today they are -50/-71/-93 (a different mapping, research B section 0). `thresholds(traits)`: `minor = -30 + (traits::break_threshold(traits) - (-50))` clamped to [-98, 0] (the trait deltas in `traits.rs` stay: Iron-willed -18, Steadfast -9, Nervous +8, Volatile +15, Neurotic +8, Very neurotic +14, Too smart +12 **[unsourced: the wiki values were not read; the existing deltas are kept]**); major `= -100 + span x 4/7`, extreme `= -100 + span / 7`, `span = minor + 100`. `traits.rs` is not edited (owned by B-1).
**Balance note:** at -30 breaks start sooner than at -50; the mood sum is not the colony sim-calibrated, so this is verified in the PC step and the constant `BASE_MINOR = -30` is one line to retune.
Mean time between breaks (unchanged, Mental_break page): minor 4 days, major 0.8, extreme 0.5. **O4:** the Foundry rise (+1x per day under the threshold up to `RISE_DAYS` 4) stays.

### 2. Durations (checked, no change for the 13)
Foundry ticks = the colony sim ticks x 0.4. Existing values already equal the wiki's: sad wander 40-60k -> 16-24k, food binge 25-45k -> 10-18k, hide 40-60k -> 16-24k, insulting 25-45k -> 10-18k, tantrum 8-12k -> 3.2-4.8k, daze 70-90k -> 28-36k, bender 40-60k -> 16-24k, berserk 40-60k -> 16-24k, fire 6-10k -> 2.4-4k, catatonic 100-300k -> 40-120k, murderous rage 100k -> 40k. (The research doc's "3 durations differ" is wrong.)

### 3. Weights (commonality; Mental_break page)
`pick` becomes weighted: `weight(kind) x ramp(kind, colony)` over `candidates`:

| Tier | Kind | Weight |
|---|---|---|
| Minor | food binge 0.8, sad wander 0.5, hide in room 0.5, insulting spree 0.5, targeted insulting spree 0.5 | as listed |
| Major | social/other drink binge ("bender") 1, daze 1, daze (short) 1, tantrum 0.333, targeted tantrum 0.333, bedroom tantrum 0.333, corpse obsession 0.4, hide in room (also major in Foundry) 0.5 **[Foundry choice]** | as listed |
| Extreme | berserk 1, fire starting 1, catatonic 1, jailbreaker 1, murderous rage 1, run wild 0.5, give up 1 (x ramp), (slaughterer 0.75 not built) | as listed |
The wiki does not say how weights combine; Foundry normalises over the available candidates.

### 4. Population ramps (Mental_break page)
`n` = colonists, not prisoners. Murderous rage and run wild: **10x rarer at 2 colonists, rising linearly to normal at 7+**: `ramp = 0.1 + 0.9 x (n - 2) / 5` for 2 <= n < 7 (n <= 2 -> 0.1; n >= 7 -> 1.0). Give up and leave: **never at 7 or fewer**; weight 0.2 at 8 rising linearly to 1.0 at 12+: `ramp = 0.2 + 0.8 x (n - 8) / 4` for 8 <= n < 12. `MindRules.min_leave` is no longer read (kept in saves, `#[serde(default)]`, unused; `/foundry mind` no longer shows it).

### 5. New break types (durations are the colony sim ticks x 0.4)
| Kind | Tier | Duration (Foundry ticks) | Weight | Condition / behaviour | Source |
|---|---|---|---|---|---|
| Targeted insulting spree | Minor | 10 000-18 000 | 0.5 | picks one victim among other colonists and insults only them; the victim's insulted thoughts stack to 10 (-5 raw each x 0.9^n -> about -33 raw, -65 shown) | Mental_break page ("up to -33 mood on the victim at 10 stacked insults"), Social page |
| Short daze | Major | 1 000-36 000 | 1 | like daze with a random length; "doubles daze chance" with daze | Mental_break page (2.5-90k) |
| Targeted tantrum | Major | 16 000-24 000 | 0.333 | picks one block or container once and smashes only it (`Target::Block(Pos)`); ends when it is gone or time is up | Mental_break page |
| Bedroom tantrum | Major | 16 000-24 000 | 0.333 | only with an assigned bedroom (`Camp::bedroom_of`); smashes blocks that belong to that room; ends when the bedroom is unassigned (bed claim released) | Mental_break page |
| Corpse obsession | Major | 20 000-28 000 | 0.4 | needs at least one memorial (`Camp.memorials`); the colonist walks to the nearest memorial position and keeps vigil beside it. The colony sim digs up the corpse; Foundry has no corpses (theme C, D6) so this is the **simplified form [proposed]** | Mental_break page (50-70k) |
| Jailbreaker | Extreme | 24 000 (fixed) | 1 | needs a prison with at least one prisoner; the colonist walks to the nearest occupied cell, opens it and `Camp::start_jailbreak` (B-3) sends the prisoners out; ends after the duration or when the colonist is downed | Mental_break page (60k) |
Not built (their systems are absent): social/hard drug binge (Foundry's bender stays the drink version, which is the wiki's "social drug binge" in spirit), sadistic rage (no Sadist trait), slaughterer (tamed animals), fire-starting random MTB 50 d (the spree is only a break).

### 6. Other numbers that move to the engine (B-1)
* Catharsis: raw +40, 3 days, stack 5, **mult 0.75** -> `ThoughtDef`. **LEAD-APPROVED CHANGE 2026-12-06:** the multiplier was 0.5 (Mental_break page text gave none); the Thoughts page table (colony-sim wiki "Thoughts", fetched in REVIEW.md finding 14) lists Catharsis +40, 3 days, stack 5, mult 0.75. Code: `mind.rs::catharsis_total` uses `0.75^k` instead of `2^-k`, so totals become **80 / 140 / 185 / 219 / 245** (was 80/120/140/150/155); test `catharsis_stacks_with_diminishing_returns` (`mind_tests.rs`) updated to those values; B-1 test 5 and its def follow (x2 B-1 scale: 160/280/370/438/490). Owner of the edit: whoever lands B-7/B-1 first. `Mind.buffs` is read once from old saves and converted into `Colonist.thoughts`; `catharsis_total` / `mood_effect` remain as thin wrappers until nothing calls them.
* Insulted thought: raw **-5**, **2 days**, stack 10, mult 0.9 (Social page: Insult -5 mood for 2 days). Was -6 / 1 day. `INSULT_MOOD` / `INSULT_FOR` change; `INSULT_OPINION` becomes -15 (Social page "Insult -15 opinion, 20 d") applied as a timed opinion by B-11 (until B-11 lands it adds -15 to the bond).
* Attacked: `ATTACKED_MOOD -12 / 2 d` stays (Foundry's own); `ATTACKED_OPINION` becomes -15 for 10 days ("Harmed me", Social page), timed via B-11.
* Tortured Artist payoff (50% inspired creativity after a break, not after run wild / catatonic) is B-10.

### 7. MB2 visuals for the new kinds (`break_visual.rs`)
`visual_name`: targeted insult -> "insulting"; short daze -> "sad"; targeted/bedroom tantrum -> "tantrum"; corpse obsession -> "sad"; jailbreaker -> "rage". No new client assets.

## Data model
`BreakKind` gains `TargetedInsult, ShortDaze, TargetedTantrum, BedroomTantrum, CorpseObsession, Jailbreaker` (19 in all; `ALL`, `word`, `line`, `tier`, `duration`, `visual_name`, `parse` extended; saves hold the `word`). `Target::Block(Pos)` and `Target::Spot(Pos)`; `PickCtx` gains `bedroom: bool, memorial: bool, prisoners: usize, colony: usize`. Old saves load unchanged.

## UI / menus
`/foundry break <name> <kind>` accepts the new words (`targeted_insult, short_daze, targeted_tantrum, bedroom_tantrum, corpse, jailbreak`); `/foundry mind` shows thresholds -30/-60/-90 in the new scale. Lang `mind.foundry_settlements.break_*` for the six, German by generator.

## Owned files (exclusive)
- `src/core/mind.rs`, `src/core/break_visual.rs`, `src/core/tests/mind_tests.rs` (existing threshold/duration/pick tests updated in place)
- Integrator hooks: `camp.rs` (`PickCtx` fields filled at the break check, `Target::Block` smash path), `engine/commands.rs` (new kind words), lang.

## Unit tests (`mind_tests.rs`)
1. `thresholds_new_scale`: no traits -> [-30, -60, -90]; Iron-willed -> minor -48 clamp rules, Volatile -> -15.
2. `weights_normalised`: a seeded 10 000 picks in the minor tier approach 0.8:0.5:0.5:0.5:0.5; tantrum is picked ~3x less than daze in the major tier.
3. `ramp_murderous_rage`: n = 1, 2 -> 0.1; 3 -> 0.28; 7 -> 1.0.
4. `ramp_give_up`: n = 7 -> never; 8 -> 0.2; 10 -> 0.6; 12 -> 1.0; 20 -> 1.0.
5. `durations_match_wiki_x04`: every kind's `duration` range equals the table (13 old + 6 new).
6. `jailbreaker_needs_prisoner`: candidate only with `prisoners > 0`; not for prisoners themselves.
7. `bedroom_tantrum_needs_bedroom`; `corpse_obsession_needs_memorial`; `targeted_insult_needs_two_others`.
8. `targeted_insult_stacks_to_minus_65`: ten insults from one source -> victim thought total -65 (x2 of -32.6).
9. `catharsis_matches_thoughts_engine` and `old_buffs_convert_on_load`.
10. `visual_names_for_new_kinds` (`break_visual.rs`).

## PC test step (mode `breaks`, step P7)
Seven colonists, one at mood -35: within a few in-game days a minor break fires (`/foundry mind` shows threshold -30); `/foundry break Ada bedroom_tantrum` smashes only blocks in Ada's room; `/foundry break Bram jailbreak` with a prisoner opens the cell (`evidence/breaks-p7.png`). A 2-colonist camp at mood -95 almost never gets murderous rage over 10 in-game days (log counts).

## Dependencies
B-1 (engine, scale). B-3 for `start_jailbreak`. B-11 for timed insult opinions (falls back to the bond until then). Rooms (theme E, `bedroom_of`) exist already.
