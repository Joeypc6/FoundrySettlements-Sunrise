# Carry On + Foundry Settlements: carry a downed colonist to a bed

Research and design only (2026-12-07). Nothing was built or run. Foundry = `12c75f8a39222bd8e7a9b366b66f72f75445db92`
(`src/...` anchors below). Carry On = `51beab623ed91f01ab347dd9cdee61196d4a240f` (`carryon/...` anchors).

## 1. Source and licence

| | |
|---|---|
| Registry | `sunrise-org/sunrise-mods` `registry/repositories/1468300372.toml` (package `carryon`, project `ZwykgDgN`) |
| Repo | https://github.com/arismoko/sunrise-ports, folder `carryon/`, default branch `sunrise`. Local: `<deps>/carryon-src` |
| Author | The port is arismoko's (earlier 26.3 port by lavoide). The original is Tschipp's; Tschipp does not maintain the Sunrise port |
| Listed release | 0.5.7, tag `carryon/v0.5.7`, pin `ba1f24e4ad41246b558230aa665539dc768b1287` (Dev 2026-11-26) |
| Branch head | version still 0.5.7, pin `1427a62e9c59ac8f4e593d5339b42f83ea16d967` (a main commit, ancestor of Dev 814d486). No `sdk-1427a62e...` GitHub release was found (404) |
| Licence | LGPL-3.0-only (`carryon/LICENSE`, `NOTICE`, `sunrise-mod.toml`). Forks and PRs are allowed. Our change is LGPL-3.0-only. Foundry is GPL-3.0-only and may link it |
| Repo rules | No CONTRIBUTING / AGENTS / rustfmt files seen. Recent commits carry `Signed-off-by`, so use `git commit -s` |

## 2. What exists today

**What can be carried** (`entity_pickable`, `carryon/src/lib.rs:1010-1100`), checked on the server, in order:

| Check | Where | Overridden by a pickup script's `override_checks` |
|---|---|---|
| Never a player or unknown kind | :1020 | no |
| Lists: `config/carryon/forbidden_entities.txt` / `allowed_entities.txt` (ids, `*` wildcards, `#tags`), whitelist switch; defaults `lib.rs:215-268`, matching `config.rs` `permitted` | :1049-1059 | yes (babies also pass with `allow_babies`) |
| Reach | :1060-1069 | no |
| Non-creative: hostile (`MobCategory::Monster`) unless `pickup_hostile` | :1071-1076 | yes |
| Non-creative: width/height limit (1.5 x 2.5) | :1077-1082 | no |
| Another player's pet (`Owner` tag) | :1084-1088 | no |

Plus `may_pick` (`:711-723`): carry key held, both hands empty, not adventure/spectator, not already carrying.

**How pickup works** (`pick_entity`, `:1102-1150`): leash and passengers removed, entity NBT saved into the player's
`carryon:carry` attachment (minus `Passengers`, `leash`, `Leash`, `Pos`, `Motion`), entity removed (`Discarded`).
**Set down** is `level.summon(kind, pos, data)`: right-click a block (`place`, `:1152-1310`; `pos` is the clicked block if
replaceable, else the cell beside the clicked face), onto a mob (`stack`, `:1313-1402`), on death / when hit /
`/carryon place` (`drop_carried`, `:1406-1460`). `/carryon clear` (`:1776-1804`) throws the carried entity away.
The summon keeps the UUID (the NBT carries it; Sunrise `summon_from_compound` refuses only a UUID already loaded).

**Extension points for other mods: none.** No public item in the crate, no mod event, no entity tag in the default lists
(`data/carryon/tags/entity_type/entity_blacklist.json` exists but `FORBIDDEN_ENTITIES` does not name
`#carryon:entity_blacklist`). The only hook is a data-pack pickup script (`scripts.rs`): off by default (`use_scripts`),
static matching, commands run as console before placement (`lib.rs:1257,1298`), no placed position. Not usable.

### Findings that matter even without this feature

1. **Today any survival player can pick up any Foundry colonist, prisoner, visitor or trader** (not hostile, fits the
   size limit, no `Owner`). No Foundry permission is checked. This design closes it when both mods are present.
2. A colonist picked up today stays on the roster as "Unloaded" (`src/core/camp.rs:2392-2401`); `/carryon clear`
   leaves it a ghost for ever.
3. Carry On also moves block entities (chests and so on) with `set_block`, which skips Foundry's claim permissions.
   Out of scope here (open decision 3).

## 3. Proposed Carry On API: three mod events

Mod events (`mod_api::Event`, identical at 1427a62e and 846e8b1944) rather than registered function pointers:
Sunrise already orders listeners, skips disabled mods and contains a listener's panic, and Carry On keeps no global
registry. Server side only, so the server stays the authority. No listener: behaviour is unchanged.

A dependent mod reaches them by declaring `carryon = { version = "^0.6", optional = true }` in its `sunrise-mod.toml`
(the root crate's `pub` items are linked; Cargo feature `carryon` is on only when the library is supplied).

New file `carryon/src/api.rs`, `pub mod api;` in `lib.rs`:

```rust
//! Events other mods listen to when Carry On handles an entity. Server side.
use mod_api::EntityRef;

/// A player may be about to pick up `entity`. Posted from the check, which runs at the click and again
/// when the pickup happens, so listeners must only decide. Cancel to refuse (creative too); set `allow`
/// to skip Carry On's entity lists and hostile-mob rule. Reach, size and pet ownership still apply.
#[derive(mod_api::Event)]
#[event(id = "carryon:entity_pickup", side = server, cancellable)]
#[non_exhaustive]
pub struct EntityPickupEvent {
    pub player: u128,
    pub entity: EntityRef,
    pub kind: String,
    pub allow: bool,
    pub cancelled: bool,
}

/// The pickup is going ahead: `entity` is still in the world and its data has not been saved yet, so a
/// listener may change what travels (wake it, end a task).
#[derive(mod_api::Event)]
#[event(id = "carryon:entity_capture", side = server)]
#[non_exhaustive]
pub struct EntityCaptureEvent {
    pub player: u128,
    pub entity: EntityRef,
    pub kind: String,
}

/// A carried entity left the player's arms. Posted after the carry is cleared.
#[derive(mod_api::Event)]
#[event(id = "carryon:entity_released", side = server)]
#[non_exhaustive]
pub struct EntityReleasedEvent {
    pub player: u128,
    pub kind: String,
    /// The UUID in the carried data; the summoned entity keeps it.
    pub uuid: Option<u128>,
    /// The summoned entity; `None` when it was thrown away.
    pub entity: Option<EntityRef>,
    pub dimension: String,
    /// Where it was summoned (the player's place when thrown away).
    pub pos: [f64; 3],
    pub release: Release,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum Release {
    /// Right-clicked a block: `clicked` is that block, even when the entity went beside it.
    Placed { clicked: [i32; 3], face: [i32; 3] },
    /// Set on top of another mob.
    Stacked,
    /// Set down by death, a hit or `/carryon place`.
    Dropped,
    /// Gone: `/carryon clear`, or a drop whose summon failed.
    Discarded,
}
```

Each event gets a `pub(crate) fn new(..)` (the `non_exhaustive` rule lets fields be added later).

Not included, on purpose: a placement veto (a badly placed colonist can simply be picked up again), block events,
client events.

### Fork lane F (one worker; files `carryon/src/api.rs`, `src/lib.rs`, `README.md`, `sunrise-mod.toml`, `Cargo.toml`)

| Where in `lib.rs` | Change |
|---|---|
| after :37-38 | `pub mod api;` |
| `entity_pickable`, after :1022 | `host.post(&mut EntityPickupEvent::new(..))`; cancelled returns `None`. Needs `nbt` / `reader` borrows reordered so the post has `&mut host` |
| :1057 and :1071-1073 | also pass when `event.allow` |
| `pick_entity`, between :1112 and :1117 | post `EntityCaptureEvent`, before leash, passengers, `e.nbt` (:1123) |
| `place`, entity arm, after :1306 | post `Released` with `Placed { clicked, face }`, the summoned `EntityRef` |
| `stack`, after :1398 | post `Released` with `Stacked` |
| `Job::Drop` :537-541, :1843, :2045; `drop_carried` :1406 and :1450-1456 | pass the player's UUID; post `Dropped`, or `Discarded` when the summon fails (today ignored) |
| command `clear`/`place` :1796-1799 | `clear`, or `place` with no spot: post `Discarded` for a carried entity; `place` goes through `drop_carried` |
| version | 0.6.0 (`sunrise-mod.toml`, `Cargo.toml`); keep the pin as it is |

Tests (`api.rs`, `cargo test --lib`): the carried UUID is read from `IntArray` (reuse `uuid_of`, :505); extract
`fn allowed(listed: bool, overrides: bool, allow: bool, baby: bool) -> bool` and test the four cases. Posting needs a
live host, so it is proved in game (section 6). Existing tests (`lib.rs:2222-2269`, `config.rs`) stay green.

## 4. Foundry side

### Rules

A permitted pickup also sets `allow`, so Carry On's mob lists and toggles never stop a downed colonist.

### Switches (`/foundry config carry.<key> on|off`, all on by default, read at each click)

| Key | Who | Permission |
|---|---|---|
| `carry.downed` | knocked-out colonists (down, consciousness below the downed line) | `ManageHuts` |
| `carry.disabled` | down but conscious (no working leg, crawling) and sick colonists asleep in bed | `ManageHuts` |
| `carry.prisoners` | prisoners in custody or down (not one escaping or leaving) | `AccessHuts` |
| `carry.visitors` | the downed crash survivor (travellers and traders are never down) | `ManageHuts` |
| `carry.corpses` | `foundry_settlements:corpse` blocks the colony has a record for (block events). Set on a free grave block, or in or on the graveyard hut: buried. Set elsewhere: the record moves. Thrown away: the record goes, the memorial stays | `AccessHuts` |
| `carry.raiders` | no effect yet: needs the raid runtime (a carried raider must not be respawned) | |
| `carry.kidnapped` | no effect yet: needs KIDNAP | |
| `carry.animals_downed` | no effect yet: `carried::animal_downed` is a stub | |
| `carry.animal_corpses` | no effect yet: `carried::animal_corpse` is a stub | |
| `carry.animals_tamed` | no effect yet: `carried::animal_tamed` is a stub | |

Foundry has no babies or children, and no Foundry config screen, so the command is the only control. An animal switch that
is off only withholds Foundry's `allow`; Carry On's own animal rules still decide.

| Case | Pickup | Set on a bed |
|---|---|---|
| Own colonist, downed or crawling | camp `ManageHuts` (owner, officers) or the existing op bypass | hospital bed: `sickbed`; ordinary bed: sleep there, and own it if the colonist has none and nobody owns it |
| Own colonist, standing | refused | |
| Prisoner, downed | `ManageHuts` | prison cot: that is its cot now; elsewhere nothing changes (the jail rules bring it back) |
| Own downed colonist on a prison cot | | arrested without a roll (open decision 1) |
| Prisoner standing; visitor; trader; any other `foundry_settlements:colonist` not on a roster | refused | |
| Anyone without the permission (strangers, raiding players) | refused, with a message | |
| Another camp's bed, a taken bed, plain ground | | nothing is assigned; it lies where set down, still downed |
| Downed raider (open decision 2) | `allow = true` for a player with `ManageHuts` of a camp with a free cot | on a free cot: locked up as a prisoner |

Stacked / Dropped: no assignment, only the state repair below. Discarded: the colonist dies to the roster
(`Camp::died`, `src/core/camp.rs:1091`, cause "taken away").

### State repair on every release (the entity is a new one with the same UUID)

- Death protection is keyed by entity network id (`src/engine/mod.rs:164-180`, `src/engine/world.rs:926-930`): protect
  again (`sync_body`, `camp.rs:1662`).
- Pose: `update_downed` writes only on a change (`camp.rs:1730-1759`): re-apply `set_pose(Lie)` / `set_downed_body`
  when still downed.
- **Body ticks go on while carried** (`camp.rs:1573-1590`). If it dies in the arms, `kill_with` (`camp.rs:1686-1700`)
  marks `rt.body_dead` while `w.kill` fails, and never retries. On release: clear that mark and run `sync_body` again.
- On capture: `living.stop_sleeping` before the NBT is saved, else the data keeps the old sleeping position and the old
  bed stays occupied. Remove the colonist from `rt.carrying` and abort every task that targets it (NPC rescue, tending).

### Lanes (land S first; then C and E in parallel)

**S (seam).** `src/core/carried.rs` (new; `mod carried;` in `src/core/mod.rs`):

```rust
pub enum MayCarry { Yes, NotYours, NotDowned, NotCarryable }
pub enum SetDown { Bed(Pos), Elsewhere, Discarded }
impl Camp {
    pub fn may_player_carry(&self, player: u128, id: ColonistId, bypass: bool) -> MayCarry;
    pub fn player_picked_up(&mut self, id: ColonistId);
    pub fn player_set_down(&mut self, w: &mut dyn World, id: ColonistId, to: SetDown, now: u64);
}
```

**C (core, `src/core/carried.rs` + its tests only).** Use `colonist_downed` (`camp.rs:1703`), `can` (`camp.rs:968`,
`permissions.rs:313-335`), `hospital_beds` (`camp.rs:3739`), the sick-bed state as written by `carry_downed`
(`camp.rs:1785-1810`, same as `crawl.rs:173-197`), ordinary bed ownership as `plan_sleep` (`camp.rs:3814-3834`), cots
`jail_cells` / `held_cots` / `cot_of` (`jail.rs:255,589,813-827`), arrest state as `arrest_colonist`
(`jail.rs:1138-1175`). Match a clicked bed to `rt.beds` / a cot exactly first, then the adjacent half (the scan keeps
one position per bed, `camp.rs:1965-1971`). Tests: every table row above; death while carried; taken bed; foot half
clicked; NPC rescue cancelled; on bed gives `sickbed` and the "Rescued" thought (`on_colonist_rescued`).

**E (engine, `src/engine/carryon.rs` new; `src/engine/mod.rs`; `src/lib.rs`; `src/engine/state.rs`;
`sunrise-mod.toml`; lang files).**

- Follow the `src/engine/jade.rs` shape: everything naming `carryon::` under `#[cfg(feature = "carryon")]`.
- `register` (`src/engine/mod.rs:103-125`): `r.add_listener(0, ..)` for the three events.
- Listener, pickup: return early unless `kind == COLONIST` (`engine/mod.rs:62`). Then `state::try_with_state`
  (`state.rs:150`), find the camp by `Colonist::uuid`, cancel unless `MayCarry::Yes`. State busy: cancel (fail closed,
  colonists only). Operator bypass as `src/engine/townhall.rs:130-146`. This check must decide only (it runs twice);
  rate-limit the refusal message.
- Capture and release: wake the entity at once, then queue a new `state::Deferred` variant (`state.rs:160`) and apply
  `player_picked_up` / `player_set_down` where a `World` exists (the next level tick, before colonist steps). Do not
  take the state lock and then make host calls from the listener.
- Release: ignore `uuid` values on no roster. `Placed.clicked` is the bed. Lay with `lay_in_bed`
  (`src/engine/world.rs:934-944`). Another dimension than `DIMENSION`: repair nothing, it stays "Unloaded" until
  brought back.
- `sunrise-mod.toml`: `carryon = { version = "^0.6", optional = true }`.

**R (downed raiders, after C and E, only if decision 2 is yes).** Pickup `allow` for `prison::Kind::of_entity` mobs with
`is_downed` health (`prison.rs:196`); capture marks the handle in `rt.jail.spared` (`jail.rs:372-393`); release on a free
cot discards the mob and calls `lock_up` (`jail.rs:830-850`; `World::jail`, `world.rs:1621`). First verify how
`src/core/raid_run.rs` counts and respawns a raider that is absent: a carried one must not be respawned (duplicate).

## 5. Build and check

**Carry On on its own pin** (clean clone, PR branch from `sunrise`):

```sh
cd "<deps>/carryon-src/carryon"
cargo sunrise-mod check && cargo test --lib && cargo sunrise-mod build   # target/sunrise-mod/carryon.smod
```

Unverified: whether the tool can resolve an SDK for `1427a62e` (no GitHub release found). If it cannot, build a local
developer SDK of that commit (the `<build>/build-846.sh` recipe with another commit), or check in a local
worktree repinned to Dev `814d486a73389a36d02a4e5b1e04e43edd13a439` (SDK published) and say so in the PR text. The PR
itself moves no pin.

**Local copy on Foundry's base** `846e8b1944d5bfce2578a65685952165eb133aee` (never pushed):

```sh
cd "<deps>/carryon-src"
git worktree add -b local/foundry-846 ../carryon-846 <PR branch>
# edit ../carryon-846/carryon/sunrise-mod.toml: sunrise = "846e8b1944d5bfce2578a65685952165eb133aee"
source <build>/tmp/pc-slot.sh && take_pc_slot          # PC build slot (after sunrise-env.sh)
cd ../carryon-846/carryon && <build>/devtool-846.sh check && <build>/devtool-846.sh build
cd "<workspace>/foundry-settlements"
<build>/devtool-846.sh check --with "<deps>/carryon-846/carryon"
<build>/devtool-846.sh build --with "<deps>/carryon-846/carryon"
cargo test --lib
```

Also run Foundry's `check` and tests **without** `--with` (the feature-off build must stay clean). Expect compile fixes
in Carry On from 1427a62e to 846e8b1944 (1514 commits); keep them on the local branch. Foundry work on the VM
(`~/foundry/mod-main`, `RESUME-2026-12-06.md:3`) uses the same `--with` flag with the VM's tool.

## 6. In-game proof (Windows PC, scripted)

A new `carryon` mode in `<build>/tmp/foundry814.ps1 -Base main` (it now refuses extra mods there: allow
this one, install both smods). Day, peaceful, `advance_time false`, healed.

1. Down a colonist; carry it to a hospital bed: it lies, Jade says "Resting in a hospital bed", roster agrees.
2. Same to an ordinary bed and to a prison cot.
3. A LAN guest without rank cannot pick it up; a standing colonist cannot be picked up.
4. Save and quit while carrying, rejoin, set down: same colonist, same cargo and gear.
5. `/carryon clear`: the roster drops it.
6. Without Foundry, Carry On picks up a pig and a chest as before.

Risk to check first: Carry On needs its `carryon:key` payload from a held key mapping; agent input may not reach mod key
mappings. If it does not, the owner drives steps 1-3.

## 7. Open decisions (recommended option first)

1. **Own downed colonist set on a prison cot:** (a) arrest it, as the genre's capture to a prisoner bed, with a message
   saying so; (b) just lay it there; (c) refuse the assignment.
2. **Downed raiders:** (a) yes, lane R after the colonist path works, so players can take prisoners by hand;
   (b) colonists only.
3. **Block-pickup veto** (stops strangers carrying chests out of a claimed colony): (a) separate small follow-up PR
   after the entity events are accepted; (b) add a fourth event to this PR; (c) leave it.
