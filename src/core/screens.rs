//! The camp's screens as plain data: which screen is open, what a click on it does and what that
//! changes. Every screen is a drawn window (`ui`); there are no chest menus.

use super::camp::Camp;
use super::line::Arg;
use super::permissions::{Action, Permissions, Rank};
use super::schedule::HourKind;
use super::{ColonistId, Counts, Line, Slot, Work};
use crate::line;

/// Which screen is open.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Screen {
    /// The town hall window's overview (formerly the roster).
    Camp,
    /// The town hall window's citizens tab.
    Citizens,
    Colonist(ColonistId),
    Stock,
    StockStorage(u16),
    Research,
    /// Build orders, zones and workplaces.
    Orders,
    /// The prison: its prisoners and the warden's order for each (RC1).
    Prison,
    /// B-3: the warden desk's list of guests that can be arrested.
    Arrest,
    /// The caravan's trade and the hirelings (RC2).
    Trade,
    /// H2: what the huts and colonists ask for.
    Requests,
    /// H2: one hut (by workplace id): settings, workers, its requests.
    Hut(u32),
    /// RM3: the camp's rooms.
    Rooms,
    /// RM3: one room.
    Room(super::room_info::RoomKey),
    /// H2-permissions: the ranks page, with the rank (id 0..4) whose actions are shown.
    Permissions(u8),
    /// BP2: one colonist's body and the operations ordered on it.
    Operations(ColonistId),
    /// BP2: what can be done to one part of that body.
    OperationPart(ColonistId, super::surgery::PartRef),
    /// BN1: the fabrication bench's orders.
    Bench,
    /// #849: the production bills, of one bench or all; what a bench can be told to make; one bill.
    Bills(Option<super::bills::Bench>),
    BillAdd(super::bills::Bench),
    Bill(u32),
    /// #901: the tonic policies; one of them; its rule for one tonic.
    Tonics,
    TonicPolicy(u32),
    TonicRule(u32, super::tonics::Tonic),
    /// The butcher table's bills.
    Butcher(super::Pos),
    // M1-work-orders: the work-order list, at a page.
    WorkOrders(u8),
    /// The hut window at one of its side tabs (`ui::hut`); `Hut(wp)` is its first tab.
    HutTab(u32, u8),
    /// The body sheet window at one of its side tabs (`ui::body`); `Colonist(id)` is its first tab.
    ColonistTab(ColonistId, u8),
    // ANIMALS: the town hall's Animals tab at a page (0 Herd, 1 Wild, 2 Pens), one animal's window, a herder hut's Animals page.
    Animals(u8),
    Animal(u128),
    HutAnimals(u32),
    Golems,
    // FACTIONS-EVO U1 (begin)
    Factions { faction: u8, pane: u8 },
    // FACTIONS-EVO U1 (end)
    Infestation,
    // KIDNAP K7b (begin): drawn parchment rumour letter (no side tabs).
    Letter(u32),
    // KIDNAP K7b (end)
    /// #682: the colonists' requests, promises and past answers.
    Asks,
    Caravans,
    // W1-abandoned
    Reactivate { pos: super::Pos },
    /// The work priority grid (`ui::work`).
    Work,
    /// Day plans (`ui::schedule`): the picked colonist, whether the next name pressed gets its plan, and the
    /// kind a press paints (`None` steps to the next).
    Schedule { picked: Option<ColonistId>, copying: bool, brush: Option<HourKind> },
    /// Live activity list of all colonists.
    Activity,
    Build(u8),
    /// A read-only card for a recorded guest or prisoner entity.
    Person(u128),
    Corpse(u32),
    Memorials,
    /// #854: the allowed areas, and one of them.
    Areas,
    Area(u32),
    /// #678: what the colony may craft, with a switch and a revoke per item.
    CraftPermissions,
    /// #712: what is still missing, for one order or the whole colony.
    MakeList(Option<u32>),
    /// #712: the planned tree of one missing item.
    Recipe(super::ui::recipe_tree::RecipeRef),
    /// A mob's trade window (MOBS T0), by the mob's UUID.
    Seller { mob: u128 },
    /// Insert into or extract from one authoritative battery buffer slot.
    BatteryBuffer { pos: super::Pos },
    /// A window tab addressed by its registered tab id.
    Tab { window: super::ui::registry::Window, target: u32, tab_id: super::ui::registry::TabId },
}

impl Screen {
    pub const SCHEDULE: Screen = Screen::Schedule { picked: None, copying: false, brush: None };
}

/// What a press on a window's button does.
#[derive(Clone, Debug, PartialEq)]
pub enum Click {
    Nothing,
    /// The clicks of a row's cards or options, in their order; a press names one of them (`ui::ids::Act::Cell`).
    Many(Vec<Click>),
    /// A button of a registered tab: the tab's handler gives `code` and `arg` their meaning.
    Custom { owner: super::ui::registry::TabId, code: u16, arg: u32 },
    ToggleStorage { pos: super::Pos },
    /// Order what a "How we make it" tree shows (#711).
    CraftOrder { target: super::ui::recipe_tree::RecipeRef },
    Schedule(super::schedule::Change),
    /// Stop a player's crafting order.
    CraftCancel { id: u32 },
    RevivalMark { corpse: u32, pos: super::Pos, mark: bool },
    /// One body's "Don't strip" mark.
    DontStrip { corpse: u32, on: bool },
    /// The colony rule: strip bodies before burial.
    StripRule { on: bool },
    Open(Screen),
    /// Left or right click on a priority: the next or previous number, or on/off with simple priorities.
    Priority { id: ColonistId, work: Work },
    /// Switch the camp between priority numbers and simple on/off boxes.
    WorkMode,
    /// The colony's cobblestone target: one step up (left click) or down (right click).
    MiningKeep,
    /// Whether miners dig ores.
    MiningOres,
    /// The research window's shown branch (`tab`) and selected topic (`page`: topic + 1, 0 none); a view only.
    ResearchView { tab: u8, page: u8 },
    /// B-3: arrest this guest (by name; the prison tick does it).
    Arrest { name: String },
    /// The warden's order for a prisoner.
    Order { id: ColonistId, order: super::prison::Order },
    /// Give a colonist an outfit policy (anything, worker, soldier).
    Outfit { id: ColonistId, preset: super::garments::Preset },
    /// MED: cycle a colonist's medicine rule (right click: back).
    MedicineRule { id: ColonistId },
    /// MED: cycle a camp-default medicine rule (right click: back).
    MedicineDefault { group: super::medical_policy::MedGroup },
    /// Start or stop giving everyone preventive doses.
    PreventiveDoses,
    /// #347: edit a colonist's loadout or its work type's default (right click: back).
    Loadout { id: ColonistId, act: super::loadout::LoadoutAct },
    /// GEAR: the next device a colonist should wear, and using the one worn.
    Device { id: ColonistId },
    UseDevice { id: ColonistId },
    /// Give or take an armour piece or weapon on a colonist's gear slot.
    GearSlot { id: ColonistId, slot: Slot },
    /// `hand_over` puts the stack in the player's inventory instead of dropping it.
    CargoDrop { id: ColonistId, slot: usize, snapshot: Vec<u8>, hand_over: bool },
    /// Take the stack at `slot` of a body's stacks (gear first, then the pack).
    CorpseTake { corpse: u32, slot: usize, snapshot: Vec<u8> },
    CorpseTakeAll { corpse: u32 },
    /// The expected operation prevents a stale insert hit from becoming an extraction.
    BatterySlot { pos: super::Pos, slot: u8, extract: bool },
    /// The tailor hut's sewing orders: one more of the garment (left click), one fewer (right click).
    Sew { kind: super::garments::GarmentKind, material: super::garments::Material },
    /// A deal with the trader or a hireling (RC2).
    Trade(super::traders::Act),
    /// A deal with a mob seller: `AdjustItem`, `Accept` or `Reset`.
    Seller(super::traders::Act),
    /// H2: hand a request in (left click) or withdraw it (right click).
    Request(u32),
    /// H2: step a hut's setting (left click: next, right click: back).
    Setting { wp: u32, key: &'static str },
    /// H2: assign a colonist to a hut.
    Hire { wp: u32, id: ColonistId },
    /// H2: take a worker off their hut.
    Fire { id: ColonistId },
    /// H2-permissions: toggle an action (id) for a rank (id) of the colony.
    PermToggle { rank: u8, action: u8 },
    /// H2-permissions: cycle a listed player's rank (`Permissions::cycle`).
    PermPlayer { player: u128 },
    /// BP2: order or cancel an operation.
    Op(super::operations::OpClick),
    /// BN1: order one more of a bench product (left click) or take one off (right click); `def` indexes `fabrication::products()`.
    Fabricate { def: u8 },
    Bill(super::bills::BillClick),
    Tonic(super::tonic_policy::TonicClick),
    /// The butcher table: `limit` false toggles the bills on or off, true steps the meat limit (right click: down).
    ButcherBill { limit: bool },
    ButcherStockBill { bones: bool, limit: bool },
    // M1-work-orders: cancel an order (a second click confirms).
    OrderCancel { id: u32 },
    /// The work-order window's priority buttons: one step up or down, whatever mouse button pressed it.
    OrderStep { id: u32, up: bool },
    /// The requests window's buttons: hand a request in (a decor request orders it made) or withdraw it.
    RequestHandIn(u32),
    RequestWithdraw(u32),
    /// The research window's buttons: start or cancel (the id is a tree node's), whatever mouse button pressed them.
    ResearchStart(&'static str),
    ResearchCancel(&'static str),
    /// Add a topic and what it still needs to the queue, or take a queued one out.
    ResearchQueue(&'static str),
    ResearchUnqueue(&'static str),
    /// Hut window: order the next level (MineColonies' hut window Build button).
    HutUpgrade { wp: u32 },
    /// Hut page: order a repair of the hut (MineColonies' hut window Repair button).
    HutRepair { wp: u32 },
    /// Hut page: order the hut taken down (the first click arms, a second within 5 s confirms).
    HutRemove { wp: u32 },
    /// Hut page: the builder hut's `builder_mode` (automatic staged building or manual).
    BuilderMode { wp: u32 },
    // REPAIR-RP2: forget a damaged building's ghosts (the first click arms, a second confirms).
    DamageClear { building: super::Pos },
    // REPAIR-RP5: order a damaged building's repair now (lifts pause, ignores repair_auto and delay).
    DamageRepair { building: super::Pos },
    /// B-4: banish a colonist from the camp (MANAGE_HUTS; the UI lane adds the button).
    Banish { id: ColonistId },
    /// #192: a colonist's hostility response (`None`: the colony's default).
    Response { id: ColonistId, response: Option<super::hostility::Response> },
    ColonyResponse(super::hostility::Response),
    /// #192: draft or undraft (checked against rule `draft_permission_rank`, not a colony action).
    Draft { id: ColonistId, on: bool },
    /// #676: move a builder's queued task to the front, or drop it.
    QueueFront { id: ColonistId, index: usize },
    QueueRemove { id: ColonistId, index: usize },
    // ANIMALS
    Animal(super::animals::AnimalClick),
    Mob(super::mobs::MobClick),
    /// #682: answer or change a colonist's request (the server resolves it with the loaded request kinds).
    Ask(super::colonist_requests::ui::AskClick),
    Caravan(super::ui::caravan::CaravanClick),
    Pvp(super::ui::pvp::PvpClick),
    /// #858: the Signal Console.
    Comms(super::ui::comms::CommsClick),
    // FACTIONS-EVO U1 (begin)
    FactionGift { faction: u8 },
    // FACTIONS-EVO U1 (end)
    // KIDNAP K5 (begin)
    PayRansom { record: u32 },
    SendNegotiator { id: ColonistId },
    ReadLetter { record: u32 },
    // KIDNAP K5 (end)
    // KIDNAP K9 (begin)
    AcceptRescueQuest { record: u32 },
    // KIDNAP K9 (end)
    Infest(super::infest::InfestClick),
    // KIDNAP K7b (begin): spy offer on the rumour letter (`ManageHuts`).
    Spy { record: u32, use_goodwill: bool },
    // KIDNAP K7b (end)
    // W1-abandoned
    ReactivateCreate { pos: super::Pos },
    BuildSelect { entry_id: String },
    BuildOrderCancel { id: u32 },
    BuildDeconstruct,
    /// #678: allow, refuse (`Some`) or revoke (`None`) the colony's crafting of an item it asked about.
    CraftAnswer { item: String, answer: Option<super::craft_permission::Answer> },
    ZoneRemoveMode,
    Area(super::areas::AreaClick),
    ZoneRename,
    Close,
}

/// The icon a work type shows.
pub fn work_item(w: Work) -> &'static str {
    match w {
        Work::Build => "minecraft:bricks",
        Work::Farm => "minecraft:wheat",
        Work::Mine => "minecraft:iron_pickaxe",
        Work::Haul => "minecraft:chest_minecart",
        Work::Smith => "minecraft:anvil",
        Work::Cook => "minecraft:bread",
        Work::Guard => "minecraft:iron_sword",
        Work::Doctor => "minecraft:golden_apple",
        Work::Lumber => "minecraft:iron_axe",
        Work::Research => "minecraft:writable_book",
        Work::Ranch => "minecraft:shears",
        Work::Operate => "minecraft:furnace",
        Work::Firefight => "minecraft:water_bucket",
        Work::Hunt => "minecraft:bow",
        Work::Clean => "minecraft:brush",
        Work::Tailor => "minecraft:white_wool",
        Work::Craft => "minecraft:crafting_table",
        Work::Art => "minecraft:painting",
        Work::Warden => "minecraft:iron_bars",
        Work::Fish => "minecraft:fishing_rod",
        Work::Electrician => "foundry_settlements:multimeter",
    }
}

/// The next priority a click gives: a left click steps 0 (off) → 1 → 2 → 3 → 4 → off, a right click
/// steps back.
pub fn step(level: u8, back: bool) -> u8 {
    if back { (level + 4) % 5 } else { (level + 1) % 5 }
}

/// Live numbers a screen shows that the camp itself doesn't keep.
#[derive(Default)]
pub struct Live {
    pub cargo_snapshots: Vec<(ColonistId, Vec<Option<Vec<u8>>>)>,
    /// The open body's stacks: item, count, snapshot.
    pub corpse_loot: Vec<(String, u32, Option<Vec<u8>>)>,
    /// Health and max health per colonist.
    pub health: Vec<(ColonistId, f32, f32)>,
    /// Worn and held gear per colonist.
    pub gear: Vec<(ColonistId, Vec<(Slot, String)>)>,
    pub inventory: Vec<(ColonistId, Vec<(String, u32)>)>,
    /// The stockpile's contents.
    pub stock: Counts,
    /// Meat, hides and bones near the open butcher table.
    pub nearby_stock: Counts,
    /// The land on the way of the caravan being formed.
    pub caravan_route: Vec<super::caravan::Terrain>,
    pub research_stock: Vec<u32>,
    /// Detailed colony stock across all storage kinds (for the Stock tab).
    pub stock_entries: Vec<super::stock::StockEntry>,
    pub storage_access: Vec<(super::Pos, bool)>,
    /// Build progress per order: id, blocks in place, blocks in all.
    pub orders: Vec<(u32, u32, u32)>,
    /// The bills the open hut's Upgrade, Repair and Remove would build (the adapter knows the styles).
    pub hut_bills: Vec<HutBill>,
    // FACTIONS-EVO U1 (begin)
    pub evolution: super::evolution::Evolution,
    pub roster: Option<super::diplomacy::Roster>,
    // FACTIONS-EVO U1 (end)
    /// Live block positions of loaded colonists (for the Activity tab).
    pub positions: Vec<(ColonistId, super::Pos)>,
    /// Viewer's block position (for compass direction on the Activity tab).
    pub viewer_pos: Option<super::Pos>,
    /// Live pack animal state for the Pack page (`core/mobs/ui_pack.rs`).
    pub pack: Option<super::mobs::ui_pack::PackLive>,
    pub golems: usize,
    pub herd: Vec<super::animals::ui_tab::HerdLive>,
    pub wild: Vec<super::animals::ui_tab::WildLive>,
    /// Grazeable columns per pasture zone, for the Pens page.
    pub pen_grass: Vec<(u32, u32)>,
    /// The animal the open animal window shows.
    pub animal: Option<super::animals::ui_animal::AnimalLive>,
    /// Kinds in the herd and the herder hut each belongs to, for a hut's Animals page.
    pub herd_homes: Vec<super::animals::ui_animal::HerdKind>,
    /// Whether animal training is switched on, for a hut's Animals page.
    pub herd_training_on: bool,
    /// Animals whose Release button waits for its second click.
    pub release_armed: Vec<u128>,
    /// The loaded request kinds (the window's texts); the shipped ones when `None`.
    pub asks: Option<std::sync::Arc<super::colonist_requests::Registry>>,
    /// Living insects per loaded infestation site id.
    pub infest: Vec<(u32, usize)>,
    /// The datapack's list tabs.
    pub data_tabs: std::sync::Arc<super::ui::data_tabs::DataTabs>,
    /// The open recipe tree's rows.
    pub make: Option<super::ui::recipe_tree::MakeLive>,
    /// The viewer's tutorial, for its tab.
    pub tutorial: Option<super::ui::tutorial::TutorialLive>,
}

/// The materials of one hut's actions: the next level (Upgrade) and the standing building (Repair, Remove).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct HutBill {
    pub wp: u32,
    pub next: Counts,
    pub standing: Counts,
}

/// Applies a click that changes the camp; returns the screen to show next (`None` closes).
pub fn apply(camp: &mut Camp, screen: Screen, click: &Click, right: bool) -> Option<Screen> {
    apply_styled(camp, screen, click, right, &|_, _, _| None)
}

/// A style's building for (style, building id, level), where the adapter has one (`engine::buildings::styled`).
pub type Styled<'a> = &'a dyn Fn(&str, &str, u8) -> Option<super::blueprint::Blueprint>;

/// [`apply`] with the adapter's styled-blueprint lookup, which a hut's Repair and Remove clicks need
/// to order the building the hut stands as (its style, building and level), as `/foundry repair` does.
pub fn apply_styled(camp: &mut Camp, screen: Screen, click: &Click, right: bool, styled: Styled) -> Option<Screen> {
    let owner = camp.owner;
    apply_by(camp, owner, screen, click, right, styled)
}

/// [`apply_styled`] attributed to `player` (used for clicks that queue a player-authorized action).
pub fn apply_by(camp: &mut Camp, player: u128, screen: Screen, click: &Click, right: bool, styled: Styled) -> Option<Screen> {
    let next = apply_click(camp, player, screen, click, right, styled);
    // A room's Back button returns to the screen it was opened from.
    match (click, next) {
        (Click::Open(Screen::Room(_)), Some(Screen::Room(_))) if !matches!(screen, Screen::Room(_)) => {
            // From any tab of a body sheet, Back is that colonist's sheet.
            camp.rt.rooms.back = Some(match screen {
                Screen::ColonistTab(id, _) => Screen::Colonist(id),
                Screen::Tab { window: super::ui::registry::Window::Body, target, .. } => Screen::Colonist(ColonistId(target)),
                other => other,
            });
        }
        (_, Some(Screen::Room(_))) => {}
        _ => camp.rt.rooms.back = None,
    }
    next
}

fn apply_click(camp: &mut Camp, player: u128, screen: Screen, click: &Click, right: bool, styled: Styled) -> Option<Screen> {
    match click {
        Click::RevivalMark { .. } => Some(screen),
        Click::DontStrip { corpse, on } => {
            camp.set_corpse_dont_strip(*corpse, *on);
            Some(screen)
        }
        Click::StripRule { on } => {
            camp.strip_before_bury = *on;
            Some(screen)
        }
        Click::ToggleStorage { .. } | Click::CraftOrder { .. } => Some(screen),
        Click::CraftCancel { id } => {
            camp.cancel_player_craft(*id);
            Some(screen)
        }
        Click::Nothing | Click::Many(_) => Some(screen),
        Click::Custom { owner, code, arg } => super::ui::registry::press(camp, *owner, &super::ui::registry::Press { player, screen, code: *code, arg: *arg, right }),
        Click::Open(s) => Some(*s),
        Click::Close => None,
        Click::Priority { id, work } => {
            let simple = camp.simple_work;
            if let Some(c) = camp.index(*id).map(|i| &mut camp.colonists[i]).filter(|c| c.child_until.is_none() && c.hired != Some(*work) && !super::ui::work::cant_do(&camp.rt.rules, c, *work)) {
                let p = &mut c.priorities.0[work.index()];
                *p = match (simple, *p) {
                    (false, level) => step(level, right),
                    (true, 0) => 3,
                    (true, _) => 0,
                };
                let now = camp.rt.last_tick.unwrap_or(0);
                camp.note_order(*id, now);
            }
            Some(screen)
        }
        Click::MiningKeep => {
            camp.mining.step_keep(right);
            Some(screen)
        }
        Click::MiningOres => {
            camp.mining.skip_ores = !camp.mining.skip_ores;
            Some(screen)
        }
        Click::Schedule(change) => {
            camp.change_schedule(*change, right);
            Some(match (*change, screen) {
                (super::schedule::Change::Copy { .. }, Screen::Schedule { picked, brush, .. }) => Screen::Schedule { picked, copying: false, brush },
                _ => screen,
            })
        }
        Click::WorkMode => {
            camp.simple_work = !camp.simple_work;
            Some(screen)
        }
        Click::ResearchView { tab, page } => {
            camp.research.view = (*tab, *page);
            camp.research.note = None;
            Some(screen)
        }
        Click::Request(id) => {
            request_click(camp, *id, right);
            Some(screen)
        }
        Click::RequestHandIn(id) => {
            request_click(camp, *id, false);
            Some(screen)
        }
        Click::RequestWithdraw(id) => {
            request_click(camp, *id, true);
            Some(screen)
        }
        // The camp's tick answers these: it needs the stockpile to pay or refund.
        Click::ResearchStart(id) => {
            camp.research.requests.push(super::research_tree::Request::Start((*id).to_owned()));
            Some(screen)
        }
        Click::ResearchCancel(id) => {
            camp.research.requests.push(super::research_tree::Request::Cancel((*id).to_owned()));
            Some(screen)
        }
        Click::ResearchQueue(id) => {
            camp.research.requests.push(super::research_tree::Request::Queue((*id).to_owned()));
            Some(screen)
        }
        Click::ResearchUnqueue(id) => {
            camp.research.requests.push(super::research_tree::Request::Unqueue((*id).to_owned()));
            Some(screen)
        }
        Click::Setting { wp, key } => {
            let _ = super::modules::cycle(camp, *wp, key, right);
            Some(screen)
        }
        Click::Hire { wp, id } => {
            let _ = super::modules::assign(camp, *wp, *id);
            Some(screen)
        }
        Click::Fire { id } => {
            super::modules::unassign(camp, *id);
            Some(screen)
        }
        Click::PermToggle { rank, action } => {
            // Rights are checked by the caller (`click_needs`); this is the change itself.
            if let (Some(rank), Some(action)) = (Rank::from_id(usize::from(*rank)), Action::from_id(usize::from(*action))) {
                let on = !camp.permissions.rank_can(rank, action);
                let _ = camp.permissions.set(rank, action, on);
            }
            Some(screen)
        }
        // M1-work-orders
        Click::OrderCancel { id } => {
            super::work_orders_ui::click_cancel(camp, *id);
            Some(screen)
        }
        Click::OrderStep { id, up } => {
            super::work_orders_ui::step_priority(camp, *id, *up);
            Some(screen)
        }
        Click::BuildOrderCancel { id } => {
            super::build_orders::cancel_placed_order(camp, *id);
            Some(screen)
        }
        Click::HutUpgrade { wp } => {
            if hut_upgrade_gate(camp, *wp).is_ok() {
                let _ = camp.upgrade(*wp, None, styled);
            }
            Some(screen)
        }
        Click::HutRepair { wp } => {
            let _ = camp.repair(*wp, None, styled);
            Some(screen)
        }
        Click::HutRemove { wp } => {
            if remove_armed(camp, *wp) {
                camp.rt.cancel_armed = None;
                let _ = camp.remove_building(*wp, None, styled);
            } else if camp.workplaces.iter().any(|w| w.id == *wp) {
                camp.rt.cancel_armed = Some((HUT_KEY | *wp, camp.rt.last_tick.unwrap_or(0)));
            }
            Some(screen)
        }
        Click::BuilderMode { wp } => {
            if super::research_effects::builder_mode(camp) && camp.workplaces.iter().any(|w| w.id == *wp && w.work == Work::Build) {
                let next = if builder_mode(camp, *wp) == "manual" { "auto" } else { "manual" };
                camp.modules.settings.entry(*wp).or_default().insert("builder_mode".into(), next.into());
            }
            Some(screen)
        }
        Click::PermPlayer { player } => {
            let now = camp.permissions.rank_of(*player, camp.owner);
            if *player != camp.owner {
                camp.permissions.set_rank(*player, Permissions::cycle(now));
                camp.fully_abandoned = super::abandon::is_fully(camp);
            }
            Some(screen)
        }
        Click::CraftAnswer { item, answer } => {
            if camp.crafting.answers.contains_key(item) {
                camp.answer_craft(item, *answer);
            }
            Some(screen)
        }
        Click::Arrest { name } => {
            camp.request_arrest(name);
            Some(Screen::Prison)
        }
        Click::ButcherStockBill { bones, limit } => {
            let bills = &mut camp.butcher_bills;
            let (on, target) = if *bones { (&mut bills.bones_on, &mut bills.bones_limit) } else { (&mut bills.hides_on, &mut bills.hides_limit) };
            if *limit {
                *target = if right { target.saturating_sub(super::animals::butcher::MEAT_STEP) } else { target.saturating_add(super::animals::butcher::MEAT_STEP).min(super::animals::butcher::MAX_MEAT_LIMIT) };
            } else {
                *on = !*on;
            }
            Some(screen)
        }
        Click::ButcherBill { limit } => {
            if *limit {
                camp.butcher_bills.step_limit(!right);
            } else {
                camp.butcher_bills.on = !camp.butcher_bills.on;
            }
            Some(screen)
        }
        Click::Fabricate { def } => {
            if let Some(d) = super::fabrication::products().nth(usize::from(*def)) {
                if right {
                    camp.unorder_part(d.id, 1);
                } else {
                    let _ = camp.order_part(d.id, 1);
                }
            }
            Some(screen)
        }
        Click::Area(click) => Some(camp.click_area(click, right).ok().flatten().unwrap_or(screen)),
        Click::Bill(click) => {
            use super::bills::BillClick;
            let bench = match click {
                BillClick::Add { bench, .. } => Some(*bench),
                BillClick::Delete { id } => camp.bills.get(*id).map(|b| b.bench),
                _ => None,
            };
            Some(match (camp.click_bill(click, right), bench) {
                (Some(id), Some(_)) => Screen::Bill(id),
                (None, bench @ Some(_)) => Screen::Bills(bench),
                _ => screen,
            })
        }
        Click::Tonic(click) => {
            use super::tonic_policy::TonicClick;
            Some(match camp.click_tonic(click, right) {
                Some(added) => Screen::TonicPolicy(added),
                None if matches!(click, TonicClick::Delete { .. }) => Screen::Tonics,
                None => screen,
            })
        }
        // REPAIR-RP2
        Click::DamageClear { building } => {
            camp.click_clear(*building);
            Some(screen)
        }
        // REPAIR-RP5
        Click::DamageRepair { building } => {
            camp.repair_building(*building);
            Some(screen)
        }
        Click::Banish { id } => {
            camp.banish(*id);
            // The colonist's own sheet is gone with them: back to the town hall's list.
            Some(if matches!(screen, Screen::Colonist(_) | Screen::ColonistTab(..) | Screen::Tab { window: super::ui::registry::Window::Body, .. }) { Screen::Citizens } else { screen })
        }
        // KIDNAP K5 (begin)
        Click::PayRansom { record } => {
            let _ = super::ransom::queue_pay(camp, *record, player);
            Some(screen)
        }
        Click::SendNegotiator { id } => {
            let now = camp.rt.last_tick.unwrap_or(0);
            if let Err(why) = super::peace_talks::send(camp, *id, now) {
                camp.rt.jail.notes.push(why);
            }
            Some(screen)
        }
        Click::ReadLetter { record } => {
            if super::rumour::open_letter(camp, *record) {
                Some(Screen::Letter(*record))
            } else {
                Some(screen)
            }
        }
        // KIDNAP K5 (end)
        // KIDNAP K9 (begin)
        Click::AcceptRescueQuest { record } => {
            let _ = super::captive_quests::queue_accept_record(camp, *record, player);
            Some(screen)
        }
        // KIDNAP K9 (end)
        Click::Order { id, order } => {
            camp.set_prisoner_order(*id, *order);
            Some(screen)
        }
        Click::Response { id, response } => {
            camp.set_response(*id, *response);
            Some(screen)
        }
        Click::ColonyResponse(response) => {
            camp.set_default_response(*response);
            Some(screen)
        }
        Click::Draft { id, on } => {
            let _ = camp.draft(player, *id, *on, false);
            Some(screen)
        }
        Click::QueueFront { id, index } => {
            camp.queue_to_front(*id, *index);
            Some(screen)
        }
        Click::QueueRemove { id, index } => {
            camp.queue_remove(*id, *index);
            Some(screen)
        }
        Click::Outfit { id, preset } => {
            camp.set_outfit(*id, super::wardrobe::preset_name(*preset));
            Some(screen)
        }
        Click::MedicineRule { id } => {
            camp.cycle_medicine_rule(*id, right);
            Some(screen)
        }
        Click::PreventiveDoses => {
            camp.preventive_doses = !camp.preventive_doses;
            Some(screen)
        }
        Click::MedicineDefault { group } => {
            camp.cycle_medicine_default(*group, right);
            Some(screen)
        }
        Click::Loadout { id, act } => {
            camp.edit_loadout(*id, *act, right);
            Some(screen)
        }
        Click::Device { id } => {
            camp.cycle_gear(*id, right);
            Some(screen)
        }
        Click::UseDevice { id } => {
            camp.ask_gear(player, *id);
            Some(screen)
        }
        Click::GearSlot { .. } | Click::BatterySlot { .. } => Some(screen),
        Click::CargoDrop { .. } | Click::CorpseTake { .. } | Click::CorpseTakeAll { .. } => Some(screen),
        Click::Sew { kind, material } => {
            if right {
                camp.cancel_garment(*kind, *material, 1);
            } else {
                camp.order_garment(*kind, *material, 1);
            }
            Some(screen)
        }
        Click::Trade(act) => {
            let now = camp.rt.last_tick.unwrap_or(0);
            if camp.trade_act(act, right, now) && !matches!(act, super::traders::Act::Hire(_)) {
                // VILLAGES-V7: first Foundry trade grants "What a Deal!" (never Act::Hire).
                camp.rt.advancements.push(super::camp::VillageAdvancement::Trade);
            }
            Some(screen)
        }
        Click::Seller(_) => Some(screen),
        Click::Op(op) => super::operations::apply_click(camp, op, right, screen),
        Click::Animal(click) => super::animals::ui_tab::apply(camp, screen, click),
        Click::Ask(_) => Some(screen),
        Click::Caravan(click) => super::ui::caravan::apply(camp, player, screen, click, right),
        Click::Pvp(click) => super::ui::pvp::apply(camp, screen, click),
        Click::Comms(click) => super::ui::comms::apply(camp, player, screen, click, right),
        Click::Mob(click) => match click {
            super::mobs::MobClick::PackLoad { .. } | super::mobs::MobClick::PackUnload { .. } => super::mobs::ui_pack::apply(camp, screen, click),
            _ => super::mobs::ui_golems::apply(camp, screen, click),
        },
        // FACTIONS-EVO U1 (begin)
        Click::FactionGift { .. } => Some(screen),
        // FACTIONS-EVO U1 (end)
        Click::Infest(click) => super::infest::ui::apply(camp, screen, click),
        // KIDNAP K7b (begin)
        Click::Spy { record, use_goodwill } => {
            let _ = super::rumour::queue_spy(camp, *record, camp.owner, *use_goodwill);
            Some(screen)
        }
        // KIDNAP K7b (end)
        // W1-abandoned (handled by engine/screens.rs before run_click)
        Click::ReactivateCreate { .. } | Click::BuildSelect { .. } | Click::BuildDeconstruct | Click::ZoneRemoveMode | Click::ZoneRename => None,
    }
}

/// A request's hand-in (`right` false) or withdrawal (`right` true).
fn request_click(camp: &mut Camp, id: u32, right: bool) {
    let now = camp.rt.last_tick.unwrap_or(0);
    if !right && super::decor::is_decor(camp, id) {
        // A colonist's decor ask: left click orders it made, never "hands it in" (RM4).
        super::decor::order_from_click(camp, id, now);
        return;
    }
    let _ = if right { camp.modules.board.cancel(id, now).map(|_| ()) } else { camp.modules.board.fulfil(id, u32::MAX, now).map(|_| ()) };
}

/// The "Doing: ..." line of a colonist.
pub fn doing(c: &super::camp::Colonist) -> Line {
    let what = if c.status.is_empty() { line!("screen.foundry_settlements.nothing", "nothing") } else { c.status.clone() };
    line!("screen.foundry_settlements.doing", "Doing: %s", what)
}

/// An equipment slot's name.
pub(crate) fn slot_line(slot: Slot) -> Line {
    match slot {
        Slot::Head => line!("screen.foundry_settlements.slot_head", "Head"),
        Slot::Chest => line!("screen.foundry_settlements.slot_chest", "Chest"),
        Slot::Legs => line!("screen.foundry_settlements.slot_legs", "Legs"),
        Slot::Feet => line!("screen.foundry_settlements.slot_feet", "Feet"),
        Slot::MainHand => line!("screen.foundry_settlements.slot_main_hand", "Main hand"),
        Slot::OffHand => line!("screen.foundry_settlements.slot_off_hand", "Off hand"),
    }
}

/// Who asked, for lore.
pub(crate) fn asker(camp: &Camp, from: super::modules::RequestSource) -> Line {
    use super::modules::RequestSource;
    match from {
        RequestSource::Hut(wp) => match camp.workplaces.iter().find(|w| w.id == wp) {
            Some(w) => line!("screen.foundry_settlements.req_from_hut", "From %s (#%s)", Arg::Item(super::hall::hut_block(w.building_id())), w.id),
            None => line!("screen.foundry_settlements.req_from_gone", "From a hut that is gone"),
        },
        RequestSource::Station(pos) => super::icebox::station_line(pos),
        RequestSource::Colonist(id) => match camp.colonists.iter().find(|c| c.id == id) {
            Some(c) => line!("screen.foundry_settlements.req_from_colonist", "From %s", &c.name),
            None => line!("screen.foundry_settlements.req_from_gone_colonist", "From a colonist who left"),
        },
    }
}

/// Where a request stands: waiting, being brought by someone, delivered or withdrawn.
pub(crate) fn request_status(r: &super::modules::Request, camp: &Camp) -> Line {
    use super::modules::RequestStatus;
    match r.status {
        RequestStatus::Open => line!("screen.foundry_settlements.req_open", "Waiting for a hauler"),
        RequestStatus::Claimed(id) => match camp.colonists.iter().find(|c| c.id == id) {
            Some(c) => line!("screen.foundry_settlements.req_claimed", "%s is bringing it", &c.name),
            None => line!("screen.foundry_settlements.req_open", "Waiting for a hauler"),
        },
        RequestStatus::Fulfilled => line!("screen.foundry_settlements.req_done", "Delivered"),
        RequestStatus::Cancelled => line!("screen.foundry_settlements.req_cancelled", "Withdrawn"),
    }
}


/// Marks a hut-remove arming in `rt.cancel_armed` (work-order ids stay below it).
const HUT_KEY: u32 = 1 << 31;

/// Whether a click on this hut's Remove within the last 5 seconds already asked for confirmation.
pub(crate) fn remove_armed(camp: &Camp, wp: u32) -> bool {
    let now = camp.rt.last_tick.unwrap_or(0);
    matches!(camp.rt.cancel_armed, Some((a, t)) if a == HUT_KEY | wp && now <= t + super::work_orders_ui::CONFIRM_TICKS)
}

/// A builder hut's `builder_mode`: `auto` unless set to `manual`.
pub(crate) fn builder_mode(camp: &Camp, wp: u32) -> &str {
    // H2-research-tree: until BUILDER_MODE is researched a stored Manual counts as Automatic.
    if !super::research_effects::builder_mode(camp) {
        return "auto";
    }
    camp.modules.settings.get(&wp).and_then(|s| s.get("builder_mode")).map_or("auto", String::as_str)
}

/// Why a hut can't be upgraded now (`Ok` when it can): it is gone, already being worked on, at the
/// top level, or its building isn't researched yet.
pub fn hut_upgrade_gate(camp: &Camp, wp: u32) -> Result<(), Line> {
    let w = camp.workplaces.iter().find(|w| w.id == wp).ok_or_else(|| line!("error.foundry_settlements.no_such_workplace", "no such workplace"))?;
    if w.upgrading.is_some() {
        return Err(line!("error.foundry_settlements.already_upgrading", "already being upgraded"));
    }
    if w.tier >= super::blueprint::MAX_TIER {
        return Err(line!("error.foundry_settlements.highest_tier", "already at the highest tier"));
    }
    if super::quarry::is_quarry(w.building_id()) {
        return Err(super::quarry::no_upgrade());
    }
    if camp.orders.iter().any(|o| !o.done && !o.ghosts && o.origin == w.origin) {
        return Err(line!("error.foundry_settlements.already_ordered", "it already has an open order"));
    }
    super::modules::gate(camp, w.building_id(), w.tier + 1)
}

/// What a click needs from the player's rank in the colony (checked on the server for every click).
pub fn click_needs(click: &Click) -> Option<Action> {
    match click {
        Click::Nothing | Click::Many(_) | Click::Open(_) | Click::Close | Click::ResearchView { .. } | Click::ReadLetter { .. } | Click::ReactivateCreate { .. } | Click::Draft { .. } | Click::UseDevice { .. } | Click::Seller(_) => None,
        Click::PermToggle { .. } | Click::PermPlayer { .. } => Some(Action::EditPermissions),
        Click::Schedule(_) => Some(Action::ManageSchedules),
        Click::PreventiveDoses | Click::Tonic(_) => Some(Action::ManageDrugs),
        Click::Area(_) => Some(Action::ManageAreas),
        Click::CraftOrder { .. } | Click::CraftCancel { .. } | Click::CraftAnswer { .. } | Click::Sew { .. } | Click::Fabricate { .. } | Click::Bill(_) | Click::ButcherBill { .. } | Click::ButcherStockBill { .. } => Some(Action::ManageBills),
        Click::ResearchStart(_) | Click::ResearchCancel(_) | Click::ResearchQueue(_) | Click::ResearchUnqueue(_) => Some(super::research_tree::RIGHT),
        Click::CargoDrop { .. } | Click::CorpseTake { .. } | Click::CorpseTakeAll { .. } => Some(Action::TossItem),
        Click::Comms(click) => Some(click.needs()),
        _ => Some(Action::ManageHuts),
    }
}

/// Whether `player`'s rank in the colony is enough for `click`. The comms right is enough to trade with an
/// sky-merchant over a powered console.
pub fn may_click(camp: &Camp, player: u128, click: &Click) -> bool {
    use super::traders::Act;
    let by_radio = matches!(click, Click::Trade(act) if !matches!(act, Act::Hire(_))) && camp.airship_overhead() && camp.airship_reachable();
    click_needs(click).is_none_or(|need| camp.can(player, need)) || by_radio && camp.can(player, Action::UseComms)
}

pub fn set_revival_mark(camp: &mut Camp, player: u128, corpse: u32, pos: super::Pos, mark: bool, world: &dyn super::World) -> bool {
    if !camp.admits(player) || !camp.can(player, Action::ManageHuts) {
        return false;
    }
    if !camp.can_revive_corpse(corpse).is_ok_and(|(body, _)| body.placed && body.pos == pos)
        || world.block(pos).id() != Some(super::corpses::BLOCK)
    {
        return false;
    }
    if mark {
        if camp.revival_marks.contains(&corpse) || camp.stock(world, super::revival::SERUM_ITEM) == 0 {
            return false;
        }
        camp.mark_for_revival(corpse, world)
    } else {
        camp.unmark_revival(corpse);
        true
    }
}
