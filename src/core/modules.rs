//! Hut functions (H2): MineColonies' per-hut modules, as plain data.
//!
//! * **Settings** - what a hut does: recipes on or off, which fish or crop, breed or not, patrol or hold.
//! * **Hiring** - who works there: assign and unassign colonists, the room a level gives, auto-hire.
//! * **Requests** - [`RequestBoard`]: a hut that lacks an input raises a [`Request`]; haulers claim and
//!   deliver it, or the player hands it in. Colonists raise them too (RM4's decor requests reuse the
//!   board: [`RequestBoard::raise`], [`RequestBoard::fulfil`], [`RequestBoard::list`]).
//! * **Research unlocks** - forwarders to `research_tree` / `research_effects` (H2-research-tree): the
//!   tree gates huts through its unlock effects.
//!
//! Everything is pure data over [`Camp`]; the camp's tick calls [`tick`], the screens call the rest.

use super::camp::Camp;
use super::{ColonistId, Counts, Line, Work, blueprint, building, short};
use crate::line;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

// ---------------------------------------------------------------------------------------------
// Requests
// ---------------------------------------------------------------------------------------------

/// Who is asking.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum RequestSource {
    /// A workplace (by its id) that lacks an input.
    Hut(u32),
    /// A colonist who wants something.
    Colonist(ColonistId),
    /// A station block of the camp (an ice box at this position) that lacks something (TS3).
    Station(super::Pos),
}

/// What kind of thing is asked for (picks the icon; the board treats all alike).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum RequestKind {
    /// A material or product a hut works with.
    Item,
    /// A tool a worker needs.
    Tool,
    /// Food.
    Food,
    /// Something for a room: a sculpture, plant pot, carpet, better bed (RM4).
    Decor,
}

impl RequestKind {
    pub fn name(self) -> &'static str {
        match self {
            RequestKind::Item => "item",
            RequestKind::Tool => "tool",
            RequestKind::Food => "food",
            RequestKind::Decor => "decor",
        }
    }
}

/// How far a request has come.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum RequestStatus {
    /// Waiting for someone to bring it.
    Open,
    /// A hauler is on the way.
    Claimed(ColonistId),
    /// Delivered (by a hauler or by hand).
    Fulfilled,
    /// Withdrawn by the player or the asker.
    Cancelled,
}

impl RequestStatus {
    /// Still needs something done.
    pub fn is_open(self) -> bool {
        matches!(self, RequestStatus::Open | RequestStatus::Claimed(_))
    }
}

/// Why it is asked for. Stored as data so the saved board translates with the player's language.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Reason {
    /// The hut ran out of an input.
    Lacks,
    /// A colonist wants something nicer (`what`: "a sculpture", "a better bed", ...), untranslated.
    Wants(String),
    /// Free text.
    Note(String),
}

impl Reason {
    pub fn line(&self) -> Line {
        match self {
            Reason::Lacks => line!("screen.foundry_settlements.req_reason_lacks", "The hut has run out"),
            Reason::Wants(what) => line!("screen.foundry_settlements.req_reason_wants", "Wants %s", what),
            Reason::Note(t) => Line::lit(t.clone()),
        }
    }
}

/// One request.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Request {
    pub id: u32,
    pub from: RequestSource,
    pub kind: RequestKind,
    /// The item id (`minecraft:wheat`), or for decor the kind of decoration (`sculpture`).
    pub item: String,
    /// How many are still missing.
    pub qty: u32,
    pub status: RequestStatus,
    pub reason: Reason,
    pub raised: u64,
    /// When it was fulfilled or cancelled.
    #[serde(default)]
    pub closed: u64,
}

/// What a delivery did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Delivery {
    /// This many are still missing.
    Partial(u32),
    /// The request is done.
    Done,
}

/// Why a board call failed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RequestError {
    /// No such request.
    Unknown,
    /// It is already fulfilled or cancelled.
    Closed,
    /// A delivery of nothing.
    Nothing,
}

/// What [`RequestBoard::list`] returns.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scope {
    /// Requests still open or claimed.
    Open,
    /// Everything kept, closed ones too.
    All,
    /// The open requests of one asker.
    From(RequestSource),
    /// The open requests of one kind.
    Kind(RequestKind),
}

/// Closed requests are kept this long (ticks) for the colony screen's history, then dropped.
pub const KEEP_CLOSED: u64 = 24_000;
/// A hut doesn't re-raise a request the player just fulfilled by hand for this long.
pub const SNOOZE: u64 = 2_400;
/// The most requests the board keeps open at once.
pub const MAX_OPEN: usize = 200;

/// The colony's requests.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct RequestBoard {
    next: u32,
    items: Vec<Request>,
}

impl RequestBoard {
    /// The requests' clocks, for a settlement whose time stood still.
    pub(super) fn stamps(&mut self) -> impl Iterator<Item = &mut u64> {
        self.items.iter_mut().flat_map(|r| [&mut r.raised, &mut r.closed])
    }

    /// Raises a request and returns its id. The same asker asking again for the same item (and kind)
    /// updates the open request's count instead of adding a second. At [`MAX_OPEN`] open requests a
    /// new one is refused (`None`).
    pub fn raise(&mut self, from: RequestSource, kind: RequestKind, item: &str, qty: u32, reason: Reason, now: u64) -> Option<u32> {
        let qty = qty.max(1);
        if let Some(r) = self.items.iter_mut().find(|r| r.status.is_open() && r.from == from && r.kind == kind && r.item == item) {
            r.qty = qty;
            r.reason = reason;
            return Some(r.id);
        }
        if self.items.iter().filter(|r| r.status.is_open()).count() >= MAX_OPEN {
            return None;
        }
        self.next += 1;
        self.items.push(Request { id: self.next, from, kind, item: item.to_owned(), qty, status: RequestStatus::Open, reason, raised: now, closed: 0 });
        Some(self.next)
    }

    /// Delivers `qty` of a request (a hauler's drop-off, or the player's hand-in; `u32::MAX` = all of it).
    pub fn fulfil(&mut self, id: u32, qty: u32, now: u64) -> Result<Delivery, RequestError> {
        if qty == 0 {
            return Err(RequestError::Nothing);
        }
        let r = self.items.iter_mut().find(|r| r.id == id).ok_or(RequestError::Unknown)?;
        if !r.status.is_open() {
            return Err(RequestError::Closed);
        }
        if qty >= r.qty {
            r.qty = 0;
            r.status = RequestStatus::Fulfilled;
            r.closed = now;
            return Ok(Delivery::Done);
        }
        r.qty -= qty;
        r.status = RequestStatus::Open;
        Ok(Delivery::Partial(r.qty))
    }

    /// Withdraws a request.
    pub fn cancel(&mut self, id: u32, now: u64) -> Result<(), RequestError> {
        let r = self.items.iter_mut().find(|r| r.id == id).ok_or(RequestError::Unknown)?;
        if !r.status.is_open() {
            return Err(RequestError::Closed);
        }
        r.status = RequestStatus::Cancelled;
        r.closed = now;
        Ok(())
    }

    /// The requests in `scope`, oldest first.
    pub fn list(&self, scope: Scope) -> Vec<&Request> {
        self.items
            .iter()
            .filter(|r| match scope {
                Scope::All => true,
                Scope::Open => r.status.is_open(),
                Scope::From(s) => r.status.is_open() && r.from == s,
                Scope::Kind(k) => r.status.is_open() && r.kind == k,
            })
            .collect()
    }

    pub fn get(&self, id: u32) -> Option<&Request> {
        self.items.iter().find(|r| r.id == id)
    }

    /// How many are open.
    pub fn open_count(&self) -> usize {
        self.items.iter().filter(|r| r.status.is_open()).count()
    }

    /// A hauler takes the oldest open request nobody has claimed (one that `fits` its load).
    pub fn claim(&mut self, hauler: ColonistId, fits: impl Fn(&Request) -> bool) -> Option<u32> {
        let r = self.items.iter_mut().find(|r| r.status == RequestStatus::Open && fits(r))?;
        r.status = RequestStatus::Claimed(hauler);
        Some(r.id)
    }

    /// A hauler gave up (died, fired, was reassigned): its claims open again.
    pub fn release(&mut self, hauler: ColonistId) {
        for r in &mut self.items {
            if r.status == RequestStatus::Claimed(hauler) {
                r.status = RequestStatus::Open;
            }
        }
    }

    /// Whether a request of this asker for this item was closed within [`SNOOZE`] ticks.
    pub fn snoozed(&self, from: RequestSource, item: &str, now: u64) -> bool {
        self.items.iter().any(|r| r.from == from && r.item == item && !r.status.is_open() && now < r.closed + SNOOZE)
    }

    /// Drops what an asker no longer is: requests of a workplace that is gone, or of a colonist who left.
    pub fn forget(&mut self, keep: impl Fn(RequestSource) -> bool) {
        self.items.retain(|r| keep(r.from));
    }

    /// Drops closed requests older than [`KEEP_CLOSED`].
    pub fn prune(&mut self, now: u64) {
        self.items.retain(|r| r.status.is_open() || now < r.closed + KEEP_CLOSED);
    }
}

/// What a workplace works with: (building id, item, count per level, kind). A hut missing one of its
/// inputs raises a request for the shortfall.
pub const NEEDS: &[(&str, &str, u32, RequestKind)] = &[
    ("cook", "minecraft:wheat", 4, RequestKind::Food),
    ("baker", "minecraft:wheat", 8, RequestKind::Food),
    ("kitchen", "minecraft:potato", 4, RequestKind::Food),
    ("smith", "minecraft:iron_ingot", 4, RequestKind::Item),
    ("smith", "minecraft:coal", 4, RequestKind::Item),
    ("craft", "minecraft:oak_log", 8, RequestKind::Item),
    ("crusher", "minecraft:cobblestone", 16, RequestKind::Item),
    ("sifter", "minecraft:gravel", 16, RequestKind::Item),
    ("smeltery", "minecraft:raw_iron", 8, RequestKind::Item),
    ("stonesmeltery", "minecraft:cobblestone", 16, RequestKind::Item),
    ("glassblower", "minecraft:sand", 16, RequestKind::Item),
    ("fletcher", "minecraft:stick", 16, RequestKind::Item),
    ("tailor", "minecraft:white_wool", 4, RequestKind::Item),
    ("research", "minecraft:paper", 2, RequestKind::Item),
    ("university", "minecraft:paper", 4, RequestKind::Item),
    ("farm", "minecraft:wheat_seeds", 8, RequestKind::Item),
    ("fish", "minecraft:fishing_rod", 1, RequestKind::Tool),
];

/// What `wp`'s hut asks for now, given the stock: (item, kind, shortfall). Empty while the hut is off,
/// being upgraded or has no recipes switched on.
pub fn hut_needs(camp: &Camp, wp: u32, have: &Counts) -> Vec<(&'static str, RequestKind, u32)> {
    let Some(w) = camp.workplaces.iter().find(|w| w.id == wp) else { return Vec::new() };
    if w.upgrading.is_some() || !enabled(camp, wp) || !recipes_on(camp, wp) {
        return Vec::new();
    }
    NEEDS
        .iter()
        .filter(|(b, ..)| *b == w.building_id())
        .filter_map(|(_, item, per, kind)| {
            // A tool is asked for once per hut, not per level (F57).
            let want = if *kind == RequestKind::Tool { *per } else { per * u32::from(w.tier.max(1)) };
            let got = have.get(*item).copied().unwrap_or(0);
            (got < want).then_some((*item, *kind, want - got))
        })
        .collect()
}

/// Brings the hut requests up to date with the stock: a lacking hut raises, a stocked one withdraws.
/// Requests of huts that no longer exist are dropped. Returns how many were raised.
pub fn sync_requests(camp: &mut Camp, have: &Counts, now: u64) -> usize {
    let ids: Vec<u32> = camp.workplaces.iter().map(|w| w.id).collect();
    let mut raised = 0;
    for wp in &ids {
        let needs = hut_needs(camp, *wp, have);
        let from = RequestSource::Hut(*wp);
        let open: Vec<(u32, String)> = camp.modules.board.list(Scope::From(from)).iter().map(|r| (r.id, r.item.clone())).collect();
        for (id, item) in open {
            if !needs.iter().any(|n| n.0 == item) {
                let _ = camp.modules.board.cancel(id, now);
            }
        }
        for (item, kind, short) in needs {
            if camp.modules.board.snoozed(from, item, now) {
                continue;
            }
            let before = camp.modules.board.open_count();
            if camp.modules.board.raise(from, kind, item, short, Reason::Lacks, now).is_some() && camp.modules.board.open_count() > before {
                raised += 1;
            }
        }
    }
    let alive = |s: RequestSource| match s {
        RequestSource::Hut(w) => ids.contains(&w),
        RequestSource::Colonist(_) | RequestSource::Station(_) => true,
    };
    camp.modules.board.forget(alive);
    camp.modules.board.prune(now);
    raised
}

// ---------------------------------------------------------------------------------------------
// Settings
// ---------------------------------------------------------------------------------------------

/// One setting a hut offers: a key, its title and the values it cycles through (the first is the default).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SettingDef {
    pub key: &'static str,
    pub title_key: &'static str,
    pub title: &'static str,
    pub options: &'static [&'static str],
}

const ON_OFF: &[&str] = &["on", "off"];

const S_ENABLED: SettingDef = SettingDef { key: "enabled", title_key: "screen.foundry_settlements.set_enabled", title: "Working", options: ON_OFF };
const S_RECIPES: SettingDef = SettingDef { key: "recipes", title_key: "screen.foundry_settlements.set_recipes", title: "Crafting recipes", options: ON_OFF };
const S_RECIPE_MODE: SettingDef = SettingDef { key: "recipe_mode", title_key: "screen.foundry_settlements.set_recipe_mode", title: "Recipe choice", options: &["priority", "max_stock"] };
const S_HIRING: SettingDef = SettingDef { key: "hiring", title_key: "screen.foundry_settlements.set_hiring", title: "Hiring", options: &["manual", "auto"] };
const S_CATCH: SettingDef = SettingDef { key: "catch", title_key: "screen.foundry_settlements.set_catch", title: "Catch", options: &["any", "cod", "salmon", "tropical_fish", "pufferfish"] };
const S_CROP: SettingDef = SettingDef { key: "crop", title_key: "screen.foundry_settlements.set_crop", title: "Crop", options: &["any", "wheat", "carrots", "potatoes", "beetroots"] };
const S_BREED: SettingDef = SettingDef { key: "breed", title_key: "screen.foundry_settlements.set_breed", title: "Breeding", options: ON_OFF };
const S_STANCE: SettingDef = SettingDef { key: "stance", title_key: "screen.foundry_settlements.set_stance", title: "Guard stance", options: &["patrol", "hold"] };
const S_HARVEST: SettingDef = SettingDef { key: "harvest", title_key: "screen.foundry_settlements.set_harvest", title: "Harvest", options: &["both", "comb", "honey"] };

/// The settings a building offers. Every workplace can be switched off and set to hire by itself;
/// the rest depend on what the building does.
pub fn defs(building_id: &str) -> Vec<SettingDef> {
    let Some(work) = building::work_of(building_id) else { return Vec::new() };
    let mut out = vec![S_ENABLED, S_HIRING];
    match work {
        Work::Cook | Work::Craft | Work::Smith | Work::Tailor | Work::Art => {
            out.push(S_RECIPES);
            out.push(S_RECIPE_MODE);
        }
        Work::Fish => out.push(S_CATCH),
        Work::Farm => out.push(S_CROP),
        Work::Ranch => {
            out.push(S_BREED);
            if building_id == "beekeeper" {
                out.push(S_HARVEST);
            }
        }
        Work::Guard => out.push(S_STANCE),
        _ => {}
    }
    out
}

/// A hut's chosen settings (only the ones changed from the default).
pub type HutSettings = BTreeMap<String, String>;

/// The value of `key` for workplace `wp`: the chosen one, else the default (`""` for no such setting).
pub fn get<'a>(camp: &'a Camp, wp: u32, key: &str) -> &'a str {
    if let Some(v) = camp.modules.settings.get(&wp).and_then(|s| s.get(key)) {
        return v;
    }
    camp.workplaces
        .iter()
        .find(|w| w.id == wp)
        .and_then(|w| defs(w.building_id()).into_iter().find(|d| d.key == key))
        .map_or("", |d| d.options[0])
}

/// Sets `key` of workplace `wp` to `value` (one of the setting's options). `recipe_mode` only changes
/// once the RECIPE_MODE research is done (MineColonies shows it greyed out until then).
pub fn set(camp: &mut Camp, wp: u32, key: &str, value: &str) -> Result<(), Line> {
    if key == "recipe_mode" && !super::research_effects::recipe_mode(camp) {
        return Err(line!("error.foundry_settlements.needs_research", "the %s needs the %s research", "recipe choice", "Warehouse Master"));
    }
    let w = camp.workplaces.iter().find(|w| w.id == wp).ok_or_else(|| line!("error.foundry_settlements.no_such_workplace", "no such workplace"))?;
    let def = defs(w.building_id()).into_iter().find(|d| d.key == key).ok_or_else(|| line!("error.foundry_settlements.no_such_setting", "this hut has no setting %s", key))?;
    let option = def.options.iter().find(|o| **o == value).ok_or_else(|| line!("error.foundry_settlements.bad_setting_value", "%s can't be %s", key, value))?;
    let entry = camp.modules.settings.entry(wp).or_default();
    if *option == def.options[0] {
        entry.remove(key);
    } else {
        entry.insert(key.to_owned(), (*option).to_owned());
    }
    if entry.is_empty() {
        camp.modules.settings.remove(&wp);
    }
    Ok(())
}

/// Steps a setting to its next (or, `back`, previous) value; returns the new one.
pub fn cycle(camp: &mut Camp, wp: u32, key: &str, back: bool) -> Result<String, Line> {
    let w = camp.workplaces.iter().find(|w| w.id == wp).ok_or_else(|| line!("error.foundry_settlements.no_such_workplace", "no such workplace"))?;
    let def = defs(w.building_id()).into_iter().find(|d| d.key == key).ok_or_else(|| line!("error.foundry_settlements.no_such_setting", "this hut has no setting %s", key))?;
    let n = def.options.len();
    let now = def.options.iter().position(|o| *o == get(camp, wp, key)).unwrap_or(0);
    let next = def.options[if back { (now + n - 1) % n } else { (now + 1) % n }];
    set(camp, wp, key, next)?;
    Ok(next.to_owned())
}

/// Whether the hut works at all (a switched-off hut takes no jobs and raises no requests).
pub fn enabled(camp: &Camp, wp: u32) -> bool {
    get(camp, wp, "enabled") != "off"
}

/// Whether the hut's crafting recipes are on (always true for a hut without that setting).
pub fn recipes_on(camp: &Camp, wp: u32) -> bool {
    get(camp, wp, "recipes") != "off"
}

/// Whether crafters pick the recipe whose ingredients the stock holds most of: the RECIPE_MODE research
/// is done and some crafting hut is set to `max_stock` (MineColonies' `AbstractCraftingBuildingModule`).
pub fn recipe_by_stock(camp: &Camp) -> bool {
    super::research_effects::recipe_mode(camp) && camp.modules.settings.values().any(|s| s.get("recipe_mode").is_some_and(|v| v == "max_stock"))
}

/// The item a fisherman or farmer is told to go for (`None`: any). `cod` -> `minecraft:cod`.
pub fn chosen_item(camp: &Camp, wp: u32) -> Option<String> {
    let v = ["catch", "crop"].into_iter().map(|k| get(camp, wp, k)).find(|v| !v.is_empty() && *v != "any")?;
    Some(format!("minecraft:{v}"))
}

/// A setting's value as a lore line (`on` -> "On", a fish -> its name).
pub fn value_line(value: &str) -> Line {
    match value {
        "on" => line!("screen.foundry_settlements.val_on", "On"),
        "off" => line!("screen.foundry_settlements.val_off", "Off"),
        "any" => line!("screen.foundry_settlements.val_any", "Any"),
        "manual" => line!("screen.foundry_settlements.val_manual", "Manual"),
        "auto" => line!("screen.foundry_settlements.val_auto", "Automatic"),
        "patrol" => line!("screen.foundry_settlements.val_patrol", "Patrol"),
        "hold" => line!("screen.foundry_settlements.val_hold", "Hold position"),
        "priority" => line!("screen.foundry_settlements.val_priority", "Priority"),
        "max_stock" => line!("screen.foundry_settlements.val_max_stock", "Most in stock"),
        "comb" => line!("screen.foundry_settlements.val_comb", "Comb"),
        "honey" => line!("screen.foundry_settlements.val_honey", "Honey"),
        "both" => line!("screen.foundry_settlements.val_both", "Both"),
        other => Line::lit(other.replace('_', " ")),
    }
}

// ---------------------------------------------------------------------------------------------
// Hiring
// ---------------------------------------------------------------------------------------------

/// How many colonists a hut of `building_id` at `level` employs: the blueprint's room, except for the
/// buildings that differ (a warehouse is one clerk per level at most, the tavern and graveyard have one).
pub fn max_workers(building_id: &str, level: u8) -> usize {
    let room = blueprint::workers(level);
    match building::canonical(building_id).as_deref() {
        Some("tavern") => 0,
        Some("graveyard") | Some("netherworker") => 1.min(room),
        Some("warehouse") => (level as usize).clamp(1, room),
        _ => room,
    }
}

/// Assigns a colonist to a hut. Refused when the hut is full, the colonist is a prisoner, or the hut is
/// off.
pub fn assign(camp: &mut Camp, wp: u32, colonist: ColonistId) -> Result<(), Line> {
    let w = camp.workplaces.iter().find(|w| w.id == wp).ok_or_else(|| line!("error.foundry_settlements.no_such_workplace", "no such workplace"))?;
    let room = max_workers(w.building_id(), w.tier);
    let staff = camp.colonists.iter().filter(|c| c.workplace == Some(wp) && c.id != colonist).count();
    if staff >= room {
        return Err(line!("error.foundry_settlements.hut_full", "the hut has room for %s workers", room));
    }
    if camp.colonists.iter().any(|c| c.id == colonist && c.prisoner.is_some()) {
        return Err(line!("error.foundry_settlements.hire_prisoner", "a prisoner can't work"));
    }
    camp.hire_at(colonist, wp)
}

/// Takes a colonist off their hut.
pub fn unassign(camp: &mut Camp, colonist: ColonistId) -> bool {
    camp.modules.board.release(colonist);
    camp.fire(colonist)
}

/// Fills the room of every hut set to hire by itself with the best free colonists; returns the hires.
pub fn auto_hire(camp: &mut Camp) -> Vec<(u32, ColonistId)> {
    let mut hired = Vec::new();
    let huts: Vec<(u32, Work, u8, String)> = camp.workplaces.iter().map(|w| (w.id, w.work, w.tier, w.building_id().to_owned())).collect();
    for (wp, work, tier, building) in huts {
        if get(camp, wp, "hiring") != "auto" || !enabled(camp, wp) {
            continue;
        }
        loop {
            let staff = camp.colonists.iter().filter(|c| c.workplace == Some(wp)).count();
            if staff >= max_workers(&building, tier) {
                break;
            }
            let best = camp.colonists.iter().filter(|c| c.hired.is_none() && c.prisoner.is_none()).max_by_key(|c| (c.skill(work), std::cmp::Reverse(c.id.0))).map(|c| c.id);
            let Some(id) = best else { break };
            if assign(camp, wp, id).is_err() {
                break;
            }
            hired.push((wp, id));
        }
    }
    hired
}

// ---------------------------------------------------------------------------------------------
// Research unlocks (forwarders: the tree is `research_tree`, its effects `research_effects`)
// ---------------------------------------------------------------------------------------------

/// Whether a research hut stands with a researcher at work.
pub fn has_university(camp: &Camp) -> bool {
    super::research_tree::has_university(camp)
}

/// Why a topic (a node id, its last segment or an old topic's name) can't be started now (`None`: it can,
/// or it is done).
pub fn study_blocked(camp: &Camp, topic: &str) -> Option<Line> {
    let node = super::research_tree::find(topic)?;
    if camp.research.done.contains(&node.id) {
        return None;
    }
    super::research_tree::blocked(camp, node)
}

/// Whether the topic can be started now.
pub fn can_study(camp: &Camp, topic: &str) -> bool {
    super::research_tree::find(topic).is_some_and(|n| !camp.research.done.contains(&n.id) && super::research_tree::blocked(camp, n).is_none())
}

/// Whether anything is being researched (the session earns progress only then).
pub fn steer(camp: &mut Camp) -> bool {
    !camp.research.active.is_empty()
}

/// Progress units a study session earns: the colonist's base plus the university's level.
pub fn study_gain(camp: &Camp, base: u32) -> u32 {
    let uni = camp.workplaces.iter().filter(|w| w.building_id() == "university").map(|w| u32::from(w.tier)).max().unwrap_or(0);
    base + uni
}

/// Whether `building_id` at `level` may be built or upgraded to; the refusal names the research.
pub fn gate(camp: &Camp, building_id: &str, level: u8) -> Result<(), Line> {
    let _ = level;
    super::research_effects::hut_gate(camp, building_id)
}

/// The buildings a researched node opens, for the research page.
pub fn opened_by(topic: &str) -> Vec<String> {
    let Some(node) = super::research_tree::find(topic) else { return Vec::new() };
    let t = super::research_tree::tree();
    node.effects.iter().filter_map(|e| t.effect(&e.id)?.unlocks.as_deref().and_then(building::canonical)).map(|b| building::title(&b)).collect()
}

// ---------------------------------------------------------------------------------------------
// The camp's state and tick
// ---------------------------------------------------------------------------------------------

/// What the modules keep in a camp (saved with it).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Modules {
    pub board: RequestBoard,
    /// Per workplace id: the settings changed from their defaults.
    pub settings: BTreeMap<u32, HutSettings>,
    /// RM4: the colonists' decor asks.
    #[serde(default)]
    pub decor: super::decor::DecorBook,
}

/// How often (ticks) the camp refreshes its hut requests and auto-hires.
pub const EVERY: u64 = 100;

/// The camp's periodic upkeep of the modules: refresh the hut requests against the stockpiles and fill
/// auto-hire huts. Called from the camp's tick.
pub fn tick(camp: &mut Camp, w: &dyn super::World, now: u64) {
    super::decor::tick(camp, w, now);
    let mut have = Counts::new();
    for &p in &camp.rt.stockpiles {
        for (k, v) in w.container(p).unwrap_or_default() {
            *have.entry(k).or_default() += v;
        }
    }
    camp.add_network(&mut have);
    if camp.rt.stockpiles.is_empty() && camp.rt.net.ready.is_empty() {
        // No stockpile yet: nothing to ask haulers to fill.
        return;
    }
    sync_requests(camp, &have, now);
    auto_hire(camp);
}

/// An item's display name.
pub fn item_name(item: &str) -> String {
    short(item).replace('_', " ")
}

/// `EntityType.getDescriptionId`, for a vanilla or mod kind.
pub fn entity_key(kind: &str) -> String {
    let (namespace, path) = kind.split_once(':').unwrap_or(("minecraft", kind));
    format!("entity.{namespace}.{}", path.replace('/', "."))
}

/// The translation keys an item's name may sit under, in the order to try them: blocks have no `item.` key.
pub fn item_keys(item: &str) -> [String; 2] {
    let (namespace, path) = item.split_once(':').unwrap_or(("minecraft", item));
    let path = path.replace('/', ".");
    [format!("item.{namespace}.{path}"), format!("block.{namespace}.{path}")]
}

/// Foundry's own research topics' names, for tests and pages.
pub fn topics() -> impl Iterator<Item = &'static str> {
    super::research_tree::FOUNDRY_NODES.iter().map(|n| n.name)
}
