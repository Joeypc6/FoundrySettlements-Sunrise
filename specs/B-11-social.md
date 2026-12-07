# B-11 social: timed opinions, interactions and fights

Rows: FEATURES 48, 49 (relationships), 38. Proposed new row **NEW-B6** "Social: timed opinions, chats, insults, social fights". Romance, marriage and family are **out of scope** (lead decision; O11).
Research: `specs/research/B-people.md` section 6 (colony-sim wiki "Social", Mental_break). Conventions: `B-1-thoughts.md`. Lead decision: timed opinions plus fights; O10 (friend threshold 20, remap).

## Behaviour

### Opinions
* `effective opinion(a -> b) = clamp(base + sum(timed), -100, 100)` where `base` is the existing `Bonds` score (work-side-by-side +1 / quarrel -3, `camp.rs::worked_beside`, unchanged) and `timed` are `Opinion { key, delta, until }` entries (new, saved per pair, cap 10 per key, each next stack x0.9, Social page "stack limit 10, x0.9").
* Opinion numbers are **not** doubled (opinion scale is -100..100 in the colony sim too). Mood still reads `0.3 x average colonist bond` as today (Foundry's own term; not reopened).
* **Standing thresholds (O10):** friend at opinion **>= 20**, rival **<= -20** (Social page: friend 20..100, rival -100..-20). `Standing::Friendly` is no longer produced (variant kept for compile compatibility, merged into `Friend`); callers (`traits.rs`, `camp.rs`) keep matching `Friend`. Old rival threshold -40 -> -20.

### Interactions (Social page numbers)
| Interaction | Opinion | Days | Weight | Also |
|---|---|---|---|---|
| Chitchat | +0.66 | 20 **[unsourced duration; the wiki lists n/a]** | 1 | |
| Deep talk | +15 | 20 | 0.075 x compatibility | |
| Kind words | +15 | 20 | 0.01 | +5 raw mood 2 d, only for initiators with the Kind trait |
| Slight | -5 | 20 | 0.02 | |
| Insult | -15 | 20 | 0.007 | -5 raw mood 2 d (the Insulted thought, B-7) |
* Negative weights (slight, insult) are multiplied by the initiator's opinion of the target: -100 x6, -50 x4, -25 x2, 0 x1, 50 x0.1, 100 x0 (linear between); by compatibility (-2.5 x4 down to 3 x0.4, linear; **[unsourced between the end points]**); by Abrasive x2.3 (`traits.rs` quarrel multiplier already has 2.3).
* **Compatibility** (hidden, per pair): the colony sim `0.45 x (1 - min(2, ageDiff/10))` plus a per-pair random (mean 0.3). Foundry has no ages: `compat = 0.45 + pair_random` with `pair_random` from `unit(hash(a, b))` mapped to a bell around -0.15..0.45 (mean about 0.3 in total) **[proposed; sd unsourced]**, clamped -2.5..3.
* **Cadence [proposed, unsourced]:** each pair of colonists awake, not in a break, within 6 blocks of each other, rolls once per `SOCIAL_EVERY = 1000` ticks (a Foundry hour) with a global `SOCIAL_P = 0.5` that one pair does anything; then one interaction by the weights above. Replaces nothing of the work-adjacent bonds.
* **Event opinions** (Social page): Harmed me -15 (10 d); Rescued me +25 (30 d) (a colonist carried to a bed, C); Recruited me +20 (120 d) (B-3 `JailEvent::Recruited`); Crashed together +25 (20 d) (a crash survivor who joined, B-8); Botched surgery -20 (90 d) (C; hook only); Sold my loved one: not built (no family).

### Social fights (non-mood break; Mental_break and Social pages)
* A fight can start when an **insult** (4%) or a **slight** (0.5%) happens, times modifiers: malnutrition x1.5-3 (Foundry: hunger < 15% x1.5, < 5% x3 **[proposed thresholds]**), Bloodlust x4 (trait exists), Abrasive via the insult weight. Alcohol/withdrawal/genes: not built.
* Lasts at least **420 the colony sim ticks = 168 Foundry ticks** (x0.4) or until one is downed (health <= 1/3, B-downed's constant), then ends. No weapons: `World::strike(a, b, FIGHT_DAMAGE = 1.0)` alternating (minor cuts and bruises, **[proposed]** half of `BERSERK_DAMAGE`); on peaceful no damage is dealt (as the rage code).
* Each hit gives the victim "Harmed me" -15 opinion 10 d.
* Aftermath: 50% **cathartic** (+38 opinion 20 d both ways) or 50% **angering** (-22 opinion 20 d both ways) (Social page).
* The fight uses the mind-break dispatch skip: dispatch must skip colonists with `social.fight.is_some()` (integrator hook).

## Data model
`Colonist.social: SocialState { fight: Option<Fight>, last_roll: u64 }` and `Camp.opinions: Vec<PairOpinions>` (saved, `#[serde(default)]`; `PairOpinions { a, b, list }` capped 24 pairs per colonist, oldest expired first). `people.rs`: `Standing` thresholds and `effective_opinion(base, &timed, now)`.

## UI / menus
The colonist screen lists the strongest opinions ("Ada: Bram +34 (friend): Deep talk +15, Insulted -15"), Jade nothing new. Chat on a fight "%s and %s are fighting!" and the result. Debug `/foundry opinion <a> <b> [delta]`, `/foundry fight <a> <b>`. Lang `opinion.foundry_settlements.*`, `message.foundry_settlements.fight_*`, German by generator.

## Owned files (exclusive)
- `src/core/social.rs` (new), `src/core/people.rs` (`Standing`, `effective_opinion`), `src/core/tests/social_tests.rs` (new)
- Integrator hooks: `mod.rs`, `tests.rs`, `camp.rs` (`social_pass` call in the social tick, fields, dispatch skip, `worked_beside` unchanged, consumers of `JailEvent::Recruited`/rescue), `engine/commands.rs`, `screens.rs` (opinion lines), lang.

## Unit tests (`social_tests.rs`)
1. `weights_scale_by_opinion_and_compat`: insult weight at opinion -100 is 6x, at 100 is 0; Abrasive x2.3; compat ends x4 / x0.4.
2. `stack_limit_and_multiplier`: 11 deep talks stack to 10 with x0.9 each.
3. `opinions_expire_and_effective_opinion`.
4. `friend_at_20_rival_at_minus_20`.
5. `kind_words_only_for_kind_trait`; `insult_gives_mood_thought`.
6. `fight_starts_at_4_percent_after_insult_and_half_after_slight_rate` (seeded 10 000; Bloodlust x4).
7. `fight_lasts_168_ticks_minimum_or_until_downed`; `peaceful_no_damage`.
8. `fight_aftermath_split`: seeded, about half cathartic +38 and half angering -22.
9. `event_opinions_recruited_and_rescued`.
10. `old_save_loads_and_standing_remap`.

## PC test step (mode `people`, step P11)
Two colonists side by side for a few in-game days (fast-forward): `/foundry info` shows timed opinions between them; `/foundry fight A B` produces the chat lines and, with a stat log, only minor damage; afterwards the opinion lines show the cathartic or angering result (`evidence/people-p11.log`).

## Dependencies
B-1 (engine, insult thought via B-7 constants), B-3 (`Recruited` events), B-7 (insult/attack opinion hooks), B-8 (crash-survivor join), C (rescued). Needs none of them to compile.
