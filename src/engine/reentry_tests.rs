//! Re-entrancy: the state mutex is not re-entrant, and the game fires hooks synchronously inside the host
//! calls a command or the level tick makes while it holds the state. A hook that locked the state again would
//! hang the server thread on itself (the round-106 `/foundry body hit` hang).
//!
//! `MockHost` stands in for the host: each of its operations fires the hooks the real game fires for it
//! (`hooks_of`), and every hook runs the state half this mod's registered hook runs. The operations run while
//! the state is held, as in a command or the tick; `with_state` panics in tests when it is re-entered, so a hook
//! that took the lock again fails here instead of hanging the game.
//!
//! ## The op -> hook table (`hooks_of`)
//!
//! It mirrors the SDK at the pin, main `206002f75491e35945f17d62335632c81f4a8c73` (**re-check it whenever the SDK
//! base moves**). Against `846e8b1944d5bfce2578a65685952165eb133aee` no hook below was added, removed or moved: its fire sites only gained the `lp` turn argument. It was checked against the source at `8d520dc2653fcc6d9c9dd76a4920df25dfd904f8`; review rollup 303 on
//! top of it (#7596, #7817, #7947, #8091, #8288: rendering, worldgen, registries) changes none of these dispatch paths,
//! and neither does rollup 304 (#8289 loot luck, #8291 `entity_set_pose`, #8293 vetoes on item frames, composters
//! and droppers: none of the ops below puts an item into one).
//! The RAIDS R1 and FILTH FL1 rows were written against `814d486a73389a36d02a4e5b1e04e43edd13a439`: no dispatch line
//! of those hooks differs between it and the pin.
//! Likewise the FIRE-F2 rows (`block_ignite`, `block_spread`, `block_burn`, `fire_odds`, `entity_join_level`): no line
//! naming those hooks differs. FIRE-F5 adds no hook; its container reads, extracts and item drop run none that lock.
//!
//! The REPAIR-RP2 rows: `block_changed` runs inside every changed state written through the level (ours too, where it
//! returns at `state::held()`); it, and the `break_block` and `entity_place` halves of `engine/damage.rs`, use only
//! that file's snapshot and queue (their own locks, never held across a host call).
//!
//! | host op                                          | hooks of this mod that run inside it (SDK names) |
//! |--------------------------------------------------|--------------------------------------------------|
//! | hurt (`hurt`, `guest_attack`), not lethal        | `living_damage_post` (`sunrise-sim` health/hit.rs) |
//! | hurt, lethal or protected                        | `living_damage_post`, then `living_death` (`finish_mob_damage_at`) |
//! | kill of a mob                                    | `living_death` only (`mob_die`)                  |
//! | `set_health`                                     | none: no heal or damage hook runs; death comes on a later tick |
//! | a player's place                                 | `right_click_block`, the `use_item_on_block` phase (the fireplace's `use_item_on`), `entity_place`, `set_placed_by` of hut, town hall and building terminal |
//! | the crew's use of a block                        | `right_click_block`, `use_item_on_block`, `block_use_without_item` (hut, town hall, fireplace, fabrication bench, building terminal) |
//! | a player's, the crew's or a carrier's break      | `break_block` (carrier_transfers `player_break_block`) |
//! | a player opens / closes a menu                   | `container_opened` / `player_container_close`: the integrated host included, never a menu this mod opens |
//! | a LAN guest's press of a window button          | `menu_button_valid`, then `menu_button` (the drawn windows; `engine/window.rs`) |
//! | (startup) `block_entity_type_add_blocks`        | none run inside a host op: it fires at registration, before any level, and touches no state (`freezer::add_blocks` only reads two keys) |
//! | (client) `register_block_state_models`, the gore block model property and `refresh_block_model_properties` | client thread only: the property is asked at resource load and inside the refresh `gore_client` makes from `client_tick_post`; both read the setting and never the state |
//! | (client) `register_client_commands`; `/foundry_gore` fires `setting_changed` | client thread only: registration builds one command, the setting drops caches of `gore_client`; neither touches the state |
//! | (client) `client_tick_pre` (#335)              | client thread only, never inside a host op: it takes Traveler's Titles' registry lock, never the state |
//! | `/foundry body down`, `body hit ... <part>`, `body set`, `body heal`, `debug captive`, `debug temp` | no new hook: they use `set_health`, `kill` of a body (`living_death`, deferred) and spawn (none), as `body hit` does |
//! | any changed state through the level (`set_block`, a place, a break, an explosion, pistons, fluids, commands) | `block_changed` (REPAIR-RP2) |
//! | the game's fluid ticks; an event fluid's own block tick | `fluid_passage` (reads blocks only); `on_place`, `tick_block` of the two fluid blocks (a tick and `river_flood::look_at`; own lock only, never state) |
//! | `set_block` (also the corpse marker's `spill`, `clear_block` and the fireplace's `lit`), the builder's `play_sound`, equip, spawn (item, body item), teleport, sleep, give, `open_mod_menu`, stack component writes | no other |
//! | spawn of a mob                                   | `finalize_spawn` (a raider: refused), `entity_join_level` (a raider: noted) |
//! | (startup) VILLAGES-V1 `add_pack_finders`          | runs at repository discovery, never inside a host op, and touches no state |
//! | (data load) `add_server_reload_listeners` (#217)  | runs at server load and `/reload`, never inside a host op, and touches no state |
//! | VILLAGES-V1: spawn of a villager or iron golem; the game's siege tick | `finalize_spawn`, `entity_join_level` (villager queued; golem stopgap uses `try_with_state` and skips while held); `village_siege`: none re-locks the state, and the gamerule commands run after it is released |
//! | VILLAGES-V2/V3: colonist lightning conversion; stray right-click; infection cure finalize | `living_conversion_pre`, `entity_interact` (`try_with_state`), `finalize_spawn` (village_infect) |
//! | discard (also a chunk unload)                    | `entity_leave_level` (a raider: forgotten by the renderer; no state) |
//! | the game's fire, lava and lightning ticks        | `block_ignite`, `block_spread`, `block_burn` (FIRE-F2; never inside our own calls) |
//! | a fire's TNT priming (`summon` by command)       | `entity_join_level` (not a raider: nothing noted) |
//! | a fire-odds read (`LevelRef::fire_odds`)         | `fire_odds` of Foundry's own blocks (FIRE-F2) |
//! | a player's left click on a block                 | `left_click_block` (FIRE-F4; the crew never clicks that way) |
//! | a bell rings (a player, redstone, a villager)    | `bell_ring` (FIRE-F4; the alarm only plays the sound) |
//! | a raider arrow spawns or hits a block            | `entity_join_level`, `projectile_impact` (RAIDS-R4B; own locks only, never state) |
//! | a living entity's equipment changes, or a raider is hit | `living_equipment_change`, `living_incoming_damage`, `living_damage_pre` (RAIDS #428; own locks only, never state) |
//! | a player picks up a colonist (Carry On)          | `EntityPickupEvent` (`carryon::ask`); its capture and release listeners only defer |
//!
//! Big animal beds (#600): the block part's `can_survive`, `set_placed_by` and `update_shape`, the creative
//! `break_block` and the extra cells `entity_place` checks read block states only, never the mod's state.
//!
//! B-corpses graveyard: `right_click_block` also reads a grave's epitaph (`graves::read_epitaph`, `try_with_state`,
//! skipped while held); the death hook reads the dying colonist's equipment before it asks for the state;
//! `get_equipment_drop_chance` touches no state. The gravestone is a `set_block` and `set_block_property`.
//!
//! TS4 part hooks (2026-12-06) touch NO state, only the placed-part ledger `part_block::BOOK`, which is never held
//! across a host call: `container_opened` part strip (also for guests; extracts and gives/drops the part),
//! `break_block` -> `part_block::broken`, `on_block_placed_by` of `ItemPart` (a player's place), and the read-only
//! vetoes `entity_interact`, `inventory_move_item`, `hopper_pickup_item`, `menu_slot_rules` (`PartGuard`),
//! `player_item_frame_change` and `compost_item` (sunrise#8293; no op of ours puts an item in a frame or composter).
//! The placed-part and player passes run from the tick (state held) and call `set_block_property`,
//! `give_stack` and `set_inventory_slot`: those fire none of the hooks above.
//!
//! RAIDS (R0): a raider's `living_death`, `living_damage_post` and `entity_join_level` only queue a
//! `Deferred::Raid` note (free or held), applied by the next tick. Its `living_incoming_damage`, `living_drops` and
//! `living_conversion_pre` decide at once and stay free of the state: R4's damage rules keep a lock of their own
//! (`raid_damage::FIGHT`), never held across a host call; a hard hit's thorns wait in the queue too.
//!
//! `entity_size` (a downed colonist's low box, `prone.rs`) runs for every entity, inside spawns, ticks and the
//! `set_pose` of a downed body while the state is held: it reads only the event and the entity's type, never the
//! state, so it has no row here. The crawl's writes (`set_pose`, `set_attribute_base`, `set_pathfinding_malus`)
//! and the fisher's `roll_loot` fire none of the hooks above.
//!
//! `player_break_speed` (#235) reads the block state and material data, never the mod's state: no row.
//!
//! RAIDS (R2): a tier extra (witch, evoker, ravager) is noted by the same three hooks. The runtime's own ops (boss
//! bar writes, `player_play_sound`, `set_glowing`, `add_tag`) fire none of this mod's hooks; its camp fires are
//! `set_block`s and its removals discards, and a capture queues its note before the discard.
//!
//! RAIDS (R1): `finalize_spawn` and `living_experience_drop` decide from the type id alone. `entity_join_level` also
//! gives a raider its goals and notes its id (`raiders::LOADED`, a lock of its own, never held across a host call),
//! `living_drops` of a debug-spawned raider reads its tag, and `living_death` and `finalize_spawn` keep a raider's
//! kill from rising as a zombie villager (`raiders::SLAIN`): none of them asks for the state.
//!
//! FILTH (FL1): `living_death` of an animal or monster (a hunter's kill runs under the state) and
//! `explosion_detonate` only push to the filth module's own bounded queues (free or held), drained by the tick
//! (FL2 registers the hooks). The filth block's `random_tick` Part never locks. FL6's `prepare_item_craft` must
//! use `try_with_state` and fail closed. The speed modifier writes (FL3) and the filth `set_block`s fire none of
//! this mod's hooks.
//!
//! FIRE-F2: the three fire hooks, `fire_odds` and the flint-and-steel half of `right_click_block` touch NO state, only
//! `engine/fire.rs`'s snapshot and queue (their own locks, never held across a host call). The tick drains the queue.
//!
//! FIRE-F4: `left_click_block` (a punch on a shown flame), `bell_ring` and the water-bucket half of
//! `right_click_block` do the same, with the snapshot of shown flames.
//!
//! The gravestone's `block_entity_update_tag` and `block_entity_submit` (`graves::Stone`) read only the block entity's
//! own data; `graves::inscribe` writes it from the tick (state held), which fires only the former.
//!
//! `item_tooltip` (prosthetic efficiency lines) is client-side, reads only the item id and a const table, and
//! touches no state, so it has no row here.
//!
//! FACTIONS-EVO WS: `furnace_smelt`, `entity_place`'s industry count and the raiders' kill count only push to
//! `engine/evolution.rs`'s own queues, drained by the tick. `level_save` (the game's autosave, never inside our
//! calls) writes `world.json` under `try_with_state` and skips when held (the tick writes it anyway).
//!
//! ANIMALS (S0): hooks read only `engine/animals/table.rs` (its own short `RwLock`) or slice-local locks and defer state
//! updates via `Deferred::Animal`. `modify_default_components` runs at data load and `living_model_posed`/`render_living_pre`
//! run on the client thread only, touching no state.
//!
//! LIGHT1: `Hooks::visuals` runs on the client thread only, reading only `engine/lights.rs`'s client-local
//! `CLIENT_LIGHTS` mutex (populated by the play-to-client packet), never touching server `state`. Server
//! `lights::sync` gathers a snapshot under `with_state` and releases the lock before calling `set_equipment`,
//! `set_remaining_fire_ticks`, or sending the packet. `level_tick_post` (`restore_hands`) does the same: it snapshots the
//! remembered main hands under `try_with_state` (skipping the pass when held), releases the lock before `set_equipment`,
//! and takes a second `try_with_state` only to stash a tool the hand could not take.
//!
//! ENDGAME (#863): `right_click_block` of `engine/endgame.rs` (a Helm Console, a Victory Plaque) uses `try_with_state`.
//!
//! CAR3 (#412): `entity_interact` of `engine/caravan_commands.rs` (hand-loading a led pack animal) uses
//! `try_with_state`; its `set_inventory_slot` runs with the state released.
//!
//! SCALE1 (#864): `living_incoming_damage` (`timing::shielded`), the animals' hunger tick and the hive's clock ask only
//! `engine/timing.rs`'s published snapshot, never the state.
//!
//! GEAR (#853): the frenzied half of `living_incoming_damage` reads only `engine/gear.rs`'s own set; a rocket's blast is
//! queued by the tick and set off at the server tick end under `try_with_state`, with the state released.
//!
//! DRAFT (#192): `right_click_block`, `use_item_on_block` and `entity_interact` of `engine/draft.rs` use `try_with_state` and
//! give no order while it is held; the draft key's payload handler is network input, never inside a host op.
//!
//! COMMS (#858): `right_click_block` of `engine/comms.rs` (Signal Console) and `engine/pod_launcher.rs` (Launch Tube) use
//! `try_with_state` and let the click pass while the state is held; a pod's smoke and sound fire none of the hooks above.
//!
//! **Any new hook that touches the state, and any new host op that can fire one, must be added to this table**
//! (`Hook`, `ALL_HOOKS`, `Op`, `ALL_OPS`, `hooks_of`); `every_hook_is_fired_by_some_op` fails when a hook has no op.
//!
//! ## Rules for a hook that touches the state
//!
//! - It uses `try_with_state`, never `with_state`.
//! - Side effects (bookkeeping, orders, messages) go to `state::defer`.
//! - A hook that must decide at once (a place or break veto, the permission bypass, `container_opened`,
//!   `right_click_block`) can't defer: held, it FAILS CLOSED (refuses; the bypass is not granted).

use super::state::{self, Deferred, PendingDeath, held, take_deferred, take_deferred_deaths, take_deferred_hurts, try_with_state, with_state};
use super::{huts, screens, townhall};

/// Every hook of this mod that touches the state (the mod's `Hooks` and Part impls).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Hook {
    LivingDeath,
    LivingDamagePost,
    EntityPlace,
    BreakBlock,
    RightClickBlock,
    ContainerOpened,
    PlayerContainerClose,
    MenuButtonValid,
    MenuButton,
    HutSetPlacedBy,
    HallSetPlacedBy,
    TerminalSetPlacedBy,
    TerminalUseWithoutItem,
    HutUseWithoutItem,
    HallUseWithoutItem,
    FireplaceUseItemOn,
    FireplaceUseWithoutItem,
    BlockDrops,
    BenchUseWithoutItem,
    ButcherUseWithoutItem,
    RaiderDeath,
    RaiderDamagePost,
    RaiderIncoming,
    RaiderJoined,
    RaiderConversion,
    RaiderFinalize,
    RaiderExperience,
    RaiderGoals,
    FilthDeath,
    FilthExplosion,
    BlockIgnite,
    BlockSpread,
    BlockBurn,
    FireOdds,
    LeftClickBlock,
    BellRing,
    BlockChanged,
    VillagerFinalize,
    VillagerJoined,
    VillageSiege,
    FurnaceSmelt,
    LevelSave,
    AnimalTickPost,
    AnimalLivingHeal,
    AnimalChangeTarget,
    AnimalBabySpawn,
    AnimalEntityTame,
    AnimalMobDespawn,
    AnimalSpawnPlacement,
    AnimalPotentialSpawns,
    AnimalMobGriefing,
    AnimalExplosionStart,
    AnimalExplosionDetonate,
    AnimalJoined,
    AnimalLeft,
    AnimalIncoming,
    AnimalDeath,
    AnimalDrops,
    AnimalDamagePost,
    AnimalConversion,
    AnimalFinalize,
    AnimalInteract,
    // RAIDS-R4B
    RaidArrowJoined,
    RaidProjectileImpact,
    ColonistConversion,
    StrayInteract,
    InfestHiveTick,
    InfestJoined,
    InfestChangeTarget,
    InfestChangeBlockPre,
    InfestEntityPlace,
    InfestBreakBlock,
    InfestBlockDrops,
    InfestBlockBurn,
    InfestItemExpire,
    MobJoined,
    MobLeft,
    MobFinalize,
    MobDespawn,
    MobBabySpawn,
    MobEntityPlace,
    MobConversion,
    MobIncoming,
    MobDamagePost,
    MobDeath,
    MobDrops,
    MobChangeTarget,
    MobGriefing,
    MobInteract,
    MobPhantomSpawn,
    MobChangeBlockPre,
    MobChangeBlock,
    MobEnderTeleport,
    CarryPickup,
    // PWR1
    PowerChunkLoad,
    PowerChunkUnload,
    PowerBlockChanged,
    EventFluidTick,
    PowerRightClick,
    // BAT1/BAT2
    BatteryRightClick,
    BatteryBreakBlock,
    // DEF (#851)
    DefenceBlockChanged,
    DefenceRightClick,
    // DRAFT (#192)
    DraftRightClick,
    DraftUseItemOn,
    DraftEntityInteract,
    VaultState,
    // CAR3 (#412)
    CaravanLoad,
}

const ALL_HOOKS: [Hook; 108] = [
    Hook::DraftRightClick,
    Hook::DraftUseItemOn,
    Hook::DraftEntityInteract,
    Hook::FurnaceSmelt,
    Hook::LevelSave,
    Hook::BlockChanged,
    Hook::LivingDeath,
    Hook::LivingDamagePost,
    Hook::EntityPlace,
    Hook::BreakBlock,
    Hook::RightClickBlock,
    Hook::ContainerOpened,
    Hook::PlayerContainerClose,
    Hook::MenuButtonValid,
    Hook::MenuButton,
    Hook::HutSetPlacedBy,
    Hook::HallSetPlacedBy,
    Hook::TerminalSetPlacedBy,
    Hook::TerminalUseWithoutItem,
    Hook::HutUseWithoutItem,
    Hook::HallUseWithoutItem,
    Hook::FireplaceUseItemOn,
    Hook::FireplaceUseWithoutItem,
    Hook::BlockDrops,
    Hook::BenchUseWithoutItem,
    Hook::ButcherUseWithoutItem,
    Hook::RaiderDeath,
    Hook::RaiderDamagePost,
    Hook::RaiderIncoming,
    Hook::RaiderJoined,
    Hook::RaiderConversion,
    Hook::RaiderFinalize,
    Hook::RaiderExperience,
    Hook::RaiderGoals,
    Hook::FilthDeath,
    Hook::FilthExplosion,
    Hook::BlockIgnite,
    Hook::BlockSpread,
    Hook::BlockBurn,
    Hook::FireOdds,
    Hook::LeftClickBlock,
    Hook::BellRing,
    Hook::VillagerFinalize,
    Hook::VillagerJoined,
    Hook::VillageSiege,
    Hook::AnimalTickPost,
    Hook::AnimalLivingHeal,
    Hook::AnimalChangeTarget,
    Hook::AnimalBabySpawn,
    Hook::AnimalEntityTame,
    Hook::AnimalMobDespawn,
    Hook::AnimalSpawnPlacement,
    Hook::AnimalPotentialSpawns,
    Hook::AnimalMobGriefing,
    Hook::AnimalExplosionStart,
    Hook::AnimalExplosionDetonate,
    Hook::AnimalJoined,
    Hook::AnimalLeft,
    Hook::AnimalIncoming,
    Hook::AnimalDeath,
    Hook::AnimalDrops,
    Hook::AnimalDamagePost,
    Hook::AnimalConversion,
    Hook::AnimalFinalize,
    Hook::AnimalInteract,
    Hook::RaidArrowJoined,
    Hook::RaidProjectileImpact,
    Hook::ColonistConversion,
    Hook::StrayInteract,
    Hook::InfestHiveTick,
    Hook::InfestJoined,
    Hook::InfestChangeTarget,
    Hook::InfestChangeBlockPre,
    Hook::InfestEntityPlace,
    Hook::InfestBreakBlock,
    Hook::InfestBlockDrops,
    Hook::InfestBlockBurn,
    Hook::InfestItemExpire,
    Hook::MobJoined,
    Hook::MobLeft,
    Hook::MobFinalize,
    Hook::MobDespawn,
    Hook::MobBabySpawn,
    Hook::MobEntityPlace,
    Hook::MobConversion,
    Hook::MobIncoming,
    Hook::MobDamagePost,
    Hook::MobDeath,
    Hook::MobDrops,
    Hook::MobChangeTarget,
    Hook::MobGriefing,
    Hook::MobInteract,
    Hook::MobPhantomSpawn,
    Hook::MobChangeBlockPre,
    Hook::MobChangeBlock,
    Hook::MobEnderTeleport,
    Hook::CarryPickup,
    Hook::PowerChunkLoad,
    Hook::PowerChunkUnload,
    Hook::PowerBlockChanged,
    Hook::EventFluidTick,
    Hook::PowerRightClick,
    Hook::BatteryRightClick,
    Hook::BatteryBreakBlock,
    Hook::DefenceBlockChanged,
    Hook::DefenceRightClick,
    Hook::VaultState,
    Hook::CaravanLoad,
];

const RAIDER: &str = "foundry_settlements:barbarian";

const PLAYER: u128 = 0xA11CE;
const POS: [i32; 3] = [10, 64, 10];

impl Hook {
    /// Runs the state half of the hook (what its registered impl does with the state) as the game would call it.
    fn fire(self) {
        match self {
            Hook::LivingDeath => {
                // `colonist_died`: apply now when free, else queue.
                let death = PendingDeath { uuid: 8001, pos: None, cause: "test".into(), gear: Vec::new(), killer: None };
                if try_with_state(|_| ()).is_none() {
                    state::defer_death(death);
                }
            }
            Hook::FurnaceSmelt => super::evolution::smelted(POS),
            Hook::LevelSave => {
                try_with_state(|_| ());
            }
            Hook::LivingDamagePost => state::note_hurt(state::ColonistHurt::simple(8001, 0, "minecraft:generic".into(), 3.0)),
            // The protection hooks ask whether an operator bypasses the claim's ranks.
            Hook::EntityPlace | Hook::ContainerOpened => {
                let _ = townhall::bypass_core(4, true);
                // REPAIR-RP2: the redesign note and the hall ghost question read snapshots only.
                super::damage::placed_by(PLAYER, POS);
                let _ = super::damage::on_hall_ghost(PLAYER, POS);
            }
            Hook::BlockChanged => super::damage::changed_core(POS),
            // The permission check, then a grave's epitaph: only a message, skipped while the state is held.
            Hook::RightClickBlock => {
                let _ = townhall::bypass_core(4, true);
                assert_eq!(try_with_state(|s| super::graves::epitaph(s, POS)).is_none(), held());
                assert_eq!(super::comms::console_core(PLAYER, None, POS).is_none(), held());
                assert_eq!(super::pod_launcher::tube_core(PLAYER, None).is_none(), held());
                assert_eq!(try_with_state(|s| super::endgame::touch(s, PLAYER, None, POS, true, None, |_| true)).is_none(), held());
            }
            // MOBS G6: only queues for the tick.
            Hook::VaultState => super::mobs::dangers::vault_change_state(super::DIMENSION, POS, "unlocking"),
            Hook::DraftRightClick | Hook::DraftUseItemOn => {
                let _ = townhall::bypass_core(4, true);
                assert_eq!(super::draft::move_click_core(PLAYER, false, [10.0, 64.0, 10.0], POS, |_| None).is_none(), held());
            }
            Hook::DraftEntityInteract => {
                let _ = townhall::bypass_core(4, true);
                assert_eq!(super::draft::entity_order_core(PLAYER, false, [10.0, 64.0, 10.0], [12.0, 64.0, 10.0], Some(8001), |_| None).is_none(), held());
            }
            // Hand-loading a pack animal asks the state only when it is free.
            Hook::CaravanLoad => {
                assert_eq!(super::caravan_commands::load_room(PLAYER, 8001, "minecraft:bread", 1), None);
            }
            // A town hall or a hut broken by a player.
            Hook::BreakBlock => {
                let _ = townhall::bypass_core(4, true);
                let _ = townhall::hall_broken_core(PLAYER, POS);
                let _ = huts::broken_core(PLAYER, POS);
                super::damage::broken_by(PLAYER, POS);
            }
            Hook::PlayerContainerClose => {
                let _ = screens::closed_core(PLAYER, Some(3));
            }
            // The shape check reads no state; the press is refused while the state is held (a press made inside a
            // host call under the lock is not a player's) and, free, resolves only against the server's own targets.
            Hook::MenuButtonValid => assert!(crate::core::ui::ids::Id::decode(-1).is_none()),
            Hook::MenuButton => {
                assert_eq!(screens::click_allowed(), !held());
                let id = crate::core::ui::ids::Id::new(crate::core::ui::ids::Act::Close, 0);
                assert!(try_with_state(|s| screens::window_click(s, PLAYER, id).is_none()).unwrap_or(true));
            }
            Hook::HutSetPlacedBy => {
                // Held: the order waits for the tick (`Deferred::HutPlaced`); the veto itself never read the state.
                assert_eq!(matches!(huts::site_core(PLAYER, POS), huts::Site::Held), held());
            }
            Hook::HallSetPlacedBy => {
                let _ = townhall::hall_core(PLAYER, POS);
            }
            // Held: the terminal joins when next used, and the use opens nothing.
            Hook::TerminalSetPlacedBy => super::net_terminal::placed_core(POS),
            Hook::TerminalUseWithoutItem => {
                assert_eq!(super::net_terminal::use_core(PLAYER, POS).is_none(), held());
            }
            // The warden's desk check, then the hut's workplace for the hut window: nothing opens while held.
            Hook::HutUseWithoutItem => {
                let _ = huts::prisoners_core();
                assert_eq!(huts::workplace_core(PLAYER, POS).is_none(), held());
            }
            // The bench asks which camp to open: nothing opens while held.
            Hook::BenchUseWithoutItem => {
                assert_eq!(super::bench::bench_core(PLAYER, POS).is_none(), held());
            }
            Hook::ButcherUseWithoutItem => {
                assert_eq!(super::butcher_table::butcher_core(PLAYER, POS).is_none(), held());
            }
            Hook::HallUseWithoutItem => {
                let _ = townhall::hall_core(PLAYER, POS);
            }
            Hook::FireplaceUseItemOn => {
                let _ = super::climate::fuel_core(POS, PLAYER, "minecraft:coal");
            }
            Hook::FireplaceUseWithoutItem => {
                let _ = super::climate::fuel_left_core(POS);
            }
            // FARMING / MORE_ORES / ORES: own snapshots only, never the state.
            Hook::BlockDrops => {
                let _ = super::ores::drop_count_core(Some(super::FAKE_UUID), "foundry_settlements:compacted_steel");
                let _ = townhall::drop_bonus_core(Some(super::FAKE_UUID), POS, "minecraft:wheat");
            }
            Hook::FilthDeath => super::filth::note_death("minecraft:cow", POS),
            Hook::FilthExplosion => super::filth::note_explosion(vec![POS; 20]),
            Hook::RaiderDeath => super::raid_damage::died(9001, RAIDER, None, None),
            Hook::RaiderDamagePost => super::raid_damage::damaged(
                9,
                3.0,
                Some(1),
                Some(crate::core::downed_fate::HitCtx::new(Some("minecraft:iron_sword".into()), 3.0, crate::core::body::Damage::Cut)),
            ),
            // R4: the friendly-fire check reads its own locks only.
            Hook::RaiderIncoming => assert!(!super::raid_damage::raid_unit(9)),
            Hook::RaiderJoined => super::raid_world::joined(9, RAIDER),
            // `register_goals` adds two goals that read only the order board.
            Hook::RaiderGoals => {
                let _ = super::raider_goals::order_of(9);
                let _ = super::raider_goals::is_carrying_order(9);
                let _ = super::kidnap_world::is_carried(9);
            }
            Hook::RaiderConversion => assert!(matches!(super::raiders::conversion(RAIDER), mod_api::Flow::Cancel)),
            Hook::RaiderFinalize => assert!(matches!(super::raiders::finalize(RAIDER, mod_api::SpawnReason::Event, [0.0; 3]), mod_api::Flow::Cancel)),
            Hook::RaiderExperience => {
                let mut amount = 12;
                super::raiders::experience(RAIDER, &mut amount);
                assert_eq!(amount, crate::core::raiders::XP);
            }
            // FIRE-F2: the fire hooks' own snapshot and queue, never the state (held or free).
            Hook::BlockIgnite => super::fire::hooked(|areas, queue| super::fire::on_ignite(areas, queue, POS, "lava")),
            Hook::BlockSpread => {
                let _ = super::fire::hooked(|areas, queue| super::fire::on_spread(areas, queue, "fire", POS, POS));
            }
            Hook::BlockBurn => {
                let _ = super::fire::hooked(|areas, _| super::fire::managed(areas, POS));
            }
            // The part answers a constant.
            Hook::FireOdds => {}
            // FIRE-F4: the snapshots and the queue only. No flame is shown here: the click is left alone.
            Hook::LeftClickBlock => assert!(!super::fire::hooked(|areas, queue| super::fire::on_punch(areas, queue, POS))),
            Hook::BellRing => super::fire::hooked(|areas, queue| super::fire::on_bell(areas, queue, POS, true)),
            // VILLAGES-V1 / V2: atomics and the queues' own locks only.
            Hook::VillagerFinalize => {
                super::village_infect::finalize_spawn("minecraft:overworld", "minecraft:villager", mod_api::SpawnReason::Conversion, [0.0; 3]);
                let _ = super::villages::spawn_blocked("minecraft:overworld", "minecraft:villager", mod_api::SpawnReason::Conversion, [0.0; 3]);
            }
            Hook::VillagerJoined => {
                super::villages::queue(7001, "minecraft:overworld", "minecraft:villager", [0.0; 3], false);
                let colonists = super::villages::golem_claim_colonists(crate::core::village_rules::Mode::Removed, "minecraft:overworld", [0.0; 3]);
                if held() {
                    assert!(colonists.is_none(), "golem join stopgap skips when the state is held");
                }
            }
            Hook::VillageSiege => {
                let _ = super::villages::siege_blocked();
            }
            Hook::ColonistConversion => {
                let _ = super::village_convert::conversion(super::COLONIST, "minecraft:witch");
            }
            Hook::StrayInteract => {
                assert!(super::village_convert::stray_name(7002).is_none());
            }
            // ANIMALS (S0): hooks touch only the short flag table or slice-local state, never `with_state`.
            Hook::AnimalIncoming | Hook::AnimalJoined => {
                let _ = super::animals::table::get(9999);
            }
            Hook::AnimalLeft => super::animals::table::leave(9999),
            Hook::AnimalBabySpawn
            | Hook::AnimalEntityTame
            | Hook::AnimalMobDespawn
            | Hook::AnimalConversion
            | Hook::AnimalInteract => {
                let _ = super::animals::table::get(9999);
                let _ = super::animals::tame::snapshot_settings();
            }
            Hook::AnimalDamagePost => {
                let _ = super::animals::table::get(9999);
                super::animals::revenge::note_hit(9999, 9998);
                super::animals::revenge::reset();
            }
            Hook::AnimalTickPost
            | Hook::AnimalLivingHeal
            | Hook::AnimalChangeTarget
            | Hook::AnimalSpawnPlacement
            | Hook::AnimalPotentialSpawns
            | Hook::AnimalMobGriefing
            | Hook::AnimalExplosionStart
            | Hook::AnimalExplosionDetonate
            | Hook::AnimalDeath
            | Hook::AnimalDrops
            | Hook::AnimalFinalize => {
                let _ = super::animals::table::get(9999);
            }
            // RAIDS-R4B: reads its own atomic/locks only, never the state.
            Hook::RaidArrowJoined => {
                let _ = super::raid_fire::should_burn_arrow(true, crate::core::raid_fire_units::PHARAOH, None, &std::collections::BTreeSet::new());
            }
            Hook::RaidProjectileImpact => super::raid_fire::queue_hit(POS),
            // INFESTATION (I0): hooks never lock `with_state`; state updates defer via `Deferred::Infest`.
            // The hive's block entity steps its clocks with `try_with_state`, so it skips a held state.
            Hook::InfestHiveTick => {
                let _ = state::try_with_state(|_| ());
            }
            Hook::InfestJoined
            | Hook::InfestChangeTarget
            | Hook::InfestChangeBlockPre
            | Hook::InfestEntityPlace
            | Hook::InfestBreakBlock
            | Hook::InfestBlockDrops
            | Hook::InfestBlockBurn
            // Reads the item entity and the blocks around it.
            | Hook::InfestItemExpire => {
                let _ = super::animals::table::get(9999);
            }
            Hook::MobLeft => super::mobs::left(9999),
            Hook::MobDeath => {
                let _ = super::animals::table::get(9999);
                super::mobs::pack::probe(9999);
                super::mobs::piglins::probe(9999);
            }
            Hook::MobChangeTarget | Hook::MobDamagePost | Hook::MobInteract => {
                let _ = super::animals::table::get(9999);
                super::mobs::piglins::probe(9999);
                super::mobs::witch::probe(9999);
                state::defer(Deferred::Mob(crate::core::mobs::Note::BlockStolen { pos: POS, block: "minecraft:dirt".into() }));
            }
            Hook::MobJoined
            | Hook::MobFinalize
            | Hook::MobDespawn
            | Hook::MobBabySpawn
            | Hook::MobEntityPlace
            | Hook::MobConversion
            | Hook::MobIncoming
            | Hook::MobDrops
            | Hook::MobGriefing
            | Hook::MobPhantomSpawn
            | Hook::MobChangeBlockPre
            | Hook::MobChangeBlock
            | Hook::MobEnderTeleport => {
                let _ = super::animals::table::get(9999);
                state::defer(Deferred::Mob(crate::core::mobs::Note::BlockStolen { pos: POS, block: "minecraft:dirt".into() }));
            }
            // Held, the pickup is refused without a message; free, an unknown colonist is refused with one.
            Hook::CarryPickup => assert_eq!(matches!(super::carryon::ask(PLAYER, 8002, false), super::carryon::Pickup::Refuse(None)), held()),
            // PWR1: chunk load/unload & block_changed only push to power's own queue; multimeter uses try_with_state.
            Hook::PowerChunkLoad => super::power::chunk_load(super::DIMENSION, [0, 0]),
            Hook::PowerChunkUnload => super::power::chunk_unload(super::DIMENSION, [0, 0]),
            Hook::PowerBlockChanged => {
                super::power::chunk_load(super::DIMENSION, crate::core::power::chunk_of(POS));
            }
            Hook::EventFluidTick => super::river_flood::look_at(POS),
            Hook::PowerRightClick => {
                assert!(super::power::try_meter_action(POS, false, None).is_none() || !held());
            }
            // BAT1/BAT2: buffer insert/extract and break-drop use try_with_state and fail closed when held.
            Hook::BatteryRightClick => {
                assert!(super::battery::try_extract_battery(POS, 0).is_none() || !held());
            }
            Hook::BatteryBreakBlock => {
                assert!(super::battery::try_take_buffer_on_break(POS, 0).is_none() || !held());
            }
            // DEF: block changes only queue; a click fails closed when held.
            Hook::DefenceBlockChanged => {
                super::defences::note_change("minecraft:air", crate::core::mortars::BLOCK, POS);
                assert_eq!(super::defences::take_notes().len(), 1);
            }
            Hook::DefenceRightClick => {
                let read = super::defences::click(PLAYER, POS, crate::core::defences::Device::Mortar, false, 0);
                assert_eq!(read.is_none(), held());
            }
        }
    }
}

/// A host operation a command, the tick or the game makes, for the hooks the game fires inside it.
#[derive(Debug, Clone, Copy)]
enum Op {
    GameSmelt,
    WorldSave,
    HurtNonLethal,
    HurtLethal,
    GuestAttackNonLethal,
    GuestAttackLethal,
    KillMob,
    SetHealth,
    SetBlock,
    PlayerPlace,
    CrewPlace,
    PlayerBreak,
    CrewBreak,
    CarrierBreak,
    /// RAIDS R3: `level_destroy_block`.
    DestroyBlock,
    CrewUse,
    Equip,
    SpawnMob,
    SpawnItem,
    SpawnBodyItem,
    Discard,
    Convert,
    SetStackComponent,
    OpenModMenu,
    GuestOpenMenu,
    GuestCloseMenu,
    GuestMenuButton,
    Teleport,
    StartSleeping,
    Give,
    Explosion,
    GameFireTick,
    ItemExpires,
    PrimeTnt,
    FireOddsRead,
    PlayerLeftClick,
    BellRung,
    SiegeAttempt,
    EntityTick,
    HealMob,
    TargetChange,
    BreedAnimal,
    VanillaTame,
    DespawnCheck,
    InteractEntity,
    // RAIDS-R4B
    RaidArrowShot,
    RaidArrowHit,
    HiveBlockTick,
    EventFluidBlockTick,
    MobChangeBlock,
    PhantomCheck,
    MobBlockChange,
    EnderTeleport,
    PlayerCarry,
    ChunkLoad,
    ChunkUnload,
}

const ALL_OPS: [Op; 56] = [
    Op::GameSmelt,
    Op::WorldSave,
    Op::HurtNonLethal,
    Op::HurtLethal,
    Op::GuestAttackNonLethal,
    Op::GuestAttackLethal,
    Op::KillMob,
    Op::SetHealth,
    Op::SetBlock,
    Op::PlayerPlace,
    Op::CrewPlace,
    Op::PlayerBreak,
    Op::CrewBreak,
    Op::CarrierBreak,
    Op::DestroyBlock,
    Op::CrewUse,
    Op::Equip,
    Op::SpawnMob,
    Op::SpawnItem,
    Op::SpawnBodyItem,
    Op::Discard,
    Op::Convert,
    Op::SetStackComponent,
    Op::OpenModMenu,
    Op::GuestOpenMenu,
    Op::GuestCloseMenu,
    Op::GuestMenuButton,
    Op::Teleport,
    Op::StartSleeping,
    Op::Give,
    Op::Explosion,
    Op::GameFireTick,
    Op::ItemExpires,
    Op::PrimeTnt,
    Op::FireOddsRead,
    Op::PlayerLeftClick,
    Op::BellRung,
    Op::SiegeAttempt,
    Op::EntityTick,
    Op::HealMob,
    Op::TargetChange,
    Op::BreedAnimal,
    Op::VanillaTame,
    Op::DespawnCheck,
    Op::InteractEntity,
    Op::RaidArrowShot,
    Op::RaidArrowHit,
    Op::HiveBlockTick,
    Op::EventFluidBlockTick,
    Op::MobChangeBlock,
    Op::PhantomCheck,
    Op::MobBlockChange,
    Op::EnderTeleport,
    Op::PlayerCarry,
    Op::ChunkLoad,
    Op::ChunkUnload,
];

/// The hooks of this mod the game fires inside `op` (see the table at the top; SDK names in the comments).
fn hooks_of(op: Op) -> &'static [Hook] {
    match op {
        Op::HurtNonLethal | Op::GuestAttackNonLethal => &[
            Hook::RaiderIncoming,
            Hook::AnimalIncoming,
            Hook::MobIncoming,
            Hook::LivingDamagePost,
            Hook::RaiderDamagePost,
            Hook::AnimalDamagePost,
            Hook::MobDamagePost,
        ],
        Op::HurtLethal | Op::GuestAttackLethal => &[
            Hook::RaiderIncoming,
            Hook::AnimalIncoming,
            Hook::MobIncoming,
            Hook::LivingDamagePost,
            Hook::AnimalDamagePost,
            Hook::MobDamagePost,
            Hook::LivingDeath,
            Hook::AnimalDeath,
            Hook::MobDeath,
            Hook::AnimalDrops,
            Hook::MobDrops,
            Hook::RaiderDamagePost,
            Hook::RaiderDeath,
            Hook::RaiderExperience,
            Hook::FilthDeath,
        ],
        // `mob_die`: no damage hook.
        Op::KillMob => &[Hook::LivingDeath, Hook::AnimalDeath, Hook::MobDeath, Hook::AnimalDrops, Hook::MobDrops, Hook::RaiderDeath, Hook::RaiderExperience, Hook::FilthDeath],
        Op::Explosion => &[Hook::AnimalExplosionStart, Hook::AnimalMobGriefing, Hook::MobGriefing, Hook::AnimalExplosionDetonate, Hook::FilthExplosion, Hook::BlockChanged],
        Op::SpawnMob => &[
            Hook::AnimalPotentialSpawns,
            Hook::AnimalSpawnPlacement,
            Hook::AnimalFinalize,
            Hook::MobFinalize,
            Hook::AnimalJoined,
            Hook::InfestJoined,
            Hook::MobJoined,
            Hook::RaiderFinalize,
            Hook::RaiderGoals,
            Hook::RaiderJoined,
            Hook::VillagerFinalize,
            Hook::VillagerJoined,
        ],
        Op::DestroyBlock => &[Hook::BlockDrops, Hook::BlockChanged],
        Op::SiegeAttempt => &[Hook::VillageSiege],
        // A zombie raider in water or lightning on a colonist.
        Op::Convert => &[Hook::AnimalConversion, Hook::MobConversion, Hook::RaiderConversion, Hook::ColonistConversion],
        // "No heal or damage hook runs"; a mob at 0 health dies on a later tick.
        Op::SetHealth => &[],
        Op::SetBlock => &[Hook::BlockChanged, Hook::PowerBlockChanged],
        // `right_click_block`, then the `use_item_on_block` phase, then `entity_place` and `set_placed_by`.
        Op::PlayerPlace | Op::CrewPlace => &[Hook::RightClickBlock, Hook::DraftRightClick, Hook::DraftUseItemOn,Hook::FireplaceUseItemOn, Hook::BlockChanged, Hook::DefenceBlockChanged, Hook::EntityPlace, Hook::InfestEntityPlace, Hook::MobEntityPlace, Hook::HutSetPlacedBy, Hook::HallSetPlacedBy, Hook::TerminalSetPlacedBy],
        // `player_break_block` (a player's, the crew's fake player's, a carrier's).
        Op::PlayerBreak | Op::CrewBreak | Op::CarrierBreak => &[Hook::BreakBlock, Hook::InfestBreakBlock, Hook::BatteryBreakBlock, Hook::BlockChanged, Hook::DefenceBlockChanged, Hook::BlockDrops, Hook::InfestBlockDrops],
        // The crew's click: `right_click_block`, `use_item_on_block`, `block_use_without_item`.
        Op::CrewUse => &[Hook::RightClickBlock, Hook::DraftRightClick, Hook::DraftUseItemOn,Hook::PowerRightClick, Hook::BatteryRightClick, Hook::DefenceRightClick, Hook::FireplaceUseItemOn, Hook::HutUseWithoutItem, Hook::HallUseWithoutItem, Hook::FireplaceUseWithoutItem, Hook::BenchUseWithoutItem, Hook::ButcherUseWithoutItem, Hook::VaultState, Hook::TerminalUseWithoutItem],
        // Every player, the integrated host included; never a menu this mod opens.
        Op::GuestOpenMenu => &[Hook::ContainerOpened],
        Op::GuestCloseMenu => &[Hook::PlayerContainerClose],
        Op::GuestMenuButton => &[Hook::MenuButtonValid, Hook::MenuButton],
        Op::ItemExpires => &[Hook::InfestItemExpire],
        Op::GameFireTick => &[Hook::BlockIgnite, Hook::BlockSpread, Hook::BlockBurn, Hook::InfestBlockBurn],
        Op::PrimeTnt => &[Hook::RaiderJoined, Hook::AnimalJoined, Hook::InfestJoined],
        Op::FireOddsRead => &[Hook::FireOdds],
        Op::PlayerLeftClick => &[Hook::LeftClickBlock],
        Op::BellRung => &[Hook::BellRing],
        Op::EntityTick => &[Hook::AnimalTickPost],
        Op::HealMob => &[Hook::AnimalLivingHeal],
        Op::TargetChange => &[Hook::AnimalChangeTarget, Hook::InfestChangeTarget, Hook::MobChangeTarget],
        Op::HiveBlockTick => &[Hook::InfestHiveTick],
        Op::EventFluidBlockTick => &[Hook::EventFluidTick],
        Op::MobChangeBlock => &[Hook::InfestChangeBlockPre],
        Op::BreedAnimal => &[Hook::AnimalBabySpawn, Hook::MobBabySpawn],
        Op::VanillaTame => &[Hook::AnimalEntityTame],
        Op::DespawnCheck => &[Hook::AnimalMobDespawn, Hook::MobDespawn],
        Op::InteractEntity => &[Hook::DraftEntityInteract, Hook::CaravanLoad, Hook::AnimalInteract, Hook::MobInteract, Hook::StrayInteract],
        Op::Discard => &[Hook::AnimalLeft, Hook::MobLeft],
        Op::RaidArrowShot => &[Hook::RaidArrowJoined],
        Op::RaidArrowHit => &[Hook::RaidProjectileImpact],
        Op::PhantomCheck => &[Hook::MobPhantomSpawn],
        Op::MobBlockChange => &[Hook::MobChangeBlockPre, Hook::MobChangeBlock],
        Op::EnderTeleport => &[Hook::MobEnderTeleport],
        Op::PlayerCarry => &[Hook::CarryPickup],
        Op::ChunkLoad => &[Hook::PowerChunkLoad],
        Op::ChunkUnload => &[Hook::PowerChunkUnload],
        Op::OpenModMenu => &[],
        Op::GameSmelt => &[Hook::FurnaceSmelt],
        Op::WorldSave => &[Hook::LevelSave],
        Op::Equip | Op::SpawnItem | Op::SpawnBodyItem | Op::SetStackComponent | Op::Teleport | Op::StartSleeping | Op::Give => &[],
    }
}

struct MockHost {
    log: Vec<(Op, Hook)>,
}

impl MockHost {
    /// Runs `op`: every hook the game fires inside it fires now, on this thread.
    fn run(&mut self, op: Op) {
        for hook in hooks_of(op) {
            self.log.push((op, *hook));
            hook.fire();
        }
    }
}

/// The queues are process-wide: the tests that drain them take turns.
fn queues() -> std::sync::MutexGuard<'static, ()> {
    let guard = state::QUEUE_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let _ = take_deferred();
    let _ = take_deferred_deaths();
    let _ = take_deferred_hurts();
    guard
}

/// The check for any future hook: every operation, run inside the held state, fires its hooks without a re-lock
/// (a re-lock panics in tests), and the hooks' work is queued for the tick.
#[test]
fn every_host_op_under_the_held_state_fires_its_hooks_without_relocking() {
    let _q = queues();
    let mut host = MockHost { log: Vec::new() };
    with_state(|_| {
        for op in ALL_OPS {
            host.run(op);
        }
    });
    assert!(host.log.len() >= 25, "the table fires hooks: {}", host.log.len());
    let queued = take_deferred();
    for want in [
        Deferred::HallBroken { player: PLAYER, pos: POS },
        Deferred::HutBroken { player: PLAYER, pos: POS },
        Deferred::ScreenClosed { player: PLAYER, window: Some(3) },
    ] {
        assert!(queued.iter().any(|d| std::mem::discriminant(d) == std::mem::discriminant(&want)), "a deferred hook work item is lost");
    }
    assert!(queued.iter().any(|d| matches!(d, Deferred::Raid(crate::core::raids::Note::Died { uuid: 9001, .. }))), "a raider's death waits for the tick");
    assert!(take_deferred_deaths().iter().any(|d| d.uuid == 8001));
    assert!(take_deferred_hurts().iter().any(|h| h.victim == 8001));
    assert!(super::filth::take_deaths().iter().any(|d| d.0 == "minecraft:cow" && d.1 == POS), "a kill under the held state is queued");
    assert!(super::filth::take_explosions().iter().all(|cells| cells.len() == super::filth::CELLS_PER_EXPLOSION));
}

/// The same hooks run normally when the state is free (the next tick, a player's own click).
#[test]
fn the_hooks_run_for_real_when_the_state_is_free() {
    let _q = queues();
    assert!(!held());
    let mut host = MockHost { log: Vec::new() };
    for op in ALL_OPS {
        host.run(op);
    }
    assert!(!held(), "no hook leaves the state held");
    // Raider and mob notes always wait for the tick.
    assert!(take_deferred().iter().all(|d| matches!(d, Deferred::Raid(_) | Deferred::Mob(_))), "nothing else is deferred while the state is free");
}

#[test]
fn recipe_invalidation_drops_snapshot_while_state_is_held() {
    use crate::core::recipes::{Consumption, Debit, GenerationError, Ingredient, Input, Metadata, TagMembership};

    let _q = queues();
    super::recipes::reset();
    super::recipes::invalidate();
    let before = super::recipes::publish_for_test();
    let input = Input {
        ingredient: Ingredient::Item { id: "minecraft:iron_ingot".into(), metadata: Metadata::IdOnly },
        amount: Some(2),
        consumption: Consumption::Consumed,
    };
    assert_eq!(super::recipes::snapshot().unwrap().generation, before);
    assert_eq!(super::recipes::checked_debit(before, &input), Ok(Debit::Gross(2)));
    assert_eq!(super::recipes::resolve_item_tag(before, "c:ores"), Ok(TagMembership::Unavailable));
    // TagsUpdatedEvent is non-exhaustive and has no public constructor in the SDK.
    with_state(|_| super::recipes::invalidate());
    assert!(super::recipes::snapshot().is_none());
    assert_eq!(super::recipes::checked_debit(before, &input), Err(GenerationError::Mismatch));
    assert_eq!(super::recipes::resolve_item_tag(before, "c:ores"), Err(GenerationError::Mismatch));
    let after = super::recipes::publish_for_test();
    assert!(after > before);
    assert_eq!(super::recipes::snapshot().unwrap().generation, after);
    assert_eq!(super::recipes::checked_debit(before, &input), Err(GenerationError::Mismatch));
    assert_eq!(super::recipes::resolve_item_tag(before, "c:ores"), Err(GenerationError::Mismatch));
    assert_eq!(super::recipes::checked_debit(after, &input), Ok(Debit::Gross(2)));
    assert_eq!(super::recipes::resolve_fluid_tag(after, "c:water"), Ok(TagMembership::Unavailable));
    super::recipes::reset();
}

/// Every hook is exercised by some op (a hook added to the table without an op that fires it is a hole).
#[test]
fn every_hook_is_fired_by_some_op() {
    for hook in ALL_HOOKS {
        let fired = ALL_OPS.iter().any(|op| hooks_of(*op).contains(&hook));
        assert!(fired, "{hook:?} is fired by no op");
    }
}

/// The guard itself: a second `with_state` on the thread that holds the state panics (never blocks).
#[test]
fn with_state_reentered_on_the_same_thread_panics_in_tests() {
    let caught = std::panic::catch_unwind(|| {
        with_state(|_| {
            assert!(held());
            with_state(|_| ());
        });
    });
    let err = caught.expect_err("the nested with_state must panic, not block");
    let msg = err.downcast_ref::<String>().cloned().or_else(|| err.downcast_ref::<&str>().map(|s| (*s).to_owned())).unwrap_or_default();
    assert!(msg.contains("with_state re-entered"), "clear message: {msg}");
    assert!(!held(), "the flag is released by the unwind");
    assert!(with_state(|_| true), "the state is usable afterwards");
}

/// A hook written the old way (a plain `with_state`) is caught by the mock host's op.
#[test]
fn a_hook_that_takes_the_state_again_is_caught() {
    let caught = std::panic::catch_unwind(|| {
        with_state(|_| {
            // What a naive `living_death` did.
            with_state(|s| s.dirty = true);
        });
    });
    assert!(caught.is_err());
}

/// A held state answers `None` to `try_with_state`, and a free one runs the closure.
#[test]
fn try_with_state_answers_none_only_inside_the_held_state() {
    assert!(try_with_state(|_| 1).is_some());
    with_state(|_| {
        assert!(try_with_state(|_| 1).is_none());
    });
    assert!(try_with_state(|_| 1).is_some());
}

/// The gravestone's block entity hooks run on whatever thread holds the state: they read only their own data.
#[test]
fn the_gravestone_text_hooks_take_no_state() {
    use super::graves::{stone_data, stone_of};
    with_state(|_| assert_eq!(stone_of(&stone_data("Ada", 3)), Some(("Ada".to_owned(), 3))));
}

/// The claims and a colony's land for the veto tests below (the claims copy is process-wide).
fn colony_at(centre: [i32; 3]) -> crate::core::camp::Camp {
    crate::core::camp::Camp::new(0xB055, "Veto", centre)
}

/// (a) An off-land hut place is still refused inside a re-entrant call: the veto reads only the claims copy.
#[test]
fn an_off_land_hut_place_is_still_refused_with_the_state_held() {
    let _q = queues();
    townhall::refresh(&[colony_at([12, 100, 40])]);
    with_state(|_| {
        assert!(held());
        assert!(townhall::on_claim([12, 100, 40]), "the colony's own land is land");
        assert!(!townhall::on_claim([400, 100, 40]), "far off its land: refused by the hut veto");
    });
    townhall::refresh(&[]);
}

/// A town hall's founding pre-check can't be answered while the state is held: it refuses (never lets it through).
#[test]
fn a_town_hall_place_is_refused_when_the_state_is_held() {
    let _q = queues();
    townhall::refresh(&[]);
    assert!(!matches!(townhall::founding_check(PLAYER, [0, 64, 0]), townhall::FoundingCheck::Busy), "free: a real verdict");
    with_state(|_| {
        assert!(matches!(townhall::founding_check(PLAYER, [0, 64, 0]), townhall::FoundingCheck::Busy));
    });
}

/// (b) An unauthorised player's break inside a protected colony is still refused with the state held (the
/// operator bypass is withheld, not granted).
#[test]
fn an_unauthorised_break_in_a_protected_colony_is_still_refused_with_the_state_held() {
    use crate::core::permissions::Action;
    let _q = queues();
    let centre = [12, 100, 40];
    townhall::refresh(&[colony_at(centre)]);
    let stranger = 0x5712A;
    assert!(!townhall::may_with(stranger, centre, Action::BreakBlocks, || false), "the premise: a stranger may not break here");
    with_state(|_| {
        assert!(!townhall::bypass_core(4, true), "held: no bypass");
        assert!(!townhall::may_with(stranger, centre, Action::BreakBlocks, || townhall::bypass_core(4, true)));
        assert!(!townhall::may_with(stranger, centre, Action::OpenContainer, || townhall::bypass_core(4, true)));
        // The crew and the owner still work.
        assert!(townhall::may_with(super::FAKE_UUID, centre, Action::BreakBlocks, || false));
        assert!(townhall::may_with(0xB055, centre, Action::BreakBlocks, || false));
    });
    townhall::refresh(&[]);
}

/// (c) An unauthorised right-click on a vanilla lever on a colony's land is still refused with the state held:
/// `right_click` decides from the claims copy and the operator bypass, and a held state withholds the bypass
/// (it never grants a click the rank denies).
#[test]
fn an_unauthorised_right_click_on_a_lever_is_still_refused_with_the_state_held() {
    use crate::core::permissions::{Action, click_requires};
    let _q = queues();
    let centre = [12, 100, 40];
    townhall::refresh(&[colony_at(centre)]);
    let stranger = 0x5712B;
    assert_eq!(click_requires(false), &[Action::RightclickBlock], "a lever is a plain block: RIGHTCLICK_BLOCK");
    assert!(!townhall::may_with(stranger, centre, Action::RightclickBlock, || false), "the premise: a stranger may not right-click here");
    with_state(|_| {
        assert!(!townhall::may_with(stranger, centre, Action::RightclickBlock, || townhall::bypass_core(4, true)), "held: refused, no bypass");
        assert!(townhall::may_with(0xB055, centre, Action::RightclickBlock, || false), "the owner still may");
        assert!(townhall::may_with(super::FAKE_UUID, centre, Action::RightclickBlock, || false), "the crew still may");
    });
    townhall::refresh(&[]);
}

/// A2's corpse hooks touch only slice-local locks and `engine::animals::table`, never the state.
#[test]
fn animal_corpse_hooks_take_no_state() {
    with_state(|_| {
        super::animals::corpse::probe(999);
    });
}

/// N1's hunger hooks touch only slice-local locks and `engine::animals::table`, never the state.
#[test]
fn animal_hunger_hooks_take_no_state() {
    with_state(|_| {
        super::animals::hunger::probe(998);
    });
}

/// H1's herd join hook touches only its slice-local queue and `engine::animals::table`, never the state.
#[test]
fn animal_herd_hooks_take_no_state() {
    with_state(|_| {
        super::animals::herd::probe(997);
    });
}

/// A3's carry and butcher hooks touch only slice-local locks and `engine::animals::table`, never the state.
#[test]
fn animal_butcher_and_carry_hooks_take_no_state() {
    with_state(|_| {
        super::animals::carry::probe(997);
        super::animals::butcher::probe(997);
    });
}

/// K1's creeper hooks touch only slice-local locks and `engine::animals::table`, never the state.
#[test]
fn animal_creeper_hooks_take_no_state() {
    with_state(|_| {
        super::animals::creeper::probe(995);
    });
}

/// H2's gather and H3's pens hooks touch only slice-local locks and `engine::animals::table`, never the state.
#[test]
fn animal_gather_and_pens_hooks_take_no_state() {
    with_state(|_| {
        super::animals::gather::probe(996);
        super::animals::pens::probe(996);
    });
}

#[test]
fn golem_join_stopgap_reads_claim_when_free_and_skips_when_held() {
    use crate::core::village_rules::Mode;
    let _q = queues();
    state::reset();
    let centre = [12, 100, 40];
    let mut camp = colony_at(centre);
    camp.enlist(0xC010, "Ada", 0);
    with_state(|s| {
        s.loaded = true;
        s.camps.push(camp);
    });
    assert_eq!(super::villages::golem_claim_colonists(Mode::Removed, "minecraft:overworld", [12.0, 100.0, 40.0]), Some(vec![0xC010]));
    assert_eq!(super::villages::golem_claim_colonists(Mode::Removed, "minecraft:overworld", [400.0, 100.0, 40.0]), None);
    assert_eq!(super::villages::golem_claim_colonists(Mode::Vanilla, "minecraft:overworld", [12.0, 100.0, 40.0]), None);
    assert_eq!(super::villages::golem_claim_colonists(Mode::Removed, "minecraft:the_nether", [12.0, 100.0, 40.0]), None);
    with_state(|_| {
        assert_eq!(super::villages::golem_claim_colonists(Mode::Removed, "minecraft:overworld", [12.0, 100.0, 40.0]), None);
    });
    state::reset();
}

/// BURN2: player fire/lava damage queueing never touches `STATE`, and medicine self-tend fails closed when `STATE` is held.
#[test]
fn player_burn_damage_and_self_tend_hooks_never_reenter_state() {
    use crate::core::body::Medicine;
    use crate::core::burns::{BurnSource, PlayerBurns, Settings};
    let _q = queues();
    state::reset();
    super::burns::reset();
    let player = 0xB041_1234u128;
    with_state(|s| {
        let mut pb = PlayerBurns::with_seed(42);
        pb.record_contact(BurnSource::Lava, 4.0, 100, Settings::default());
        s.player_burns.insert(player, pb);
        // While STATE is held: damage hook queues without locking, self-tend fails closed (None).
        super::burns::note_player_hit(7, "minecraft:lava", 4.0);
        assert_eq!(super::burns::try_self_tend(player, Medicine::Medicine), None, "held: fails closed");
    });
    assert_eq!(super::burns::take_player_hits(), vec![(7, "minecraft:lava".to_owned(), 4.0)]);
    // Once STATE is free: self-tend succeeds.
    assert!(super::burns::try_self_tend(player, Medicine::Medicine).is_some(), "free: self-tend succeeds");
    super::burns::reset();
    state::reset();
}

/// RAIDS R9: spawner-born camp raider `finalize_spawn` and `CampWalkAI` home registration use only
/// slice-local locks and never touch colony state.
#[test]
fn camp_raider_spawner_hooks_take_no_state() {
    let _q = queues();
    let pos = [120.5, 68.0, -44.5];
    with_state(|_| {
        assert!(matches!(super::raiders::finalize("foundry_settlements:barbarian", mod_api::SpawnReason::Spawner, pos), mod_api::Flow::Cancel));
        super::raider_goals::register_camp(9_101, [120, 68, -45]);
        assert!(super::raider_goals::camp_home_of(9_101).is_some());
        super::raider_goals::forget(9_101);
    });
    super::raiders::reset();
}

/// KIDNAP K7a: prison outpost `entity_join_level` and `living_death` hooks only defer notes onto
/// `state::defer` and never lock `STATE`, even when fired synchronously under `with_state`.
#[test]
fn prison_camp_join_and_death_hooks_defer_without_reentering_state() {
    use crate::core::prison_camp::Note;
    let _q = queues();
    let _ = state::take_deferred();
    with_state(|_| {
        super::prison_camp_world::note(Note::Joined { entity: 401 });
        super::prison_camp_world::note(Note::GuardDied { uuid: 0xDEAD_0001 });
        super::prison_camp_world::note(Note::CaptiveDied { uuid: 0xDEAD_0002 });
    });
    let notes: Vec<Note> = state::take_deferred()
        .into_iter()
        .filter_map(|d| match d {
            state::Deferred::PrisonCamp(n) => Some(n),
            _ => None,
        })
        .collect();
    assert_eq!(
        notes,
        vec![
            Note::Joined { entity: 401 },
            Note::GuardDied { uuid: 0xDEAD_0001 },
            Note::CaptiveDied { uuid: 0xDEAD_0002 },
        ]
    );
}

/// NEW-BLOOD1: combat blood hit queueing never touches `STATE`.
#[test]
fn combat_blood_damage_hook_never_reenters_state() {
    let _q = queues();
    super::filth::reset();
    with_state(|_| {
        super::filth::note_combat_hit(42, "minecraft:player", "minecraft:mob_attack", 6.0);
        // Non-bleeding damage types and non-bleeding mobs are ignored.
        super::filth::note_combat_hit(43, "minecraft:player", "minecraft:drown", 4.0);
        super::filth::note_combat_hit(44, "minecraft:skeleton", "minecraft:player_attack", 8.0);
    });
    assert_eq!(super::filth::take_combat_hits(), vec![(42, "minecraft:player".to_owned(), "minecraft:mob_attack".to_owned(), 6.0)]);
    super::filth::reset();
}

/// Revival serum (#84): right-clicking a corpse block with revival serum uses `try_with_state` and fails closed when held.
#[test]
fn revival_serum_right_click_hook_never_reenters_state() {
    let _q = queues();
    with_state(|_| {
        assert!(super::graves::try_plan_revive(0x1111, [0, 64, 0]).is_none());
    });
}

/// #482: the body bag's click and the bagged item's destroy hooks use `try_with_state` and fail closed when held.
#[test]
fn body_bag_hooks_never_reenter_state() {
    let _q = queues();
    with_state(|_| {
        assert!(super::ae2::bag_record(0x1111, [0, 64, 0], 1, 0).is_none());
        assert!(super::ae2::unbag_record(0x1111, 1, 0.0, [0, 64, 0], 0).is_none());
        assert!(!super::ae2::drop_record(1, None));
    });
}

/// KIDNAP K7b: betrayed sleeper death hook defers without re-entering `STATE`.
#[test]
fn rumour_betrayal_death_hook_defers_without_reentering_state() {
    use crate::core::rumour::Note;
    let _q = queues();
    let _ = state::take_deferred();
    with_state(|_| {
        super::rumour_world::note(Note::BetrayedDied { uuid: 0xDEAD_7B01, at: Some([2.0, 64.0, 2.0]) });
    });
    let notes: Vec<Note> = state::take_deferred()
        .into_iter()
        .filter_map(|d| match d {
            state::Deferred::Rumour(n) => Some(n),
            _ => None,
        })
        .collect();
    assert_eq!(notes, vec![Note::BetrayedDied { uuid: 0xDEAD_7B01, at: Some([2.0, 64.0, 2.0]) }]);
}

/// MECHS: a construct's damage hook only notes, and its shots wait in their own queue, even while `with_state` is held.
#[test]
fn construct_hooks_never_reenter_state() {
    use crate::core::mobs::constructs::{ARC_MARKSMAN, BLADE_STALKER};
    use crate::core::raids::Note;
    use mod_api::Flow;
    let _q = queues();
    let _ = state::take_deferred();
    with_state(|_| {
        super::mobs::constructs::queue_probe();
        assert!(matches!(super::mobs::constructs::incoming(BLADE_STALKER, "minecraft:drown", 5), Flow::Cancel));
        assert!(matches!(super::mobs::constructs::incoming(ARC_MARKSMAN, "minecraft:lightning_bolt", 6), Flow::Continue));
        assert!(matches!(super::mobs::constructs::incoming("foundry_settlements:barbarian", "minecraft:drown", 7), Flow::Continue));
    });
    let notes = state::take_deferred();
    assert_eq!(notes.len(), 1);
    assert!(matches!(notes[0], state::Deferred::Raid(Note::Shocked { entity: 6 })));
}

/// KIDNAP K10: turned raider `finalize_spawn`, `entity_join_level`, and `living_death` hooks reuse
/// the raid deferred queue and never touch `STATE`, even while `with_state` is held.
#[test]
fn turned_raider_hooks_never_reenter_state() {
    use crate::core::raids::Note;
    use crate::core::turned;
    let _q = queues();
    let _ = state::take_deferred();
    with_state(|_| {
        assert!(matches!(super::raiders::finalize(turned::ENTITY, mod_api::SpawnReason::Event, [1.0, 64.0, 1.0]), mod_api::Flow::Cancel));
        assert!(matches!(super::raiders::conversion(turned::ENTITY), mod_api::Flow::Cancel));
        let mut xp = 0;
        super::raiders::experience(turned::ENTITY, &mut xp);
        assert_eq!(xp, crate::core::raiders::XP);
        super::raid_world::joined(777, turned::ENTITY);
        super::raid_damage::died(0xCAFE_0010, turned::ENTITY, Some([2.0, 64.0, 2.0]), None);
    });
    let notes: Vec<Note> = state::take_deferred()
        .into_iter()
        .filter_map(|d| match d {
            state::Deferred::Raid(n) => Some(n),
            _ => None,
        })
        .collect();
    assert_eq!(
        notes,
        vec![
            Note::Joined { entity: 777 },
            Note::Died { uuid: 0xCAFE_0010, kind: turned::ENTITY, at: Some([2.0, 64.0, 2.0]), by: None },
        ]
    );
}

/// RAIDS (#428): the raider armour hooks keep their own locks and never touch `STATE`.
#[test]
fn raider_armour_hooks_never_reenter_state() {
    with_state(|_| super::raid_damage::armour_probe(0x0004_2800));
}

/// GEAR (#853): the frenzied check and the rocket queue keep their own locks; a rocket's `explosion_detonate` only tries for the state.
#[test]
fn gear_hooks_never_reenter_state() {
    let _q = queues();
    with_state(|_| super::gear::held_probe(0x0008_5300));
}

/// FOOD1 / FOOD2 / FOOD3: player food rebalance, crop growth/drop/grass-seed snapshots, and Jade
/// crop status helpers never re-enter `STATE`.
#[test]
fn food_and_crop_hooks_never_reenter_state() {
    let mut rules = crate::core::rules::Rules::default();
    rules.food_rebalance = true;
    rules.food_rebalance_affects_player = false;
    rules.crop_growth_percent = 150;
    rules.crop_yield_percent = 75;
    super::crops::publish(&rules);
    with_state(|_| {
        let _ = super::food::snapshot_for_test();
        let snap = super::crops::snapshot_for_test();
        assert_eq!(snap, (true, 150, 75));
        assert!(crate::core::crops::grass_seed_drop("minecraft:short_grass", 0.01, 0.25).is_some());
        let rice = crate::core::crops::def("foundry_settlements:rice").unwrap();
        let _ = crate::core::crops::jade_status(rice, 3, 20.0, 15, &crate::core::fertility::Bed::Basin { speed: 1.0 });
    });
    super::crops::reset();
    super::food::reset();
}

/// SEASONS3: the power tick hands basins and lamps to the crop hook while it holds `STATE`.
#[test]
fn the_crop_hook_reads_the_greenhouse_without_the_state() {
    use crate::core::hydroponics::{BASIN_SPEED, Greenhouse, LAMP_C};
    let _q = queues();
    let (basin, crop) = ([0, 64, 0], [0, 65, 0]);
    with_state(|_| {
        super::crops::publish_greenhouse(std::sync::Arc::new(Greenhouse { basins: [basin].into(), lamps: vec![[0, 68, 0]], night: false }));
        assert_eq!(super::crops::greenhouse().basin_speed(basin, false), BASIN_SPEED);
        assert_eq!(super::crops::test_air(crop, 0), (20.0_f32.max(LAMP_C), 15));
    });
    super::crops::reset();
    assert_eq!(super::crops::greenhouse().basin_speed(basin, true), 0.0);
}

/// Resetting an empty basin must not write the world out every second.
#[test]
fn only_a_wilted_crop_is_worth_a_save() {
    use crate::core::hydroponics::wilts_after;
    use crate::core::power::{PowerNode, chunk_of};
    use crate::core::power_machines::{ConsumerKind, ConsumerState};
    let pos = [0, 64, 0];
    let mut state = super::state::State::default();
    state.power.on_chunk_load(chunk_of(pos));
    let dry = |state: &mut super::state::State, dry_ticks| {
        state.power.set_node(pos, PowerNode::Consumer(ConsumerState { dry_ticks, ..ConsumerState::new(ConsumerKind::HydroponicBasin) }));
    };
    let left = |state: &super::state::State| match state.power.node(pos) {
        Some(PowerNode::Consumer(c)) => c.dry_ticks,
        other => panic!("{other:?}"),
    };
    for ticks in [1, 40_000] {
        dry(&mut state, ticks);
        assert!(super::power::wilt_dry_basins(&mut state, |_| Some(false)).is_empty());
        assert_eq!((left(&state), state.dirty), (0, false), "an empty basin");
    }
    dry(&mut state, wilts_after(pos) - 1);
    assert!(super::power::wilt_dry_basins(&mut state, |_| Some(true)).is_empty());
    assert_eq!((left(&state), state.dirty), (wilts_after(pos) - 1, false), "a crop that still holds out");
    dry(&mut state, wilts_after(pos));
    assert!(super::power::wilt_dry_basins(&mut state, |_| None).is_empty() && !state.dirty, "an unread block");
    assert_eq!(super::power::wilt_dry_basins(&mut state, |_| Some(true)), [pos]);
    assert_eq!((left(&state), state.dirty), (0, true));
}

#[test]
fn the_seasonal_temperature_rule_turns_the_swing_off() {
    let _q = queues();
    let winter = 17 * 24_000 + 12_000;
    let mut rules = crate::core::rules::Rules::default();
    super::crops::publish(&rules);
    assert_eq!(super::crops::season_c(winter, 0.8), crate::core::seasons::WINTER_C);
    rules.seasonal_temperature = false;
    super::crops::publish(&rules);
    assert_eq!(super::crops::season_c(winter, 0.8), 0.0);
    super::crops::reset();
}

/// Hit-scan (#93): `attack_entity` and `projectile_impact` part staging and `living_damage_post` hurt
/// forwarding never re-enter `STATE`.
#[test]
fn hitscan_melee_and_projectile_hooks_never_reenter_state() {
    use crate::core::body::{Kind, Side};
    use crate::core::hitboxes::{HitPart, Struck};
    use mod_api::HurtSource;
    let _q = queues();
    let _ = take_deferred_hurts();
    super::hitscan::reset();
    with_state(|_| {
        super::hitscan::record_part(9101, HitPart::new(Kind::Head, Side::Center), Struck::Melee(42));
        let source = HurtSource { damage_type: "minecraft:player_attack", causing: 42, direct: 42, direct_type: None, position: None };
        // A sweep hits another victim, thorns and mobs are other sources: none of them takes the part.
        assert_eq!(super::hitscan::take_part(9102, &source), None);
        for (damage_type, id) in [("minecraft:thorns", 42), ("minecraft:mob_attack", 77), ("minecraft:arrow", 88)] {
            let other = HurtSource { damage_type, causing: id, direct: id, ..source };
            assert_eq!(super::hitscan::take_part(9101, &other), None, "{damage_type}");
        }
        let staged = super::hitscan::take_ray(9101, &source);
        assert_eq!(staged.map(|r| r.part), Some(HitPart::new(Kind::Head, Side::Center)));
        super::weapon_profiles::capture_strike(9101, &source, Some("foundry_settlements:stab".into()), None, Vec::new);
        let struck_as = super::weapon_profiles::struck_as(9101, &source);
        super::weapon_profiles::end_strike(9101, &source);
        assert_eq!(struck_as.as_deref(), Some("foundry_settlements:stab"));
        state::note_hurt(state::ColonistHurt {
            victim: 9101,
            attacker: 42,
            damage: "minecraft:player_attack".into(),
            raw: 6.0,
            fin: 5.0,
            weapon: None,
            part: staged.map(|r| (r.part.kind, r.part.side)),
            ray: staged,
            struck_as,
            hand: None,
        });
    });
    let hurts = take_deferred_hurts();
    assert!(hurts.iter().any(|h| h.victim == 9101 && h.part == Some((Kind::Head, Side::Center)) && h.raw == 6.0));
    super::animals::downed::reset();
    with_state(|_| {
        super::animals::downed::record_part(9102, "front_left_leg");
        assert_eq!(super::animals::downed::take_part(9102).as_deref(), Some("front_left_leg"));
    });
    super::animals::downed::reset();
    super::hitscan::reset();
}

/// FACTIONS-EVO S3: faction presence join, leave, damage, container-loot, and hall-break hooks
/// never re-enter `STATE` even while `with_state` is held.
#[test]
fn faction_npc_hooks_never_reenter_state() {
    use crate::core::presence::Note;
    use crate::core::sites::SiteKey;
    let _q = queues();
    let _ = state::take_deferred();
    super::faction_npcs::reset();
    let key = SiteKey::Seed { set: 0, cx: 4, cz: -2 };
    with_state(|_| {
        super::faction_npcs::note(Note::Joined { entity: 501, region: [0, -1], site: key, activation: 3 });
        super::faction_npcs::damage_post_by_id(501, 77, false, 6.0);
        super::faction_npcs::left(501);
        super::faction_npcs::container_opened(0xAA11, [64, 65, -32]);
        super::faction_npcs::hall_broken(0xAA11, [68, 65, -30]);
    });
    let notes: Vec<Note> = state::take_deferred()
        .into_iter()
        .filter_map(|d| match d {
            state::Deferred::FactionNpc(n) => Some(n),
            _ => None,
        })
        .collect();
    assert_eq!(
        notes,
        vec![
            Note::Joined { entity: 501, region: [0, -1], site: key, activation: 3 },
            Note::ContainerOpened { player: 0xAA11, pos: [64, 65, -32] },
            Note::HallBroken { player: 0xAA11, pos: [68, 65, -30] },
        ]
    );
    super::faction_npcs::reset();
}

/// KIDNAP K4: child scale updates (`set_attribute_base` for `minecraft:scale`) and spawning a child
/// colonist via `births::pass` / `foundry birth` never re-enter `STATE` while `with_state` is held.
#[test]
fn child_scale_sync_never_reenters_state() {
    let mut cache = std::collections::HashMap::new();
    with_state(|_| {
        assert!(super::children::apply_child_scale(&mut cache, 0xC41D_0001, true, Some(1.0), |_| true));
        assert!(super::children::apply_child_scale(&mut cache, 0xC41D_0001, false, Some(0.5), |_| true));
    });
    assert_eq!(cache.get(&0xC41D_0001), Some(&false));
}

/// ANIMALS H5+B1: training and bonding helpers touch no state lock while `with_state` is held.
#[test]
fn animal_train_and_bond_hooks_take_no_state() {
    with_state(|_| {
        super::animals::train::probe(0x5501);
        super::animals::bond::probe(0x5502);
    });
}

/// ANIMALS H6: trained behaviour hooks touch no state lock while `with_state` is held.
#[test]
fn animal_trained_hooks_take_no_state() {
    with_state(|_| {
        super::animals::trained::probe(0x5601);
    });
}

/// PWR1: chunk_load, chunk_unload, and multimeter right-click never re-enter `STATE`.
#[test]
fn power_hooks_never_reenter_state() {
    use crate::core::power::{CableMaterial, CableSpec, CableThickness, PowerNode};
    let _q = queues();
    super::power::reset();
    let tin = PowerNode::cable(CableSpec::new(CableMaterial::Tin, CableThickness::X1, true));
    let comb_gen = PowerNode::from_block(crate::core::power_machines::COMBUSTION_GEN_LV, Some("north"));
    let gen_pos = [POS[0] + 2, POS[1], POS[2]];
    with_state(|_| {
        super::power::chunk_load(super::DIMENSION, [2, -3]);
        super::power::chunk_unload(super::DIMENSION, [2, -3]);
        // Multimeter and fuel insertion fail closed while state is held.
        assert!(super::power::try_meter_action(POS, false, Some(tin.clone())).is_none());
        assert!(super::power::try_insert_fuel(gen_pos, "minecraft:coal", comb_gen.clone()).is_none());
    });
    let notes = super::power::take_notes();
    assert_eq!(
        notes,
        vec![super::power::PowerNote::ChunkLoad([2, -3]), super::power::PowerNote::ChunkUnload([2, -3])]
    );
    // When state is free, multimeter and fuel insertion work cleanly.
    assert!(super::power::try_meter_action(POS, false, Some(tin)).is_some());
    let conv = PowerNode::from_block(crate::core::rf_converter::RF_CONVERTER_BLOCK, Some("east"));
    assert!(super::power::try_meter_action([POS[0] + 1, POS[1], POS[2]], false, conv).is_some());
    assert!(super::power::try_insert_fuel(gen_pos, "minecraft:coal", comb_gen).is_some());
    assert!(super::power::try_meter_action(gen_pos, false, None).is_some());
    super::power::reset();
}

/// BAT1/BAT2: battery buffer right-click and break-block hooks never re-enter `STATE`.
#[test]
fn battery_hooks_never_reenter_state() {
    use crate::core::battery::{BatteryBufferState, BatteryItem, BufferSize, InsertResult};
    use crate::core::power::{Face, PowerNode, VoltageTier};
    let _q = queues();
    let buf = PowerNode::BatteryBuffer(BatteryBufferState::new(VoltageTier::Lv, BufferSize::S4, Face::North));
    let bat = BatteryItem::new_empty(VoltageTier::Lv);
    with_state(|_| {
        assert!(super::battery::try_insert_battery(POS, bat, 100, Some(buf.clone())).is_none());
        assert!(super::battery::try_extract_battery(POS, 100).is_none());
        assert!(super::battery::try_take_buffer_on_break(POS, 100).is_none());
    });
    assert_eq!(
        super::battery::try_insert_battery(POS, bat, 100, Some(buf)),
        Some(InsertResult::Inserted { slot: 0 })
    );
    assert!(super::battery::try_extract_battery(POS, 200).is_some());
    assert!(super::battery::try_take_buffer_on_break(POS, 300).is_some());
}

/// BAT1/BAT2 dimension isolation: chunk hooks of other dimensions queue nothing for the overworld grid.
#[test]
fn battery_grid_ignores_other_dimensions() {
    use crate::core::battery::{BatteryBufferState, BatteryItem, BufferSize};
    use crate::core::power::{Face, PowerNode, VoltageTier};
    let _q = queues();
    super::power::reset();
    for dimension in ["minecraft:the_nether", "minecraft:the_end", "example:moon"] {
        super::power::chunk_load(dimension, [1, 1]);
        super::power::chunk_unload(dimension, [1, 1]);
    }
    assert!(super::power::take_notes().is_empty());
    super::power::chunk_load(super::DIMENSION, [1, 1]);
    assert_eq!(super::power::take_notes(), vec![super::power::PowerNote::ChunkLoad([1, 1])]);
    let buf = PowerNode::BatteryBuffer(BatteryBufferState::new(VoltageTier::Lv, BufferSize::S1, Face::North));
    let bat = BatteryItem::new_empty(VoltageTier::Lv);
    assert!(super::battery::try_extract_battery(POS, 1).is_none(), "no buffer is known before the overworld places one");
    assert!(super::battery::try_insert_battery(POS, bat, 1, Some(buf)).is_some());
    assert!(super::battery::try_take_buffer_on_break(POS, 2).is_some());
    super::power::reset();
}

/// LIGHT1: client `visuals` hook ranking path reads only client-local state and never re-enters `STATE`.
#[test]
fn lights_visuals_hook_never_reenters_state() {
    use crate::core::lights::{DynamicLight, LightSourceKind, TORCH_LEVEL};
    let _q = queues();
    super::lights::reset();
    let lights = vec![
        DynamicLight::new([2.0, 65.0, 0.0], LightSourceKind::CarriedTorch, TORCH_LEVEL),
        DynamicLight::new([5.0, 65.0, 0.0], LightSourceKind::RaiderTorch, TORCH_LEVEL),
    ];
    let ranked = with_state(|_| super::lights::test_client_visuals_rank(lights, [0.0, 64.0, 0.0]));
    assert_eq!(ranked.len(), 2);
    assert_eq!(ranked[0].rgb, LightSourceKind::RaiderTorch.rgb());
    super::lights::test_client_eclipse([0, 0]);
    assert_eq!(with_state(|_| super::lights::fog_light([10.0, 70.0, -10.0])), 20, "the fog hook reads only client state");
    assert_eq!(super::lights::fog_light([400.0, 70.0, 0.0]), 100);
    super::lights::reset();
}

/// SCALE1: what the hooks ask about a paused settlement reads its own snapshot, never the state.
#[test]
fn a_paused_settlement_is_known_without_the_state() {
    use super::timing;
    let _q = queues();
    timing::reset();
    assert!(!timing::known() && !timing::shielded(41) && !timing::colony_paused(7) && timing::frozen(7).is_none());
    timing::test_still(41, 7, 900);
    with_state(|_| {
        assert!(timing::shielded(41) && !timing::shielded(42));
        assert!(timing::colony_paused(7) && !timing::colony_paused(8));
        assert_eq!((timing::known(), timing::frozen(7), timing::frozen(8)), (true, Some(900), None));
    });
    timing::reset();
    assert!(!timing::shielded(41));
}

/// LIGHT2: lamp/alarm interaction uses `try_with_state` and fails closed while `STATE` is held.
#[test]
fn lights_lamp_interact_never_reenters_state() {
    use crate::core::lights::{COLORED_LAMP_BLOCK, LampColor, RAID_ALARM_BLOCK};
    let _q = queues();
    super::lights::reset();
    with_state(|_| {
        assert!(super::lights::try_lamp_interact(POS, COLORED_LAMP_BLOCK, LampColor::White, true, Some(LampColor::Red), false, false).is_none());
        assert!(super::lights::try_lamp_interact(POS, RAID_ALARM_BLOCK, LampColor::White, false, None, true, false).is_none());
    });
    // When state is free, dyeing, cycling, toggling, and alarm inspection work cleanly.
    assert_eq!(
        super::lights::try_lamp_interact(POS, COLORED_LAMP_BLOCK, LampColor::White, true, Some(LampColor::Cyan), false, false),
        Some(super::lights::LampInteract::ColorSet(LampColor::Cyan))
    );
    assert_eq!(
        super::lights::try_lamp_interact(POS, COLORED_LAMP_BLOCK, LampColor::Cyan, true, None, true, true),
        Some(super::lights::LampInteract::Toggled(false))
    );
    assert_eq!(
        super::lights::try_lamp_interact([POS[0] + 1, POS[1], POS[2]], RAID_ALARM_BLOCK, LampColor::White, false, None, true, false),
        Some(super::lights::LampInteract::AlarmStatus(false))
    );
    super::lights::reset();
}

/// FACTIONS-EVO S4: `colony_build` tracker reset and region-cache build/founded queries never
/// lock `STATE` while `with_state` is held.
#[test]
fn colony_build_helpers_never_reenter_state() {
    with_state(|_| {
        super::colony_build::reset();
        let _ = super::discovery::build_candidates(0, 0.0, None);
        let _ = super::discovery::founded_sites();
    });
}

#[test]
fn animal_allegiance_hooks_take_no_state() {
    with_state(|_| {
        super::animals::allegiance::probe(9999);
        super::mobs::predator::probe(9999);
    });
}

/// ANIMALS H4: rescue helpers read only the animal flag table and never re-enter `STATE`.
#[test]
fn animal_rescue_hooks_take_no_state() {
    with_state(|_| {
        super::animals::rescue::probe(9999);
    });
}

#[test]
fn abandoned_town_hall_and_claim_hooks_never_reenter_state() {
    use crate::core::abandon;
    use crate::core::permissions::Action;
    let _q = queues();
    let centre = [48, 72, -32];
    let mut camp = colony_at(centre);
    camp.hall = Some(centre);
    abandon::abandon(&mut camp, true);
    assert!(camp.fully_abandoned);

    townhall::refresh(&[camp.clone()]);
    with_state(|s| s.camps.push(camp));

    let stranger = 0x5712C;
    assert_eq!(townhall::hall_core(stranger, centre), Some((true, true, true)));
    with_state(|_| {
        assert_eq!(townhall::hall_core(stranger, centre), None);
        assert!(townhall::may_with(stranger, centre, Action::BreakBlocks, || townhall::bypass_core(0, false)));
        assert!(townhall::may_with(stranger, centre, Action::PlaceBlocks, || townhall::bypass_core(0, false)));
        assert!(townhall::may_with(stranger, centre, Action::OpenContainer, || townhall::bypass_core(0, false)));
        assert!(!townhall::may_with(stranger, centre, Action::ManageHuts, || townhall::bypass_core(4, true)));
        assert!(!townhall::may_with(stranger, centre, Action::EditPermissions, || townhall::bypass_core(4, true)));
        assert!(!townhall::may_with(stranger, centre, Action::TeleportToColony, || townhall::bypass_core(4, true)));
        assert!(!townhall::may_with(stranger, centre, Action::Explode, || townhall::bypass_core(4, true)));
        assert!(!townhall::may_with(stranger, centre, Action::RallyGuards, || townhall::bypass_core(4, true)));
    });

    with_state(|s| s.camps.retain(|c| c.hall != Some(centre)));
    townhall::refresh(&[]);
}

/// #155: the recipe sync reads the rule only when the state is free, and never waits for it.
#[test]
fn converter_recipe_sync_never_reenters_state() {
    let _q = queues();
    let mut host = mod_api::testing::FakeHost::new();
    with_state(|_| super::power::sync_converter_recipe(&mut host));
}

/// NET6: the creative tab hook reads only whether AE2 is installed, and takes only the cable out without it.
#[test]
fn creative_tab_hook_never_reenters_state() {
    use mod_api::prelude::ItemsHost;
    use mod_api::{
        CreativeTabEditError, CreativeTabList, CreativeTabOutput, CreativeTabPlacement, CreativeTabVisibility, HostSide,
        Identifier, ItemStack, ItemStackView,
    };
    struct Tab(Vec<ItemStack>);
    impl CreativeTabOutput for Tab {
        fn entries(&self, _list: CreativeTabList, visit: &mut dyn FnMut(ItemStackView<'_>)) -> Result<(), CreativeTabEditError> {
            self.0.iter().for_each(|s| visit(ItemStackView::from_stack(s)));
            Ok(())
        }
        fn insert(&mut self, _: CreativeTabPlacement, _: ItemStack, _: CreativeTabVisibility) -> Result<(), CreativeTabEditError> {
            unreachable!()
        }
        fn remove(&mut self, _: &ItemStack, _: CreativeTabVisibility) -> Result<(), CreativeTabEditError> {
            unreachable!()
        }
        fn remove_if(
            &mut self,
            _: CreativeTabVisibility,
            predicate: &mut dyn FnMut(ItemStackView<'_>) -> bool,
        ) -> Result<(), CreativeTabEditError> {
            self.0.retain(|s| !predicate(ItemStackView::from_stack(s)));
            Ok(())
        }
    }
    let mut host = mod_api::testing::FakeHost::new();
    let ids = [crate::core::net_cable::CABLE_BLOCK, "minecraft:stone"].map(|id| Identifier::parse(id).unwrap());
    host.registries.resolve_items(ids.clone()).unwrap();
    let [cable, stone] = ids.map(|id| host.item_key(&id).unwrap());
    let mut tab = Tab([cable, stone].map(|key| ItemStack::new(key, 1).unwrap()).into());
    with_state(|_| super::ae2_net::creative_tabs(&HostSide::Server(&mut host), &mut tab));
    assert_eq!(tab.0.iter().map(|s| s.item()).collect::<Vec<_>>(), [stone]);
}

/// #224: the client's gore command is built without the state.
#[test]
fn client_command_hook_never_reenters_state() {
    with_state(|_| drop(super::gore::command()));
}
