# ILL-illness-stub: MineColonies-style colony illness (STUB, later spec)

Rows: none yet (propose a new FEATURES row "ILL: colony illness and cure items" under RC4). Research: `specs/research/C-body.md` section 2. Written 2026-12-06.
**lead decision 2026-12-06 D2:** wound infection (BP1-infection) ships now; this MineColonies illness system is a **later, separate spec**. This file only fixes scope, source numbers and hooks so the later author does not redo the research. **Do not implement from this stub.**

## What MineColonies does (source numbers, GPL-3.0, `<minecolonies-src>\...`, abbreviated `MC:`)

* `MC: CitizenDiseaseHandler`: `SEEK_DOCTOR_HEALTH = 6.0` (of 20); chance `DISEASE_FACTOR = 100000/3` x config modifier, checked every 60 ticks (one in 5 x 10 000); no disease while the colony has not grown beyond its initial citizen count, and no disease on healers; `IMMUNITY_TIME = 20 x 60 x 90` ticks (90 minutes) after a cure, x10 with the Vaccines research, half when not cured in bed; contagious on collision (1%; the Masks research halves it; Vaccines double the cooldown).
* Diseases are data (`data/minecolonies/colony/diseases/*.json`): influenza (rarity 100, cure carrot + potato), measles, smallpox (rarity 1, cure honey bottle + golden apple).
* `MC: EntityAISickTask`: sick citizen walks to the best hospital, `REQUIRED_TIME_TO_CURE = 60`, 20 bed attempts, minimum distance 10; `sleepsAtHospital`.
* `MC: EntityAIWorkHealer`: states DECIDE / REQUEST_CURE / CURE / FREE_CURE / CURE_PLAYER / WANDER; patient files NEW / REQUESTED / TREATED; cure request `REQUEST_COUNT = 16`; cure takes `MAX_PROGRESS_TICKS = 30`; `BASE_XP_GAIN = 2`.

## Scope for the later spec (decisions it must make)

1. Data: diseases as `data/foundry_settlements/diseases/*.json` (id, rarity, cure items, duration). Keep MC's three; names and lang from the generator.
2. Where it hooks in (do not break BP1): a disease is a `Body`-level condition `Body.illness: Option<Illness { id, hours_left, immune_until_hour }>` (new field, serde default) that adds consciousness/work penalties through `Body::capacities` and sets `Colonist.sick`; the doctor flow is RC4-medical's `Treat` with a *cure item* request (RC4 already has `Reason::WaitingFor`); cure sets immunity.
3. Contagion: `Camp::social` pass, 1% on collision within 2 blocks; research "Masks" halves; "Vaccines" x10 immunity (new TOPICS rows, shared hunk with BN1-bench-research; ask for ownership then).
4. Interplay with the colony sim rules: the colony sim has "illness" too (flu, plague) but its numbers were not fetched; the later author must choose MC numbers (as above) or fetch the colony sim's.
5. Colony size gate (MC: none while citizens <= initial count) as an option in settings.

## Files that will be touched (for collision planning only)

`src/core/body.rs` (one field), `src/core/camp.rs` (`social`), `src/core/work.rs`/`jobs.rs` (cure request), `src/core/illness.rs` (new), `data/foundry_settlements/diseases/`, TOPICS/TREE rows. Not owned by any current spec.

## Dependencies

BP1-wiring, RC4-medical (treat flow, medicine policy), BP1-infection (the `sick` flag shared). No tests, no PC step: stub.
