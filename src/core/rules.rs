//! The world's rules (config), CFG-rules: one saved struct every other system reads, changed by
//! operators with `/foundry config <key> [value]`. Pure data; the world passes a `&Rules` in.

use super::Line;
use crate::line;
use serde::{Deserialize, Serialize};

/// The world's rules. Every field has a default so older saves load.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Rules {
    pub ghost_contribute: bool,
    pub hand_min_efficiency_percent: i32,
    /// Chunks between colonies (MineColonies `minColonyDistance`).
    pub min_colony_distance: i32,
    /// Chunks claimed around the hall of a new colony (`initialColonySize`).
    pub initial_colony_size: i32,
    /// Upper bound of a claim radius (`maxColonySize`); stored for later, not read yet.
    pub max_colony_size: i32,
    /// Colonies one player may lead (a Foundry rule, not MineColonies).
    pub max_sites_per_owner: i32,
    /// Hours away before a colony is abandoned; 0 = off.
    pub abandon_after_hours: i32,
    pub abandon_clear_officers: bool,
    /// Debug: research progress multiplier in percent (100 = real time).
    pub research_speed: i32,
    /// Debug: multiplier on the away timer.
    pub debug_away_speed: i32,
    /// Permission level that bypasses colony permissions (`permissioneventbypassminpermlevel`).
    pub op_bypass_level: i32,
    /// MineColonies `researchCreativeCompletion`.
    pub creative_research_completion: bool,
    /// TS4 (`heldspoil`): food spoils in players' inventories (at a quarter of a Sim's rate). Off stops that
    /// only; parts and Sims never switch off with it.
    pub held_spoilage: bool,
    /// TS4: placed body-part blocks one world keeps.
    pub max_placed_parts: i32,
    // FACTIONS-EVO (begin): evolution weights are millionths per unit (see `core::evolution`).
    /// Off freezes the evolution sums.
    pub evolution_enabled: bool,
    pub evolution_time_weight: i32,
    pub evolution_colony_weight: i32,
    pub evolution_industry_weight: i32,
    pub evolution_industry_daily_cap: i32,
    pub evolution_destroy_weight: i32,
    pub evolution_kill_weight: i32,
    /// Faction NPCs, founding and discovery.
    pub factions_enabled: bool,
    pub faction_inhabited_percent: i32,
    /// Blocks outside a colony's border at which it is discovered on the map.
    pub map_discovery_radius: i32,
    /// Days of one expansion epoch; 0 = no founding.
    pub faction_expansion_days: i32,
    pub faction_expansion_percent: i32,
    pub faction_resettle_days: i32,
    pub faction_npcs_per_site: i32,
    /// Debug: faction-clock ticks per game tick.
    pub debug_faction_speed: i32,
    // FACTIONS-EVO (end)
    // ---- RAIDS (R0)
    /// MineColonies `enablecolonyraids`.
    pub raids_enabled: bool,
    /// MineColonies `raidDifficulty`, 0..=10.
    pub raid_difficulty: i32,
    /// MineColonies `maxRaiders` (a smaller cap here, for the tick).
    pub raid_max_raiders: i32,
    /// Raids arrive at nightfall; off, at a time of the following day.
    pub raid_night_only: bool,
    /// Raiders may carry off downed colonists.
    pub raid_kidnapping: bool,
    /// MineColonies `minimumNumberOfNightsBetweenRaids`.
    pub raid_min_nights: i32,
    /// MineColonies `averageNumberOfNightsBetweenRaids`.
    pub raid_average_nights: i32,
    /// MineColonies `raidersbreakblocks`.
    pub raid_break_blocks: bool,
    /// MineColonies `raidersbreakdoors`.
    pub raid_break_doors: bool,
    /// Off: doctors stay on duty during raids instead of sheltering.
    pub raid_doctors_shelter: bool,
    /// RAID2 (#852): raids may also come as sappers, sieges, landings and from several sides.
    pub raid_tactics: bool,
    /// The most blocks the breachers of one raid dig away; 0: no sapper raids.
    pub raid_breach_blocks: i32,
    /// #192: the lowest colony rank that may draft and command colonists.
    pub draft_permission_rank: String,
    /// #192: colonists carry the downed to a bed on their own.
    pub rescue_downed: bool,
    /// #856: illnesses break out in settlements.
    pub diseases: bool,
    /// #856: age and old injuries bring lasting conditions.
    pub chronic_conditions: bool,
    /// #346: the lowest Doctoring level that tends its own wounds; below it, only a bandage.
    pub self_tend_min_skill: i32,
    /// #350: what a tainted piece loses, in percent.
    pub taint_armour_percent: i32,
    pub taint_tool_speed_percent: i32,
    pub taint_tool_wear_percent: i32,
    pub taint_weapon_damage_percent: i32,
    /// Server-level opt-in for colony-versus-colony raids.
    pub pvp_raids_enabled: bool,
    pub pvp_offline_protection: bool,
    pub pvp_offline_grace_minutes: i32,
    pub pvp_target_cooldown_hours: i32,
    pub pvp_attacker_cooldown_hours: i32,
    pub pvp_max_party_size: i32,
    pub pvp_allow_arson: bool,
    pub pvp_allow_kidnap: bool,
    // ---- end RAIDS
    // SCALE (#864, #865)
    /// A settlement's time stands still while its owner, officers and members are all offline.
    pub offline_pause: bool,
    /// Per settlement; `/foundry cap` sets another number for one of them.
    pub cap_turrets: i32,
    /// 0 or 1: there is never more than one siege camp at a settlement, so this switches them on and off.
    pub cap_sieges: i32,
    pub cap_threats: i32,
    pub cap_quests: i32,
    /// Quest places standing or on offer on the whole server; captive camps come on top.
    pub cap_quest_sites: i32,
    // STORY (#881, #882)
    /// Off: raids and big events keep their own schedules instead of each settlement's storyteller.
    pub storyteller: bool,
    /// ENDGAME (#928): a dormant ark lies far from every settlement for a caravan to wake.
    pub dormant_ark: bool,
    /// The share of full strength, in percent, no settlement's threats go below or above.
    pub threat_min_percent: i32,
    pub threat_max_percent: i32,
    /// Raids under way at once on the whole server.
    pub cap_raids_server: i32,
    // FIRE-F1
    /// Off: no sparks and no spread into colonies; lit blocks still burn out and can be fought.
    pub fire_spread: bool,
    /// Multiplies a spark's chance to catch, in percent.
    pub fire_spread_percent: i32,
    /// Off: no pyromaniac fires and no raider fire.
    pub arson: bool,
    // BURN1 / BURN2
    /// Off: disables detailed burn injury mechanics on colonists.
    pub fire_burns: bool,
    /// Off: disables burn injuries, pain modifiers and infection on players.
    pub player_burns: bool,
    /// Scales burn injury severity in percent (0..=300).
    pub burn_severity_percent: i32,
    // FILTH-FL1
    /// Off: no new filth (what lies there stays and is cleaned).
    pub filth: bool,
    /// Scales tracked-in and animal filth, in percent.
    pub filth_tracking_percent: i32,
    /// Scales blood stains and pools, in percent (0..=300; 0 suppresses new blood only).
    pub filth_blood_percent: i32,
    /// Off: rain and time remove no filth.
    pub filth_weathering: bool,
    /// Off: rubble slows colonists only.
    pub rubble_slows_players: bool,
    /// Walking speed on a road block, in percent (100..=300).
    pub road_speed_percent: i32,
    /// Off: paths ignore roads.
    pub road_preference: bool,
    /// Players get the road speed too.
    pub road_speed_players: bool,
    /// Off: builders hold no queue; every block start comes from the planner.
    pub task_queue: bool,
    // REPAIR-RP1
    /// Off: no new damage is recorded (ghosts already there stay).
    pub repair_ghosts: bool,
    /// Builders repair without a click.
    pub repair_auto: bool,
    /// Quiet time before the automatic repair order.
    pub repair_delay_seconds: i32,
    /// Ghosts one colony keeps; past it the oldest are dropped.
    pub repair_ghost_cap: i32,
    // ANIMALS (specs/ANIMALS.md 10)
    pub animals: bool,
    pub animal_downed: bool,
    pub animal_downed_seconds: i32,
    pub animal_death_down_percent: i32,
    pub animal_low_health_down_percent: i32,
    pub animal_corpses: bool,
    pub animal_corpse_cap: i32,
    pub taming: bool,
    pub tame_revenge_percent: i32,
    pub player_tame_skill: i32,
    pub animal_training: bool,
    pub horse_riding: bool,
    pub vehicle_riding: bool,
    pub animal_bonding: bool,
    pub tamed_undead_burn: bool,
    pub animal_hunger: bool,
    pub animal_hunger_percent: i32,
    pub creeper_death_explosion: bool,
    pub creeper_death_fire: bool,
    pub creeper_death_block_damage: bool,
    pub creeper_swell_block_damage: bool,
    pub volatile_oil_explodes: bool,
    /// Live per-mob overrides (`/foundry config mob`), over the `mob_rules` data map.
    pub mobs: std::collections::BTreeMap<String, super::animals::mobrules::MobRule>,
    /// On gives vanilla villages, villagers, traders and raids back.
    pub villages_vanilla: bool,
    /// Existing and commanded villagers and traders become Sims.
    pub villages_convert: bool,
    /// Colonists killed by zombies rise as zombie villagers instead of leaving a corpse.
    pub zombie_infection: bool,
    // INFESTATION (specs/INFESTATION.md 8)
    pub infestations: bool,
    pub infestation_first_day: i32,
    pub infestation_days: i32,
    pub infestation_max_hives: i32,
    pub infestation_insect_cap: i32,
    pub infestation_roof_depth: i32,
    pub infestation_max_light: i32,
    pub infestation_spread: bool,
    pub infestation_mining_permille: i32,
    pub infestation_sites: bool,
    pub infestation_auto_clear: bool,
    // KIDNAP (begin)
    pub captive_max_records: i32,
    pub captive_max_days: i32,
    pub captive_tend_percent: i32,
    pub captive_tend_kind_bonus: i32,
    pub captive_escape_percent: i32,
    pub captive_execute_enemy_percent: i32,
    pub captive_execute_other_percent: i32,
    pub captive_turn_enemy_percent: i32,
    pub captive_turn_other_percent: i32,
    pub captive_turn_loyal_scale: i32,
    pub captive_turn_weak_scale: i32,
    pub captive_turn_tied_scale: i32,
    pub captive_walk_death_percent: i32,
    pub captive_death_news_percent: i32,
    pub captive_demand_from_hour: i32,
    pub captive_demand_to_hour: i32,
    pub captive_ransom_hours: i32,
    pub captive_rumour_percent: i32,
    pub captive_rumour_from_hour: i32,
    pub captive_rumour_wait_hours: i32,
    pub captive_rumour_days: i32,
    pub captive_outpost_guards: i32,
    pub captive_sleeper_base_percent: i32,
    pub captive_sleeper_day_percent: i32,
    pub captive_sleeper_max_percent: i32,
    pub captive_sleeper_zealous_scale: i32,
    pub captive_sleeper_lenient_scale: i32,
    pub captive_sleeper_delay_days: i32,
    pub captive_spy_silver: i32,
    pub captive_spy_goodwill: i32,
    pub captive_stranger_percent: i32,
    pub captive_stranger_known_percent: i32,
    pub debug_captive_speed: i32,
    pub join_couple_percent: i32,
    pub join_family_percent: i32,
    pub romance_enabled: bool,
    pub romance_percent: i32,
    pub romance_min_opinion: i32,
    pub mood_kidnapped_colonist: i32,
    pub mood_kidnapped_friend: i32,
    pub mood_kidnapped_family: i32,
    pub mood_kidnapped_lover: i32,
    pub mood_home_colonist: i32,
    pub mood_home_friend: i32,
    pub mood_home_family: i32,
    pub mood_home_lover: i32,
    pub mood_rescued_from_captivity: i32,
    pub mood_my_lover_died: i32,
    pub mood_my_family_died: i32,
    pub mood_turned_colonist: i32,
    pub mood_turned_friend: i32,
    pub mood_turned_family: i32,
    pub mood_turned_lover: i32,
    pub mood_broke_up: i32,
    pub children_enabled: bool,
    pub birth_days: i32,
    pub birth_percent: i32,
    pub child_days: i32,
    // KIDNAP (end)
    pub pack_animals: bool,
    pub caravan_animals: bool,
    pub predators: bool,
    pub fox_theft: bool,
    pub overworld_hoglins: bool,
    pub bat_guano: bool,
    pub fisher_water_life: bool,
    #[serde(default)]
    pub undead_rise: bool,
    pub undead_rise_percent: i32,
    pub undead_rise_after_hours: i32,
    pub undead_rise_cap: i32,
    pub sleepless_phantoms: bool,
    pub phantom_after_days: i32,
    pub enderman_theft_percent: i32,
    pub witch_trader: bool,
    pub golem_cap: i32,
    pub snow_golem_melts: bool,
    pub mob_events: bool,
    pub event_rampage: bool,
    pub event_insanity: bool,
    pub event_migration: bool,
    pub event_sniffer: bool,
    pub event_undead: bool,
    pub mob_event_days: i32,
    pub piglin_faction: bool,
    pub illager_raids: bool,
    pub old_dangers: bool,
    pub boss_remains: bool,
    /// Who a player may carry with Carry On (`carry.*`).
    pub carry: CarryRules,
    /// Revival serum: allow late-tech synthesis after `foundry/revival_serum` research (default false).
    pub revival_serum_craftable: bool,
    /// Revival serum: allow rare deep-structure chest loot (default true).
    pub revival_serum_loot: bool,
    /// Revival serum: roll decay-scaled side effects on revival (default true).
    pub revival_side_effects: bool,
    // FOOD1 / FOOD2
    /// Enables rebalanced food nutrition, colonist hunger drain, and crop growth/yield tuning.
    pub food_rebalance: bool,
    /// Applies rebalanced food nutrition and saturation to player eating as well (when `food_rebalance` is on).
    pub food_rebalance_affects_player: bool,
    /// Scales retuned crop harvest yields in percent (25..=300).
    pub crop_yield_percent: i32,
    /// Scales retuned crop growth speed in percent (25..=300).
    pub crop_growth_percent: i32,
    /// Days in one season (1..=30).
    pub season_days: i32,
    /// Whether the seasons change the temperature.
    pub seasonal_temperature: bool,
    /// Whether the cold of winter stops crops outdoors.
    pub winter_crop_freeze: bool,
    // PWR1: GregTech-style electricity rules.
    /// Off disables power packet routing, transformers and cable shocks.
    pub power_enabled: bool,
    /// On: overvoltage destroys and ignites the machine; off: burns it out without an explosion.
    pub power_overvolt_explodes: bool,
    /// On: cables lose EU per packet per block travelled.
    pub power_cable_loss: bool,
    /// On: energized uninsulated wires shock living entities that touch them.
    pub power_shock_damage: bool,
    /// On: demand exceeding supply triggers brownout throttling (PWR3).
    pub power_brownout: bool,
    // BAT1/BAT2: batteries and battery buffers.
    /// On: batteries stored outside a buffer slowly self-discharge over days.
    pub battery_self_discharge: bool,
    /// Scales battery EU capacities in percent (25..=300).
    pub battery_capacity_percent: i32,
    // PWR4: lossy one-way RF -> LV converter.
    pub power_rf_converter: bool,
    pub power_rf_efficiency_percent: i32,
    pub power_rf_wear: bool,
    // LIGHT1 / LIGHT2
    /// Enables carried/dynamic lights for colonists, raider torch carriers, and burning entities.
    pub lights_dynamic: bool,
    /// Enables coloured visual lights for lamps, medical bays, fires, and soul camps.
    pub lights_colored: bool,
    /// Enables raid alarm lights turning on during active raids.
    pub lights_alarm: bool,
    /// Enables warm flicker on fire/torch lights and pulsing on raid alarm lights.
    pub lights_flicker: bool,
    // EVENTS (#172)
    pub events_enabled: bool,
    pub events_difficulty: String,
    pub events_min_gap_days: i32,
    pub events_narrator: String,
    pub events_threat_big: bool,
    pub events_threat_small: bool,
    pub events_good: bool,
    pub events_neutral: bool,
    pub events_weather: bool,
    /// HAZARDS3 (#925): new sealed ruin vaults are buried in the wild.
    pub ruin_vaults: bool,
    // ORES (#232)
    pub ore_worldgen: bool,
    // PASS1 (#508)
    pub passion_xp_none_percent: i32,
    pub passion_xp_interested_percent: i32,
    pub passion_xp_burning_percent: i32,
    // PASS2 (#509)
    pub mood_passion_interested: i32,
    pub mood_passion_burning: i32,
    pub mood_dull_work: i32,
    pub passion_dull_after_hours: i32,
    // PASSION3 (#870)
    pub skill_decay_percent: i32,
    pub caravan_speed_percent: i32,
    pub caravan_ambush_chance_percent: i32,
    pub max_active_caravans_per_camp: i32,
    // COMMS3 (#911)
    pub pods_enabled: bool,
    pub pod_max_range: i32,
    pub pod_max_flights: i32,
}

/// One switch per carryable kind; the pickup reads them at each click.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct CarryRules {
    /// Knocked-out colonists.
    pub downed: bool,
    /// Colonists who are down but conscious (no working leg, crawling) or lie sick in bed.
    pub disabled: bool,
    /// Prisoners in custody or down.
    pub prisoners: bool,
    /// Downed strangers: the crash survivor.
    pub visitors: bool,
    pub corpses: bool,
    pub raiders: bool,
    pub kidnapped: bool,
    pub animals_downed: bool,
    pub animal_corpses: bool,
    pub animals_tamed: bool,
    /// Carry any mob, as Carry On does by default (off: only downed, corpse or tamed animals).
    pub any_mob: bool,
}

impl Default for CarryRules {
    fn default() -> CarryRules {
        CarryRules { downed: true, disabled: true, prisoners: true, visitors: true, corpses: true, raiders: true, kidnapped: true, animals_downed: true, animal_corpses: true, animals_tamed: true, any_mob: false }
    }
}

/// The line for an option worth explaining when set.
fn note(key: &str, value: &str) -> Option<Line> {
    Some(match key {
        "revival_serum_loot" if value == "true" => line!("message.foundry_settlements.config_revival_serum_loot", "%s = %s. Rare Revival Serum loot may appear in deep structure chests.", key, value),
        "revival_serum_loot" => line!("message.foundry_settlements.config_revival_serum_loot_off", "%s = %s. Deep structure chests will not contain Revival Serum.", key, value),
        "carry.raiders" => line!("message.foundry_settlements.config_carry_raiders", "%s = %s. No effect yet: raiders are not carried until raids run.", key, value),
        "carry.kidnapped" => line!("message.foundry_settlements.config_carry_kidnapped", "%s = %s. No effect yet: kidnapping is not in the game.", key, value),
        "carry.animals_downed" => line!("message.foundry_settlements.config_carry_animals_downed", "%s = %s. No effect yet: animals are not knocked out.", key, value),
        "carry.animal_corpses" => line!("message.foundry_settlements.config_carry_animal_corpses", "%s = %s. No effect yet: there are no animal corpses.", key, value),
        "carry.animals_tamed" => line!("message.foundry_settlements.config_carry_animals_tamed", "%s = %s. No effect yet: taming is not in the game.", key, value),
        "events_threat_big" => line!("message.foundry_settlements.config_events_threat_big", "%s = %s. Controls scheduled big threat events.", key, value),
        "events_threat_small" => line!("message.foundry_settlements.config_events_threat_small", "%s = %s. Controls scheduled small threat events.", key, value),
        "events_good" => line!("message.foundry_settlements.config_events_good", "%s = %s. Controls scheduled good events.", key, value),
        "events_neutral" => line!("message.foundry_settlements.config_events_neutral", "%s = %s. Controls scheduled neutral events.", key, value),
        "events_weather" => line!("message.foundry_settlements.config_events_weather", "%s = %s. Controls scheduled weather events.", key, value),
        "ruin_vaults" => line!("message.foundry_settlements.config_ruin_vaults", "%s = %s. Controls whether new sealed ruin vaults are buried in the wild; those already there stay.", key, value),
        "carry.any_mob" if value == "true" => line!("message.foundry_settlements.config_carry_any_mob", "%s = %s. Any mob may be carried, as Carry On does.", key, value),
        "carry.any_mob" => line!("message.foundry_settlements.config_carry_any_mob_off", "%s = %s. Only downed creatures, corpses and tamed animals can be carried.", key, value),
        _ => return None,
    })
}

impl Default for Rules {
    fn default() -> Rules {
        Rules {
            ghost_contribute: false,
            hand_min_efficiency_percent: 25,
            min_colony_distance: 8,
            initial_colony_size: super::claims::CLAIM_RADIUS,
            max_colony_size: 20,
            max_sites_per_owner: super::camp::MAX_SITES as i32,
            abandon_after_hours: 0,
            abandon_clear_officers: false,
            research_speed: 100,
            debug_away_speed: 1,
            op_bypass_level: 2,
            creative_research_completion: false,
            held_spoilage: true,
            max_placed_parts: super::part_spoil::MAX_PLACED as i32,
            // FACTIONS-EVO (begin)
            evolution_enabled: true,
            factions_enabled: true,
            evolution_time_weight: 6600,
            evolution_colony_weight: 1000,
            evolution_industry_weight: 8400,
            evolution_industry_daily_cap: 5000,
            evolution_destroy_weight: 29000,
            evolution_kill_weight: 720,
            faction_inhabited_percent: 70,
            map_discovery_radius: 64,
            faction_expansion_days: 10,
            faction_expansion_percent: 15,
            faction_resettle_days: 20,
            faction_npcs_per_site: 12,
            debug_faction_speed: 1,
            // FACTIONS-EVO (end)
            // ---- RAIDS (R0)
            raids_enabled: true,
            raid_difficulty: 5,
            raid_max_raiders: 24,
            raid_night_only: true,
            raid_kidnapping: true,
            raid_min_nights: 10,
            raid_average_nights: 14,
            raid_break_blocks: true,
            raid_break_doors: true,
            raid_doctors_shelter: false,
            raid_tactics: true,
            raid_breach_blocks: 48,
            draft_permission_rank: "officer".into(),
            rescue_downed: true,
            diseases: true,
            chronic_conditions: true,
            self_tend_min_skill: 8,
            taint_armour_percent: 25,
            taint_tool_speed_percent: 20,
            taint_tool_wear_percent: 50,
            taint_weapon_damage_percent: 15,
            pvp_raids_enabled: false,
            pvp_offline_protection: true,
            pvp_offline_grace_minutes: 15,
            pvp_target_cooldown_hours: 24,
            pvp_attacker_cooldown_hours: 6,
            pvp_max_party_size: 8,
            pvp_allow_arson: false,
            pvp_allow_kidnap: true,
            offline_pause: true,
            cap_turrets: 40,
            cap_sieges: 1,
            cap_threats: 5,
            cap_quests: 2,
            cap_quest_sites: 40,
            // STORY
            storyteller: true,
            dormant_ark: true,
            threat_min_percent: 25,
            threat_max_percent: 250,
            cap_raids_server: 4,
            // ---- end RAIDS
            // FIRE-F1
            fire_spread: true,
            fire_spread_percent: 100,
            arson: true,
            // BURN1 / BURN2
            fire_burns: true,
            player_burns: true,
            burn_severity_percent: 100,
            // FILTH-FL1
            filth: true,
            filth_tracking_percent: 100,
            filth_blood_percent: 100,
            filth_weathering: true,
            rubble_slows_players: true,
            road_speed_percent: 150,
            road_preference: true,
            road_speed_players: false,
            task_queue: true,
            // REPAIR-RP1
            repair_ghosts: true,
            repair_auto: true,
            repair_delay_seconds: 30,
            repair_ghost_cap: 1024,
            // ANIMALS
            animals: true,
            animal_downed: true,
            animal_downed_seconds: 120,
            animal_death_down_percent: 33,
            animal_low_health_down_percent: 15,
            animal_corpses: true,
            animal_corpse_cap: 128,
            taming: true,
            tame_revenge_percent: 100,
            player_tame_skill: 8,
            animal_training: true,
            horse_riding: false,
            vehicle_riding: false,
            animal_bonding: true,
            tamed_undead_burn: false,
            animal_hunger: true,
            animal_hunger_percent: 100,
            creeper_death_explosion: true,
            creeper_death_fire: true,
            creeper_death_block_damage: false,
            creeper_swell_block_damage: true,
            volatile_oil_explodes: true,
            mobs: Default::default(),
            // VILLAGES-V1
            villages_vanilla: false,
            villages_convert: true,
            zombie_infection: false,
            // INFESTATION
            infestations: true,
            infestation_first_day: 10,
            infestation_days: 20,
            infestation_max_hives: 30,
            infestation_insect_cap: 24,
            infestation_roof_depth: 8,
            infestation_max_light: 7,
            infestation_spread: true,
            infestation_mining_permille: 1,
            infestation_sites: true,
            infestation_auto_clear: true,
            // KIDNAP (begin)
            captive_max_records: 8,
            captive_max_days: 20,
            captive_tend_percent: 50,
            captive_tend_kind_bonus: 20,
            captive_escape_percent: 2,
            captive_execute_enemy_percent: 4,
            captive_execute_other_percent: 2,
            captive_turn_enemy_percent: 6,
            captive_turn_other_percent: 8,
            captive_turn_loyal_scale: 50,
            captive_turn_weak_scale: 150,
            captive_turn_tied_scale: 50,
            captive_walk_death_percent: 10,
            captive_death_news_percent: 40,
            captive_demand_from_hour: 12,
            captive_demand_to_hour: 48,
            captive_ransom_hours: 24,
            captive_rumour_percent: 35,
            captive_rumour_from_hour: 48,
            captive_rumour_wait_hours: 24,
            captive_rumour_days: 9,
            captive_outpost_guards: 2,
            captive_sleeper_base_percent: 10,
            captive_sleeper_day_percent: 2,
            captive_sleeper_max_percent: 60,
            captive_sleeper_zealous_scale: 150,
            captive_sleeper_lenient_scale: 75,
            captive_sleeper_delay_days: 2,
            captive_spy_silver: 200,
            captive_spy_goodwill: 10,
            captive_stranger_percent: 5,
            captive_stranger_known_percent: 50,
            debug_captive_speed: 1,
            join_couple_percent: 10,
            join_family_percent: 15,
            romance_enabled: true,
            romance_percent: 5,
            romance_min_opinion: 40,
            mood_kidnapped_colonist: -3,
            mood_kidnapped_friend: -8,
            mood_kidnapped_family: -12,
            mood_kidnapped_lover: -14,
            mood_home_colonist: 4,
            mood_home_friend: 10,
            mood_home_family: 12,
            mood_home_lover: 15,
            mood_rescued_from_captivity: 18,
            mood_my_lover_died: -20,
            mood_my_family_died: -14,
            mood_turned_colonist: -3,
            mood_turned_friend: -8,
            mood_turned_family: -12,
            mood_turned_lover: -12,
            mood_broke_up: -8,
            children_enabled: true,
            birth_days: 3,
            birth_percent: 50,
            child_days: 3,
            // KIDNAP (end)
            pack_animals: true,
            caravan_animals: true,
            predators: true,
            fox_theft: true,
            overworld_hoglins: true,
            bat_guano: true,
            fisher_water_life: true,
            undead_rise: true,
            undead_rise_percent: 25,
            undead_rise_after_hours: 24,
            undead_rise_cap: 4,
            sleepless_phantoms: true,
            phantom_after_days: 3,
            enderman_theft_percent: 10,
            witch_trader: true,
            golem_cap: 4,
            snow_golem_melts: false,
            mob_events: true,
            event_rampage: true,
            event_insanity: true,
            event_migration: true,
            event_sniffer: true,
            event_undead: true,
            mob_event_days: 8,
            piglin_faction: true,
            illager_raids: true,
            old_dangers: true,
            boss_remains: true,
            carry: CarryRules::default(),
            revival_serum_craftable: false,
            revival_serum_loot: true,
            revival_side_effects: true,
            // FOOD1 / FOOD2
            food_rebalance: true,
            food_rebalance_affects_player: true,
            crop_yield_percent: 100,
            crop_growth_percent: 100,
            season_days: super::seasons::SEASON_DAYS as i32,
            seasonal_temperature: true,
            winter_crop_freeze: true,
            // PWR1
            power_enabled: true,
            power_overvolt_explodes: true,
            power_cable_loss: true,
            power_shock_damage: true,
            power_brownout: true,
            // BAT1/BAT2
            battery_self_discharge: true,
            battery_capacity_percent: 100,
            // PWR4
            power_rf_converter: true,
            power_rf_efficiency_percent: 75,
            power_rf_wear: true,
            // LIGHT1 / LIGHT2
            lights_dynamic: true,
            lights_colored: true,
            lights_alarm: true,
            lights_flicker: true,
            // EVENTS (#172)
            events_enabled: true,
            events_difficulty: "normal".to_owned(),
            events_min_gap_days: 2,
            events_narrator: "steady".to_owned(),
            events_threat_big: true,
            events_threat_small: true,
            events_good: true,
            events_neutral: true,
            events_weather: true,
            ruin_vaults: true,
            // ORES (#232)
            ore_worldgen: true,
            // PASS1 (#508)
            passion_xp_none_percent: 35,
            passion_xp_interested_percent: 100,
            passion_xp_burning_percent: 150,
            // PASS2 (#509)
            mood_passion_interested: 2,
            mood_passion_burning: 4,
            mood_dull_work: -2,
            passion_dull_after_hours: 4,
            // PASSION3 (#870)
            skill_decay_percent: 100,
            caravan_speed_percent: 100,
            caravan_ambush_chance_percent: 100,
            max_active_caravans_per_camp: 4,
            // COMMS3 (#911)
            pods_enabled: true,
            pod_max_range: 4_000,
            pod_max_flights: 4,
        }
    }
}

/// How a key's value is read.
enum Kind {
    Int(i32, i32),
    Bool,
    Choice(&'static [&'static str]),
}

const KEYS: [(&str, Kind); 270] = [
    ("ghost_contribute", Kind::Bool),
    ("hand_min_efficiency_percent", Kind::Int(0, 100)),
    ("min_colony_distance", Kind::Int(1, 200)),
    ("initial_colony_size", Kind::Int(1, 15)),
    ("max_colony_size", Kind::Int(1, 250)),
    ("max_sites_per_owner", Kind::Int(1, 100)),
    ("abandon_after_hours", Kind::Int(0, 87_600)),
    ("abandon_clear_officers", Kind::Bool),
    ("research_speed", Kind::Int(1, 10_000)),
    ("debug_away_speed", Kind::Int(1, 1_000)),
    ("op_bypass_level", Kind::Int(0, 4)),
    ("creative_research_completion", Kind::Bool),
    ("heldspoil", Kind::Bool),
    ("max_placed_parts", Kind::Int(1, 4096)),
    // FACTIONS-EVO (begin)
    ("evolution_enabled", Kind::Bool),
    ("factions_enabled", Kind::Bool),
    ("evolution_time_weight", Kind::Int(0, 1_000_000)),
    ("evolution_colony_weight", Kind::Int(0, 1_000_000)),
    ("evolution_industry_weight", Kind::Int(0, 1_000_000)),
    ("evolution_industry_daily_cap", Kind::Int(0, 1_000_000)),
    ("evolution_destroy_weight", Kind::Int(0, 1_000_000)),
    ("evolution_kill_weight", Kind::Int(0, 1_000_000)),
    ("faction_inhabited_percent", Kind::Int(0, 100)),
    ("map_discovery_radius", Kind::Int(0, 512)),
    ("faction_expansion_days", Kind::Int(0, 1_000)),
    ("faction_expansion_percent", Kind::Int(0, 100)),
    ("faction_resettle_days", Kind::Int(1, 1_000)),
    ("faction_npcs_per_site", Kind::Int(0, 32)),
    ("debug_faction_speed", Kind::Int(1, 1_000)),
    // FACTIONS-EVO (end)
    // ---- RAIDS (R0)
    ("raids_enabled", Kind::Bool),
    ("raid_difficulty", Kind::Int(0, 10)),
    ("raid_max_raiders", Kind::Int(6, 80)),
    ("raid_night_only", Kind::Bool),
    ("raid_kidnapping", Kind::Bool),
    ("raid_min_nights", Kind::Int(1, 30)),
    ("raid_average_nights", Kind::Int(1, 50)),
    ("raid_break_blocks", Kind::Bool),
    ("raid_break_doors", Kind::Bool),
    ("raid_doctors_shelter", Kind::Bool),
    ("raid_tactics", Kind::Bool),
    ("raid_breach_blocks", Kind::Int(0, 256)),
    ("draft_permission_rank", Kind::Choice(&["owner", "officer", "member", "friend"])),
    ("rescue_downed", Kind::Bool),
    ("diseases", Kind::Bool),
    ("chronic_conditions", Kind::Bool),
    ("self_tend_min_skill", Kind::Int(0, 10)),
    ("taint_armour_percent", Kind::Int(0, 100)),
    ("taint_tool_speed_percent", Kind::Int(0, 100)),
    ("taint_tool_wear_percent", Kind::Int(0, 500)),
    ("taint_weapon_damage_percent", Kind::Int(0, 100)),
    ("pvp_raids_enabled", Kind::Bool),
    ("pvp_offline_protection", Kind::Bool),
    ("pvp_offline_grace_minutes", Kind::Int(0, 1440)),
    ("pvp_target_cooldown_hours", Kind::Int(0, 87600)),
    ("pvp_attacker_cooldown_hours", Kind::Int(0, 87600)),
    ("pvp_max_party_size", Kind::Int(1, 64)),
    ("pvp_allow_arson", Kind::Bool),
    ("pvp_allow_kidnap", Kind::Bool),
    ("offline_pause", Kind::Bool),
    ("cap_turrets", Kind::Int(0, 500)),
    ("cap_sieges", Kind::Int(0, 1)),
    ("cap_threats", Kind::Int(0, 20)),
    ("cap_quests", Kind::Int(0, 20)),
    ("cap_quest_sites", Kind::Int(0, 200)),
    // STORY
    ("storyteller", Kind::Bool),
    ("dormant_ark", Kind::Bool),
    ("threat_min_percent", Kind::Int(0, 500)),
    ("threat_max_percent", Kind::Int(10, 500)),
    ("cap_raids_server", Kind::Int(1, 100)),
    // ---- end RAIDS
    // FIRE-F1
    ("fire_spread", Kind::Bool),
    ("fire_spread_percent", Kind::Int(0, 500)),
    ("arson", Kind::Bool),
    // BURN1 / BURN2
    ("fire_burns", Kind::Bool),
    ("player_burns", Kind::Bool),
    ("burn_severity_percent", Kind::Int(0, 300)),
    // FILTH-FL1
    ("filth", Kind::Bool),
    ("filth_tracking_percent", Kind::Int(0, 500)),
    ("filth_blood_percent", Kind::Int(0, 300)),
    ("filth_weathering", Kind::Bool),
    ("rubble_slows_players", Kind::Bool),
    // ROADS (#240)
    ("road_speed_percent", Kind::Int(100, 300)),
    ("road_preference", Kind::Bool),
    ("road_speed_players", Kind::Bool),
    ("task_queue", Kind::Bool),
    // REPAIR-RP1
    ("repair_ghosts", Kind::Bool),
    ("repair_auto", Kind::Bool),
    ("repair_delay_seconds", Kind::Int(0, 600)),
    ("repair_ghost_cap", Kind::Int(0, 4096)),
    // ANIMALS
    ("animals", Kind::Bool),
    ("animal_downed", Kind::Bool),
    ("animal_downed_seconds", Kind::Int(10, 3600)),
    ("animal_death_down_percent", Kind::Int(0, 100)),
    ("animal_low_health_down_percent", Kind::Int(0, 100)),
    ("animal_corpses", Kind::Bool),
    ("animal_corpse_cap", Kind::Int(0, 1024)),
    ("taming", Kind::Bool),
    ("tame_revenge_percent", Kind::Int(0, 500)),
    ("player_tame_skill", Kind::Int(0, 20)),
    ("animal_training", Kind::Bool),
    ("horse_riding", Kind::Bool),
    ("vehicle_riding", Kind::Bool),
    ("animal_bonding", Kind::Bool),
    ("tamed_undead_burn", Kind::Bool),
    ("animal_hunger", Kind::Bool),
    ("animal_hunger_percent", Kind::Int(0, 500)),
    ("creeper_death_explosion", Kind::Bool),
    ("creeper_death_fire", Kind::Bool),
    ("creeper_death_block_damage", Kind::Bool),
    ("creeper_swell_block_damage", Kind::Bool),
    ("volatile_oil_explodes", Kind::Bool),
    // VILLAGES-V1
    ("villages.vanilla", Kind::Bool),
    ("villages.convert", Kind::Bool),
    ("zombie_infection", Kind::Bool),
    // INFESTATION
    ("infestations", Kind::Bool),
    ("infestation_first_day", Kind::Int(0, 1000)),
    ("infestation_days", Kind::Int(1, 1000)),
    ("infestation_max_hives", Kind::Int(0, 128)),
    ("infestation_insect_cap", Kind::Int(0, 96)),
    ("infestation_roof_depth", Kind::Int(1, 24)),
    ("infestation_max_light", Kind::Int(0, 15)),
    ("infestation_spread", Kind::Bool),
    ("infestation_mining_permille", Kind::Int(0, 100)),
    ("infestation_sites", Kind::Bool),
    ("infestation_auto_clear", Kind::Bool),
    // KIDNAP (begin)
    ("captive_max_records", Kind::Int(1, 32)),
    ("captive_max_days", Kind::Int(5, 100)),
    ("captive_tend_percent", Kind::Int(0, 100)),
    ("captive_tend_kind_bonus", Kind::Int(0, 100)),
    ("captive_escape_percent", Kind::Int(0, 100)),
    ("captive_execute_enemy_percent", Kind::Int(0, 100)),
    ("captive_execute_other_percent", Kind::Int(0, 100)),
    ("captive_turn_enemy_percent", Kind::Int(0, 100)),
    ("captive_turn_other_percent", Kind::Int(0, 100)),
    ("captive_turn_loyal_scale", Kind::Int(0, 1000)),
    ("captive_turn_weak_scale", Kind::Int(0, 1000)),
    ("captive_turn_tied_scale", Kind::Int(0, 1000)),
    ("captive_walk_death_percent", Kind::Int(0, 100)),
    ("captive_death_news_percent", Kind::Int(0, 100)),
    ("captive_demand_from_hour", Kind::Int(1, 240)),
    ("captive_demand_to_hour", Kind::Int(1, 240)),
    ("captive_ransom_hours", Kind::Int(1, 240)),
    ("captive_rumour_percent", Kind::Int(0, 100)),
    ("captive_rumour_from_hour", Kind::Int(1, 480)),
    ("captive_rumour_wait_hours", Kind::Int(1, 480)),
    ("captive_rumour_days", Kind::Int(1, 60)),
    ("captive_outpost_guards", Kind::Int(1, 16)),
    ("captive_sleeper_base_percent", Kind::Int(0, 100)),
    ("captive_sleeper_day_percent", Kind::Int(0, 100)),
    ("captive_sleeper_max_percent", Kind::Int(0, 100)),
    ("captive_sleeper_zealous_scale", Kind::Int(0, 1000)),
    ("captive_sleeper_lenient_scale", Kind::Int(0, 1000)),
    ("captive_sleeper_delay_days", Kind::Int(0, 20)),
    ("captive_spy_silver", Kind::Int(0, 10000)),
    ("captive_spy_goodwill", Kind::Int(0, 1000)),
    ("captive_stranger_percent", Kind::Int(0, 100)),
    ("captive_stranger_known_percent", Kind::Int(0, 100)),
    ("debug_captive_speed", Kind::Int(1, 1000)),
    ("join_couple_percent", Kind::Int(0, 100)),
    ("join_family_percent", Kind::Int(0, 100)),
    ("romance_enabled", Kind::Bool),
    ("romance_percent", Kind::Int(0, 100)),
    ("romance_min_opinion", Kind::Int(0, 100)),
    ("mood_kidnapped_colonist", Kind::Int(-50, 50)),
    ("mood_kidnapped_friend", Kind::Int(-50, 50)),
    ("mood_kidnapped_family", Kind::Int(-50, 50)),
    ("mood_kidnapped_lover", Kind::Int(-50, 50)),
    ("mood_home_colonist", Kind::Int(-50, 50)),
    ("mood_home_friend", Kind::Int(-50, 50)),
    ("mood_home_family", Kind::Int(-50, 50)),
    ("mood_home_lover", Kind::Int(-50, 50)),
    ("mood_rescued_from_captivity", Kind::Int(-50, 50)),
    ("mood_my_lover_died", Kind::Int(-50, 50)),
    ("mood_my_family_died", Kind::Int(-50, 50)),
    ("mood_turned_colonist", Kind::Int(-50, 50)),
    ("mood_turned_friend", Kind::Int(-50, 50)),
    ("mood_turned_family", Kind::Int(-50, 50)),
    ("mood_turned_lover", Kind::Int(-50, 50)),
    ("mood_broke_up", Kind::Int(-50, 50)),
    ("children_enabled", Kind::Bool),
    ("birth_days", Kind::Int(1, 100)),
    ("birth_percent", Kind::Int(1, 100)),
    ("child_days", Kind::Int(1, 100)),
    // KIDNAP (end)
    ("pack_animals", Kind::Bool),
    ("caravan_animals", Kind::Bool),
    ("predators", Kind::Bool),
    ("fox_theft", Kind::Bool),
    ("overworld_hoglins", Kind::Bool),
    ("bat_guano", Kind::Bool),
    ("fisher_water_life", Kind::Bool),
    ("undead_rise", Kind::Bool),
    ("undead_rise_percent", Kind::Int(0, 100)),
    ("undead_rise_after_hours", Kind::Int(0, 240)),
    ("undead_rise_cap", Kind::Int(0, 32)),
    ("sleepless_phantoms", Kind::Bool),
    ("phantom_after_days", Kind::Int(1, 30)),
    ("enderman_theft_percent", Kind::Int(0, 100)),
    ("witch_trader", Kind::Bool),
    ("golem_cap", Kind::Int(0, 32)),
    ("snow_golem_melts", Kind::Bool),
    ("mob_events", Kind::Bool),
    ("event_rampage", Kind::Bool),
    ("event_insanity", Kind::Bool),
    ("event_migration", Kind::Bool),
    ("event_sniffer", Kind::Bool),
    ("event_undead", Kind::Bool),
    ("mob_event_days", Kind::Int(1, 60)),
    ("piglin_faction", Kind::Bool),
    ("illager_raids", Kind::Bool),
    ("old_dangers", Kind::Bool),
    ("boss_remains", Kind::Bool),
    // CARRY
    ("carry.downed", Kind::Bool),
    ("carry.disabled", Kind::Bool),
    ("carry.prisoners", Kind::Bool),
    ("carry.visitors", Kind::Bool),
    ("carry.corpses", Kind::Bool),
    ("carry.raiders", Kind::Bool),
    ("carry.kidnapped", Kind::Bool),
    ("carry.animals_downed", Kind::Bool),
    ("carry.animal_corpses", Kind::Bool),
    ("carry.animals_tamed", Kind::Bool),
    ("carry.any_mob", Kind::Bool),
    // REVIVAL
    ("revival_serum_craftable", Kind::Bool),
    ("revival_serum_loot", Kind::Bool),
    ("revival_side_effects", Kind::Bool),
    // FOOD1 / FOOD2
    ("food_rebalance", Kind::Bool),
    ("food_rebalance_affects_player", Kind::Bool),
    ("crop_yield_percent", Kind::Int(25, 300)),
    ("crop_growth_percent", Kind::Int(25, 300)),
    ("season_days", Kind::Int(1, 30)),
    ("seasonal_temperature", Kind::Bool),
    ("winter_crop_freeze", Kind::Bool),
    // PWR1
    ("power_enabled", Kind::Bool),
    ("power_overvolt_explodes", Kind::Bool),
    ("power_cable_loss", Kind::Bool),
    ("power_shock_damage", Kind::Bool),
    ("power_brownout", Kind::Bool),
    // BAT1/BAT2
    ("battery_self_discharge", Kind::Bool),
    ("battery_capacity_percent", Kind::Int(25, 300)),
    // PWR4
    ("power_rf_converter", Kind::Bool),
    ("power_rf_efficiency_percent", Kind::Int(10, 90)),
    ("power_rf_wear", Kind::Bool),
    // LIGHT1 / LIGHT2
    ("lights_dynamic", Kind::Bool),
    ("lights_colored", Kind::Bool),
    ("lights_alarm", Kind::Bool),
    ("lights_flicker", Kind::Bool),
    // EVENTS (#172)
    ("events_enabled", Kind::Bool),
    ("events_difficulty", Kind::Choice(&["easy", "normal", "hard"])),
    ("events_min_gap_days", Kind::Int(0, 30)),
    ("events_narrator", Kind::Choice(super::narrator_styles::CHOICES)),
    ("events_threat_big", Kind::Bool),
    ("events_threat_small", Kind::Bool),
    ("events_good", Kind::Bool),
    ("events_neutral", Kind::Bool),
    ("events_weather", Kind::Bool),
    ("ruin_vaults", Kind::Bool),
    // ORES (#232)
    ("ore_worldgen", Kind::Bool),
    // PASS1 (#508)
    ("passion_xp_none_percent", Kind::Int(0, 500)),
    ("passion_xp_interested_percent", Kind::Int(0, 500)),
    ("passion_xp_burning_percent", Kind::Int(0, 500)),
    // PASS2 (#509)
    ("mood_passion_interested", Kind::Int(-50, 50)),
    ("mood_passion_burning", Kind::Int(-50, 50)),
    ("mood_dull_work", Kind::Int(-50, 50)),
    ("passion_dull_after_hours", Kind::Int(0, 24)),
    // PASSION3 (#870)
    ("skill_decay_percent", Kind::Int(0, 500)),
    ("caravan_speed_percent", Kind::Int(10, 500)),
    ("caravan_ambush_chance_percent", Kind::Int(0, 500)),
    ("max_active_caravans_per_camp", Kind::Int(1, 16)),
    // COMMS3 (#911)
    ("pods_enabled", Kind::Bool),
    ("pod_max_range", Kind::Int(100, 32_000)),
    ("pod_max_flights", Kind::Int(1, 16)),
];

impl Rules {
    fn int_mut(&mut self, key: &str) -> Option<&mut i32> {
        Some(match key {
            "hand_min_efficiency_percent" => &mut self.hand_min_efficiency_percent,
            "min_colony_distance" => &mut self.min_colony_distance,
            "initial_colony_size" => &mut self.initial_colony_size,
            "max_colony_size" => &mut self.max_colony_size,
            "max_sites_per_owner" => &mut self.max_sites_per_owner,
            "abandon_after_hours" => &mut self.abandon_after_hours,
            "research_speed" => &mut self.research_speed,
            "debug_away_speed" => &mut self.debug_away_speed,
            "op_bypass_level" => &mut self.op_bypass_level,
            "max_placed_parts" => &mut self.max_placed_parts,
            "road_speed_percent" => &mut self.road_speed_percent,
            // FACTIONS-EVO
            "evolution_time_weight" => &mut self.evolution_time_weight,
            "evolution_colony_weight" => &mut self.evolution_colony_weight,
            "evolution_industry_weight" => &mut self.evolution_industry_weight,
            "evolution_industry_daily_cap" => &mut self.evolution_industry_daily_cap,
            "evolution_destroy_weight" => &mut self.evolution_destroy_weight,
            "evolution_kill_weight" => &mut self.evolution_kill_weight,
            "faction_inhabited_percent" => &mut self.faction_inhabited_percent,
            "map_discovery_radius" => &mut self.map_discovery_radius,
            "faction_expansion_days" => &mut self.faction_expansion_days,
            "faction_expansion_percent" => &mut self.faction_expansion_percent,
            "faction_resettle_days" => &mut self.faction_resettle_days,
            "faction_npcs_per_site" => &mut self.faction_npcs_per_site,
            "debug_faction_speed" => &mut self.debug_faction_speed,
            "raid_difficulty" => &mut self.raid_difficulty,
            "raid_max_raiders" => &mut self.raid_max_raiders,
            "raid_min_nights" => &mut self.raid_min_nights,
            "raid_average_nights" => &mut self.raid_average_nights,
            "pvp_offline_grace_minutes" => &mut self.pvp_offline_grace_minutes,
            "pvp_target_cooldown_hours" => &mut self.pvp_target_cooldown_hours,
            "pvp_attacker_cooldown_hours" => &mut self.pvp_attacker_cooldown_hours,
            "pvp_max_party_size" => &mut self.pvp_max_party_size,
            "cap_turrets" => &mut self.cap_turrets,
            "cap_sieges" => &mut self.cap_sieges,
            "cap_threats" => &mut self.cap_threats,
            "cap_quests" => &mut self.cap_quests,
            "cap_quest_sites" => &mut self.cap_quest_sites,
            "threat_min_percent" => &mut self.threat_min_percent,
            "threat_max_percent" => &mut self.threat_max_percent,
            "cap_raids_server" => &mut self.cap_raids_server,
            "raid_breach_blocks" => &mut self.raid_breach_blocks,
            "fire_spread_percent" => &mut self.fire_spread_percent,
            "burn_severity_percent" => &mut self.burn_severity_percent,
            "filth_tracking_percent" => &mut self.filth_tracking_percent,
            "filth_blood_percent" => &mut self.filth_blood_percent,
            // REPAIR-RP1
            "repair_delay_seconds" => &mut self.repair_delay_seconds,
            "repair_ghost_cap" => &mut self.repair_ghost_cap,
            // ANIMALS
            "animal_downed_seconds" => &mut self.animal_downed_seconds,
            "animal_death_down_percent" => &mut self.animal_death_down_percent,
            "animal_low_health_down_percent" => &mut self.animal_low_health_down_percent,
            "animal_corpse_cap" => &mut self.animal_corpse_cap,
            "tame_revenge_percent" => &mut self.tame_revenge_percent,
            "player_tame_skill" => &mut self.player_tame_skill,
            "self_tend_min_skill" => &mut self.self_tend_min_skill,
            "taint_armour_percent" => &mut self.taint_armour_percent,
            "taint_tool_speed_percent" => &mut self.taint_tool_speed_percent,
            "taint_tool_wear_percent" => &mut self.taint_tool_wear_percent,
            "taint_weapon_damage_percent" => &mut self.taint_weapon_damage_percent,
            "animal_hunger_percent" => &mut self.animal_hunger_percent,
            // INFESTATION
            "infestation_first_day" => &mut self.infestation_first_day,
            "infestation_days" => &mut self.infestation_days,
            "infestation_max_hives" => &mut self.infestation_max_hives,
            "infestation_insect_cap" => &mut self.infestation_insect_cap,
            "infestation_roof_depth" => &mut self.infestation_roof_depth,
            "infestation_max_light" => &mut self.infestation_max_light,
            "infestation_mining_permille" => &mut self.infestation_mining_permille,
            // KIDNAP (begin)
            "captive_max_records" => &mut self.captive_max_records,
            "captive_max_days" => &mut self.captive_max_days,
            "captive_tend_percent" => &mut self.captive_tend_percent,
            "captive_tend_kind_bonus" => &mut self.captive_tend_kind_bonus,
            "captive_escape_percent" => &mut self.captive_escape_percent,
            "captive_execute_enemy_percent" => &mut self.captive_execute_enemy_percent,
            "captive_execute_other_percent" => &mut self.captive_execute_other_percent,
            "captive_turn_enemy_percent" => &mut self.captive_turn_enemy_percent,
            "captive_turn_other_percent" => &mut self.captive_turn_other_percent,
            "captive_turn_loyal_scale" => &mut self.captive_turn_loyal_scale,
            "captive_turn_weak_scale" => &mut self.captive_turn_weak_scale,
            "captive_turn_tied_scale" => &mut self.captive_turn_tied_scale,
            "captive_walk_death_percent" => &mut self.captive_walk_death_percent,
            "captive_death_news_percent" => &mut self.captive_death_news_percent,
            "captive_demand_from_hour" => &mut self.captive_demand_from_hour,
            "captive_demand_to_hour" => &mut self.captive_demand_to_hour,
            "captive_ransom_hours" => &mut self.captive_ransom_hours,
            "captive_rumour_percent" => &mut self.captive_rumour_percent,
            "captive_rumour_from_hour" => &mut self.captive_rumour_from_hour,
            "captive_rumour_wait_hours" => &mut self.captive_rumour_wait_hours,
            "captive_rumour_days" => &mut self.captive_rumour_days,
            "captive_outpost_guards" => &mut self.captive_outpost_guards,
            "captive_sleeper_base_percent" => &mut self.captive_sleeper_base_percent,
            "captive_sleeper_day_percent" => &mut self.captive_sleeper_day_percent,
            "captive_sleeper_max_percent" => &mut self.captive_sleeper_max_percent,
            "captive_sleeper_zealous_scale" => &mut self.captive_sleeper_zealous_scale,
            "captive_sleeper_lenient_scale" => &mut self.captive_sleeper_lenient_scale,
            "captive_sleeper_delay_days" => &mut self.captive_sleeper_delay_days,
            "captive_spy_silver" => &mut self.captive_spy_silver,
            "captive_spy_goodwill" => &mut self.captive_spy_goodwill,
            "captive_stranger_percent" => &mut self.captive_stranger_percent,
            "captive_stranger_known_percent" => &mut self.captive_stranger_known_percent,
            "debug_captive_speed" => &mut self.debug_captive_speed,
            "join_couple_percent" => &mut self.join_couple_percent,
            "join_family_percent" => &mut self.join_family_percent,
            "romance_percent" => &mut self.romance_percent,
            "romance_min_opinion" => &mut self.romance_min_opinion,
            "mood_kidnapped_colonist" => &mut self.mood_kidnapped_colonist,
            "mood_kidnapped_friend" => &mut self.mood_kidnapped_friend,
            "mood_kidnapped_family" => &mut self.mood_kidnapped_family,
            "mood_kidnapped_lover" => &mut self.mood_kidnapped_lover,
            "mood_home_colonist" => &mut self.mood_home_colonist,
            "mood_home_friend" => &mut self.mood_home_friend,
            "mood_home_family" => &mut self.mood_home_family,
            "mood_home_lover" => &mut self.mood_home_lover,
            "mood_rescued_from_captivity" => &mut self.mood_rescued_from_captivity,
            "mood_my_lover_died" => &mut self.mood_my_lover_died,
            "mood_my_family_died" => &mut self.mood_my_family_died,
            "mood_turned_colonist" => &mut self.mood_turned_colonist,
            "mood_turned_friend" => &mut self.mood_turned_friend,
            "mood_turned_family" => &mut self.mood_turned_family,
            "mood_turned_lover" => &mut self.mood_turned_lover,
            "mood_broke_up" => &mut self.mood_broke_up,
            "birth_days" => &mut self.birth_days,
            "birth_percent" => &mut self.birth_percent,
            "child_days" => &mut self.child_days,
            // KIDNAP (end)
            "undead_rise_percent" => &mut self.undead_rise_percent,
            "undead_rise_after_hours" => &mut self.undead_rise_after_hours,
            "undead_rise_cap" => &mut self.undead_rise_cap,
            "phantom_after_days" => &mut self.phantom_after_days,
            "enderman_theft_percent" => &mut self.enderman_theft_percent,
            "golem_cap" => &mut self.golem_cap,
            "mob_event_days" => &mut self.mob_event_days,
            // FOOD1 / FOOD2
            "crop_yield_percent" => &mut self.crop_yield_percent,
            "crop_growth_percent" => &mut self.crop_growth_percent,
            "season_days" => &mut self.season_days,
            // BAT1/BAT2
            "battery_capacity_percent" => &mut self.battery_capacity_percent,
            // PWR4
            "power_rf_efficiency_percent" => &mut self.power_rf_efficiency_percent,
            // EVENTS (#172)
            "events_min_gap_days" => &mut self.events_min_gap_days,
            // PASS1 (#508)
            "passion_xp_none_percent" => &mut self.passion_xp_none_percent,
            "passion_xp_interested_percent" => &mut self.passion_xp_interested_percent,
            "passion_xp_burning_percent" => &mut self.passion_xp_burning_percent,
            "mood_passion_interested" => &mut self.mood_passion_interested,
            "mood_passion_burning" => &mut self.mood_passion_burning,
            "mood_dull_work" => &mut self.mood_dull_work,
            "passion_dull_after_hours" => &mut self.passion_dull_after_hours,
            "skill_decay_percent" => &mut self.skill_decay_percent,
            "caravan_speed_percent" => &mut self.caravan_speed_percent,
            "caravan_ambush_chance_percent" => &mut self.caravan_ambush_chance_percent,
            "max_active_caravans_per_camp" => &mut self.max_active_caravans_per_camp,
            "pod_max_range" => &mut self.pod_max_range,
            "pod_max_flights" => &mut self.pod_max_flights,
            _ => return None,
        })
    }

    fn bool_mut(&mut self, key: &str) -> Option<&mut bool> {
        Some(match key {
            "pods_enabled" => &mut self.pods_enabled,
            "ghost_contribute" => &mut self.ghost_contribute,
            "seasonal_temperature" => &mut self.seasonal_temperature,
            "winter_crop_freeze" => &mut self.winter_crop_freeze,
            "abandon_clear_officers" => &mut self.abandon_clear_officers,
            "creative_research_completion" => &mut self.creative_research_completion,
            "heldspoil" => &mut self.held_spoilage,
            // FACTIONS-EVO
            "evolution_enabled" => &mut self.evolution_enabled,
            "factions_enabled" => &mut self.factions_enabled,
            "raids_enabled" => &mut self.raids_enabled,
            "raid_night_only" => &mut self.raid_night_only,
            "raid_kidnapping" => &mut self.raid_kidnapping,
            "raid_break_blocks" => &mut self.raid_break_blocks,
            "raid_break_doors" => &mut self.raid_break_doors,
            "raid_doctors_shelter" => &mut self.raid_doctors_shelter,
            "raid_tactics" => &mut self.raid_tactics,
            "rescue_downed" => &mut self.rescue_downed,
            "diseases" => &mut self.diseases,
            "chronic_conditions" => &mut self.chronic_conditions,
            "pvp_raids_enabled" => &mut self.pvp_raids_enabled,
            "pvp_offline_protection" => &mut self.pvp_offline_protection,
            "pvp_allow_arson" => &mut self.pvp_allow_arson,
            "pvp_allow_kidnap" => &mut self.pvp_allow_kidnap,
            "offline_pause" => &mut self.offline_pause,
            "storyteller" => &mut self.storyteller,
            "dormant_ark" => &mut self.dormant_ark,
            "fire_spread" => &mut self.fire_spread,
            "arson" => &mut self.arson,
            "fire_burns" => &mut self.fire_burns,
            "player_burns" => &mut self.player_burns,
            "filth" => &mut self.filth,
            "filth_weathering" => &mut self.filth_weathering,
            "rubble_slows_players" => &mut self.rubble_slows_players,
            "road_preference" => &mut self.road_preference,
            "road_speed_players" => &mut self.road_speed_players,
            "task_queue" => &mut self.task_queue,
            // REPAIR-RP1
            "repair_ghosts" => &mut self.repair_ghosts,
            "repair_auto" => &mut self.repair_auto,
            // ANIMALS
            "animals" => &mut self.animals,
            "animal_downed" => &mut self.animal_downed,
            "animal_corpses" => &mut self.animal_corpses,
            "taming" => &mut self.taming,
            "animal_training" => &mut self.animal_training,
            "horse_riding" => &mut self.horse_riding,
            "vehicle_riding" => &mut self.vehicle_riding,
            "animal_bonding" => &mut self.animal_bonding,
            "tamed_undead_burn" => &mut self.tamed_undead_burn,
            "animal_hunger" => &mut self.animal_hunger,
            "creeper_death_explosion" => &mut self.creeper_death_explosion,
            "creeper_death_fire" => &mut self.creeper_death_fire,
            "creeper_death_block_damage" => &mut self.creeper_death_block_damage,
            "creeper_swell_block_damage" => &mut self.creeper_swell_block_damage,
            "volatile_oil_explodes" => &mut self.volatile_oil_explodes,
            // VILLAGES-V1
            "villages.vanilla" => &mut self.villages_vanilla,
            "villages.convert" => &mut self.villages_convert,
            "zombie_infection" => &mut self.zombie_infection,
            // INFESTATION
            "infestations" => &mut self.infestations,
            "infestation_spread" => &mut self.infestation_spread,
            "infestation_sites" => &mut self.infestation_sites,
            "infestation_auto_clear" => &mut self.infestation_auto_clear,
            // KIDNAP (begin)
            "romance_enabled" => &mut self.romance_enabled,
            "children_enabled" => &mut self.children_enabled,
            // KIDNAP (end)
            "pack_animals" => &mut self.pack_animals,
            "caravan_animals" => &mut self.caravan_animals,
            "predators" => &mut self.predators,
            "fox_theft" => &mut self.fox_theft,
            "overworld_hoglins" => &mut self.overworld_hoglins,
            "bat_guano" => &mut self.bat_guano,
            "fisher_water_life" => &mut self.fisher_water_life,
            "undead_rise" => &mut self.undead_rise,
            "sleepless_phantoms" => &mut self.sleepless_phantoms,
            "witch_trader" => &mut self.witch_trader,
            "snow_golem_melts" => &mut self.snow_golem_melts,
            "mob_events" => &mut self.mob_events,
            "event_rampage" => &mut self.event_rampage,
            "event_insanity" => &mut self.event_insanity,
            "event_migration" => &mut self.event_migration,
            "event_sniffer" => &mut self.event_sniffer,
            "event_undead" => &mut self.event_undead,
            "piglin_faction" => &mut self.piglin_faction,
            "illager_raids" => &mut self.illager_raids,
            "old_dangers" => &mut self.old_dangers,
            "boss_remains" => &mut self.boss_remains,
            "carry.downed" => &mut self.carry.downed,
            "carry.disabled" => &mut self.carry.disabled,
            "carry.prisoners" => &mut self.carry.prisoners,
            "carry.visitors" => &mut self.carry.visitors,
            "carry.corpses" => &mut self.carry.corpses,
            "carry.raiders" => &mut self.carry.raiders,
            "carry.kidnapped" => &mut self.carry.kidnapped,
            "carry.animals_downed" => &mut self.carry.animals_downed,
            "carry.animal_corpses" => &mut self.carry.animal_corpses,
            "carry.animals_tamed" => &mut self.carry.animals_tamed,
            "carry.any_mob" => &mut self.carry.any_mob,
            "revival_serum_craftable" => &mut self.revival_serum_craftable,
            "revival_serum_loot" => &mut self.revival_serum_loot,
            "revival_side_effects" => &mut self.revival_side_effects,
            // FOOD1 / FOOD2
            "food_rebalance" => &mut self.food_rebalance,
            "food_rebalance_affects_player" => &mut self.food_rebalance_affects_player,
            // PWR1
            "power_enabled" => &mut self.power_enabled,
            "power_overvolt_explodes" => &mut self.power_overvolt_explodes,
            "power_cable_loss" => &mut self.power_cable_loss,
            "power_shock_damage" => &mut self.power_shock_damage,
            "power_brownout" => &mut self.power_brownout,
            // BAT1/BAT2
            "battery_self_discharge" => &mut self.battery_self_discharge,
            // PWR4
            "power_rf_converter" => &mut self.power_rf_converter,
            "power_rf_wear" => &mut self.power_rf_wear,
            // LIGHT1 / LIGHT2
            "lights_dynamic" => &mut self.lights_dynamic,
            "lights_colored" => &mut self.lights_colored,
            "lights_alarm" => &mut self.lights_alarm,
            "lights_flicker" => &mut self.lights_flicker,
            // EVENTS (#172)
            "events_enabled" => &mut self.events_enabled,
            "events_threat_big" => &mut self.events_threat_big,
            "events_threat_small" => &mut self.events_threat_small,
            "events_good" => &mut self.events_good,
            "events_neutral" => &mut self.events_neutral,
            "events_weather" => &mut self.events_weather,
            "ruin_vaults" => &mut self.ruin_vaults,
            // ORES (#232)
            "ore_worldgen" => &mut self.ore_worldgen,
            _ => return None,
        })
    }

    fn choice_mut(&mut self, key: &str) -> Option<&mut String> {
        Some(match key {
            "events_difficulty" => &mut self.events_difficulty,
            "events_narrator" => &mut self.events_narrator,
            "draft_permission_rank" => &mut self.draft_permission_rank,
            _ => return None,
        })
    }

    /// The value of `key` as text.
    pub fn get(&self, key: &str) -> Option<String> {
        let mut me = self.clone();
        if let Some(v) = me.int_mut(key) {
            return Some(v.to_string());
        }
        if let Some(v) = me.choice_mut(key) {
            return Some(v.clone());
        }
        me.bool_mut(key).map(|v| v.to_string())
    }

    /// Sets `key` to `value`; the confirmation (`key = value`), or why it was refused.
    pub fn set(&mut self, key: &str, value: &str) -> Result<Line, Line> {
        let Some((_, kind)) = KEYS.iter().find(|(k, _)| *k == key) else {
            return Err(line!("message.foundry_settlements.config_unknown", "No rule named %s. /foundry config lists them.", key));
        };
        match kind {
            Kind::Int(lo, hi) => {
                let n: i64 = value.trim().parse().map_err(|_| line!("message.foundry_settlements.config_range", "%s must be a whole number from %s to %s.", key, *lo, *hi))?;
                if n < i64::from(*lo) || n > i64::from(*hi) {
                    return Err(line!("message.foundry_settlements.config_range", "%s must be a whole number from %s to %s.", key, *lo, *hi));
                }
                if let Some(slot) = self.int_mut(key) {
                    *slot = n as i32;
                }
            }
            Kind::Bool => {
                let b = match value.trim().to_ascii_lowercase().as_str() {
                    "true" | "on" | "yes" | "1" => true,
                    "false" | "off" | "no" | "0" => false,
                    _ => return Err(line!("message.foundry_settlements.config_bool", "%s must be true or false.", key)),
                };
                if let Some(slot) = self.bool_mut(key) {
                    *slot = b;
                }
            }
            Kind::Choice(allowed) => {
                let norm = value.trim().to_ascii_lowercase();
                if !allowed.iter().any(|&a| a == norm) {
                    return Err(line!(
                        "message.foundry_settlements.config_choice",
                        "%s must be one of: %s.",
                        key,
                        allowed.join(", ")
                    ));
                }
                if let Some(slot) = self.choice_mut(key) {
                    *slot = norm;
                }
            }
        }
        self.describe(key)
    }

    /// `key = value`, and for a switch that does nothing yet, why.
    pub fn describe(&self, key: &str) -> Result<Line, Line> {
        let Some(now) = self.get(key) else {
            return Err(line!("message.foundry_settlements.config_unknown", "No rule named %s. /foundry config lists them.", key));
        };
        Ok(note(key, &now).unwrap_or_else(|| line!("message.foundry_settlements.config_set", "%s = %s", key, now)))
    }

    /// Every rule: key, value and default.
    pub fn list(&self) -> Vec<(String, String, String)> {
        let d = Rules::default();
        KEYS.iter().map(|(k, _)| (k.to_string(), self.get(k).unwrap_or_default(), d.get(k).unwrap_or_default())).collect()
    }

    /// The claim radius a colony founded now gets; saved with that colony, so changing the rule
    /// later leaves existing claims alone.
    pub fn new_claim_radius(&self) -> i32 {
        self.initial_colony_size
    }

    pub fn encode(&self) -> String {
        serde_json::to_string(self).expect("rules always serialize")
    }

    /// Decodes saved rules; unreadable text gives the defaults.
    pub fn decode(text: &str) -> Rules {
        let mut rules: Rules = serde_json::from_str(text).unwrap_or_default();
        if let Some(old) = serde_json::from_str::<serde_json::Value>(text).ok().and_then(|v| v.get("captive_spy_emeralds")?.as_u64()) {
            rules.captive_spy_silver = super::silver::from_emeralds(old.min(1000) as u32) as i32;
        }
        rules.hand_min_efficiency_percent = rules.hand_min_efficiency_percent.clamp(0, 100);
        rules.road_speed_percent = rules.road_speed_percent.clamp(100, 300);
        rules
    }
}
