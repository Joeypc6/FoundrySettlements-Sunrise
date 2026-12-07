# VILLAGES.md review (round 1)

Reviewed: `specs/VILLAGES.md` at `2f759b3d`, against Foundry local main and Sunrise `846e8b1944` (read with
`git show` / `git grep`, nothing run). **Verdict: REJECT.** 3 blockers, 7 majors, 6 minors.

## SDK claims that hold

- A mod's `data/minecraft/worldgen/structure_set/villages.json` replaces vanilla's: `worldgen_entry` refuses the
  `minecraft` namespace for biomes only, and the bundle is written with `doc.set` over the vanilla entry.
- An empty `structures` list decodes, and start selection over it picks nothing.
- `spawn_wandering_traders` exists and gates the trader spawner; `raids` exists.
- `living_conversion_pre` is documented as not told about a cure or a zombie's villager kill; both spawn the new mob with
  reason `Conversion`.
- The world datapack route works on paper: the world generator reads `structure_set` from world packs, and a `file/`
  pack nobody has mentioned is enabled by itself (`datapack::enabled_ids`). Section 7's second PC risk is low.
- `entity_join_level`, `village_siege`, `world_dir`, `run_command`, `living_baby` and `entity_nbt` exist.

## Blockers

**1. A colonist can never be infected (section 5, row 195).**
A living colonist's entity is protected: lethal hits are clamped to 1 health (`engine/mod.rs` `colonist_damage`) and
`living_death` is cancelled (`colonist_death_vetoed`). Only the body ends a colonist, through `entity.kill()`
(`core/camp.rs` `kill_with`, `engine/world.rs:1087`). Vanilla raises a zombie villager only from the mob attack that
killed the victim (`mod_server.rs:5130`, `zombie_killed`). So no `Conversion` spawn ever follows a colonist death, and
the unit tests would pass on a path the game never takes. PC step 5.1 fails.
Fix: make infection Foundry's own. At `kill_with`, if the death is due to zombie damage (the body's recorded last
attacker or wounds), roll by difficulty, spawn `minecraft:zombie_villager` yourself, store `Infected`, and skip the
corpse. State which death counts (blood loss after zombie wounds? the downed roll?). Add a unit test that starts from a
zombie hit on a protected colonist. Own `core/camp.rs` / `engine/mod.rs` in V5.

**2. The baby rule does not catch breeding (2.2), so colonists breed free recruits.**
`villager_birth` (`game/mobs/villagers.rs`) calls `spawn_mob_raw("minecraft:villager")` and sets `age = -24000` only
**after** the spawn returns. At `entity_join_level` the newborn reads as an adult, and `spawn_mob_raw` skips
`finalize_spawn`, so the `Breeding` row of 2.1 never applies either. The join rule then queues it for conversion.
Fix: the join hook only queues. In the tick, read `living_baby` (the age is set by then): a baby that did not come from
disk is discarded, anything else is converted. Test the decision with "not a baby at join, baby at drain". PC step 2.4
must wait for an actual birth attempt (hearts) or it proves nothing.

**3. Rules are not loaded when villagers join and when `level_load` fires, so `villages.vanilla true` worlds can be
converted (irreversibly).**
Foundry state, rules included, is read in the first overworld `level_tick` (`engine/mod.rs:214`, `state::load`, which may
also retry on later ticks). Entities restored from disk can join before that, and 2.3 sets the gamerules at
`level_load`. Atomics that default to "removed" would block or queue in a vanilla world; atomics left over from the
previous world in the same client process would apply its rules.
Fix: three states (unknown, removed, vanilla), reset on server stop. While unknown, queue and never convert or block
from disk. Decide, and set the gamerules, in the first tick after `state.loaded`. Test: vanilla world, villager present,
reopen, still a villager.

## Majors

**4. Settlers are deleted or never adopted by the existing guest and trade code (3.3, 3.5).**
- `guest_step` drops a guest whose entity is not loaded for 60 scans (`core/events.rs`, `g.missing >= 60`). A settler
  who "never leaves" disappears from the list after about a minute away, leaving an unlisted persistent colonist that
  was already removed from `strays`.
- `trade_tick` returns when `colonists.iter().all(..)` (`core/traders.rs:413`), which is true for **no** colonists. A
  freshly founded or claimed hall with nobody in it never adopts, which is exactly 3.2's "found a colony here".
- `/foundry hire` and `Act::Hire` accept only `Role::Hireable` (`engine/commands.rs:2063-2069`, `core/traders.rs:702`,
  `core/ui/trade.rs:103`, and the `/foundry trade` gate at `commands.rs:2048`).
Fix: `Settler` is exempt from the missing counter; adoption runs outside the early return; list all four hire sites and
give them to one slice. Add tests for an unloaded settler and an empty camp.

**5. The slices cannot be built as listed (section 9).** Files needed but unowned or owned by the wrong slice:
- V1 saves the gamerules' old values (2.3, section 4): that needs a field in `engine/state.rs`, owned by V2.
- V2 adds `Role::Settler`, but `join_guest` and `guest_step` match `Role` exhaustively in `core/events.rs` (V4's).
- `Role::Cured` is declared by nobody: V2 lists only `Settler`, V5 does not own `core/events.rs`.
- V5's "no corpse" changes `engine/mod.rs` `apply_death` / `core/camp.rs`; the `Infected` state field is `engine/state.rs`.
- V4's hire and guest rows need `engine/commands.rs` (V1/V2 only).
- `core/mod.rs` and `engine/mod.rs` module lines are not listed.
- V7: a raid is won in `core/raid_run.rs:239`, not `engine/raid_world.rs`; trades run through `core/screens.rs:335`, not
  `engine/screens.rs`, and `/foundry hire` also calls `trade_act`, so "first trade" must exclude `Act::Hire`.
Fix: V2 declares both roles with their exhaustive arms, all state fields (the gamerule backup moves to V1, which then
owns `engine/state.rs` before V2) and the module lines; assign every file above to exactly one parallel slice.

**6. The `settlement` set needs a structure tag (1.3).** `engine/map.rs:52` probes `#foundry_settlements:<set.name>`.
Without `data/foundry_settlements/tags/worldgen/structure/settlement.json` the probe always fails, so no settlement is
ever inhabited or mapped. Add the file to V6 and a test that every `SETS` name has a tag listing its structures.

**7. Bells are not craftable (section 4).** Vanilla has no bell recipe; the sources are village structures, three
villager trades and ruined portal chests, and this spec removes the first two. Foundry's own blueprints place bells
(`townhall4/5`, `school3-5`, `university5`), so builders stall. Fix: add a recipe or sell bells in the bulk caravan,
correct the row, and assign the file.

**8. Villager-only content is not mapped.** Owner requirement is that every villager-dependent system is mapped or
disabled. Missing:
- Advancement "Surge Protector" (`adventure/lightning_rod_with_villager_no_fire`) matches `minecraft:villager`:
  unobtainable. Grant it or document it.
- Globe banner pattern (cartographer only): unobtainable. Sell it from a caravan or document it.
- Wandering trader llamas: new ones are gone, and a converted trader's llamas are left leashed to a discarded entity.
  Say what happens to them.
Recheck the vanilla trade tables for any other item with no second source.

**9. Conversion outside the overworld never runs (section 3).** "Joining any level" is converted in `level_tick_pre`,
but `engine::level_tick` returns at once for every level but the overworld. Fix: drain a per-dimension queue before that
return (state lock rules apply), and do not cap it the way `state::defer` does (256, silent drop), or a large trading
hall loses entries until reload. Add a Nether PC or unit case.

**10. The tests miss the paths that fail above.** No check for a vanilla-config world reload (3), a settler left
unloaded or an empty new hall (4), a natural zombie fight against a live colonist (1 covers it only if the colonist
really dies of it; say how, for example a pre-wounded body), or a settlement being probed as held (6).

## Minors

11. Section 2.4 is stale: MOBS now answers both questions (cats wanted; `MobSummoned` iron golems cancelled). Cite it,
    and say whether that golem cancel still applies with `villages.vanilla true`.
12. Wild cure disagrees across specs: MOBS 6.2 text says a wild cured one is `Role::Wanderer`, its PC step expects
    `Role::Cured`, and VILLAGES 5 sends one outside a claim to stray settler. State one table: recorded / wild, inside /
    outside a claim, vanilla / doctor cure, and `convert = false`.
13. The `villagers_converted` message tells players how to keep vanilla only after trades are already lost. Say in the
    message that the converted ones stay converted. Keeping the old `entity_nbt` on the stray record would make a later
    restore possible.
14. With no camp, Foundry saves state only when `state.dirty` (`engine/mod.rs:233-241`): strays, infected records and
    the gamerule backup must set it. Add it to the save round-trip tests.
15. 3.1 does not say how inventory and age are read: `ServerHost::entity_nbt` (`Inventory`, `Age`) and `living_baby`.
    Name them in section 7's "Used" list.
16. Setting `villages.vanilla true` on a new world cannot affect chunks already generated at creation. The reply says
    "only new chunks"; the guide page should say the spawn area stays without villages.

## Estimate

48 worker-h / 4 PC-h is low. Own infection logic (1), the guest and trade changes (4), the bell and item sources
(7, 8) and the per-dimension drain (9) add about 8 to 10 worker-h: plan **about 58 worker-h**. The PC lists hold about 25
checks with several world reopens and a vanilla cure wait: plan **5 to 6 PC-h**. V1 at 7 h is plausible once it also
carries findings 2 and 3 (about +2 h).

## Checked and fine

Requirement coverage of the override, spawn blocks, conversion, the two config keys with removed as default, and an early
V1; `SETS` index 5 keeps saved `SiteKey::Seed` values; `sunrise:exclusion_zone` is a real key; ANIMALS.md has nothing
that conflicts.

Not verified: that colonists breed in practice, cat and golem behaviour around colonist beds, and anything needing the
game.

# Round 2

Reviewed: `specs/VILLAGES.md` at `25a31747` (changes `fe70c6f9`, `25a31747`) against Foundry local main and Sunrise
`846e8b1944` (`git show` / `git grep`, nothing run). **Verdict: APPROVE WITH CHANGES.** V2 can start once R2 is in the
spec. V3, V4, V6 and V7 can start after V2. **V5 must not start until R1 is fixed.**

## Round-1 findings

| # | State | Note |
|---|---|---|
| 1 | **Partly** | Own turning, roll, no corpse and ownership are right. The bite is never recorded in the game (R1) |
| 2 | Resolved | `villager_birth` still sets `age` straight after `spawn_mob_raw`; the drain runs in a later `level_tick_pre` |
| 3 | Resolved | `server_stopped` exists and Foundry already drops its state there (`state::reset`, so `loaded` is false for the next world); `Unknown` holds everything |
| 4 | Resolved | The five hire sites match every `Role::Hireable` hire or gate use; adoption is outside `trade_tick` |
| 5 | Resolved | No file has two owners among V3 to V7 |
| 6, 7, 8, 9 | Resolved | |
| 10 | **Partly** | The infection tests would pass on a path the game does not take (R1) |
| 11 to 16 | Resolved | |

## Open

**R1 (blocker, V5 only). `apply_hits` never sees an attacker.**
Section 5.1 sets and clears `Colonist.bitten` in `apply_hits`. In the game its only source is `drain_hits`
(`engine/world.rs:974`), a health poll that builds every blow as `source: "minecraft:generic", attacker: None`. So the
bite is never set, and any poll hit would clear it: nobody is ever infected, and PC 5.1 fails. Only the debug hit command
passes an attacker, so unit tests built on `apply_hits` pass anyway.
Fix: set and clear `bitten` on the hurt-event path, which does know the attacker: `living_damage_post` -> `note_hurt` ->
the `state.hurts` loop in `engine::level_tick` -> `Camp::attacked(id, by, ..)` (`core/camp.rs:1151`). `by` is the
attacker's entity type, or the damage type id when there is none. Rule: amount above 0 and `by` one of the four zombie
ids sets it; amount above 0 and anything else clears it; amount 0 (a dodge) changes nothing. `apply_hits` does not touch
it. The loop runs before `camp.tick`, so the bite is there when the same blow's roll or bleeding kills. Both files are
already V5's. The unit test must call `attacked(.., "minecraft:zombie", ..)` and deliver the damage as a `generic` Hit
with no attacker.

**R2 (major, V2 types). A cured, not yet hired colonist has no state in the record.**
The `Colonist` has to stay in `Camp.infected` from the cure until the hire, but `Infected` only has
`zombie: Option<u128>`, and `None` means "spawn a zombie". As written, a reload or the tick can raise a second zombie
for a cured person, and 5.2's "peaceful closes every record" kills the cured guest's person.
Fix: `stage: Turning | Zombie(uuid) | Cured(guest_uuid)`. Only `Turning` spawns; peaceful closes only `Turning` and
`Zombie`; a dead `Cured` guest runs the ordinary death with the stored colonist; hiring consumes the record
(`join_guest` restores it and does not build a new colonist).

**R3 (minor, V2).** V2 places the calls: `village_infect`'s tick must run before `villages::drain` (both ahead of the
overworld-only return), or the drain converts the vanilla-cured villager into a settler first. V2 also declares the
`infected_tests` module line.

Not verified: anything in game, including that a zombie targets a downed colonist (PC 5.1).
