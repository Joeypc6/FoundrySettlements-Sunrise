//! H2-permissions: MineColonies' five ranks (owner, officer, friend, neutral, hostile) and its
//! default actions (`Action.java`, `Permissions.loadRanks`). Pure data; the engine asks `can` on the
//! server for every action (a client is never trusted). SCALE3 (#866) adds Member and Visitor and the
//! actions from [`Action::ManageSchedules`] on, for settlements that several players share.

use super::Line;
use crate::line;
use serde::{Deserialize, Serialize};

/// MineColonies' rank ids 0..4, then SCALE3's. Saves and clicks use the ids, so new ranks go last.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Rank {
    Owner,
    Officer,
    Friend,
    Neutral,
    Hostile,
    /// Lives here: works on the settlement without running it.
    Member,
    /// Let in as a guest: walks in, opens doors, touches nothing else.
    Visitor,
}

/// How many ranks there are.
pub const RANKS: usize = 7;

impl Rank {
    pub const ALL: [Rank; RANKS] = [Rank::Owner, Rank::Officer, Rank::Friend, Rank::Neutral, Rank::Hostile, Rank::Member, Rank::Visitor];
    /// From the most to the least trusted, as the permissions page lists them.
    pub const SHOWN: [Rank; RANKS] = [Rank::Owner, Rank::Officer, Rank::Member, Rank::Friend, Rank::Visitor, Rank::Neutral, Rank::Hostile];

    pub fn id(self) -> usize {
        self as usize
    }

    /// Whether this rank is trusted as much as `least`. The ids say nothing about that.
    pub fn at_least(self, least: Rank) -> bool {
        let place = |rank| Rank::SHOWN.iter().position(|r| *r == rank);
        place(self) <= place(least)
    }

    pub fn from_id(i: usize) -> Option<Rank> {
        Rank::ALL.get(i).copied()
    }

    pub fn key(self) -> &'static str {
        match self {
            Rank::Owner => "owner",
            Rank::Officer => "officer",
            Rank::Friend => "friend",
            Rank::Neutral => "neutral",
            Rank::Hostile => "hostile",
            Rank::Member => "member",
            Rank::Visitor => "visitor",
        }
    }

    pub fn parse(s: &str) -> Option<Rank> {
        let s = s.trim();
        // The page calls a Friend an ally.
        if s.eq_ignore_ascii_case("ally") {
            return Some(Rank::Friend);
        }
        Rank::ALL.into_iter().find(|r| r.key().eq_ignore_ascii_case(s))
    }

    pub fn title(self) -> Line {
        match self {
            Rank::Owner => line!("perm.rank.owner", "Owner"),
            Rank::Officer => line!("perm.rank.officer", "Officer"),
            Rank::Friend => line!("perm.rank.friend", "Ally"),
            Rank::Neutral => line!("perm.rank.neutral", "Neutral"),
            Rank::Hostile => line!("perm.rank.hostile", "Hostile"),
            Rank::Member => line!("perm.rank.member", "Member"),
            Rank::Visitor => line!("perm.rank.visitor", "Visitor"),
        }
    }
}

/// MineColonies' 31 actions, in its id order (the bit of a rank's flags). Ids 1, 20, 23 and 24 were not
/// readable from the sources the spec cites: kept as reserved slots so ids stay equal to MineColonies'.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Action {
    AccessHuts = 0,
    Reserved1 = 1,
    PlaceHuts = 2,
    BreakHuts = 3,
    EditPermissions = 4,
    ManageHuts = 5,
    ReceiveMessages = 6,
    UseScanTool = 7,
    PlaceBlocks = 8,
    BreakBlocks = 9,
    TossItem = 10,
    PickupItem = 11,
    FillBucket = 12,
    OpenContainer = 13,
    RightclickBlock = 14,
    RightclickEntity = 15,
    ThrowPotion = 16,
    ShootArrow = 17,
    AttackCitizen = 18,
    AttackEntity = 19,
    Reserved20 = 20,
    TeleportToColony = 21,
    Explode = 22,
    Reserved23 = 23,
    Reserved24 = 24,
    RallyGuards = 25,
    HurtCitizen = 26,
    HurtVisitor = 27,
    MapBorder = 28,
    MapDeaths = 29,
    AccessToggleables = 30,
    // SCALE3 (#866): what a shared settlement hands out apart from MANAGE_HUTS.
    ManageSchedules = 31,
    ManageBills = 32,
    ManageDrugs = 33,
    ManageAreas = 34,
    ManageDefences = 35,
    UseComms = 36,
    StartReactor = 37,
}

pub const ACTION_COUNT: usize = 38;

impl Action {
    pub const ALL: [Action; ACTION_COUNT] = [
        Action::AccessHuts,
        Action::Reserved1,
        Action::PlaceHuts,
        Action::BreakHuts,
        Action::EditPermissions,
        Action::ManageHuts,
        Action::ReceiveMessages,
        Action::UseScanTool,
        Action::PlaceBlocks,
        Action::BreakBlocks,
        Action::TossItem,
        Action::PickupItem,
        Action::FillBucket,
        Action::OpenContainer,
        Action::RightclickBlock,
        Action::RightclickEntity,
        Action::ThrowPotion,
        Action::ShootArrow,
        Action::AttackCitizen,
        Action::AttackEntity,
        Action::Reserved20,
        Action::TeleportToColony,
        Action::Explode,
        Action::Reserved23,
        Action::Reserved24,
        Action::RallyGuards,
        Action::HurtCitizen,
        Action::HurtVisitor,
        Action::MapBorder,
        Action::MapDeaths,
        Action::AccessToggleables,
        Action::ManageSchedules,
        Action::ManageBills,
        Action::ManageDrugs,
        Action::ManageAreas,
        Action::ManageDefences,
        Action::UseComms,
        Action::StartReactor,
    ];

    pub fn id(self) -> usize {
        self as usize
    }

    pub fn from_id(i: usize) -> Option<Action> {
        Action::ALL.get(i).copied()
    }

    /// The actions the permissions page lists: all but the reserved slots.
    pub fn listed() -> impl Iterator<Item = Action> {
        Action::ALL.into_iter().filter(|a| !matches!(a, Action::Reserved1 | Action::Reserved20 | Action::Reserved23 | Action::Reserved24))
    }

    /// The lowercase snake name (MineColonies' enum name), also the `perm.action.<name>` lang key.
    pub fn key(self) -> &'static str {
        match self {
            Action::AccessHuts => "access_huts",
            Action::Reserved1 => "reserved_1",
            Action::PlaceHuts => "place_huts",
            Action::BreakHuts => "break_huts",
            Action::EditPermissions => "edit_permissions",
            Action::ManageHuts => "manage_huts",
            Action::ReceiveMessages => "receive_messages",
            Action::UseScanTool => "use_scan_tool",
            Action::PlaceBlocks => "place_blocks",
            Action::BreakBlocks => "break_blocks",
            Action::TossItem => "toss_item",
            Action::PickupItem => "pickup_item",
            Action::FillBucket => "fill_bucket",
            Action::OpenContainer => "open_container",
            Action::RightclickBlock => "rightclick_block",
            Action::RightclickEntity => "rightclick_entity",
            Action::ThrowPotion => "throw_potion",
            Action::ShootArrow => "shoot_arrow",
            Action::AttackCitizen => "attack_citizen",
            Action::AttackEntity => "attack_entity",
            Action::Reserved20 => "reserved_20",
            Action::TeleportToColony => "teleport_to_colony",
            Action::Explode => "explode",
            Action::Reserved23 => "reserved_23",
            Action::Reserved24 => "reserved_24",
            Action::RallyGuards => "rally_guards",
            Action::HurtCitizen => "hurt_citizen",
            Action::HurtVisitor => "hurt_visitor",
            Action::MapBorder => "map_border",
            Action::MapDeaths => "map_deaths",
            Action::AccessToggleables => "access_toggleables",
            Action::ManageSchedules => "manage_schedules",
            Action::ManageBills => "manage_bills",
            Action::ManageDrugs => "manage_drugs",
            Action::ManageAreas => "manage_areas",
            Action::ManageDefences => "manage_defences",
            Action::UseComms => "use_comms",
            Action::StartReactor => "start_reactor",
        }
    }

    pub fn parse(s: &str) -> Option<Action> {
        Action::ALL.into_iter().find(|a| a.key().eq_ignore_ascii_case(s.trim()))
    }

    /// Whether the engine checks this action somewhere (the rest are stored and editable only).
    pub fn enforced(self) -> bool {
        matches!(
            self,
            Action::AccessHuts
                | Action::PlaceHuts
                | Action::BreakHuts
                | Action::EditPermissions
                | Action::ManageHuts
                | Action::ReceiveMessages
                | Action::PlaceBlocks
                | Action::BreakBlocks
                | Action::RightclickBlock
                | Action::OpenContainer
                | Action::ManageSchedules
                | Action::ManageBills
                | Action::ManageDrugs
                | Action::ManageAreas
                | Action::UseComms
                | Action::StartReactor
        )
    }
}

/// Whether an operator bypasses the colony's permissions: at or above `op_bypass_level` AND in
/// creative mode, as MineColonies asks. `level` is the player's permission level.
pub fn op_bypasses(level: i32, op_bypass_level: i32, creative: bool) -> bool {
    creative && level >= op_bypass_level
}

/// What a right-click on a block inside a colony's claim needs: nothing here for a hut or the town
/// hall (they keep their own ACCESS_HUTS check), RIGHTCLICK_BLOCK for any other block. Opening a
/// container is OPEN_CONTAINER, checked where the menu opens ([`is_container_menu`]).
/// The `container_opened` veto fires for every player, the integrated server's host included (it takes the guests' path).
pub fn click_requires(hut_or_hall: bool) -> &'static [Action] {
    if hut_or_hall { &[] } else { &[Action::RightclickBlock] }
}

/// Whether a menu type (the `container_opened` hook's `kind`) is a container holding items: chests
/// and barrels, shulker boxes, dispensers, hoppers, furnaces, brewing stands, crafters. Crafting
/// tables, anvils, lecterns, villagers and the like are not.
pub fn is_container_menu(kind: &str) -> bool {
    kind.strip_prefix("minecraft:").is_some_and(|k| {
        k.starts_with("generic_9x") || matches!(k, "generic_3x3" | "hopper" | "furnace" | "blast_furnace" | "smoker" | "brewing_stand" | "shulker_box" | "crafter")
    })
}

const fn bit(a: Action) -> u64 {
    1 << a as u64
}

/// SCALE3's actions: whoever could manage huts before they existed keeps doing all of this.
const SPLIT_FROM_MANAGE_HUTS: u64 = bit(Action::ManageSchedules)
    | bit(Action::ManageBills)
    | bit(Action::ManageDrugs)
    | bit(Action::ManageAreas)
    | bit(Action::ManageDefences)
    | bit(Action::UseComms);
const NEUTRAL: u64 = bit(Action::AccessToggleables) | bit(Action::MapBorder);
const FRIEND: u64 = NEUTRAL
    | bit(Action::AccessHuts)
    | bit(Action::UseScanTool)
    | bit(Action::TossItem)
    | bit(Action::PickupItem)
    | bit(Action::RightclickBlock)
    | bit(Action::RightclickEntity)
    | bit(Action::ThrowPotion)
    | bit(Action::ShootArrow)
    | bit(Action::AttackCitizen)
    | bit(Action::AttackEntity)
    | bit(Action::TeleportToColony);
const OFFICER: u64 = FRIEND
    | bit(Action::PlaceHuts)
    | bit(Action::BreakHuts)
    | bit(Action::ManageHuts)
    | bit(Action::ReceiveMessages)
    | bit(Action::PlaceBlocks)
    | bit(Action::BreakBlocks)
    | bit(Action::FillBucket)
    | bit(Action::OpenContainer)
    | bit(Action::RallyGuards)
    | bit(Action::MapDeaths)
    | SPLIT_FROM_MANAGE_HUTS;
/// Builds, stores, fights and runs the daily work, but does not decide what stands where.
const MEMBER: u64 = FRIEND
    | bit(Action::ReceiveMessages)
    | bit(Action::PlaceBlocks)
    | bit(Action::BreakBlocks)
    | bit(Action::FillBucket)
    | bit(Action::OpenContainer)
    | bit(Action::RallyGuards)
    | bit(Action::MapDeaths)
    | bit(Action::ManageSchedules)
    | bit(Action::ManageBills)
    | bit(Action::UseComms);
const VISITOR: u64 = NEUTRAL | bit(Action::RightclickBlock) | bit(Action::RightclickEntity);
const OWNER: u64 = OFFICER | bit(Action::EditPermissions) | OWNER_ONLY;
const HOSTILE: u64 = bit(Action::HurtCitizen) | bit(Action::HurtVisitor) | bit(Action::MapBorder);
/// `Permissions.OP_RANK`: what an operator in creative mode may do whatever their rank.
const OP_RANK: u64 = bit(Action::AccessHuts)
    | bit(Action::UseScanTool)
    | bit(Action::TossItem)
    | bit(Action::PickupItem)
    | bit(Action::RightclickBlock)
    | bit(Action::RightclickEntity)
    | bit(Action::ThrowPotion)
    | bit(Action::ShootArrow)
    | bit(Action::AttackCitizen)
    | bit(Action::AttackEntity)
    | bit(Action::TeleportToColony)
    | bit(Action::AccessToggleables)
    | bit(Action::PlaceHuts)
    | bit(Action::BreakHuts)
    | bit(Action::ManageHuts)
    | bit(Action::PlaceBlocks)
    | bit(Action::BreakBlocks)
    | bit(Action::FillBucket)
    | bit(Action::OpenContainer)
    | bit(Action::RallyGuards)
    | bit(Action::MapBorder)
    | SPLIT_FROM_MANAGE_HUTS;
/// The owner can never lose these (`upgradePermissions`, "Fix bad saved values").
const OWNER_LOCKED: u64 = bit(Action::EditPermissions) | bit(Action::AccessHuts) | bit(Action::ManageHuts) | OWNER_ONLY;
/// Nobody else can be given these, an operator included: launching an ark (#927).
const OWNER_ONLY: u64 = bit(Action::StartReactor);

/// W1-abandoned (`Permissions.fullyAbandonedPermissionsFlag`): every action except
/// `EDIT_PERMISSIONS`, `MANAGE_HUTS`, `TELEPORT_TO_COLONY`, `EXPLODE`, `RALLY_GUARDS`.
const FULLY_ABANDONED_DENIED: u64 = bit(Action::EditPermissions)
    | bit(Action::ManageHuts)
    | bit(Action::TeleportToColony)
    | bit(Action::Explode)
    | bit(Action::RallyGuards)
    | OWNER_ONLY
    | SPLIT_FROM_MANAGE_HUTS;

pub const fn fully_abandoned_flag() -> u64 {
    let all_mask = (1u64 << ACTION_COUNT) - 1;
    all_mask & !FULLY_ABANDONED_DENIED
}

pub const fn fully_abandoned_allows(action: Action) -> bool {
    fully_abandoned_flag() & bit(action) != 0
}

/// The current saved format.
pub const VERSION: u8 = 2;

/// A colony's ranks: one action bitset per rank and the players that are not Neutral.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(from = "Saved")]
pub struct Permissions {
    /// 0 = never set (an old save: the camp migrates `members`); [`VERSION`] = current.
    pub version: u8,
    pub flags: [u64; RANKS],
    pub players: Vec<(u128, Rank)>,
}

/// What a save holds: version 1 has five ranks and no SCALE3 actions.
#[derive(Deserialize)]
struct Saved {
    version: u8,
    flags: Vec<u64>,
    #[serde(default)]
    players: Vec<(u128, Rank)>,
}

impl From<Saved> for Permissions {
    fn from(saved: Saved) -> Permissions {
        let mut flags = Permissions::defaults().flags;
        for (slot, kept) in flags.iter_mut().zip(&saved.flags) {
            *slot = *kept;
            if saved.version == 1 && kept & bit(Action::ManageHuts) != 0 {
                *slot |= SPLIT_FROM_MANAGE_HUTS;
            }
        }
        for rank in Rank::ALL {
            if rank == Rank::Owner {
                flags[rank.id()] |= OWNER_ONLY;
            } else {
                flags[rank.id()] &= !OWNER_ONLY;
            }
        }
        // Version 0 stays: the camp still has its legacy members to migrate.
        let version = if saved.version == 0 { 0 } else { VERSION };
        Permissions { version, flags, players: saved.players }
    }
}

impl Default for Permissions {
    /// What an old save without permissions loads as: unmigrated.
    fn default() -> Self {
        Permissions { version: 0, flags: Permissions::defaults().flags, players: Vec::new() }
    }
}

impl Permissions {
    /// MineColonies' default actions per rank.
    pub fn defaults() -> Permissions {
        Permissions { version: VERSION, flags: [OWNER, OFFICER, FRIEND, NEUTRAL, HOSTILE, MEMBER, VISITOR], players: Vec::new() }
    }

    /// An unmigrated (version 0) value: legacy `members` become Officers, so nobody loses build rights.
    pub fn migrate(&mut self, members: &[u128]) {
        if self.version >= VERSION {
            return;
        }
        *self = Permissions::defaults();
        for m in members {
            self.set_rank(*m, Rank::Officer);
        }
    }

    /// Anyone not listed is Neutral; the owner is always Owner.
    pub fn rank_of(&self, player: u128, owner: u128) -> Rank {
        if player == owner {
            return Rank::Owner;
        }
        self.players.iter().find(|(p, _)| *p == player).map_or(Rank::Neutral, |(_, r)| *r)
    }

    /// Owner, Officer, Member or Friend: one of the colony's own (REPAIR.md section 1).
    pub fn is_member(&self, player: u128, owner: u128) -> bool {
        matches!(self.rank_of(player, owner), Rank::Owner | Rank::Officer | Rank::Member | Rank::Friend)
    }

    /// Whose presence keeps the settlement's time running: the owner, officers and members, not allies or guests.
    pub fn residents(&self, owner: u128) -> Vec<u128> {
        std::iter::once(owner).chain(self.players.iter().filter(|(_, r)| matches!(r, Rank::Officer | Rank::Member)).map(|(p, _)| *p)).collect()
    }

    pub fn rank_can(&self, rank: Rank, action: Action) -> bool {
        self.flags[rank.id()] & bit(action) != 0
    }

    /// Whether `player` (of the colony led by `owner`) may do `action`.
    pub fn can(&self, player: u128, owner: u128, action: Action) -> bool {
        self.rank_can(self.rank_of(player, owner), action)
    }

    /// `can`, or the operator bypass (`Permissions.hasPermission`: an op in creative is checked against
    /// the OP rank instead). `bypass` is the caller's "permission level >= op_bypass_level".
    pub fn can_with_bypass(&self, player: u128, owner: u128, action: Action, bypass: bool) -> bool {
        (bypass && OP_RANK & bit(action) != 0) || self.can(player, owner, action)
    }

    /// Sets `player`'s rank (Neutral forgets them). The owner's rank cannot be changed.
    pub fn set_rank(&mut self, player: u128, rank: Rank) -> bool {
        if rank == Rank::Owner {
            return false;
        }
        self.players.retain(|(p, _)| *p != player);
        if rank != Rank::Neutral {
            self.players.push((player, rank));
        }
        true
    }

    /// Turns `action` on or off for every player of `rank`. The owner never loses
    /// edit-permissions, access-huts or manage-huts: those toggles are refused.
    pub fn set(&mut self, rank: Rank, action: Action, on: bool) -> Result<(), Line> {
        if !on && rank == Rank::Owner && OWNER_LOCKED & bit(action) != 0 {
            return Err(line!("message.foundry_settlements.perm_owner_locked", "The owner always keeps this permission."));
        }
        if on && rank != Rank::Owner && OWNER_ONLY & bit(action) != 0 {
            return Err(line!("message.foundry_settlements.perm_owner_exclusive", "Only the owner can have this permission."));
        }
        if on {
            self.flags[rank.id()] |= bit(action);
        } else {
            self.flags[rank.id()] &= !bit(action);
        }
        Ok(())
    }

    /// The colony managers: the owner and every Officer (W1-abandoned's "keeps the colony active").
    pub fn managers(&self, owner: u128) -> Vec<u128> {
        std::iter::once(owner).chain(self.players.iter().filter(|(_, r)| *r == Rank::Officer).map(|(p, _)| *p)).collect()
    }

    /// Everyone named by the colony (owner first) whose rank may do `action`.
    pub fn who_can(&self, owner: u128, action: Action) -> Vec<u128> {
        std::iter::once(owner).chain(self.players.iter().map(|(p, _)| *p)).filter(|p| self.can(*p, owner, action)).collect()
    }

    /// The next rank in the page's cycle (Neutral -> Visitor -> Friend -> Member -> Officer -> Hostile -> Neutral).
    pub fn cycle(r: Rank) -> Rank {
        match r {
            Rank::Neutral => Rank::Visitor,
            Rank::Visitor => Rank::Friend,
            Rank::Friend => Rank::Member,
            Rank::Member => Rank::Officer,
            Rank::Officer => Rank::Hostile,
            _ => Rank::Neutral,
        }
    }
}
