# H2-permissions: MineColonies' ranks and default actions

Rows: new FEATURES row needed ("Permissions, ranks"); MINECOLONIES-PLAN M1 permissions page.
Sources: `api/colony/permissions/Action.java` (31 actions), `core/colony/permissions/Permissions.java:124-260` (`loadRanks`, `upgradePermissions`),
`api/colony/permissions/IPermissions.java:22-26` (rank ids), research A section 6.

## Header: stale rows, correct state (verified 2026-12-06)

- Research A section 6 says "Foundry has only owner + members (`claims.rs:35`)". Correct: `Claim { owner, members, name, hall, center }`,
  `admits(player)` = owner or member, `may_build` = unclaimed or admitted. `Camp.members: Vec<u128>` and `Camp::admits` carry it.
  Nothing else (no ranks, no action flags). `engine/townhall.rs` claims by use. No FEATURES row exists for permissions: this spec adds row 84.
- Research A says it "did not enumerate" the actions; now enumerated here from `Action.java` and `Permissions.java`.

## Decision (lead decision 2026-12-06)

MineColonies' rank set (owner / officer / friend / neutral / hostile) with its default actions.

## Behaviour (all from the cited files)

Rank ids: Owner 0, Officer 1, Friend 2, Neutral 3, Hostile 4 (`IPermissions.java:22-26`). Any player not listed in the colony is **Neutral**
(`getRank`: `ranks.get(NEUTRAL_RANK_ID)` when unknown). The owner is the founder. Foundry supports only these five ranks (MineColonies lets players add
custom ranks, id >= 5; **not copied**, flagged).

Default actions (fall-through order Owner includes Officer includes Friend includes Neutral; `Permissions.loadRanks`):

| Action (id) | Neutral | Friend | Officer | Owner |
|---|---|---|---|---|
| ACCESS_TOGGLEABLES (30) | yes | yes | yes | yes |
| MAP_BORDER (28) | yes | yes | yes | yes |
| ACCESS_HUTS (0) | | yes | yes | yes |
| USE_SCAN_TOOL (7) | | yes | yes | yes |
| TOSS_ITEM (10) | | yes | yes | yes |
| PICKUP_ITEM (11) | | yes | yes | yes |
| RIGHTCLICK_BLOCK (14) | | yes | yes | yes |
| RIGHTCLICK_ENTITY (15) | | yes | yes | yes |
| THROW_POTION (16) | | yes | yes | yes |
| SHOOT_ARROW (17) | | yes | yes | yes |
| ATTACK_CITIZEN (18) | | yes | yes | yes |
| ATTACK_ENTITY (19) | | yes | yes | yes |
| TELEPORT_TO_COLONY (21) | | yes | yes | yes |
| PLACE_HUTS (2) | | | yes | yes |
| BREAK_HUTS (3) | | | yes | yes |
| MANAGE_HUTS (5) | | | yes | yes |
| RECEIVE_MESSAGES (6) | | | yes | yes |
| PLACE_BLOCKS (8) | | | yes | yes |
| BREAK_BLOCKS (9) | | | yes | yes |
| FILL_BUCKET (12) | | | yes | yes |
| OPEN_CONTAINER (13) | | | yes | yes |
| RALLY_GUARDS (25) | | | yes | yes |
| MAP_DEATHS (29) | | | yes | yes |
| EDIT_PERMISSIONS (4) | | | | yes |
| HURT_CITIZEN (26), HURT_VISITOR (27) | | | | **Hostile only** (plus MAP_BORDER) |
| EXPLODE (22) | no rank by default (toggle) | | | |

Officer is a **colony manager** (`rank.setColonyManager(true)`: counts as an owner-equivalent for keeping the colony active and abandonment, W1-abandoned.md).
**Op bypass** (`Permissions.hasPermission(Player, Action)`, lines ~695-705): a player with permission level >= `permissionEventMinBypassPermLevel` (config default 2) **in creative mode** is checked against the special OP rank instead (the actions in `OP_RANK`, lines 124-148: access huts, scan tool, toss/pickup, rightclick block/entity, potion, arrow, attack citizen/entity, teleport, toggleables, place/break huts, manage huts, place/break blocks, fill bucket, open container, rally guards, map border). Foundry: same rule with rules key `op_bypass_level` (CFG-rules.md, default 2) so ops in creative are never locked out.
Hostile is flagged hostile (guards attack hostile players; guard AI not in scope here: the flag is stored and exposed).
Owner cannot lose `EDIT_PERMISSIONS`, `ACCESS_HUTS`, `MANAGE_HUTS` (`upgradePermissions` "Fix bad saved values"): the UI toggles are disabled for these on the Owner rank.
Each non-owner rank's actions are editable with the town hall page; toggling an action for a rank changes it for all players of that rank (`setPermission`).
`permissionsVersion` = 5 in MineColonies; Foundry stores `version: 1`.

Player management: owner/officer (`EDIT_PERMISSIONS` is owner-only, so **only the owner** can promote/demote and remove; MineColonies lets officers
edit ranks that are below theirs: not read, flagged) sets a player's rank by name (online or recorded); a player can be removed (becomes Neutral again).
`/foundry rank <who:player> <rank:word>` (owner only) and `/foundry perm <rank:word> <action:word> <state:word>` (new `Command::new` registrations). The existing `/foundry invite <who>` / `/foundry uninvite <who>` (which today add/remove `members`) become: invite = rank **Friend** (MineColonies' invite level), uninvite = Neutral; the owner raises to Officer with `/foundry rank`.

### Migration from members
Existing `Camp.members` become **Officer**, so nobody loses build rights on an existing server (members could break/place blocks today: spec author choice, flagged:
MineColonies' Friend cannot place blocks). `/foundry` help text shows the mapping; the owner can demote to Friend.

### Enforcement: which hooks check which action (first wave; the rest are stored and shown "not enforced yet")
| Action | Where checked |
|---|---|
| PLACE_BLOCKS, BREAK_BLOCKS | the claim hooks already calling `may_build` (inside a claim only; unclaimed land is free, unchanged) |
| PLACE_HUTS, BREAK_HUTS | placing/breaking a hut block (`engine/huts.rs`); placing the town hall keeps `founding` |
| MANAGE_HUTS | every hut/town-hall menu click that changes state (hire, fire, upgrade, settings, orders) |
| ACCESS_HUTS | opening a hut/town-hall menu |
| OPEN_CONTAINER | right-clicking a container inside a claim (if the engine has a hook; if it has not, Missing API, noted in MISSING-APIS.md by the implementer) |
| RIGHTCLICK_BLOCK | stored; enforced only where the same hook exists |
| EDIT_PERMISSIONS | the permissions page and commands |
| RECEIVE_MESSAGES | colony chat lines (raids, requests, deaths) go only to ranks with it |
| TELEPORT_TO_COLONY | `/foundry home` (if added) |
| ATTACK_CITIZEN, HURT_CITIZEN | player hitting a colonist: allowed for Neutral? MineColonies: Neutral lacks ATTACK_CITIZEN (cannot hurt); Hostile has HURT_CITIZEN |
Everything else (EXPLODE, FILL_BUCKET, THROW_POTION, SHOOT_ARROW, TOSS/PICKUP, RALLY_GUARDS, MAP_*, USE_SCAN_TOOL, ACCESS_TOGGLEABLES) is stored and editable but has no hook yet.

## Data model

`core/permissions.rs` (new):
```
pub enum Rank { Owner, Officer, Friend, Neutral, Hostile }   // ids 0..4
pub enum Action { AccessHuts, PlaceHuts, ... (31, same names as MineColonies) }
pub struct Permissions { version: u8, flags: [u32; 5] /* bitset per rank, bit = Action id */, players: Vec<(u128, Rank)> }
impl Permissions { fn defaults() -> Self; fn rank_of(&self, player: u128, owner: u128) -> Rank; fn can(&self, player, owner, Action) -> bool; fn set(...); }
```
`Claim` gains `perms: Permissions` and `admits(player)` is replaced by `can(player, Action)`; `may_build(claims, player, p)` uses `PLACE_BLOCKS`/`BREAK_BLOCKS`
(two functions `may_place`, `may_break`). `Camp.members` is kept for save compatibility and migrated on load (see above).
Saves: `Camp.permissions: Permissions` (serde default = `defaults()`; legacy members merged on first load).

## Owned files

- `src/core/permissions.rs`, `src/core/permissions_tests.rs` (new).
- `src/core/claims.rs` (**this spec owns the whole file**; B3-colony-distance.md and W1-abandoned.md call `founding`/`Claim` as given; the distance rule is a new file).
- `src/core/camp.rs`: the `members` field and `admits` method (and the load migration) only.
- `src/engine/townhall.rs`: `use_without_item` permission checks only (W1-abandoned.md owns the ownerless-hall branch lines 220-231; this spec must not touch that branch).
- `src/engine/commands.rs`: new `foundry rank`/`foundry perm` registrations and the bodies of the existing `foundry invite`/`uninvite` (marked region; INDEX.md: each spec adds registrations in its own marked region of `all()`).
- `src/core/screens.rs`/`engine/screens.rs`: the permissions page (new `Screen::Permissions`), added by this spec.

## UI / menus

`Screen::Permissions` (town hall page 3, M1-townhall-overview.md links to it): left: five rank buttons (owner..hostile) as icons; click selects a rank;
the 31 actions as toggle icons (green/red banner), 5 rows x 7 columns paged; below: the player list with rank buttons (click cycles Neutral -> Friend -> Officer -> Hostile,
owner only). Names are translatable: `perm.action.<name>` with a one-line description lore. Read-only (no toggles) for players without `EDIT_PERMISSIONS`.

## Assets

None (banners / dye items as toggles).

## Unit tests (`permissions_tests.rs`)

- `defaults_match_minecolonies_table` (every row of the table above, 31 actions x 5 ranks).
- `unknown_player_is_neutral`, `owner_cannot_lose_edit_permissions`.
- `hostile_has_hurt_citizen_and_flag`.
- `members_migrate_to_officer_and_keep_build_rights`.
- `may_place_and_may_break_follow_the_rank_flags` (friend refused, officer allowed, neutral refused, in a claim; outside a claim all allowed).
- `set_permission_changes_all_players_of_that_rank`.
- `save_round_trip_and_legacy_load`.

## PC test step (the PC test script)

Two clients (host + guest, LAN as in row 14): host founds; guest (Neutral) tries to place a block in the claim: refused with the claim line; host runs
`/foundry rank <guest> friend`: the guest still cannot place (Friend lacks PLACE_BLOCKS), can open the town hall menu; host runs
`/foundry rank <guest> officer`: the guest places a block. Evidence: chat lines + the block present.

## Dependencies

CFG-rules.md (none strictly). W1-abandoned.md reads `Rank::Officer` (colony manager) and `Permissions::managers()`. M1-townhall-overview.md links the page.
