//! Foundry Settlements: an original colony simulator for Sunrise.
//!
//! - `core`: the simulation (camp, colonists, zones, blueprints, jobs, reservations, dispatch), plain
//!   Rust with unit tests; it never names an engine type.
//! - `engine`: the Sunrise adapter, the only module that calls `mod_api`.
//!
//! The colonists' citizen models and textures are MineColonies' (ldtteam, GPL-3.0; see NOTICE and
//! `engine/citizens.rs`).

pub mod api;
pub mod core;
mod engine;

#[doc(hidden)]
pub use engine::mob_wounds::watch_renderers;

use mod_api::*;

#[derive(Default)]
struct Mod;

#[mod_api::sunrise_mod]
impl Hooks for Mod {
    fn anvil_update(&self, host: HostSide<'_>, event: &mut AnvilUpdateEvent<'_>) -> Flow {
        engine::bow_identity::anvil(host, event)
    }

    fn grindstone_place(&self, host: &mut dyn ServerHost, event: &mut GrindstonePlaceEvent<'_>) -> Flow {
        engine::bow_identity::grindstone(host, event)
    }

    fn container_loot_filled(&self, level: &dyn LevelHost, event: &mut ContainerLootFilledEvent<'_, '_>) {
        engine::revival::container_loot_filled(level, event);
    }

    fn register(&self, r: &mut dyn Registrar, cx: &RegistrationContext) {
        engine::register(r, cx);
    }

    // ---- ANIMALS: each only fans out into `engine::animals`.

    fn entity_tick_post(&self, mut host: HostSide<'_>, event: &mut EntityTickPostEvent<'_>) {
        engine::animals::entity_tick(&mut host, event);
        engine::raider_body::ticked(&mut host, event);
    }

    fn living_heal(&self, _context: &dyn LoopContext, event: &mut LivingHealEvent<'_>) -> Flow {
        engine::animals::living_heal(event)
    }

    fn living_change_target(&self, host: &dyn Host, event: &mut LivingChangeTargetEvent<'_>) -> Flow {
        engine::raider_goals::change_target(event);
        engine::kidnap_world::change_target(event);
        if matches!(engine::animals::change_target(host, event), Flow::Cancel) {
            return Flow::Cancel;
        }
        if matches!(engine::infest::change_target(host, event), Flow::Cancel) {
            return Flow::Cancel;
        }
        engine::mobs::living_change_target(host, event)
    }

    fn baby_entity_spawn(&self, host: &mut dyn ServerHost, event: &mut BabyEntitySpawnEvent<'_>) -> Flow {
        if matches!(engine::animals::tame::baby(host, event), Flow::Cancel) {
            return Flow::Cancel;
        }
        engine::mobs::baby_entity_spawn(host, event)
    }

    fn entity_tame(&self, host: &mut dyn ServerHost, event: &mut EntityTameEvent<'_>) {
        engine::animals::tame::vanilla_tamed(host, event);
    }

    fn mob_despawn(&self, host: &dyn Host, event: &mut MobDespawnEvent<'_>) {
        engine::animals::tame::despawn(host, event);
        engine::mobs::mob_despawn(host, event);
    }

    fn mob_spawn_placement_check(&self, host: &dyn Host, event: &mut MobSpawnPlacementCheckEvent<'_>) {
        engine::animals::mobrules::placement(host, event);
    }

    fn potential_spawns(&self, host: &dyn Host, event: &mut PotentialSpawnsEvent<'_>) -> Flow {
        engine::animals::mobrules::potential(host, event)
    }

    fn entity_mob_griefing(&self, host: &dyn Host, event: &mut EntityMobGriefingEvent) {
        engine::animals::creeper::griefing(host, event);
        engine::animals::tame::griefing(host, event);
        engine::infest::griefing(event);
        engine::mobs::entity_mob_griefing(host, event);
        engine::colonist_griefing(host, event);
    }

    fn player_spawn_phantoms(&self, host: &mut dyn ServerHost, event: &mut PlayerSpawnPhantomsEvent<'_>) -> Option<PhantomSpawnResult> {
        engine::mobs::player_spawn_phantoms(host, event)
    }

    fn entity_change_block_pre(&self, host: &mut dyn ServerHost, event: &mut EntityChangeBlockPreEvent<'_>) -> Flow {
        engine::infest::entity_change_block_pre(host, event)
    }

    fn living_destroy_block(&self, host: &mut dyn ServerHost, event: &mut LivingDestroyBlockEvent<'_>) -> Flow {
        engine::mobs::living_destroy_block(host, event)
    }

    fn entity_change_block(&self, host: &mut dyn ServerHost, event: &mut EntityChangeBlockEvent<'_>) {
        engine::mobs::entity_change_block(host, event);
    }

    fn ender_entity_teleport(&self, context: &dyn LoopContext, event: &mut EnderEntityTeleportEvent<'_>) -> Flow {
        engine::mobs::ender_entity_teleport(context, event)
    }

    fn explosion_start(&self, host: &mut dyn ServerHost, event: &mut ExplosionStartEvent<'_>) -> Flow {
        engine::animals::creeper::explosion_start(host, event)
    }

    fn explosion_detonate(&self, host: &mut dyn ServerHost, event: &mut ExplosionDetonateEvent<'_>) {
        engine::mobs::constructs::detonate(&*host, event);
        engine::animals::explosion_detonate(host, event);
        engine::gear::detonate(host, event);
        // FILTH-FL2: queued only; the tick lays the rubble once the blocks are gone.
        engine::filth::explosion(event.dimension, event.blocks);
    }

    fn modify_default_components(&self, context: &dyn DataLoadContext, event: &mut ModifyDefaultComponentsEvent<'_>) {
        engine::stack_limits::default_components(context, event);
        engine::animals::volatile_oil::default_components(event);
    }

    fn living_model_posed(&self, _context: &dyn LoopContext, event: &mut LivingModelPosedEvent<'_>) {
        engine::animals::lying_client::posed(event);
        engine::limp_posed(event);
        engine::mob_wounds::posed(event);
    }

    /// `foundry_settlements:quality` on garment stacks (AP-quality-stack).
    fn component_types(&self, _cx: &RegistrationContext, event: &mut ComponentTypesEvent<'_>) {
        engine::stack_quality::component_types(event);
        engine::battery::component_types(event);
        engine::part_item::component_types(event);
        engine::resync::component_types(event);
        engine::ae2::component_types(event);
    }

    /// The part icons' gore/clean switch: `foundry_settlements:gore` for `minecraft:range_dispatch`.
    fn register_range_select_item_model_property(&self, _cx: &RegistrationContext, event: &mut RegisterRangeSelectItemModelPropertyEvent<'_>) {
        engine::gore::register_property(event);
    }

    fn register_client_item_extensions(&self, _cx: &RegistrationContext, event: &mut RegisterClientItemExtensionsEvent<'_>) {
        engine::gore::register_client_item_extensions(event.extensions);
    }

    /// The blood decal's and the placed body parts' gore/clean switch: the blockstate `sunrise:select`s read
    /// `foundry_settlements:gore`, each player's own option (client).
    fn register_block_state_models(&self, _cx: &RegistrationContext, event: &mut RegisterBlockStateModelsEvent<'_>) {
        engine::gore::register_block_property(event);
    }

    // FILTH-FL5: client block tint source for blood, insect blood and bile decals.
    fn register_block_tint_sources(&self, _cx: &RegistrationContext, event: &mut RegisterBlockTintSourcesEvent<'_>) {
        engine::gore_client::register_tints(event);
    }

    /// The ice box (a data block on the barrel template) is a valid block of the barrel's entity type: it gets the
    /// barrel's inventory.
    fn block_entity_type_add_blocks(&self, _cx: &RegistrationContext, event: &mut BlockEntityTypeAddBlocksEvent<'_>) {
        engine::freezer::add_blocks(event);
    }

    /// LIGHT1: client-local dynamic lights pushed into Sunrise's visual frame (touches no server state).
    fn visuals(&self, host: &dyn ClientHost, event: &mut VisualsEvent<'_>) {
        engine::lights::visuals(host, event);
    }

    fn compute_fog_color(&self, host: &dyn ClientHost, event: &mut ComputeFogColorEvent<'_>) {
        engine::lights::fog_color(host, event);
    }

    fn item_expire(&self, host: &mut dyn ServerHost, event: &mut ItemExpireEvent) {
        engine::infest::item_expire(host, event);
        engine::ae2::item_expire(host, event);
    }

    /// Prosthetics, bionics and relic parts say what they do (client, touches no state).
    fn item_tooltip(&self, host: &dyn ClientHost, event: &mut ItemTooltipEvent<'_>) {
        engine::sculpture_stack::tooltip(host, event);
        engine::part_item::bionic_tooltip(host, event);
        engine::food::tooltip(host, event);
        engine::ae2::tooltip(host, event);
    }

    fn build_creative_mode_tab_contents(&self, mut host: HostSide<'_>, event: &mut BuildCreativeModeTabContentsEvent<'_>) {
        engine::ae2::creative_tab(&mut host, event);
        engine::ae2_net::creative_tabs(&host, &mut *event.output);
    }

    fn server_starting(&self, host: &mut dyn ServerHost, _event: &mut ServerStartingEvent) {
        engine::food::learn_foods(host);
        mod_api::if_installed!(host, ae2, {
            engine::ae2::ensure_registered();
        });
    }

    fn living_entity_use_item_start(&self, host: HostSide<'_>, event: &mut LivingEntityUseItemStartEvent<'_>) -> Flow {
        engine::food::use_item_start(host, event);
        Flow::Continue
    }

    fn living_entity_use_item_finish(&self, host: HostSide<'_>, event: &mut LivingEntityUseItemFinishEvent<'_>) {
        engine::food::use_item_finish(host, event);
    }

    fn crop_grow_pre(&self, level: &mut dyn LevelRandomHost, event: &mut CropGrowPreEvent<'_>) {
        engine::crops::crop_grow_pre(level, event);
    }

    fn register_commands(&self, _host: &mut dyn ServerHost, event: &mut RegisterCommandsEvent<'_>) {
        event.commands.extend(engine::commands::all());
        event.commands.extend(engine::caravan_commands::all());
        event.commands.extend(engine::comms::commands());
        // FILTH-FL1
        event.commands.extend(engine::filth::commands());
        event.commands.extend(engine::animals::commands::all());
        event.commands.extend(engine::infest::commands());
        event.commands.extend(engine::mobs::commands::all());
        event.commands.extend(engine::health::commands());
    }

    fn add_server_reload_listeners(&self, _context: &dyn ReloadContext, event: &mut AddServerReloadListenersEvent<'_>) {
        engine::health::add_reload_listener(event.listeners);
        engine::colonist_titles::add_reload_listener(event.listeners);
        engine::materials::add_reload_listener(event.listeners);
        engine::stack_limits::add_reload_listener(event.listeners);
        engine::damage_types::add_reload_listener(event.listeners);
        engine::weapon_profiles::add_reload_listeners(event.listeners);
        engine::armour_data::add_reload_listener(event.listeners);
        engine::data_tabs::add_reload_listener(event.listeners);
        engine::unarmed::add_reload_listener(event.listeners);
        engine::backstories::add_reload_listener(event.listeners);
        engine::tutorial::add_reload_listener(event.listeners);
        engine::machine_data::add_reload_listener(event.listeners);
    }

    fn tags_updated(&self, _context: &dyn ReloadContext, event: &mut TagsUpdatedEvent) {
        if matches!(event.cause, TagsUpdateCause::ServerDataLoad { .. }) {
            engine::recipes::invalidate();
            engine::animals::tame::forget_own_kinds();
            engine::filth::forget_species();
        }
    }

    /// The camps run in the overworld's own tick, while that level is in place (the crew's fake
    /// player and its actions belong to the level in place).
    fn level_tick_pre(&self, host: HostSide<'_>, event: &mut LevelTickPreEvent) {
        if let HostSide::Server(host) = host {
            engine::level_tick(host, event.level);
        }
    }

    /// After the level's entities ran: gives back a main hand the villager brain emptied this tick.
    fn level_tick_post(&self, host: HostSide<'_>, event: &mut LevelTickPostEvent) {
        if let HostSide::Server(host) = host {
            engine::level_tick_post(host, event.level);
        }
    }

    fn server_tick(&self, host: &mut dyn ServerHost, event: &mut ServerTickEvent<'_>) {
        if matches!(event.phase, ServerTickPhase::ServerTickEnd { world_running: true }) {
            engine::place_event_structures(host);
            engine::power::sync_converter_recipe(host);
            engine::recipes::refresh(host);
            engine::shots::fire_queued(host);
            engine::mobs::constructs::fire_queued(host);
            engine::drops::drop_pending(host);
            engine::caravan_commands::open_windows(host);
            engine::potion_execution::tick(host);
            engine::village_extras::grant_advancements(host);
        }
    }

    fn entity_join_level(&self, host: &mut dyn ServerHost, event: &mut EntityJoinLevelEvent<'_>) -> Flow {
        engine::raid_damage::note_kind(&*host, event.subject, event.kind);
        if event.kind == engine::COLONIST {
            engine::colonist_joined(host, event.subject);
            engine::prison_camp_world::joined(&*host, event.subject, event.kind);
            // FACTIONS-EVO S3
            engine::faction_npcs::joined(&*host, event.subject, event.kind);
        } else {
            engine::raiders::joined(host, event.subject, event.kind);
            engine::raid_world::joined(event.subject.id().get(), event.kind);
            engine::prison_camp_world::joined(&*host, event.subject, event.kind);
            // FACTIONS-EVO S3
            engine::faction_npcs::joined(&*host, event.subject, event.kind);
            engine::animals::joined(host, event.subject, event.kind);
            engine::infest::joined(host, event.subject, event.kind);
            engine::mobs::joined(host, event.subject, event.kind);
            // RAIDS-R4B
            engine::raid_fire::arrow_joined(host, event.subject, event.kind);
            engine::crossbow_arrow_joined(host, event.subject);
        }
        // VILLAGES-V1 / V2
        engine::village_infect::joined(host, event);
        if engine::villages::joined(host, event) {
            return Flow::Cancel;
        }
        Flow::Continue
    }

    /// RAIDS: a raider unloaded or discarded is no longer drawn or watched.
    fn entity_leave_level(&self, host: HostSide<'_>, event: &mut EntityLeaveLevelEvent<'_>) {
        if matches!(host, HostSide::Server(_)) {
            engine::raiders::forget(event.entity);
            // FACTIONS-EVO S3
            engine::faction_npcs::left(event.entity);
            engine::animals::left(event.entity);
            engine::mobs::left(event.entity);
            engine::kidnap_world::forget(event.entity);
        }
    }

    fn living_death(&self, host: &mut dyn ServerHost, event: &mut LivingDeathEvent<'_>) -> Flow {
        if host.entity(event.entity).is_some_and(|e| engine::animals::is_corpse(&*host, e)) {
            return Flow::Continue;
        }
        if event.kind != engine::COLONIST && matches!(engine::animals::living_death_downed(host, event), Flow::Cancel) {
            return Flow::Cancel;
        }
        if event.kind != engine::COLONIST {
            let _ = engine::mobs::living_death(host, event);
        }
        if engine::raid_damage::unit_of(event.kind, event.entity).is_some() {
            engine::raid_damage::death(host, event);
            let has_tag = host.entity(event.entity).and_then(|e| e.tags(&*host)).is_some_and(|t| t.contains(engine::raid_world::RAID_TAG));
            if engine::evolution::counts_for_evolution(event.kind, has_tag) {
                let killer = (event.source.causing > 0).then(|| host.entity(event.source.causing as u32)).flatten();
                if killer.and_then(|k| engine::killer_of(host, k)).is_some() {
                    engine::evolution::killed();
                }
            }
        }
        engine::raiders::killed(&*host, event);
        // FILTH-FL2: runs under the state on a hunter's kill, so it only queues.
        engine::filth::death(host, event);
        // KIDNAP K7a: outpost guard and captive deaths (deferred; never locks state).
        engine::prison_camp_world::living_death(host, event);
        engine::rumour_world::living_death(host, event);
        // FACTIONS-EVO S3: faction presence NPC deaths (deferred; never locks state).
        engine::faction_npcs::living_death(host, event);
        // VILLAGES-V2: infected zombies and cured guests run before ordinary colonist/guest death.
        if engine::village_infect::living_death(host, event) {
            return Flow::Continue;
        }
        if event.kind != engine::COLONIST && matches!(engine::animals::living_death_corpse(host, event), Flow::Cancel) {
            return Flow::Cancel;
        }
        if event.kind == engine::COLONIST {
            if let Some(entity) = host.entity(event.entity) {
                if engine::colonist_death_vetoed(host, entity, event.source.damage_type) {
                    return Flow::Cancel;
                }
                let killer = (event.source.causing > 0).then(|| host.entity(event.source.causing as u32)).flatten();
                let cause = killer.map(|k| engine::kind_of(host, k)).unwrap_or_else(|| event.source.damage_type.to_owned());
                let by = killer.and_then(|k| engine::killer_of(host, k));
                engine::colonist_died(host, entity, cause, by);
            }
        }
        Flow::Continue
    }

    fn player_break_speed(&self, host: HostSide<'_>, event: &mut PlayerBreakSpeedEvent) -> Flow {
        engine::sculpture_keep::break_speed(host, event);
        Flow::Continue
    }

    fn loot_drops(&self, host: &mut dyn ServerHost, event: &mut LootDropsEvent<'_, '_>) {
        engine::sculpture_keep::loot_drops(host, event);
    }

    /// RAIDS R4: raider drops, damage rules and no conversion.
    fn living_drops(&self, host: &mut dyn ServerHost, event: &mut LivingDropsEvent<'_>) -> Flow {
        if crate::core::raids::raider(event.kind).is_some() || event.kind == crate::core::turned::ENTITY {
            if engine::raiders::probe_drops(host, event) {
                return Flow::Continue;
            }
            return engine::raid_damage::drops(host, event);
        }
        engine::mobs::pack::strip_saddlebags(host, event);
        if matches!(engine::animals::living_drops(host, event), Flow::Cancel) {
            return Flow::Cancel;
        }
        engine::mobs::living_drops(host, event)
    }

    /// RAIDS: every raider gives the same experience.
    fn living_experience_drop(&self, _host: &mut dyn ServerHost, event: &mut LivingExperienceDropEvent<'_>) -> Flow {
        engine::raiders::experience(event.kind, &mut event.amount);
        Flow::Continue
    }

    /// RAIDS: the zombie and skeleton templates' spawn rolls never reach a raider.
    fn finalize_spawn(&self, host: &dyn Host, event: &mut FinalizeSpawnEvent<'_>) -> Flow {
        if matches!(engine::animals::finalize_spawn(host, event), Flow::Cancel) {
            return Flow::Cancel;
        }
        if matches!(engine::mobs::finalize_spawn(host, event), Flow::Cancel) {
            return Flow::Cancel;
        }
        if engine::raiders::risen(event.kind, event.reason, event.pos) {
            event.spawn_cancelled = true;
        }
        // VILLAGES-V1 / V2
        engine::village_infect::finalize_spawn(event.dimension, event.kind, event.reason, event.pos);
        if engine::villages::spawn_blocked(event.dimension, event.kind, event.reason, event.pos) {
            event.spawn_cancelled = true;
        }
        engine::raiders::finalize(event.kind, event.reason, event.pos)
    }

    // VILLAGES-V1
    fn add_pack_finders(&self, _context: &mut dyn PackDiscoveryContext, event: &mut AddPackFindersEvent<'_>) {
        engine::villages::add_pack(event);
    }

    // VILLAGES-V1: colonist beds can read as a village
    fn village_siege(&self, _host: &mut dyn ServerHost, _event: &mut VillageSiegeEvent<'_>) -> Flow {
        if engine::villages::siege_blocked() { Flow::Cancel } else { Flow::Continue }
    }
    fn living_incoming_damage(&self, level: &mut dyn HitHost, event: &mut LivingIncomingDamageEvent<'_>) -> Flow {
        engine::weapon_profiles::begin_strike(&*level, event.entity, event.source);
        if engine::colonist_shielded(event.kind)
            || engine::timing::shielded(event.entity)
            || engine::raider_body::handless_blow(event.source.damage_type, event.source.causing, event.source.direct)
        {
            return Flow::Cancel;
        }
        engine::unarmed::incoming(event);
        // Before bow_identity, whose penetration also scales the raider's own armour.
        engine::raid_damage::replace_worn_armour(&*level, event);
        engine::bow_identity::incoming(&*level, event);
        engine::taint::incoming(event);
        engine::armour_data::replace_native_armour(event);
        if u32::try_from(event.entity).is_ok_and(|id| engine::animals::table::get(id).corpse) {
            return engine::animals::corpse::incoming(level, event);
        }
        if matches!(engine::wild::incoming_damage(level, event), Flow::Cancel) {
            return Flow::Cancel;
        }
        engine::mobs::golems::snowball(event);
        if matches!(engine::mobs::constructs::incoming(event.kind, event.source.damage_type, event.entity), Flow::Cancel) {
            return Flow::Cancel;
        }
        engine::mobs::constructs::bolt(&*level, event);
        if crate::core::raids::raider(event.kind).is_some() || event.kind == crate::core::turned::ENTITY {
            return engine::raid_damage::incoming(level, event);
        }
        if matches!(engine::animals::incoming_damage(level, event), Flow::Cancel) {
            return Flow::Cancel;
        }
        engine::mobs::living_incoming_damage(level, event)
    }

    fn entity_travel_to_dimension(&self, host: &mut dyn ServerHost, event: &mut EntityTravelToDimensionEvent<'_>) -> Flow {
        engine::mobs::entity_travel(&*host, event)
    }

    fn living_conversion_pre(&self, host: &mut dyn ServerHost, event: &mut LivingConversionPreEvent<'_>) -> Flow {
        if matches!(engine::animals::conversion(host, event), Flow::Cancel) {
            return Flow::Cancel;
        }
        if matches!(engine::mobs::living_conversion_pre(host, event), Flow::Cancel) {
            return Flow::Cancel;
        }
        // VILLAGES-V2: colonist -> witch (lightning) protection (V3).
        if matches!(engine::village_convert::conversion(event.kind, event.outcome), Flow::Cancel) {
            return Flow::Cancel;
        }
        engine::raiders::conversion(event.kind)
    }

    /// Tough, Delicate and Nimble colonists take less, more or no damage; no hit leaves a colonist whose body lives under 1 health.
    fn living_damage_pre(&self, level: &mut dyn HitHost, event: &mut LivingDamagePreEvent<'_>) {
        if event.kind == engine::COLONIST {
            let health = level.victim().and_then(|v| v.health());
            engine::colonist_damage(event.entity, event.source.damage_type, health, &mut event.container);
        }
        engine::raid_damage::armour_roll(level, event);
    }

    fn living_equipment_change(&self, host: &mut dyn ServerHost, event: &mut LivingEquipmentChangeEvent<'_>) {
        engine::raid_damage::equipment_changed(&*host, event.entity);
    }

    /// Hits on colonists feed their memories and their feelings about players (resolved next tick).
    fn living_damage_post(&self, level: &mut dyn HitHost, event: &mut LivingDamagePostEvent<'_>) {
        engine::animals::damage_post(level, event);
        engine::mobs::living_damage_post(level, event);
        engine::hit_reaction_post(level, event);
        // BURN2: player fire/lava contact hits (queued without locking state).
        engine::burns::damage_post(event);
        // NEW-BLOOD1: combat blood splatter hits (queued without locking state).
        engine::filth::damage_post(event);
        if event.kind == engine::COLONIST && event.entity > 0 {
            let victim = event.entity as u32;
            let ray = engine::hitscan::take_ray(victim, event.source);
            let part = ray.map(|r| (r.part.kind, r.part.side));
            let weapon = level
                .causing()
                .and_then(|c| c.with_hand_item(Hand::Main, |v| v.project()).flatten())
                .map(|s| s.item());
            let hit = engine::state::ColonistHurt {
                victim,
                attacker: event.source.causing,
                damage: event.source.damage_type.to_owned(),
                raw: event.container.original(),
                fin: event.container.new_damage(),
                weapon,
                part,
                ray,
                struck_as: engine::weapon_profiles::struck_as(event.entity, event.source),
                hand: engine::hand_of(level),
            };
            engine::state::note_hurt(hit);
            // #218: a faction's colony NPC has no camp body; its blows go to the one saved on the entity.
            if engine::faction_npcs::colony_npc(victim) {
                engine::raid_damage::npc_damage_post(level, event, ray);
            }
        }
        if event.entity > 0 && engine::raid_damage::unit_of(event.kind, event.entity as u32).is_some() {
            engine::raid_damage::damage_post(level, event);
        }
        // FACTIONS-EVO S3: hits on faction presence NPCs (deferred; never locks state).
        engine::faction_npcs::damage_post(event);
        engine::weapon_profiles::end_strike(event.entity, event.source);
    }

    /// Hit-scan (#93): resolve which colonist body part a player's melee aim ray strikes.
    fn attack_entity(&self, host: &mut dyn ServerHost, event: &mut AttackEntityEvent<'_>) -> Flow {
        engine::hitscan::attack_entity(host, event);
        Flow::Continue
    }

    /// A downed colonist lies in the swimming pose, whose box is low (both sides; touches no state).
    fn entity_size(&self, host: &dyn Host, event: &mut EntitySizeEvent<'_>) {
        engine::prone::size(host, event);
        engine::animals::entity_size(host, event);
    }

    /// What colonists wear and hold never drops by itself: it stays on the corpse (`engine::colonist_died`).
    fn get_equipment_drop_chance(&self, host: &mut dyn ServerHost, event: &mut GetEquipmentDropChanceEvent<'_>) {
        if event.kind == engine::COLONIST {
            event.chance = 0.0;
        } else if host.entity(event.entity).and_then(|e| e.tags(&*host)).is_some_and(|t| t.contains(crate::core::mobs::TAG_RISEN)) {
            // The game would drop it on a player's kill only, worn at random: `risen::living_drops` drops all of it.
            event.chance = 0.0;
        }
    }

    /// A Foundry screen closed.
    fn player_container_close(&self, host: &mut dyn ServerHost, event: &mut PlayerContainerCloseEvent<'_>) {
        if event.menu_type == engine::window::MENU {
            engine::screens::closed(&*host, event.player, event.menu);
        }
    }

    /// The colonists' citizen models are drawn over their (hidden) body (client).
    fn register_entity_layers(&self, _context: &RegistrationContext, event: &mut RegisterEntityLayersEvent<'_>) {
        engine::citizens::register_layers(event.layers);
        engine::raider_render::register_layers(event.layers);
        engine::mob_wounds::register_layers(event.layers);
    }

    /// The colonists are drawn as MineColonies' citizens: the villager body under them is hidden.
    fn render_living_pre(&self, host: &dyn ClientHost, event: &mut RenderLivingPreEvent<'_>) -> Flow {
        if matches!(engine::animals::render_living(host, event), Flow::Cancel) {
            return Flow::Cancel;
        }
        engine::gore_client::note_render(event.entity);
        engine::citizens::hide_body(event);
        engine::raider_render::hide_body(event);
        Flow::Continue
    }

    fn client_tick_pre(&self, host: &mut dyn ClientHost, _event: &mut ClientTickPreEvent) {
        engine::titles::hide_biome_titles(host);
    }

    fn client_tick_post(&self, host: &mut dyn ClientHost, _event: &mut ClientTickPostEvent) {
        mod_api::if_installed!(host, ae2, {
            engine::ae2::ensure_registered();
        });
        engine::placement::client_tick(host);
        engine::preview::client_tick(host);
        engine::build_contribution::client_tick(host);
        engine::zone_tool::client_tick(host);
        engine::hitscan::debug::client_tick(&*host);
        engine::gore_client::client_tick(host);
        engine::mob_wounds::client_tick(host);
        engine::animals::lying_client::client_tick(host);
        engine::burns::client_tick(host);
        engine::lights::client_tick(host);
        engine::jade::client_tick(host);
        engine::titles::client_tick(host);
        engine::keys::client_tick(host);
        engine::draft::client_tick(host);
    }

    /// Colony names from one server are never offered on the next.
    fn client_player_logging_out(&self, _host: &mut dyn ClientHost, _event: &mut ClientPlayerLoggingOutEvent) {
        engine::blood_drops::clear();
        engine::placement::clear();
        engine::build_contribution::clear_client();
        engine::deconstruct::clear();
        engine::titles::clear();
        engine::corpse_render::clear();
        engine::animals::lying_client::clear();
        engine::mob_wounds::clear();
        engine::limp_clear();
        engine::zone_tool::clear_client();
        engine::hitscan::debug::clear_client();
    }

    fn render_gui_post(&self, host: &dyn ClientHost, event: &mut RenderGuiPostEvent<'_>) {
        engine::burns::render_hud(host, event.draw);
        engine::placement::render_hud(host, event.draw);
        engine::deconstruct::render_hud(host, event.draw);
    }

    fn mouse_scrolling(&self, host: &mut dyn ClientHost, event: &mut MouseScrollingEvent) -> Flow {
        engine::placement::mouse_scrolling(host, event)
    }

    fn interaction_key_mapping_triggered(&self, host: &mut dyn ClientHost, event: &mut InteractionKeyMappingTriggeredEvent) -> Flow {
        if engine::deconstruct::interaction_key(host, event) == Flow::Cancel {
            return Flow::Cancel;
        }
        if matches!(engine::zone_tool::interaction_key_mapping_triggered(host, event), Flow::Cancel) {
            return Flow::Cancel;
        }
        if engine::placement::interaction_key(host, event) == Flow::Cancel { return Flow::Cancel; }
        engine::build_contribution::interaction_key(host, event)
    }

    fn screen_render_background(&self, host: &dyn ClientHost, event: &mut ScreenRenderBackgroundEvent<'_>) {
        engine::zone_tool::screen_background(host, event);
    }

    fn screen_closing(&self, _host: &dyn ClientHost, event: &mut ScreenClosingEvent<'_>) {
        engine::zone_tool::screen_closing(event);
    }

    fn screen_init_post(&self, _host: &dyn ClientHost, event: &mut ScreenInitPostEvent<'_>) {
        engine::zone_tool::screen_init(event);
    }

    fn input_key(&self, host: &mut dyn ClientHost, event: &mut InputKeyEvent<'_>) {
        engine::deconstruct::input_key(host, event);
        engine::zone_tool::input_key(host, event);
    }

    fn screen_opening(&self, _host: &dyn ClientHost, _event: &mut ScreenOpeningEvent<'_>) -> Option<ScreenOpening> {
        engine::deconstruct::screen_opening()
    }

    /// GORE: `/foundry_gore <on|off>` (client).
    fn register_client_commands(&self, _host: &mut dyn ClientHost, event: &mut RegisterClientCommandsEvent<'_>) {
        event.commands.push(engine::gore::command());
    }

    /// GORE: the player flipped a setting; drop the cached mode (client).
    fn setting_changed(&self, _host: &dyn Host, event: &mut SettingChangedEvent<'_>) {
        engine::gore_client::setting_changed(event);
    }

    /// Build previews: the held hut block's building and the colony's unfinished orders, see-through.
    fn submit_custom_geometry(&self, host: &dyn ClientHost, event: &mut SubmitCustomGeometryEvent<'_>) {
        engine::blood_drops::draw(host, event.draw);
        engine::preview::draw(host, event.view, event.draw);
        engine::zone_tool::draw(host, event.draw);
        engine::hitscan::debug::draw(event.draw);
    }

    /// The wheel scrolls a Foundry window's list or columns.
    fn screen_mouse_scrolled_pre(&self, _host: &mut dyn ClientHost, event: &mut ScreenMouseScrolledPreEvent<'_>) -> Flow {
        engine::window::wheel(event)
    }

    fn screen_mouse_button_released_pre(&self, host: &mut dyn ClientHost, event: &mut ScreenMouseButtonReleasedPreEvent<'_>) -> Flow {
        engine::window::released(host, event)
    }

    fn screen_mouse_dragged_pre(&self, _host: &mut dyn ClientHost, event: &mut ScreenMouseDraggedPreEvent<'_>) -> Flow {
        engine::window::drag(event)
    }

    fn screen_key_pressed_pre(&self, host: &mut dyn ClientHost, event: &mut ScreenKeyPressedPreEvent<'_>) -> Flow {
        // A focused search box takes its letters before the key bindings do.
        if engine::window::key_pressed(host, event) == Flow::Cancel { return Flow::Cancel; }
        engine::keys::screen_key(host, event)
    }

    fn screen_render_pre(&self, _host: &dyn ClientHost, event: &mut ScreenRenderPreEvent<'_>) -> Flow {
        engine::window::render_pre(event);
        Flow::Continue
    }

    fn screen_transparent_background(&self, _host: &dyn ClientHost, event: &mut ScreenTransparentBackgroundEvent<'_>) -> Flow {
        engine::window::transparent_background(event)
    }

    fn screen_char_typed_pre(&self, _host: &mut dyn ClientHost, event: &mut ScreenCharTypedPreEvent<'_>) -> Flow {
        engine::window::char_typed(event)
    }

    fn client_resources_reloaded(&self, _context: &dyn ClientReloadHost, _event: &mut ClientResourcesReloadedEvent) {
        engine::preview::forget_models();
        engine::titles::invalidate();
    }

    /// Colony land: only its owner and the players it let in place blocks there; town halls found
    /// colonies where they may stand.
    fn entity_place(&self, host: &mut dyn ServerHost, event: &mut EntityPlaceEvent) -> Flow {
        engine::rooms::changed([event.pos.x, event.pos.y, event.pos.z]);
        let mut flow = engine::townhall::entity_place(host, event);
        if matches!(flow, Flow::Continue) {
            flow = engine::workstation_rule::entity_place(host, event);
        }
        // REPAIR-RP2
        if matches!(flow, Flow::Continue) {
            engine::damage::entity_place(host, event);
            // FACTIONS-EVO WS: industry (counted when it is on a claim).
            engine::evolution::entity_place(host, event);
            engine::infest::entity_place(host, event);
            engine::mobs::entity_place(host, event);
        }
        flow
    }

    // FACTIONS-EVO WS (begin): smelts are industry; `world.json` is written with the level.
    fn furnace_smelt(&self, _host: &mut dyn ServerHost, event: &mut FurnaceSmeltEvent<'_>) {
        engine::evolution::smelted(event.pos);
    }

    fn level_save(&self, host: &mut dyn ServerHost, event: &mut LevelSaveEvent<'_>) {
        if event.dimension == engine::DIMENSION {
            engine::state::try_with_state(|state| engine::regions::save(&*host, state));
            // FACTIONS-EVO S2
            engine::discovery::save_all(&*host);
        }
    }
    // FACTIONS-EVO WS (end)

    // REPAIR-RP2, PWR1 & LIGHT2: every changed state (none takes the state lock).
    fn block_changed(&self, level: &dyn LevelHost, event: &mut BlockChangedEvent) {
        engine::damage::block_changed(level, event);
        engine::power::block_changed(level, event);
        engine::defences::block_changed(level, event);
        engine::lights::block_changed(level, event);
    }

    // Where the events' own fluids may run (never touches state).
    fn fluid_passage(&self, level: &dyn LevelHost, event: &mut FluidPassageEvent<'_>) {
        engine::river_flood::fluid_passage(level, event);
    }

    fn camera_submersion(&self, host: &dyn ClientHost, event: &mut CameraSubmersionEvent<'_>) {
        engine::river_flood::camera_submersion(host, event);
    }

    fn register_fluid_models(&self, _cx: &RegistrationContext, event: &mut RegisterFluidModelsEvent<'_>) {
        engine::river_flood::fluid_models(event);
    }

    // PWR1: chunk-aware power network recomputation (never touches state).
    fn chunk_load(&self, _host: &mut dyn ServerHost, event: &mut ChunkLoadEvent<'_>) {
        engine::power::chunk_load(event.dimension, event.chunk);
    }

    fn chunk_unload(&self, _host: &mut dyn ServerHost, event: &mut ChunkUnloadEvent<'_>) {
        engine::power::chunk_unload(event.dimension, event.chunk);
    }

    /// Colony land: only its owner and the players it let in break blocks there.
    fn break_block(&self, host: &mut dyn ServerHost, event: &mut BreakBlockEvent<'_>) -> Flow {
        engine::rooms::changed(event.pos);
        let flow = engine::townhall::break_block(host, event);
        // TS4: a broken placed part drops with its rot.
        if matches!(flow, Flow::Continue) {
            engine::part_block::broken(host, event);
            engine::double_bed::broken(host, event);
            engine::big_beds::broken(host, event);
            // REPAIR-RP2
            engine::damage::break_block(host, event);
            engine::infest::break_block(host, event);
            engine::battery::break_block(host, event);
            engine::power::break_block(host, event);
            engine::defences::break_block(host, event);
        }
        flow
    }

    /// Research: FARMING and MORE_ORES add drops to the camp's crew and allowed players on colony land.
    fn block_drops(&self, level: &dyn LevelHost, event: &mut BlockDropsEvent<'_>) -> Flow {
        if matches!(engine::crops::block_drops(level, event), Flow::Cancel) {
            return Flow::Cancel;
        }
        if matches!(engine::ores::block_drops(level, event), Flow::Cancel) {
            return Flow::Cancel;
        }
        if matches!(engine::townhall::block_drops(level, event), Flow::Cancel) {
            return Flow::Cancel;
        }
        engine::infest::block_drops(level, event)
    }

    /// Colony land: any container menu needs OPEN_CONTAINER, however it is opened. TS4: parts that sit in a
    /// container from before the rule come out as it opens.
    fn container_opened(&self, host: &mut dyn ServerHost, event: &mut ContainerOpenedEvent<'_>) -> Flow {
        let flow = engine::townhall::container_opened(host, event);
        if matches!(flow, Flow::Continue) {
            if let Some(pos) = event.pos {
                engine::container_sweeps::container_opened(host, event.player, pos);
            }
            // FACTIONS-EVO S3: looting chests in an inhabited faction colony (deferred; never locks state).
            if let Some(pos) = event.pos {
                if event.player != engine::FAKE_UUID
                    && crate::core::permissions::is_container_menu(event.kind)
                    && !engine::townhall::on_claim(pos)
                {
                    engine::faction_npcs::container_opened(event.player, pos);
                }
            }
        }
        flow
    }

    /// TS4: no hopper or dropper moves a body part (droppers since sunrise#8293).
    fn inventory_move_item(&self, _host: &dyn Host, event: &mut InventoryMoveItemEvent<'_>) -> Flow {
        engine::part_player::refuse(event.item)
    }

    /// TS4: no item frame takes a body part (sunrise#8293; touches no state).
    fn player_item_frame_change(&self, host: &mut dyn ServerHost, event: &mut PlayerItemFrameChangeEvent<'_>) -> Flow {
        engine::part_player::frame_change(host, event)
    }

    /// TS4: no composter takes a body part, by hand, hopper or dropper (sunrise#8293; touches no state).
    fn compost_item(&self, _host: &mut dyn ServerHost, event: &mut CompostItemEvent<'_>) -> Flow {
        engine::part_player::refuse(event.item)
    }

    /// TS4: no armor stand or allay takes a body part.
    fn entity_interact(&self, mut host: HostSide<'_>, event: &mut EntityInteractEvent<'_>) -> Option<InteractionResult> {
        if let Some(result) = engine::draft::entity_interact(&mut host, event) {
            return Some(result);
        }
        // #412: before the animals, so food in hand loads a led pack animal instead of feeding it.
        if let Some(result) = engine::caravan_commands::entity_interact(&mut host, event) {
            return Some(result);
        }
        if let Some(result) = engine::animals::entity_interact(&mut host, event) {
            return Some(result);
        }
        if let Some(result) = engine::mobs::entity_interact(&mut host, event) {
            return Some(result);
        }
        // KIDNAP K7a + K7b + VILLAGES-V2: right-click on an outpost captive, rumour carrier, or stray colonist.
        if event.kind == engine::COLONIST {
            return match host {
                HostSide::Server(host) => engine::prison_camp_world::interact(host, event)
                    .or_else(|| engine::rumour_world::interact(host, event))
                    .or_else(|| engine::village_convert::interact(host, event))
                    .or_else(|| engine::screens::colonist_interact(host, event)),
                HostSide::Client(_) => None,
            };
        }
        engine::part_player::entity_interact(host, event)
    }

    fn hopper_pickup_item(&self, _level: &dyn LevelHost, event: &mut HopperPickupItemEvent<'_>) -> Flow {
        engine::part_player::hopper_pickup(event)
    }

    // FIRE-F2 (begin): colony fires are Foundry's records; vanilla's neither spread nor burn blocks there.
    fn block_ignite(&self, _level: &dyn LevelHost, event: &mut BlockIgniteEvent<'_>) -> Flow {
        engine::fire::block_ignite(event);
        Flow::Continue
    }

    fn block_spread(&self, _level: &dyn LevelHost, event: &mut BlockSpreadEvent<'_>) -> Flow {
        engine::fire::block_spread(event)
    }

    fn block_burn(&self, level: &dyn LevelHost, event: &mut BlockBurnEvent) -> Flow {
        engine::infest::block_burn(level, event);
        engine::fire::block_burn(event)
    }
    // FIRE-F2 (end)

    // FIRE-F4 (begin): a punch beats a colony fire instead of breaking its picture; a bell rung by hand calls
    // everybody to it.
    fn left_click_block(&self, host: &mut dyn ServerHost, event: &mut LeftClickBlockEvent) -> Flow {
        engine::fire::left_click(host, event)
    }

    fn bell_ring(&self, _level: &dyn LevelHost, event: &mut BellRingEvent) -> Flow {
        engine::fire::bell_ring(event);
        Flow::Continue
    }
    // FIRE-F4 (end)

    /// MECHS: poison and its like do nothing to a construct.
    fn mob_effect_applicable(&self, host: &mut dyn ServerHost, event: &mut MobEffectApplicableEvent) -> Option<EffectApplicable> {
        engine::mobs::constructs::effect_applicable(&*host, event)
    }

    // RAIDS-R4B + Hit-scan (#93): burning arrows ignite blocks; arrows hitting colonists resolve struck body part.
    fn projectile_impact(&self, host: &mut dyn ServerHost, event: &mut ProjectileImpactEvent<'_>) -> Flow {
        // DEF4: cover beside the victim.
        if engine::defences::cover_stops(host, event) {
            return Flow::Cancel;
        }
        engine::hitscan::projectile_impact(host, event);
        engine::raid_fire::projectile_impact(host, event);
        engine::mobs::constructs::projectile_impact(&*host, event);
        Flow::Continue
    }

    /// BURN2: self-tend player burns by right-clicking with a medicine item.
    fn right_click_item(&self, host: HostSide<'_>, event: &mut RightClickItemEvent<'_>) -> Flow {
        match host {
            HostSide::Server(host) => {
                let result = engine::legacy_bodies::right_click(host, event);
                if matches!(result, Flow::Cancel) { result } else { engine::burns::right_click_item(host, event) }
            },
            HostSide::Client(_) => Flow::Continue,
        }
    }

    /// Colony land: a right-click on a block needs RIGHTCLICK_BLOCK.
    fn right_click_block(&self, host: HostSide<'_>, event: &mut RightClickBlockEvent<'_>) -> Flow {
        match host {
            HostSide::Server(host) => {
                engine::draft::right_click_block(host, event);
                engine::mobs::dangers::right_click_block(event);
                let flow = engine::townhall::right_click(host, event);
                if matches!(flow, Flow::Continue) {
                    let serum = engine::graves::use_serum_on_corpse(host, event);
                    if !matches!(serum, Flow::Continue) {
                        return serum;
                    }
                    let corpse = engine::graves::open_corpse(host, event);
                    if !matches!(corpse, Flow::Continue) { return corpse; }
                    // PWR1: multimeter inspection & transformer mode toggle.
                    let meter = engine::power::right_click_block(host, event);
                    if !matches!(meter, Flow::Continue) {
                        return meter;
                    }
                    let console = engine::comms::right_click_block(host, event);
                    if !matches!(console, Flow::Continue) {
                        return console;
                    }
                    let tube = engine::pod_launcher::right_click_block(host, event);
                    if !matches!(tube, Flow::Continue) {
                        return tube;
                    }
                    let ark = engine::endgame::right_click_block(host, event);
                    if !matches!(ark, Flow::Continue) {
                        return ark;
                    }
                    // LIGHT2: coloured lamp dyeing / lighting tool & raid alarm inspection.
                    let lamp = engine::lights::right_click_block(host, event);
                    if !matches!(lamp, Flow::Continue) {
                        return lamp;
                    }
                    // BAT2: battery buffer insert/extract.
                    let bat = engine::battery::right_click_block(host, event);
                    if !matches!(bat, Flow::Continue) {
                        return bat;
                    }
                    // DEF: a device's readout and switch.
                    let device = engine::defences::right_click_block(host, event);
                    if !matches!(device, Flow::Continue) {
                        return device;
                    }
                    // FIRE-F2
                    engine::fire::right_click(host, event);
                    engine::graves::read_epitaph(host, event.click.player, event.click.pos);
                }
                flow
            }
            HostSide::Client(host) => engine::battery::predict_buffer_click(host, event),
        }
    }

    /// MOBS G6: a member's key in a trial vault clears its chambers.
    fn vault_change_state(&self, _host: &mut dyn ServerHost, event: &mut VaultChangeStateEvent<'_>) {
        engine::mobs::dangers::vault_change_state(event.dimension, event.pos, event.state);
    }

    /// #192: the drafted's move order, on a block that passed the click on.
    fn use_item_on_block(&self, host: HostSide<'_>, event: &mut UseItemOnBlockEvent<'_>) -> Flow {
        match host {
            HostSide::Server(host) => match engine::ae2::use_item_on_block(host, event) {
                Flow::Continue => engine::draft::use_item_on_block(host, event),
                flow => flow,
            },
            HostSide::Client(_) => Flow::Continue,
        }
    }

    fn server_stopped(&self, _host: &mut dyn ServerHost, _event: &mut ServerStoppedEvent) {
        engine::recipes::reset();
        engine::state::reset();
        // Work the hooks queued belongs to the closing world.
        let _ = (engine::state::take_deferred(), engine::state::take_deferred_deaths(), engine::state::take_deferred_hurts());
        engine::hitscan::reset();
        engine::draft::reset();
        engine::potion_execution::reset();
        engine::burns::reset();
        engine::world::reset_colonist_hits();
        engine::reset_protected();
        engine::filth::reset();
        engine::raid_world::reset();
        engine::raiders::reset();
        engine::raid_damage::reset();
        engine::kidnap_world::reset();
        // RAIDS-R4B
        engine::raid_fire::reset();
        engine::preview::reset();
        engine::zone_tool::reset();
        engine::damage::reset();
        engine::power::reset();
        engine::defences::reset();
        engine::townhall::refresh(&[]);
        engine::map::reset();
        engine::markers::reset();
        // FACTIONS-EVO S2
        engine::discovery::reset(&*_host);
        // FACTIONS-EVO S3
        engine::faction_npcs::reset();
        // FACTIONS-EVO S4
        engine::colony_build::reset();
        engine::event_structures::reset();
        engine::animals::reset();
        engine::health::reset();
        engine::vehicle_nav::reset();
        engine::infest::reset();
        engine::mobs::reset();
        // VILLAGES-V1 / V2
        engine::villages::reset();
        engine::village_convert::reset();
        engine::village_infect::reset();
        engine::village_extras::reset();
        engine::food::reset();
        engine::lids::reset();
        engine::build_contribution::reset();
        engine::crops::reset();
        engine::timing::reset();
        engine::scheduler::reset();
    }

    fn player_logged_in(&self, host: &mut dyn ServerHost, event: &mut PlayerLoggedInEvent<'_>) {
        engine::map::forget(event.player);
        engine::markers::forget(event.player);
        engine::food::sync_player(host, event.player);
        engine::build_contribution::sync_player(host, event.player);
        engine::burns::sync_player(host, event.player);
    }

    fn player_logged_out(&self, _host: &mut dyn ServerHost, event: &mut PlayerLoggedOutEvent<'_>) {
        engine::placement::forget(event.player);
        engine::deconstruct::forget(event.player);
        engine::map::forget(event.player);
        engine::markers::forget(event.player);
        engine::burns::forget(event.player);
        engine::zone_tool::forget(event.player);
        engine::build_contribution::forget(event.player);
        engine::hitscan::debug::forget(event.player);
        engine::mobs::seller::forget(event.player);
    }
}

// FILTH-FL6: prepare_item_craft is unwired because SDK replace-contract skips when result.is_some() and cannot clear it.
pub const STERILE_TILE: &str = "foundry_settlements:sterile_tile";
pub const STERILE_TILES_RESEARCH: &str = "foundry/sterile_tiles";

pub fn sterile_tile_craft_allowed(player: u128) -> bool {
    engine::state::try_with_state(|s| s.camps.iter().any(|c| c.permissions.is_member(player, c.owner) && c.research.has(STERILE_TILES_RESEARCH))).unwrap_or(false)
}

pub fn gate_sterile_tile_craft(player: u128, result: &mut Option<String>) {
    if result.as_deref() == Some(STERILE_TILE) && !sterile_tile_craft_allowed(player) {
        *result = None;
    }
}

#[cfg(test)]
#[path = "sterile_tile_tests.rs"]
mod sterile_tile_tests;
