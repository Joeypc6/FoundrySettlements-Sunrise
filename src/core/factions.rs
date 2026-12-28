//! The eleven world factions (FACTIONS-EVO 3; B-2): each colony's goodwill with them, status, drift and
//! the goodwill rows. Who they are (names, leaders, beliefs, relations) is `diplomacy.rs`.
//!
//! Rules follow the colony-sim wiki "Factions" page (colony-sim wiki "Factions"). Time is
//! in Foundry ticks (24 000 a day); goodwill is on the wiki's -100..100 scale. Pure: no engine type.

use super::diplomacy::{Precept, Roster};
use super::line::Line;
use crate::line;
use super::traders::Kind;
use serde::{Deserialize, Serialize};

/// A day in ticks.
pub const DAY: u64 = 24_000;
/// Goodwill bounds.
pub const MIN: f32 = -100.0;
pub const MAX: f32 = 100.0;
/// Hostile at or below this goodwill.
pub const HOSTILE_AT: f32 = -75.0;
/// Neutral again at or above this (hysteresis).
pub const NEUTRAL_AT: f32 = 0.0;
/// Ally at or above this; an ally stays one until it falls to [`NEUTRAL_AT`].
pub const ALLY_AT: f32 = 75.0;
/// Per day, goodwill above the natural maximum falls by this.
pub const DRIFT_DOWN: f32 = 0.4;
/// Per day, goodwill below the natural minimum rises by this.
pub const DRIFT_UP: f32 = 0.2;
/// Silver traded per goodwill point.
pub const SILVER_PER_TRADE_POINT: f32 = 500.0;
/// Days between two caravan calls to one faction.
pub const CALL_COOLDOWN_DAYS: u64 = 4;

// The goodwill table (wiki "Factions", "Trade", "Prisoner"; FACTIONS-EVO 3.3).
pub const RELEASE: f32 = 12.0;
pub const RELEASE_TOWARD_NATURAL: f32 = 15.0;
pub const REQUEST_FULFILLED: f32 = 12.0;
pub const RESCUED_RETURNED: f32 = 16.0;
pub const CALL_CARAVAN: f32 = -15.0;
pub const CALL_AID: f32 = -20.0;
pub const KILL_ALLIED_VISITOR: f32 = -5.0;
pub const STRIP_DOWNED: f32 = -40.0;
pub const TAKE_ORGANS: f32 = -20.0;
/// Foundry's own value (the wiki gives none): killing the lead trader.
pub const KILL_LEAD_TRADER: f32 = -20.0;
/// Arrest or capture sets goodwill to at most this.
pub const ARREST_CAP: f32 = -76.0;
/// Foundry's own values (the wiki gives none).
pub const KILL_LEADER: f32 = -25.0;
pub const EXECUTE_PRISONER: f32 = -20.0;
pub const LOOT_CHEST: f32 = -5.0;
/// MOBS 11.1: killing a piglin, and a piglin brute.
pub const KILL_PIGLIN: f32 = -5.0;
pub const KILL_BRUTE: f32 = -10.0;
/// After [`ARREST_CAP`], on destroying a faction's colony.
pub const COLONY_DESTROYED: f32 = -25.0;
/// What a faction's enemies think of the destruction of one of its camps, or one of its colonies.
pub const ENEMY_CAMP_DESTROYED: f32 = 8.0;
pub const ENEMY_COLONY_DESTROYED: f32 = 20.0;
/// A gift that raises goodwill toward the natural level counts this much more.
pub const GIFT_TOWARD_NATURAL: f32 = 1.25;
/// Goodwill changes each camp remembers per faction.
pub const RECENT: usize = 8;

/// Gift rate (silver per goodwill point) below zero goodwill, and at [`ALLY_AT`] and above.
pub const GIFT_SILVER_LOW: f32 = 40.0;
pub const GIFT_SILVER_HIGH: f32 = 160.0;

/// The factions of a world; the discriminant is the saved faction id (0-3 are B-2's four), so only append.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum FactionKind {
    CivilSettlement,
    CivilGuild,
    RoughUnion,
    Pirates,
    GentleTribe,
    FierceTribe,
    Barbarians,
    DesertRaiders,
    Norsemen,
    Piglins,
    Illagers,
    Clockwork,
}

/// The broad type of a faction.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FactionType {
    Settlers,
    Outlanders,
    Tribal,
    Enemy,
}

impl FactionType {
    pub fn title(self) -> Line {
        match self {
            FactionType::Settlers => line!("faction.foundry_settlements.type_settlers", "Friendly settlers"),
            FactionType::Outlanders => line!("faction.foundry_settlements.type_outlanders", "Rough outlanders"),
            FactionType::Tribal => line!("faction.foundry_settlements.type_tribal", "Tribe"),
            FactionType::Enemy => line!("faction.foundry_settlements.type_enemy", "Permanent enemy"),
        }
    }
}

impl FactionKind {
    pub const ALL: [FactionKind; 12] = [
        FactionKind::CivilSettlement,
        FactionKind::CivilGuild,
        FactionKind::RoughUnion,
        FactionKind::Pirates,
        FactionKind::GentleTribe,
        FactionKind::FierceTribe,
        FactionKind::Barbarians,
        FactionKind::DesertRaiders,
        FactionKind::Norsemen,
        FactionKind::Piglins,
        FactionKind::Illagers,
        FactionKind::Clockwork,
    ];

    pub fn slot(self) -> u8 {
        self as u8
    }

    pub fn from_id(id: u8) -> Option<FactionKind> {
        FactionKind::ALL.get(usize::from(id)).copied()
    }

    pub fn key(self) -> &'static str {
        match self {
            FactionKind::CivilSettlement => "settlement",
            FactionKind::CivilGuild => "guild",
            FactionKind::RoughUnion => "union",
            FactionKind::Pirates => "pirates",
            FactionKind::GentleTribe => "gentle_tribe",
            FactionKind::FierceTribe => "fierce_tribe",
            FactionKind::Barbarians => "barbarians",
            FactionKind::DesertRaiders => "desert_raiders",
            FactionKind::Norsemen => "norsemen",
            FactionKind::Piglins => "piglins",
            FactionKind::Illagers => "illagers",
            FactionKind::Clockwork => "clockwork",
        }
    }

    pub fn title(self) -> Line {
        match self {
            FactionKind::CivilSettlement => line!("faction.foundry_settlements.kind_settlement", "Civil settlement"),
            FactionKind::CivilGuild => line!("faction.foundry_settlements.kind_guild", "Civil guild"),
            FactionKind::RoughUnion => line!("faction.foundry_settlements.kind_union", "Rough union"),
            FactionKind::Pirates => line!("faction.foundry_settlements.kind_pirates", "Pirates"),
            FactionKind::GentleTribe => line!("faction.foundry_settlements.kind_gentle_tribe", "Gentle tribe"),
            FactionKind::FierceTribe => line!("faction.foundry_settlements.kind_fierce_tribe", "Fierce tribe"),
            FactionKind::Barbarians => line!("faction.foundry_settlements.kind_barbarians", "Barbarians"),
            FactionKind::DesertRaiders => line!("faction.foundry_settlements.kind_desert_raiders", "Desert raiders"),
            FactionKind::Norsemen => line!("faction.foundry_settlements.kind_norsemen", "Norsemen"),
            FactionKind::Piglins => line!("faction.foundry_settlements.kind_piglins", "Piglins"),
            FactionKind::Illagers => line!("faction.foundry_settlements.kind_illagers", "Illagers"),
            FactionKind::Clockwork => line!("faction.foundry_settlements.kind_clockwork", "Clockwork Remnant"),
        }
    }

    pub fn faction_type(self) -> FactionType {
        match self {
            FactionKind::CivilSettlement | FactionKind::CivilGuild => FactionType::Settlers,
            FactionKind::RoughUnion | FactionKind::Piglins => FactionType::Outlanders,
            FactionKind::GentleTribe | FactionKind::FierceTribe => FactionType::Tribal,
            FactionKind::Pirates | FactionKind::Barbarians | FactionKind::DesertRaiders | FactionKind::Norsemen | FactionKind::Illagers | FactionKind::Clockwork => FactionType::Enemy,
        }
    }

    /// The title its leader carries.
    pub fn leader_title(self) -> Line {
        match self {
            FactionKind::CivilSettlement => line!("faction.foundry_settlements.leader_mayor", "Mayor"),
            FactionKind::CivilGuild => line!("faction.foundry_settlements.leader_guildmaster", "Guildmaster"),
            FactionKind::RoughUnion => line!("faction.foundry_settlements.leader_boss", "Boss"),
            FactionKind::Pirates => line!("faction.foundry_settlements.leader_captain", "Captain"),
            FactionKind::GentleTribe => line!("faction.foundry_settlements.leader_elder", "Elder"),
            FactionKind::FierceTribe => line!("faction.foundry_settlements.leader_war_chief", "War chief"),
            FactionKind::Barbarians => line!("faction.foundry_settlements.leader_chieftain", "Chieftain"),
            FactionKind::DesertRaiders => line!("faction.foundry_settlements.leader_pharaoh", "Pharaoh"),
            FactionKind::Norsemen => line!("faction.foundry_settlements.leader_jarl", "Jarl"),
            FactionKind::Piglins => line!("faction.foundry_settlements.leader_piglin_chief", "Chief"),
            FactionKind::Illagers => line!("faction.foundry_settlements.leader_arch_illager", "Arch-illager"),
            FactionKind::Clockwork => line!("faction.foundry_settlements.leader_overseer", "Overseer"),
        }
    }

    /// The vanilla dye colour of the faction.
    pub fn colour(self) -> &'static str {
        match self {
            FactionKind::CivilSettlement => "blue",
            FactionKind::CivilGuild => "green",
            FactionKind::RoughUnion => "brown",
            FactionKind::Pirates => "black",
            FactionKind::GentleTribe => "lime",
            FactionKind::FierceTribe => "purple",
            FactionKind::Barbarians => "red",
            FactionKind::DesertRaiders => "yellow",
            FactionKind::Norsemen => "light_gray",
            FactionKind::Piglins => "orange",
            FactionKind::Illagers => "gray",
            FactionKind::Clockwork => "cyan",
        }
    }

    /// The faction's banner item.
    pub fn banner(self) -> &'static str {
        match self {
            FactionKind::CivilSettlement => "minecraft:blue_banner",
            FactionKind::CivilGuild => "minecraft:green_banner",
            FactionKind::RoughUnion => "minecraft:brown_banner",
            FactionKind::Pirates => "minecraft:black_banner",
            FactionKind::GentleTribe => "minecraft:lime_banner",
            FactionKind::FierceTribe => "minecraft:purple_banner",
            FactionKind::Barbarians => "minecraft:red_banner",
            FactionKind::DesertRaiders => "minecraft:yellow_banner",
            FactionKind::Norsemen => "minecraft:light_gray_banner",
            FactionKind::Piglins => "minecraft:orange_banner",
            FactionKind::Illagers => "minecraft:gray_banner",
            FactionKind::Clockwork => "minecraft:cyan_banner",
        }
    }

    /// The MineColonies raider culture it fights with (RAIDS 2); `None` for the peaceful ones.
    pub fn culture(self) -> Option<&'static str> {
        match self {
            FactionKind::Pirates => Some("pirates"),
            FactionKind::FierceTribe => Some("amazons"),
            FactionKind::RoughUnion | FactionKind::Barbarians => Some("barbarians"),
            FactionKind::DesertRaiders => Some("egyptians"),
            FactionKind::Norsemen => Some("norsemen"),
            // Illagers and the Clockwork Remnant raid on their own terms and hold no camps; Piglins never raid.
            FactionKind::CivilSettlement | FactionKind::CivilGuild | FactionKind::GentleTribe | FactionKind::Piglins | FactionKind::Illagers | FactionKind::Clockwork => None,
        }
    }

    /// MOBS 11.0: whether overworld sites are generated, founded or resettled for it.
    pub fn settles_overworld(self) -> bool {
        !matches!(self, FactionKind::Piglins | FactionKind::Illagers | FactionKind::Clockwork)
    }

    /// MOBS 11.0: the item its trade is priced in; `None` when it never trades.
    pub fn currency(self) -> Option<&'static str> {
        match self {
            FactionKind::Piglins => Some("minecraft:gold_ingot"),
            FactionKind::Illagers | FactionKind::Clockwork => None,
            _ => Some(super::silver::SILVER),
        }
    }

    /// Its tech tier at the world's evolution tier: tribes and barbarians are one behind (floor 0).
    pub fn tech_tier(self, world_tier: u8) -> u8 {
        match self {
            FactionKind::GentleTribe | FactionKind::FierceTribe | FactionKind::Barbarians => world_tier.saturating_sub(1),
            _ => world_tier,
        }
    }

    /// Goodwill at founding.
    pub fn start(self) -> f32 {
        match self {
            FactionKind::CivilSettlement | FactionKind::CivilGuild | FactionKind::GentleTribe => 0.0,
            FactionKind::RoughUnion | FactionKind::FierceTribe => -85.0,
            FactionKind::Piglins => -20.0,
            FactionKind::Pirates | FactionKind::Barbarians | FactionKind::DesertRaiders | FactionKind::Norsemen | FactionKind::Illagers | FactionKind::Clockwork => -100.0,
        }
    }

    /// The natural goodwill range (min, max).
    pub fn natural(self) -> (f32, f32) {
        match self {
            FactionKind::CivilSettlement | FactionKind::CivilGuild | FactionKind::GentleTribe | FactionKind::Piglins => (-50.0, 50.0),
            FactionKind::RoughUnion | FactionKind::FierceTribe => (-100.0, -80.0),
            FactionKind::Pirates | FactionKind::Barbarians | FactionKind::DesertRaiders | FactionKind::Norsemen | FactionKind::Illagers | FactionKind::Clockwork => (-100.0, -100.0),
        }
    }

    /// Locked factions never move (the permanent enemies).
    pub fn locked(self) -> bool {
        self.faction_type() == FactionType::Enemy
    }

    /// The trader kinds a faction sends while it is not hostile **[Foundry choice]**.
    pub fn trader_kinds(self) -> &'static [Kind] {
        match self {
            FactionKind::CivilSettlement => &[Kind::Bulk, Kind::Exotic, Kind::Slaver],
            FactionKind::CivilGuild => &[Kind::Bulk, Kind::Exotic],
            FactionKind::GentleTribe => &[Kind::Bulk],
            FactionKind::RoughUnion | FactionKind::FierceTribe => &[Kind::Combat],
            FactionKind::Pirates | FactionKind::Barbarians | FactionKind::DesertRaiders | FactionKind::Norsemen | FactionKind::Piglins | FactionKind::Illagers | FactionKind::Clockwork => &[],
        }
    }

    /// The names a faction of this kind can have.
    pub fn names(self) -> &'static [&'static str; 24] {
        match self {
            FactionKind::CivilSettlement => &SETTLEMENTS,
            FactionKind::CivilGuild => &GUILDS,
            FactionKind::RoughUnion => &UNIONS,
            FactionKind::Pirates => &PIRATES,
            FactionKind::GentleTribe => &GENTLE_TRIBES,
            FactionKind::FierceTribe => &FIERCE_TRIBES,
            FactionKind::Barbarians => &BARBARIANS,
            FactionKind::DesertRaiders => &DESERT_RAIDERS,
            FactionKind::Norsemen => &NORSEMEN,
            FactionKind::Piglins => &PIGLINS,
            FactionKind::Illagers => &ILLAGERS,
            FactionKind::Clockwork => &CLOCKWORK,
        }
    }
}

/// **[Foundry choice]** name lists, 24 per kind.
const SETTLEMENTS: [&str; 24] = [
    "Oakhaven", "Millbrook", "Stonebridge", "Elmsworth", "Fairhollow", "Greywater", "Harrowgate", "Ironmeadow", "Kingsford", "Larkspur", "Marlowe", "Northcliff", "Orchard End", "Pinewick", "Queensmoor", "Riverton", "Silverfield", "Thornbury", "Underhill", "Vale of Wren", "Willowmere", "Yarrowdale", "Ashbourne", "Brightwell",
];
const GUILDS: [&str; 24] = [
    "Guild of Weavers", "Merchants' Concord", "Order of the Anvil", "Brewers' Lodge", "Cartwrights' Company", "Coin League", "Tanners' Fellowship", "Salters' Hall", "Silk Road Syndicate", "Masons' Brotherhood", "Drapers' Guild", "Goldsmiths' Circle", "Fishmongers' Union", "Harbour Compact", "Lantern Traders", "Wheelwrights' Guild", "Spice Concern", "Vintners' Society", "Glassmakers' Hall", "Ropewalk Company", "Tinkers' League", "Chandlers' Guild", "Saddlers' Guild", "Pewterers' Hall",
];
const UNIONS: [&str; 24] = [
    "Ashen Clans", "Black Tors Tribe", "Crow Hill Folk", "Dunmoor Riders", "Ember Fen Band", "Frostfang Union", "Gorse Wolves", "Hollow Barrow Kin", "Iron Thorn Clan", "Jackal Pass Horde", "Knotted Oak Band", "Longshadow Tribe", "Mire Hounds", "Nightbramble Clan", "Old Stag Union", "Pale Ridge Folk", "Quarry Wolves", "Raven Cairn Tribe", "Stonefist Clan", "Thistle Hand", "Ulf's Marchers", "Vulture Fell Band", "Wyrm Hollow Kin", "Yew Cleft Clan",
];
const PIRATES: [&str; 24] = [
    "Red Gull Raiders", "Black Cog Reavers", "Crimson Tide Band", "Dead Man's Company", "Ebb Wolves", "Foul Wind Crew", "Gallows Fleet", "Hook and Knife Gang", "Iron Rake Marauders", "Jolly Cutlass Crew", "Kraken's Toll", "Longboat Thieves", "Mudlark Brigands", "Night Tide Corsairs", "One-Eye Raiders", "Plunder Moon Crew", "Quicksilver Rovers", "Rust Anchor Gang", "Salt Rot Reavers", "Tarred Rope Band", "Undertow Pirates", "Vile Sail Company", "Wreck Hounds", "Yardarm Cutthroats",
];
const GENTLE_TRIBES: [&str; 24] = [
    "Meadow People", "River Reed Folk", "Soft Rain Kin", "Honeycomb Clan", "Willow Song Tribe", "Morning Dew Folk", "Quiet Hill People", "Barley Moon Tribe", "Otter Creek Kin", "Fernshade Folk", "Clay Hearth Clan", "Swallow Path Tribe", "Sunflower Kin", "Mossy Ford People", "Gentle Elk Clan", "Orchard Spirit Tribe", "Still Water Folk", "Lark Meadow Kin", "Amber Leaf Clan", "Terrace Garden People", "Heron Marsh Folk", "Warm Stone Tribe", "Clover Field Kin", "Dawn Smoke Clan",
];
const FIERCE_TRIBES: [&str; 24] = [
    "Jaguar Sisters", "Thorn Spear Tribe", "Blood Orchid Clan", "Viper Canopy Band", "Howling Vine Tribe", "Red Fang Daughters", "Panther Shade Clan", "Obsidian Arrow Tribe", "Storm Parrot Band", "Black Lotus Clan", "Hunting Moon Tribe", "Serpent Root Sisters", "Scarred Tree Clan", "War Drum Tribe", "Hornet Grove Band", "Iron Feather Clan", "Night Orchid Tribe", "Screaming Falls Band", "Sharp Reed Sisters", "Fire Ant Clan", "Bone Mask Tribe", "Emerald Claw Band", "Wild Fig Clan", "Silent Dart Tribe",
];
const BARBARIANS: [&str; 24] = [
    "Skull Axe Horde", "Broken Shield Host", "Wolfpelt Reavers", "Iron Boar Horde", "Ashfire Marauders", "Bloody Antler Host", "Grim Tusk Clan", "Stormbreaker Horde", "Black Mane Raiders", "Bonecrusher Host", "Redwater Horde", "Hearthburners", "Cinder Wolf Clan", "Split Oak Horde", "Raven Maul Host", "Frost Hammer Clan", "Dire Bear Horde", "Gravel Fist Raiders", "Smoke Banner Host", "Wild Hunt Horde", "Chain Breakers", "Marrow Eaters", "Thunder Hoof Clan", "Nine Scars Horde",
];
const DESERT_RAIDERS: [&str; 24] = [
    "Sons of the Scarab", "Sunken Pyramid Host", "Cobra Dynasty", "Jackal Court", "Red Sand Legion", "Eye of the Dune", "Gilded Tomb Guard", "Scorpion Throne", "Hollow Sun Dynasty", "Black Nile Host", "Sandstorm Court", "Falcon Legion", "Dust King's Army", "Obelisk Guard", "Burning Oasis Host", "Crocodile Dynasty", "Mirage Legion", "Bone Dune Court", "Amber Sphinx Guard", "Seven Plagues Host", "Lotus Crown Dynasty", "Salt Flat Legion", "Buried City Court", "Noon Blade Host",
];
const NORSEMEN: [&str; 24] = [
    "Ravenfjord", "Wolfskerry Clan", "Ironkeel Brothers", "Frostvik", "Stormhold Jarldom", "Sea Serpent Hird", "Whalebone Clan", "Skaldmark", "Thunderfjord", "Bearsark Company", "Icewake Raiders", "Longfrost Clan", "Runestone Hold", "Drakkar Brotherhood", "Greyseal Vik", "Axewind Clan", "Northwake", "Valkyr Shore", "Hammerfell Hird", "Coldharbour Clan", "Snowtooth Jarldom", "Gullcrag", "Mistfjord", "Oathbound Hird",
];
const PIGLINS: [&str; 24] = [
    "Gilded Bastion", "Gold Tusk Horde", "Crimson Fort", "Ember Snout Clan", "Blackstone Keep", "Magma Gate", "Soulforge Band", "Nether Hoard", "Basalt Ridge Clan", "Warped Ledge Band", "Glowstone Court", "Netherbrick Hall", "Lava Sea Clan", "Hoglin Riders", "Quartz Vein Band", "Debris Diggers", "Smouldering Tusks", "Ashen Hoard", "Gold Hoof Clan", "Fire Pit Band", "Bone Spire Clan", "Brimstone Keep", "Sunken Bastion", "Red Forest Horde",
];
const ILLAGERS: [&str; 24] = [
    "Grey Banner Legion", "Dark Mansion Court", "Ominous Company", "Iron Crossbow Band", "Vindicator Lodge", "Black Tower Cult", "Ravager Riders", "Evoker's Circle", "Shadow Watch", "Cold Ember Legion", "Vex Court", "Silent Banner Band", "Northern Outpost Guild", "Hollow Spire Order", "Broken Totem Cult", "Ashgrey Company", "Night Patrol Legion", "Sharp Axe Brotherhood", "Murk Manor Court", "Twisted Banner Band", "Stone Watch Order", "Dire Lantern Cult", "Wolfsbane Company", "Last Bell Legion",
];
const CLOCKWORK: [&str; 24] = [
    "Clockwork Remnant", "Iron Automaton Collective", "Ninth Foundry", "Unwound Legion", "Brass Directive", "Silent Assembly", "Hollow Engine", "Rusted Mandate", "Last Shift", "Gearbound Host", "Buried Works", "Cogitator Vault", "Endless Pattern", "Cold Boiler Array", "Forgotten Order Nine", "Steel Chorus", "Wound Spring Column", "Unblinking Watch", "Masterless Works", "Ticking Phalanx", "Deep Forge Remnant", "Oiled Procession", "Grey Piston Line", "Orphaned Machine",
];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Status {
    Hostile,
    Neutral,
    Ally,
}

impl Status {
    pub fn title(self) -> Line {
        match self {
            Status::Hostile => line!("faction.foundry_settlements.status_hostile", "Hostile"),
            Status::Neutral => line!("faction.foundry_settlements.status_neutral", "Neutral"),
            Status::Ally => line!("faction.foundry_settlements.status_ally", "Ally"),
        }
    }
}

/// The status after goodwill moved, given the stored one (hysteresis).
pub fn next_status(status: Status, goodwill: f32) -> Status {
    let g = goodwill.round();
    match status {
        Status::Hostile if g >= NEUTRAL_AT => next_status(Status::Neutral, g),
        Status::Hostile => Status::Hostile,
        Status::Neutral if g <= HOSTILE_AT => Status::Hostile,
        Status::Neutral if g >= ALLY_AT => Status::Ally,
        Status::Neutral => Status::Neutral,
        Status::Ally if g <= NEUTRAL_AT => next_status(Status::Neutral, g),
        Status::Ally => Status::Ally,
    }
}

/// The share of the 4 factions that are not hostile -> chance a scheduled caravan comes (Trade page).
pub fn visit_chance(non_hostile: usize) -> f64 {
    match non_hostile {
        0 => 0.0,
        n => (0.6 + 0.4 * (n.min(4) - 1) as f64 / 3.0).min(1.0),
    }
}

/// Silver per goodwill point for a gift at this goodwill: 40 below 0, tapering linearly to 160 at 75
/// **[unsourced shape between the wiki's two endpoints]**.
pub fn gift_silver_per_point(goodwill: f32) -> f32 {
    if goodwill < 0.0 {
        GIFT_SILVER_LOW
    } else if goodwill >= ALLY_AT {
        GIFT_SILVER_HIGH
    } else {
        GIFT_SILVER_LOW + (GIFT_SILVER_HIGH - GIFT_SILVER_LOW) * goodwill / ALLY_AT
    }
}

/// Goodwill lost for damaging a member: ranged x1.5, melee x2 per HP point **[unsourced scale]**.
pub fn damage_delta(ranged: bool, hp: f32) -> f32 {
    -hp.max(0.0) * if ranged { 1.5 } else { 2.0 }
}

/// Why goodwill moved: saved in each faction's recent list and shown by the factions window.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Why {
    Release,
    RescuedReturned,
    TradeRequest,
    Trade,
    Gift,
    CallCaravan,
    /// #909: asked for fighters in a raid.
    CallAid,
    Damage,
    KillVisitor,
    KillTrader,
    KillLeader,
    StripDowned,
    Organs,
    Arrest,
    Execution,
    LootChest,
    ColonyDestroyed,
    /// A camp of a faction at war with this one was destroyed.
    EnemyCampDestroyed,
    /// A colony of a faction at war with this one was destroyed.
    EnemyColonyDestroyed,
    /// KIDNAP K7b: asked a friendly faction for intel on a captive.
    Spy,
    /// Random event goodwill shift (#172).
    Event,
    /// MOBS 11.1: a piglin or brute was killed.
    KillPiglin,
    KillBrute,
}

impl Why {
    /// The base change of the rows with a fixed one ([`FactionBook::record`]); `None` for those that
    /// depend on an amount or the current goodwill.
    pub fn fixed(self) -> Option<f32> {
        Some(match self {
            Why::RescuedReturned => RESCUED_RETURNED,
            Why::TradeRequest => REQUEST_FULFILLED,
            Why::CallCaravan => CALL_CARAVAN,
            Why::CallAid => CALL_AID,
            Why::KillVisitor => KILL_ALLIED_VISITOR,
            Why::KillTrader => KILL_LEAD_TRADER,
            Why::KillLeader => KILL_LEADER,
            Why::StripDowned => STRIP_DOWNED,
            Why::Organs => TAKE_ORGANS,
            Why::Execution => EXECUTE_PRISONER,
            Why::LootChest => LOOT_CHEST,
            Why::KillPiglin => KILL_PIGLIN,
            Why::KillBrute => KILL_BRUTE,
            Why::EnemyCampDestroyed => ENEMY_CAMP_DESTROYED,
            Why::EnemyColonyDestroyed => ENEMY_COLONY_DESTROYED,
            Why::Release | Why::Trade | Why::Gift | Why::Damage | Why::Arrest | Why::ColonyDestroyed | Why::Spy | Why::Event => return None,
        })
    }

    /// Rows that only count against a faction that was not hostile already.
    fn only_when_not_hostile(self) -> bool {
        matches!(self, Why::Organs | Why::Execution)
    }

    pub fn title(self) -> Line {
        match self {
            Why::Release => line!("faction.foundry_settlements.why_release", "released a prisoner"),
            Why::RescuedReturned => line!("faction.foundry_settlements.why_rescued", "returned a rescued member"),
            Why::TradeRequest => line!("faction.foundry_settlements.why_request", "fulfilled a request"),
            Why::Trade => line!("faction.foundry_settlements.why_trade", "traded"),
            Why::Gift => line!("faction.foundry_settlements.why_gift", "sent a gift"),
            Why::CallCaravan => line!("faction.foundry_settlements.why_call", "called a caravan"),
            Why::CallAid => line!("faction.foundry_settlements.why_call_aid", "called for fighters"),
            Why::Damage => line!("faction.foundry_settlements.why_damage", "attacked a member"),
            Why::KillVisitor => line!("faction.foundry_settlements.why_kill_visitor", "killed a visitor"),
            Why::KillTrader => line!("faction.foundry_settlements.why_kill_trader", "killed their trader"),
            Why::KillLeader => line!("faction.foundry_settlements.why_kill_leader", "killed their leader"),
            Why::StripDowned => line!("faction.foundry_settlements.why_strip", "stripped a downed member"),
            Why::Organs => line!("faction.foundry_settlements.why_organs", "took organs"),
            Why::Arrest => line!("faction.foundry_settlements.why_arrest", "took a member captive"),
            Why::Execution => line!("faction.foundry_settlements.why_execution", "executed a prisoner"),
            Why::LootChest => line!("faction.foundry_settlements.why_loot", "looted a chest"),
            Why::ColonyDestroyed => line!("faction.foundry_settlements.why_colony_destroyed", "destroyed their colony"),
            Why::EnemyCampDestroyed => line!("faction.foundry_settlements.why_enemy_camp", "destroyed an enemy camp"),
            Why::EnemyColonyDestroyed => line!("faction.foundry_settlements.why_enemy_colony", "destroyed an enemy colony"),
            Why::Spy => line!("faction.foundry_settlements.why_spy", "asked for captive intel"),
            Why::Event => line!("faction.foundry_settlements.why_event", "a colony event"),
            Why::KillPiglin => line!("faction.foundry_settlements.why_kill_piglin", "killed a piglin"),
            Why::KillBrute => line!("faction.foundry_settlements.why_kill_brute", "killed a piglin brute"),
        }
    }
}

/// One remembered goodwill change.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Change {
    /// Game day (`now / DAY`).
    pub day: u32,
    pub delta: f32,
    pub why: Why,
}

/// What a goodwill change did.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Applied {
    /// The points that moved, after beliefs, bounds and locking.
    pub delta: f32,
    pub before: Status,
    pub after: Status,
}

impl Applied {
    /// No such faction.
    const NONE: Applied = Applied { delta: 0.0, before: Status::Neutral, after: Status::Neutral };
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Faction {
    pub id: u8,
    pub name: String,
    pub kind: FactionKind,
    pub goodwill: f32,
    pub status: Status,
    /// When a caravan was last called from it.
    #[serde(default)]
    pub last_call: Option<u64>,
    /// Silver traded and not yet worth a point.
    #[serde(default)]
    pub trade_rest: u32,
    /// The leader's name (the world roster's).
    #[serde(default)]
    pub leader: String,
    /// Its two beliefs (the world roster's).
    #[serde(default)]
    pub beliefs: Vec<Precept>,
    /// The last [`RECENT`] changes, oldest first.
    #[serde(default)]
    pub recent: Vec<Change>,
}

impl Faction {
    /// A faction this camp has not dealt with yet.
    pub fn new(kind: FactionKind, name: String, leader: String, beliefs: Vec<Precept>) -> Faction {
        let goodwill = kind.start();
        Faction { id: kind.slot(), name, kind, goodwill, status: next_status(Status::Neutral, goodwill), last_call: None, trade_rest: 0, leader, beliefs, recent: Vec::new() }
    }

    pub fn locked(&self) -> bool {
        self.kind.locked()
    }

    pub fn has(&self, p: Precept) -> bool {
        self.beliefs.contains(&p)
    }

    /// Whether raising goodwill now moves it toward the natural level (B-2's reading of the range).
    fn rising_is_natural(&self) -> bool {
        self.goodwill < self.kind.natural().1
    }

    /// The release bonus for a healthy prisoner of this faction at its current goodwill.
    pub fn release_delta(&self) -> f32 {
        if self.locked() {
            0.0
        } else if self.rising_is_natural() {
            // Wiki: +15 instead of +12.
            RELEASE_TOWARD_NATURAL
        } else {
            RELEASE
        }
    }

    /// What this faction's beliefs make of a change.
    fn belief_factor(&self, why: Why, delta: f32) -> f32 {
        let loss = delta < 0.0;
        match why {
            Why::Trade if self.has(Precept::Mercantile) => 1.25,
            Why::Gift if self.has(Precept::Isolationist) => 0.75,
            Why::Damage | Why::KillVisitor | Why::KillTrader | Why::KillLeader | Why::KillPiglin | Why::KillBrute | Why::Execution if loss && self.has(Precept::Proud) => 1.25,
            Why::Organs if loss && self.has(Precept::BodyPurist) => 2.0,
            _ => 1.0,
        }
    }

    fn remember(&mut self, why: Why, delta: f32, now: u64) {
        if delta == 0.0 {
            return;
        }
        let day = u32::try_from(now / DAY).unwrap_or(u32::MAX);
        // A fight is many blows: one row a day.
        if let Some(last) = self.recent.last_mut().filter(|c| c.why == Why::Damage && why == Why::Damage && c.day == day) {
            last.delta += delta;
            return;
        }
        self.recent.push(Change { day, delta, why });
        let extra = self.recent.len().saturating_sub(RECENT);
        self.recent.drain(..extra);
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct FactionBook {
    pub list: Vec<Faction>,
    /// The last game day whose drift was applied.
    #[serde(default)]
    pub drift_day: u64,
}

impl FactionBook {
    /// A book of every faction as `seed`'s roster names them.
    pub fn new(seed: u64) -> FactionBook {
        let mut b = FactionBook::default();
        Roster::new(seed).fill(&mut b, 50);
        b
    }

    /// A book from a save that only had the neighbourhood goodwill (0..=100, default 50): written to
    /// both civil slots as `old - 50`, clamped to the civil range.
    pub fn from_legacy(old_goodwill: i32) -> FactionBook {
        let mut b = FactionBook::new(0);
        b.apply_legacy(old_goodwill);
        b
    }

    pub(crate) fn apply_legacy(&mut self, old: i32) {
        let g = old.saturating_sub(50).clamp(-50, 50) as f32;
        for f in self.list.iter_mut().filter(|f| matches!(f.kind, FactionKind::CivilSettlement | FactionKind::CivilGuild)) {
            f.goodwill = g;
            f.status = next_status(Status::Neutral, g);
        }
    }

    /// Fills an empty book (a new or older save) from the seed and the legacy goodwill, and adds the
    /// factions a B-2 book lacks. The world roster ([`Roster::apply`]) has the last word on identity.
    pub fn ensure(&mut self, seed: u64, legacy_goodwill: i32) {
        if self.list.len() < FactionKind::ALL.len() || self.list.iter().any(|f| f.leader.is_empty()) {
            Roster::new(seed).fill(self, legacy_goodwill);
        }
    }

    pub fn get(&self, id: u8) -> Option<&Faction> {
        self.list.iter().find(|f| f.id == id)
    }

    fn get_mut(&mut self, id: u8) -> Option<&mut Faction> {
        self.list.iter_mut().find(|f| f.id == id)
    }

    /// By name, kind or number; a command's word has `_` for a space and no apostrophe.
    pub fn find(&self, name: &str) -> Option<&Faction> {
        let word = |s: &str| s.replace(' ', "_").replace('\'', "");
        let wanted = word(name);
        self.list.iter().find(|f| word(&f.name).eq_ignore_ascii_case(&wanted) || f.kind.key().eq_ignore_ascii_case(name) || f.id.to_string() == name)
    }

    /// Moves a faction's goodwill to what `to` says (locked factions never move) and remembers it.
    fn shift(&mut self, id: u8, why: Why, now: u64, to: impl FnOnce(&Faction) -> f32) -> Applied {
        let Some(f) = self.get_mut(id) else { return Applied::NONE };
        let (before, old) = (f.status, f.goodwill);
        if !f.locked() {
            f.goodwill = to(f).clamp(MIN, MAX);
            f.status = next_status(f.status, f.goodwill);
        }
        let delta = f.goodwill - old;
        f.remember(why, delta, now);
        Applied { delta, before, after: f.status }
    }

    /// The one way goodwill moves by an amount: `delta` is the base change of the table, the
    /// faction's beliefs scale it by `why`.
    pub fn change_goodwill(&mut self, id: u8, delta: f32, why: Why, now: u64) -> Applied {
        self.shift(id, why, now, |f| f.goodwill + delta * f.belief_factor(why, delta))
    }

    /// A row with a fixed change ([`Why::fixed`]); organs and executions only count while the faction
    /// is not hostile. Nothing for the other rows.
    pub fn record(&mut self, id: u8, why: Why, now: u64) -> Applied {
        let Some(delta) = why.fixed() else { return Applied::NONE };
        if let Some(f) = self.get(id).filter(|f| why.only_when_not_hostile() && f.status == Status::Hostile) {
            return Applied { delta: 0.0, before: f.status, after: f.status };
        }
        self.change_goodwill(id, delta, why, now)
    }

    /// Damage to one of its members.
    pub fn damage(&mut self, id: u8, ranged: bool, hp: f32, now: u64) -> Applied {
        self.change_goodwill(id, damage_delta(ranged, hp), Why::Damage, now)
    }

    /// Debug: sets goodwill outright (locked factions refuse).
    pub fn set(&mut self, id: u8, goodwill: f32) -> Option<Status> {
        let f = self.get_mut(id)?;
        if f.locked() {
            return None;
        }
        f.goodwill = goodwill.clamp(MIN, MAX);
        f.status = next_status(f.status, f.goodwill);
        Some(f.status)
    }

    /// Arrest / capture: goodwill at most [`ARREST_CAP`], status Hostile.
    pub fn arrest(&mut self, id: u8, now: u64) -> Applied {
        self.shift(id, Why::Arrest, now, |f| f.goodwill.min(ARREST_CAP))
    }

    /// Its colony was destroyed: at most [`ARREST_CAP`], then [`COLONY_DESTROYED`] on top.
    pub fn colony_destroyed(&mut self, id: u8, now: u64) -> Applied {
        self.shift(id, Why::ColonyDestroyed, now, |f| f.goodwill.min(ARREST_CAP) + COLONY_DESTROYED)
    }

    /// Releases a healthy prisoner of the faction; returns the points given.
    pub fn release(&mut self, id: u8, now: u64) -> f32 {
        let d = self.get(id).map_or(0.0, Faction::release_delta);
        if d != 0.0 {
            self.change_goodwill(id, d, Why::Release, now);
        }
        d
    }

    /// Applies the drift of every day that has passed since the last one (at most a year at once).
    pub fn daily(&mut self, now: u64) {
        let today = now / DAY;
        if self.drift_day == 0 || self.drift_day > today {
            self.drift_day = today;
            return;
        }
        let days = (today - self.drift_day).min(365);
        self.drift_day = today;
        for _ in 0..days {
            for f in &mut self.list {
                if f.locked() {
                    continue;
                }
                let (lo, hi) = f.kind.natural();
                if f.goodwill > hi {
                    f.goodwill = (f.goodwill - DRIFT_DOWN).max(hi);
                } else if f.goodwill < lo {
                    let up = if f.has(Precept::Forgiving) {
                        DRIFT_UP * 2.0
                    } else if f.has(Precept::Vindictive) {
                        DRIFT_UP * 0.5
                    } else {
                        DRIFT_UP
                    };
                    f.goodwill = (f.goodwill + up).min(lo);
                }
                f.status = next_status(f.status, f.goodwill);
            }
        }
    }

    /// A non-hostile faction by a roll; allies count `ally_weight` times.
    pub fn pick_friendly(&self, roll: u64, ally_weight: u64) -> Option<u8> {
        let weight = |f: &Faction| match f.status {
            _ if f.kind.trader_kinds().is_empty() => 0,
            Status::Hostile => 0,
            Status::Neutral => 1,
            Status::Ally => ally_weight,
        };
        let total: u64 = self.list.iter().map(weight).sum();
        let mut r = roll.checked_rem(total)?;
        self.list.iter().find(|f| match r.checked_sub(weight(f)) {
            Some(rest) => {
                r = rest;
                false
            }
            None => true,
        })
        .map(|f| f.id)
    }

    /// A faction that sends traders of `kind`: a non-hostile one when there is one.
    pub fn sender_of(&self, kind: Kind) -> u8 {
        let sends = |f: &&Faction| f.kind.trader_kinds().contains(&kind);
        let friendly = self.list.iter().filter(sends).find(|f| f.status != Status::Hostile);
        friendly.or_else(|| self.list.iter().find(sends)).map_or(0, |f| f.id)
    }

    /// The factions that could visit: not hostile and with traders to send.
    pub fn non_hostile(&self) -> usize {
        self.list.iter().filter(|f| f.status != Status::Hostile && !f.kind.trader_kinds().is_empty()).count()
    }

    pub fn hostile_ids(&self) -> Vec<u8> {
        self.list.iter().filter(|f| f.status == Status::Hostile).map(|f| f.id).collect()
    }

    pub fn can_call(&self, id: u8, now: u64) -> bool {
        self.get(id).is_some_and(|f| !f.locked() && f.status != Status::Hostile && f.last_call.is_none_or(|t| now < t || now >= t + CALL_COOLDOWN_DAYS * DAY))
    }

    /// Calls a caravan: -15 goodwill and the cooldown starts; false when refused.
    pub fn call(&mut self, id: u8, now: u64) -> bool {
        if !self.can_call(id, now) {
            return false;
        }
        self.record(id, Why::CallCaravan, now);
        if let Some(f) = self.get_mut(id) {
            f.last_call = Some(now);
        }
        true
    }

    /// Trade: +1 goodwill per 500 silver traded; returns the points given.
    pub fn add_trade(&mut self, id: u8, silver: u32, now: u64) -> f32 {
        let per = SILVER_PER_TRADE_POINT as u32;
        let Some(f) = self.get_mut(id) else { return 0.0 };
        if f.locked() {
            return 0.0;
        }
        let total = f.trade_rest.saturating_add(silver);
        f.trade_rest = total % per;
        let points = total / per;
        if points == 0 {
            return 0.0;
        }
        self.change_goodwill(id, points as f32, Why::Trade, now).delta
    }

    /// A gift of silver; returns the points given.
    pub fn gift(&mut self, id: u8, silver: u32, now: u64) -> f32 {
        self.gift_silver(id, silver as f32, now)
    }

    pub(crate) fn scale_trade_rest(&mut self, by: u32) {
        for id in 0..=u8::MAX {
            if let Some(f) = self.get_mut(id) {
                f.trade_rest = f.trade_rest.saturating_mul(by);
            }
        }
    }

    pub fn gift_silver(&mut self, id: u8, silver: f32, now: u64) -> f32 {
        let Some(f) = self.get(id) else { return 0.0 };
        let mut points = silver.max(0.0) / gift_silver_per_point(f.goodwill);
        if f.rising_is_natural() {
            points *= GIFT_TOWARD_NATURAL;
        }
        self.change_goodwill(id, points, Why::Gift, now).delta
    }
}

#[cfg(test)]
#[path = "tests/faction_tests.rs"]
mod faction_tests;

impl Faction {
    /// The `/foundry factions list` row.
    pub fn list_line(&self) -> crate::core::Line {
        let goodwill = crate::core::line::signed(&format!("{:.0}", self.goodwill));
        crate::line!("message.foundry_settlements.faction_row", "%s (%s): goodwill %s, %s", &self.name, self.kind.title(), goodwill, self.status.title())
    }
}
