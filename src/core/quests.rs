//! QUESTS (#913, #914): the settlement's quest board. Neighbours ask for help on the settlement's own
//! staggered pass; the owner or an officer accepts or declines; finishing pays one of the offered rewards.
//!
//! Captive quests (`captive_quests.rs`) keep their own records and share the cap [`Cap::Quests`].

use super::camp::Camp;
use super::caravan::{self, CaravanDraft, Purpose};
use super::factions::{FactionKind, Why};
use super::kidnap::faction_title;
use super::line::Arg;
use super::peace_talks::{self, Invitation, Outcome};
use super::people::EventKind;
use super::permissions::Action;
use super::prison_camp::BUILD_RADIUS;
use super::quest_sites::{self as sites, Elsewhere, Ground, Look, Site};
use super::recreation::roll;
use super::scheduler::Cap;
use super::storyteller::POINTS_PER_RAIDER;
use super::thoughts::{DEFAULT_MULT, ThoughtDef};
use super::timing::{MC_DAY, Span};
use super::traders::{self, SILVER};
use super::{ColonistId, Line, Pos, WORKS, Work, World, events, raids};
use crate::line;
use serde::{Deserialize, Serialize};

/// Between two offers.
pub const OFFER_GAP: Span = Span::days(15, 30);
/// How long an offer waits for an answer, and how long an accepted quest runs.
pub const ANSWER: Span = Span::days(20, 40);
pub const RUN: Span = Span::days(30, 60);
pub const TRADE_RUN: Span = Span::days(40, 60);
/// A mast burns out by itself after this.
pub const MAST_RUN: Span = Span::days(20, 60);
/// A reward nobody chose by then is the first one.
pub const CHOOSE: u64 = 6 * MC_DAY;
pub const MAX_OFFERS: usize = 3;
pub const FAIL_GOODWILL: f32 = -5.0;
pub const MAST_COLD: f32 = -14.0;
pub const MAST_HEAT: f32 = 14.0;
/// Blocks within which the settlement's people have reached a place.
const REACHED: f64 = 24.0;
/// Blocks a courier travels to the asker.
const COURIER_DISTANCE: i32 = 600;
const COURIER_LOAD: f32 = 30.0;

pub const MAST_DREAD: ThoughtDef = ThoughtDef {
    key: "mast_dread",
    lang: "thought.foundry_settlements.mast_dread",
    en: "A distant mast fills the mind with dread",
    raw: -8,
    span: MC_DAY / 4,
    stack_limit: 1,
    stack_mult: DEFAULT_MULT,
    nullified_by: &[],
};

/// What a neighbour may ask for: item and the most of it.
const GOODS: &[(&str, u32)] = &[
    ("minecraft:bread", 32),
    ("minecraft:wheat", 48),
    ("minecraft:iron_ingot", 20),
    ("minecraft:leather", 16),
    ("minecraft:white_wool", 24),
    ("minecraft:oak_log", 28),
    ("minecraft:copper_ingot", 24),
];
const ORES: &[&str] = &["minecraft:iron_ore", "minecraft:gold_ore", "minecraft:copper_ore", "minecraft:coal_ore", "minecraft:lapis_ore"];
const STASHES: &[(&str, u32)] = &[("minecraft:iron_ingot", 12), ("minecraft:bread", 20), ("minecraft:gold_ingot", 6), ("minecraft:gunpowder", 12), ("minecraft:leather", 14)];
/// Rare rewards and their worth in silver.
const RARE: &[(&str, u32)] = &[("minecraft:diamond", 100), ("foundry_settlements:medicine", 40), ("foundry_settlements:plasteel", 60), ("minecraft:golden_apple", 150)];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Curse {
    Cold,
    Heat,
    Dread,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Kind {
    /// Goods under guard: drive the guards off and reach them.
    Stash { foe: u8 },
    /// A bandit camp: beat every guard.
    Outpost { foe: u8 },
    /// Send a negotiator by caravan.
    PeaceTalks,
    /// Send `count` of `item` with a courier.
    Trade { item: String, count: u32 },
    /// Someone flees to the settlement with raiders behind them: get them to safety.
    Refugee { guest: Option<u128> },
    /// A mast that spoils the settlement's weather or mood until its core is broken.
    Mast { curse: Curse, foe: u8 },
    /// An ore outcrop: mine it out.
    Vein { ore: String },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Type {
    Stash,
    Outpost,
    PeaceTalks,
    Trade,
    Refugee,
    Mast,
    Vein,
}

impl Type {
    pub const ALL: [Type; 7] = [Type::Stash, Type::Outpost, Type::PeaceTalks, Type::Trade, Type::Refugee, Type::Mast, Type::Vein];

    pub fn key(self) -> &'static str {
        match self {
            Type::Stash => "stash",
            Type::Outpost => "outpost",
            Type::PeaceTalks => "peace_talks",
            Type::Trade => "trade",
            Type::Refugee => "refugee",
            Type::Mast => "mast",
            Type::Vein => "vein",
        }
    }

    pub fn parse(s: &str) -> Option<Type> {
        Type::ALL.into_iter().find(|t| t.key() == s)
    }

    fn has_site(self) -> bool {
        matches!(self, Type::Stash | Type::Outpost | Type::Mast | Type::Vein)
    }

    fn has_foes(self) -> bool {
        matches!(self, Type::Stash | Type::Outpost | Type::Refugee | Type::Mast)
    }
}

impl Kind {
    pub fn of(&self) -> Type {
        match self {
            Kind::Stash { .. } => Type::Stash,
            Kind::Outpost { .. } => Type::Outpost,
            Kind::PeaceTalks => Type::PeaceTalks,
            Kind::Trade { .. } => Type::Trade,
            Kind::Refugee { .. } => Type::Refugee,
            Kind::Mast { .. } => Type::Mast,
            Kind::Vein { .. } => Type::Vein,
        }
    }

    pub fn title(&self) -> Line {
        match self {
            Kind::Stash { .. } => line!("ui.foundry_settlements.quest_name_stash", "Guarded stash"),
            Kind::Outpost { .. } => line!("ui.foundry_settlements.quest_name_outpost", "Bandit outpost"),
            Kind::PeaceTalks => line!("ui.foundry_settlements.quest_name_peace", "Call for peace talks"),
            Kind::Trade { .. } => line!("ui.foundry_settlements.quest_name_trade", "Goods wanted"),
            Kind::Refugee { .. } => line!("ui.foundry_settlements.quest_name_refugee", "Refugee in flight"),
            Kind::Mast { curse: Curse::Cold, .. } => line!("ui.foundry_settlements.quest_name_mast_cold", "Frost mast"),
            Kind::Mast { curse: Curse::Heat, .. } => line!("ui.foundry_settlements.quest_name_mast_heat", "Heat mast"),
            Kind::Mast { curse: Curse::Dread, .. } => line!("ui.foundry_settlements.quest_name_mast_dread", "Dread mast"),
            Kind::Vein { .. } => line!("ui.foundry_settlements.quest_name_vein", "Rich vein"),
        }
    }

    pub fn task(&self) -> Line {
        match self {
            Kind::Stash { .. } => line!("ui.foundry_settlements.quest_task_stash", "Drive the guards off and reach the goods."),
            Kind::Outpost { .. } => line!("ui.foundry_settlements.quest_task_outpost", "Beat every bandit at the camp."),
            Kind::PeaceTalks => line!("ui.foundry_settlements.quest_task_peace", "Send a good talker; the talks must go well."),
            Kind::Trade { item, count } => line!("ui.foundry_settlements.quest_task_trade", "Send a courier with %s × %s.", *count, item_name(item)),
            Kind::Refugee { .. } => line!("ui.foundry_settlements.quest_task_refugee", "Shelter them from the raiders on their heels."),
            Kind::Mast { curse: Curse::Cold, .. } => line!("ui.foundry_settlements.quest_task_mast_cold", "It chills the settlement until its lodestone core is broken."),
            Kind::Mast { curse: Curse::Heat, .. } => line!("ui.foundry_settlements.quest_task_mast_heat", "It scorches the settlement until its lodestone core is broken."),
            Kind::Mast { curse: Curse::Dread, .. } => line!("ui.foundry_settlements.quest_task_mast_dread", "It frightens the settlement until its lodestone core is broken."),
            Kind::Vein { .. } => line!("ui.foundry_settlements.quest_task_vein", "Mine out the ore."),
        }
    }

    fn foe(&self) -> Option<u8> {
        match self {
            Kind::Stash { foe } | Kind::Outpost { foe } | Kind::Mast { foe, .. } => Some(*foe),
            _ => None,
        }
    }

    fn look(&self) -> Option<Look> {
        Some(match self {
            Kind::Stash { .. } => Look::Stash,
            Kind::Outpost { .. } => Look::Camp,
            Kind::Mast { .. } => Look::Mast,
            Kind::Vein { ore } => Look::Vein(ORES.iter().find(|o| *o == ore)?),
            _ => return None,
        })
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Reward {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub items: Vec<(String, u32)>,
    #[serde(default)]
    pub goodwill: i32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub recruit: Option<(Work, u32)>,
}

impl Reward {
    /// `asker` is whose goodwill it is.
    pub fn line(&self, asker: Option<Line>) -> Line {
        let mut parts: Vec<Line> = self.items.iter().map(|(item, n)| line!("ui.foundry_settlements.quest_reward_items", "%s × %s", *n, item_name(item))).collect();
        if let Some(asker) = asker.filter(|_| self.goodwill != 0) {
            parts.push(line!("ui.foundry_settlements.quest_reward_goodwill", "+%s goodwill with %s", self.goodwill, asker));
        }
        if let Some((skill, level)) = self.recruit {
            parts.push(line!("ui.foundry_settlements.quest_reward_recruit", "A level %s %s joins", level, skill.title_line()));
        }
        Line::joined(parts, ", ")
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum State {
    Offered,
    Active,
    /// Given up: the next pass takes its place down.
    GivenUp,
    /// Done; `choice` is the reward asked for, handed over on the next tick.
    Won { choice: Option<u8> },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Quest {
    pub id: u32,
    pub kind: Kind,
    pub state: State,
    /// When the offer, the quest or the choice of the reward ends.
    pub until: u64,
    pub seed: u64,
    #[serde(default)]
    pub points: u32,
    /// The friendly faction that asked.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub asker: Option<u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub site: Option<Site>,
    pub rewards: Vec<Reward>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Board {
    pub last_id: u32,
    pub next_offer_at: u64,
    pub list: Vec<Quest>,
    /// Reward goods that wait for room in the open stock.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub owed: Vec<(String, u32)>,
}

impl Board {
    pub fn is_new(&self) -> bool {
        *self == Board::default()
    }

    pub fn get(&self, id: u32) -> Option<&Quest> {
        self.list.iter().find(|q| q.id == id)
    }

    fn get_mut(&mut self, id: u32) -> Option<&mut Quest> {
        self.list.iter_mut().find(|q| q.id == id)
    }

    fn drop_quest(&mut self, id: u32) {
        self.list.retain(|q| q.id != id);
    }

    /// Accepted and not finished yet.
    pub fn active(&self) -> usize {
        self.list.iter().filter(|q| q.state == State::Active).count()
    }

    fn offers(&self) -> usize {
        self.list.iter().filter(|q| q.state == State::Offered).count()
    }

    /// Where its places stand or are to stand.
    pub fn spots(&self) -> Vec<Pos> {
        self.list.iter().filter(|q| matches!(q.state, State::Offered | State::Active)).filter_map(|q| q.site.as_ref()).map(|s| s.pos).collect()
    }

    pub fn owns_site(&self, record_id: u32) -> bool {
        self.list.iter().any(|q| q.state == State::Active && q.site.is_some() && sites::site_id(q.id) == record_id)
    }

    pub(super) fn stamps(&mut self) -> impl Iterator<Item = &mut u64> {
        std::iter::once(&mut self.next_offer_at).chain(self.list.iter_mut().map(|q| &mut q.until))
    }
}

/// What waits for the next tick, and what the engine tells the board.
#[derive(Clone, Debug, Default)]
pub struct QuestRt {
    pub elsewhere: Elsewhere,
    pub couriers: Vec<(u32, ColonistId)>,
    /// Goods, people or blocks moved with the board: the camp is saved this tick, or a reload would move them again.
    pub changed: bool,
}

fn item_name(item: &str) -> Arg {
    Arg::item(item)
}

fn note(camp: &mut Camp, l: Line) {
    camp.rt.jail.notes.push(l);
}

fn asker_title(camp: &Camp, q: &Quest) -> Option<Line> {
    q.asker.map(|f| faction_title(camp, f))
}

/// Quests under way, captive quests included, against [`Cap::Quests`].
pub fn under_way(camp: &Camp) -> usize {
    camp.quests.len() + camp.quest_board.active()
}

/// The board is for those who run the settlement.
pub fn may_manage(camp: &Camp, player: u128) -> bool {
    camp.can(player, Action::ManageHuts)
}

fn manage(camp: &Camp, player: u128) -> Result<(), Line> {
    if may_manage(camp, player) {
        return Ok(());
    }
    Err(line!("error.foundry_settlements.quest_denied", "Only the owner and officers answer quests."))
}

fn gone() -> Line {
    line!("error.foundry_settlements.quest_gone", "There is no such quest to answer.")
}

pub fn reward_line(camp: &Camp, q: &Quest, choice: usize) -> Line {
    q.rewards.get(choice).map_or_else(|| Line::lit(""), |r| r.line(asker_title(camp, q)))
}

// ---- the players' answers

pub fn accept(camp: &mut Camp, id: u32, player: u128) -> Result<Line, Line> {
    manage(camp, player)?;
    let now = camp.rt.last_tick.unwrap_or(0);
    let Some(q) = camp.quest_board.get(id).filter(|q| q.state == State::Offered && now < q.until).cloned() else { return Err(gone()) };
    if !camp.has_room(Cap::Quests, under_way(camp)) {
        return Err(line!("error.foundry_settlements.quest_cap", "The settlement already has %s quests under way.", camp.cap_of(Cap::Quests)));
    }
    if q.kind.of() == Type::Refugee && !camp.room() {
        return Err(line!("error.foundry_settlements.quest_no_room", "The settlement has no room for another person."));
    }
    if q.kind == Kind::PeaceTalks && !peace_talks::can_invite(camp) {
        return Err(line!("error.foundry_settlements.quest_peace_open", "Other peace talks are open already."));
    }
    let run = if q.kind.of() == Type::Trade { TRADE_RUN } else { RUN };
    let until = now + run.at(roll(q.seed ^ 0xACCE));
    if let (Kind::PeaceTalks, Some(faction)) = (&q.kind, q.asker) {
        camp.trade.events.peace_talks = Some(Invitation { faction, until });
    }
    let title = q.kind.title();
    if let Some(q) = camp.quest_board.get_mut(id) {
        (q.state, q.until) = (State::Active, until);
    }
    Ok(line!("message.foundry_settlements.quest_accepted", "Quest accepted: %s.", title))
}

/// Turns an offer down, or gives up a quest that can still be given up.
pub fn decline(camp: &mut Camp, id: u32, player: u128) -> Result<Line, Line> {
    manage(camp, player)?;
    let Some(q) = camp.quest_board.get(id).cloned() else { return Err(gone()) };
    match q.state {
        State::Offered => {
            camp.quest_board.drop_quest(id);
            Ok(line!("message.foundry_settlements.quest_declined", "Quest declined: %s.", q.kind.title()))
        }
        State::Active if can_give_up(camp, &q) => {
            if let Some(q) = camp.quest_board.get_mut(id) {
                q.state = State::GivenUp;
            }
            Ok(line!("message.foundry_settlements.quest_given_up", "Quest given up: %s.", q.kind.title()))
        }
        _ => Err(line!("error.foundry_settlements.quest_bound", "This quest cannot be given up now.")),
    }
}

pub fn can_give_up(camp: &Camp, q: &Quest) -> bool {
    q.state == State::Active && !matches!(q.kind, Kind::Mast { .. } | Kind::Refugee { .. }) && !courier_out(camp, q.id) && !(q.kind == Kind::PeaceTalks && peace_talks::under_way(camp))
}

/// Asks for the reward `choice` of a finished quest; it is handed over on the next tick.
pub fn claim(camp: &mut Camp, id: u32, choice: usize, player: u128) -> Result<Line, Line> {
    manage(camp, player)?;
    let Some(q) = camp.quest_board.get(id).filter(|q| q.state == State::Won { choice: None }) else { return Err(gone()) };
    let Some(reward) = q.rewards.get(choice) else {
        return Err(line!("error.foundry_settlements.quest_reward", "The rewards are numbered 1 to %s.", q.rewards.len()));
    };
    if reward.recruit.is_some() && !camp.room() {
        return Err(line!("error.foundry_settlements.quest_no_room", "The settlement has no room for another person."));
    }
    let what = reward.line(asker_title(camp, q));
    if let Some(q) = camp.quest_board.get_mut(id) {
        q.state = State::Won { choice: Some(choice as u8) };
    }
    Ok(line!("message.foundry_settlements.quest_claimed", "Reward on its way: %s.", what))
}

pub fn courier_out(camp: &Camp, id: u32) -> bool {
    camp.active_caravans().any(|c| c.purpose == Purpose::Delivery { quest: id })
}

/// Sends `who` with the goods; they are packed and leave on the next tick.
pub fn send_courier(camp: &mut Camp, id: u32, who: ColonistId, player: u128) -> Result<Line, Line> {
    manage(camp, player)?;
    if !camp.quest_board.get(id).is_some_and(|q| q.state == State::Active && matches!(q.kind, Kind::Trade { .. })) {
        return Err(gone());
    }
    if courier_out(camp, id) || camp.rt.quests.couriers.iter().any(|c| c.0 == id) {
        return Err(line!("error.foundry_settlements.quest_courier_out", "A courier is on the way already."));
    }
    let now = camp.rt.last_tick.unwrap_or(0);
    let Some(c) = camp.index(who).map(|i| &camp.colonists[i]).filter(|c| caravan::eligible_colonist(camp, c, now)) else {
        return Err(line!("error.foundry_settlements.quest_courier", "They cannot leave now."));
    };
    let name = c.name.clone();
    camp.rt.quests.couriers.push((id, who));
    Ok(line!("message.foundry_settlements.quest_courier_packing", "%s packs the goods.", name))
}

// ---- every tick

pub fn tick(camp: &mut Camp, w: &mut dyn World, now: u64) {
    if camp.rt.quests.couriers.is_empty() && !camp.quest_board.list.iter().any(|q| matches!(q.state, State::Won { choice: Some(_) })) {
        return;
    }
    let before = camp.quest_board.clone();
    for (id, who) in std::mem::take(&mut camp.rt.quests.couriers) {
        if let Err(l) = dispatch_courier(camp, w, id, who, now) {
            note(camp, l);
        }
    }
    let claimed: Vec<(u32, u8)> = camp.quest_board.list.iter().filter_map(|q| match q.state {
        State::Won { choice: Some(c) } => Some((q.id, c)),
        _ => None,
    }).collect();
    for (id, choice) in claimed {
        hand_over(camp, w, id, choice, now);
    }
    camp.rt.quests.changed |= camp.quest_board != before;
}

fn dispatch_courier(camp: &mut Camp, w: &mut dyn World, id: u32, who: ColonistId, now: u64) -> Result<(), Line> {
    let Some(Kind::Trade { item, count }) = camp.quest_board.get(id).filter(|q| q.state == State::Active && now < q.until).map(|q| q.kind.clone()) else { return Err(gone()) };
    // Read the network again, so the check and the taking see the same goods.
    camp.rt.net.read = None;
    camp.refresh_network(w, now);
    let have: u32 = camp.open_stock(&*w, &item).into_iter().map(|p| camp.open_count(&*w, p, &item)).sum();
    if have < count {
        return Err(line!("error.foundry_settlements.quest_goods_short", "The stockpile holds %s of the %s %s needed.", have, count, item_name(&item)));
    }
    let mut destination = camp.center;
    destination[0] = destination[0].saturating_add(COURIER_DISTANCE);
    let draft = CaravanDraft {
        purpose: Purpose::Delivery { quest: id },
        destination,
        members: vec![who],
        manifest: [(item.clone(), count)].into(),
        ..CaravanDraft::default()
    };
    let caravan = camp.form_caravan(Some(&*w), draft, now).map_err(|e| e.line())?;
    let packed = camp.spend_stock(w, &item, count);
    camp.rt.quests.changed = true;
    if let Some(c) = camp.caravans.iter_mut().find(|c| c.id == caravan).filter(|_| packed > 0) {
        super::caravan_travel::stow(c, &item, packed, now);
    }
    if let Err(e) = camp.depart_caravan(caravan, Some(&*w), now) {
        // What was packed goes back into the stockpile.
        let _ = camp.cancel_caravan(caravan, now);
        return Err(e.line());
    }
    Ok(())
}

/// The goods the courier of quest `id` is to leave at the asker's.
pub(super) fn goods_due(camp: &Camp, id: u32) -> Option<(String, u32)> {
    match &camp.quest_board.get(id).filter(|q| q.state == State::Active)?.kind {
        Kind::Trade { item, count } => Some((item.clone(), *count)),
        _ => None,
    }
}

pub(super) fn delivered(camp: &mut Camp, id: u32, now: u64) {
    win(camp, id, now);
}

/// Peace talks with `faction` ended.
pub(super) fn talks_ended(camp: &mut Camp, faction: u8, outcome: Outcome, now: u64) {
    let Some(id) = camp.quest_board.list.iter().find(|q| q.state == State::Active && q.kind == Kind::PeaceTalks && q.asker == Some(faction)).map(|q| q.id) else { return };
    if outcome.goodwill() > 0.0 {
        win(camp, id, now);
    } else {
        fail(camp, id, false, now);
    }
}

fn hand_over(camp: &mut Camp, w: &mut dyn World, id: u32, choice: u8, now: u64) {
    let Some(q) = camp.quest_board.get(id).cloned() else { return };
    let Some(reward) = q.rewards.get(usize::from(choice)).cloned() else { return };
    if let Some((skill, level)) = reward.recruit {
        if !camp.room() {
            if let Some(q) = camp.quest_board.get_mut(id) {
                q.state = State::Won { choice: None };
            }
            note(camp, line!("message.foundry_settlements.quest_recruit_full", "There is no room for the newcomer: make some, or choose another reward."));
            return;
        }
        let Some(edge) = camp.edge_spot(w, q.seed ^ now) else { return };
        let name = traders::pick_name(camp, roll(q.seed ^ 0x4E));
        let Ok(uuid) = w.guest_spawn(&name, traders::centre(edge)) else { return };
        let Some(who) = camp.recruit(uuid, &name, now) else {
            w.guest_remove(uuid);
            return;
        };
        if let Some(i) = camp.index(who) {
            camp.colonists[i].begin_offering(skill, level);
            camp.colonists[i].memory.record(now, EventKind::Welcomed);
        }
        let home = camp.name.clone();
        note(camp, line!("message.foundry_settlements.quest_recruit_joined", "%s, sent in thanks, joined %s.", name, home));
    }
    let asker = asker_title(camp, &q);
    camp.quest_board.drop_quest(id);
    for (item, n) in &reward.items {
        match camp.quest_board.owed.iter_mut().find(|o| o.0 == *item) {
            Some(o) => o.1 = o.1.saturating_add(*n),
            None => camp.quest_board.owed.push((item.clone(), *n)),
        }
    }
    if let Some(f) = q.asker.filter(|_| reward.goodwill != 0) {
        camp.factions.change_goodwill(f, reward.goodwill as f32, Why::Event, now);
    }
    note(camp, line!("message.foundry_settlements.quest_rewarded", "Reward for %s: %s.", q.kind.title(), reward.line(asker)));
    if !reward.items.is_empty() {
        pay_owed(camp, w);
        if let Some(l) = owed_line(camp) {
            note(camp, l);
        }
    }
}

/// Puts what the settlement is owed into its open stock; the rest goes on waiting.
fn pay_owed(camp: &mut Camp, w: &mut dyn World) {
    for (item, n) in std::mem::take(&mut camp.quest_board.owed) {
        let left = n - camp.store_stock(w, &item, n);
        if left > 0 {
            camp.quest_board.owed.push((item, left));
        }
    }
}

/// The reward goods that wait for room.
pub fn owed_line(camp: &Camp) -> Option<Line> {
    let owed = &camp.quest_board.owed;
    (!owed.is_empty()).then(|| {
        let goods = Reward { items: owed.clone(), ..Reward::default() }.line(None);
        line!("message.foundry_settlements.quest_reward_waits", "Reward goods wait for a loaded stockpile with room: %s.", goods)
    })
}

// ---- the settlement's staggered pass

pub fn pass(camp: &mut Camp, w: &mut dyn World, now: u64) {
    let before = camp.quest_board.clone();
    pay_owed(camp, w);
    let ids: Vec<u32> = camp.quest_board.list.iter().map(|q| q.id).collect();
    for id in ids {
        advance(camp, w, id, now);
    }
    let board = &mut camp.quest_board;
    if board.next_offer_at == 0 {
        board.next_offer_at = now + OFFER_GAP.at(roll(now ^ 0x9E57));
    } else if now >= board.next_offer_at {
        let seed = roll(camp.seed() ^ now);
        camp.quest_board.next_offer_at = now + OFFER_GAP.at(seed);
        if !camp.fully_abandoned {
            let first = (seed >> 24) as usize % Type::ALL.len();
            (0..Type::ALL.len()).any(|k| offer(camp, w, Type::ALL[(first + k) % Type::ALL.len()], now, seed ^ k as u64).is_some());
        }
    }
    camp.rt.quests.changed |= camp.quest_board != before;
}

/// Whether anyone of the settlement stands within `reach` of `at`.
fn ours_near(camp: &Camp, w: &dyn World, at: Pos, reach: f64) -> bool {
    camp.permissions.residents(camp.owner).into_iter().filter_map(|p| w.player_pos(p)).any(|p| super::dist2(p, at) <= reach * reach)
}

fn advance(camp: &mut Camp, w: &mut dyn World, id: u32, now: u64) {
    let Some(q) = camp.quest_board.get(id).cloned() else { return };
    match q.state {
        State::Offered if now >= q.until => {
            camp.quest_board.drop_quest(id);
            note(camp, line!("message.foundry_settlements.quest_lapsed", "The offer lapsed: %s.", q.kind.title()));
        }
        State::Offered => {}
        State::Won { choice: None } if now >= q.until => {
            if let Some(q) = camp.quest_board.get_mut(id) {
                q.state = State::Won { choice: Some(0) };
            }
        }
        State::Won { .. } => {}
        State::GivenUp => {
            sites::clear(camp, w, id);
            if q.kind == Kind::PeaceTalks {
                camp.trade.events.peace_talks = None;
            }
            fail(camp, id, true, now);
        }
        State::Active => match &q.kind {
            Kind::Trade { .. } => {
                if now >= q.until && !courier_out(camp, id) {
                    fail(camp, id, true, now);
                }
            }
            Kind::PeaceTalks => {
                if camp.trade.events.peace_talks.is_none() && !peace_talks::under_way(camp) {
                    fail(camp, id, false, now);
                }
            }
            Kind::Refugee { guest } => advance_refugee(camp, w, &q, *guest, now),
            Kind::Stash { .. } | Kind::Outpost { .. } | Kind::Mast { .. } | Kind::Vein { .. } => advance_site(camp, w, &q, now),
        },
    }
}

fn advance_refugee(camp: &mut Camp, w: &mut dyn World, q: &Quest, guest: Option<u128>, now: u64) {
    let Some(uuid) = guest else {
        if now >= q.until {
            // Nobody ever came, so nobody was let down.
            fail(camp, q.id, false, now);
        } else if camp.room() && !camp.trade.guests.iter().any(|g| matches!(g.role, events::Role::Refugee { .. })) && camp.begin_guest_event(w, now, events::Kind::Refugee) {
            let uuid = camp.trade.guests.last().map(|g| g.uuid);
            if let Some(q) = camp.quest_board.get_mut(q.id) {
                q.kind = Kind::Refugee { guest: uuid };
            }
        }
        return;
    };
    let sheltered = camp.trade.guests.iter().find(|g| g.uuid == uuid).map(|g| (matches!(g.role, events::Role::Refugee { sheltered: Some(_), .. }), g.leaving));
    match sheltered {
        Some((true, _)) => win(camp, q.id, now),
        None if camp.colonists.iter().any(|c| c.uuid == uuid) => win(camp, q.id, now),
        None | Some((false, true)) => fail(camp, q.id, true, now),
        Some((false, false)) => {}
    }
}

fn guard_count(q: &Quest) -> u8 {
    let full = q.points / POINTS_PER_RAIDER;
    match q.kind {
        Kind::Outpost { .. } => full.clamp(2, 10) as u8,
        Kind::Stash { .. } | Kind::Mast { .. } => (full / 2).clamp(2, 6) as u8,
        _ => 0,
    }
}

fn advance_site(camp: &mut Camp, w: &mut dyn World, q: &Quest, now: u64) {
    let (Some(site), Some(look)) = (q.site.clone(), q.kind.look()) else { return };
    if !site.built {
        if now >= q.until {
            return over(camp, w, q, now);
        }
        if !sites::free(camp, site.pos, Some(q.id)) {
            return relocate(camp, w, q, now);
        }
        if !w.player_within(site.pos, BUILD_RADIUS) {
            return;
        }
        match sites::ground(camp, w, q.id, site.pos) {
            Ground::Wait => {}
            Ground::Unfit => relocate(camp, w, q, now),
            Ground::At(at) => {
                let level = 1 + q.points / 400;
                let built = sites::build(camp, w, q.id, look, q.kind.foe().unwrap_or(0), level.min(10), guard_count(q), at);
                if matches!(look, Look::Mast | Look::Vein(_)) && built.marks.is_empty() {
                    sites::clear(camp, w, q.id);
                    return relocate(camp, w, q, now);
                }
                if let Some(s) = camp.quest_board.get_mut(q.id).and_then(|q| q.site.as_mut()) {
                    *s = Site { pos: at, built: true, marks: built.marks, ..s.clone() };
                }
            }
        }
        return;
    }
    if !sites::clear_of_land(camp, site.pos, 0) || w.foreign_claim(site.pos, camp.center) {
        // Somebody settled there: the place makes way at nobody's cost.
        sites::clear(camp, w, q.id);
        return withdraw(camp, q);
    }
    let standing = |(p, block): &(Pos, String)| w.full_state(*p).is_none_or(|(id, _)| id == *block);
    let done = match q.kind {
        Kind::Stash { .. } | Kind::Outpost { .. } => sites::guards_left(camp, q.id) == 0 && ours_near(camp, w, site.pos, REACHED),
        _ => !site.marks.iter().any(standing),
    };
    if done {
        if matches!(q.kind, Kind::Stash { .. }) {
            let (item, n) = STASHES[(roll(q.seed ^ 0x57A5) % STASHES.len() as u64) as usize];
            w.spawn_event_items(site.pos, None, Some(item), n, false);
        }
        sites::clear(camp, w, q.id);
        return win(camp, q.id, now);
    }
    if now >= q.until && !w.player_within(site.pos, BUILD_RADIUS) {
        over(camp, w, q, now);
    }
}

/// Its time is up.
fn over(camp: &mut Camp, w: &mut dyn World, q: &Quest, now: u64) {
    sites::clear(camp, w, q.id);
    if matches!(q.kind, Kind::Mast { .. }) {
        camp.quest_board.drop_quest(q.id);
        note(camp, line!("message.foundry_settlements.quest_mast_out", "%s burnt out by itself.", q.kind.title()));
    } else {
        fail(camp, q.id, true, now);
    }
}

fn relocate(camp: &mut Camp, w: &mut dyn World, q: &Quest, now: u64) {
    let moved = q.site.as_ref().map_or(0, |s| s.moved) + 1;
    match sites::pick(camp, roll(q.seed ^ now ^ u64::from(moved))) {
        Some(pos) if moved < sites::MOVES => {
            if let Some(q) = camp.quest_board.get_mut(q.id) {
                q.site = Some(Site { pos, moved, ..Site::default() });
            }
        }
        _ => {
            sites::clear(camp, w, q.id);
            withdraw(camp, q);
        }
    }
}

fn withdraw(camp: &mut Camp, q: &Quest) {
    camp.quest_board.drop_quest(q.id);
    note(camp, line!("message.foundry_settlements.quest_withdrawn", "Quest called off: %s. Its place is no longer free.", q.kind.title()));
}

fn win(camp: &mut Camp, id: u32, now: u64) {
    let Some(q) = camp.quest_board.get_mut(id) else { return };
    (q.state, q.until) = (State::Won { choice: None }, now + CHOOSE);
    let title = q.kind.title();
    camp.rt.quests.changed = true;
    note(camp, line!("message.foundry_settlements.quest_won", "Quest done: %s. Choose the reward in the town hall's Quests tab.", title));
}

fn fail(camp: &mut Camp, id: u32, blamed: bool, now: u64) {
    let Some(q) = camp.quest_board.get(id).cloned() else { return };
    camp.quest_board.drop_quest(id);
    camp.rt.quests.changed = true;
    if let Some(f) = q.asker.filter(|_| blamed) {
        camp.factions.change_goodwill(f, FAIL_GOODWILL, Why::Event, now);
    }
    note(camp, line!("message.foundry_settlements.quest_failed", "Quest failed: %s.", q.kind.title()));
}

// ---- offers

/// Puts a quest of `kind` on the board when everything it needs is there; its id.
pub fn offer(camp: &mut Camp, w: &dyn World, kind: Type, now: u64, seed: u64) -> Option<u32> {
    let seed = roll(seed ^ (kind as u64 + 1).wrapping_mul(0x9E37_79B9));
    let board = &camp.quest_board;
    if board.offers() >= MAX_OFFERS || board.list.iter().any(|q| q.kind.of() == kind) || camp.colonists.is_empty() {
        return None;
    }
    let points = camp.raid_points(1.0, now);
    if kind.has_foes() && (points == 0 || w.peaceful()) {
        return None;
    }
    if kind == Type::Mast && !camp.has_room(Cap::Quests, under_way(camp)) || kind == Type::Refugee && !camp.room() {
        return None;
    }
    let site = if kind.has_site() {
        if !sites::server_has_room(camp) {
            return None;
        }
        Some(Site { pos: sites::pick(camp, seed)?, ..Site::default() })
    } else {
        None
    };
    let pick = |salt: u64, n: usize| (roll(seed ^ salt) % n as u64) as usize;
    let foes: Vec<u8> = camp.factions.hostile_ids().into_iter().filter(|f| raids::culture_of_faction(*f).is_some()).collect();
    let foe = foes.get(pick(1, foes.len().max(1))).copied().unwrap_or(FactionKind::Barbarians.slot());
    let mut asker = camp.factions.pick_friendly(roll(seed ^ 2), 2);
    let mut worth = 100 + points.min(3_000) / 4;
    let kind = match kind {
        Type::Stash => Kind::Stash { foe },
        Type::Outpost => {
            worth += worth / 2;
            Kind::Outpost { foe }
        }
        Type::PeaceTalks => {
            if !peace_talks::can_invite(camp) {
                return None;
            }
            let ids = peace_talks::candidates(camp);
            asker = Some(ids[pick(3, ids.len())]);
            Kind::PeaceTalks
        }
        Type::Trade => {
            asker?;
            let (item, most) = GOODS[pick(4, GOODS.len())];
            let count = (most / 2 + pick(5, most as usize / 2 + 1) as u32).min((COURIER_LOAD / caravan::item_weight(item)) as u32).max(1);
            worth = 60 + traders::value(item).unwrap_or(1) * count * 3 / 2;
            Kind::Trade { item: item.to_owned(), count }
        }
        Type::Refugee => Kind::Refugee { guest: None },
        Type::Mast => {
            asker = None;
            Kind::Mast { curse: [Curse::Cold, Curse::Heat, Curse::Dread][pick(6, 3)], foe }
        }
        Type::Vein => {
            worth /= 2;
            Kind::Vein { ore: ORES[pick(7, ORES.len())].to_owned() }
        }
    };
    let rewards = rewards(worth, asker.is_some() && kind != Kind::PeaceTalks, seed);
    let forced = kind.of() == Type::Mast;
    let (state, until) = if forced { (State::Active, now + MAST_RUN.at(roll(seed ^ 8))) } else { (State::Offered, now + ANSWER.at(roll(seed ^ 9))) };
    camp.quest_board.last_id = camp.quest_board.last_id.wrapping_add(1).max(1);
    let id = camp.quest_board.last_id;
    let title = kind.title();
    camp.quest_board.list.push(Quest { id, kind, state, until, seed, points, asker, site, rewards });
    let days = (until - now).div_ceil(MC_DAY);
    note(camp, if forced {
        line!("message.foundry_settlements.quest_mast_up", "%s rose in the wild and reaches the settlement. See the town hall's Quests tab.", title)
    } else {
        line!("message.foundry_settlements.quest_offered", "New quest: %s. Answer within %s days in the town hall's Quests tab.", title, days)
    });
    Some(id)
}

/// Two or three rewards to choose from, the first of them always goods.
fn rewards(worth: u32, goodwill: bool, seed: u64) -> Vec<Reward> {
    let (rare, price) = RARE[(roll(seed ^ 0x2A) % RARE.len() as u64) as usize];
    let silver = |n: u32| vec![(SILVER.to_owned(), n)];
    let mut out = vec![Reward { items: silver(worth), ..Reward::default() }];
    if goodwill {
        out.push(Reward { items: silver(worth / 3), goodwill: 12 + (worth / 100).min(8) as i32, ..Reward::default() });
    }
    out.push(if roll(seed ^ 0x2B).is_multiple_of(3) {
        let r = roll(seed ^ 0x2C);
        Reward { recruit: Some((Work::ALL[(r % WORKS as u64) as usize], 3 + ((r >> 12) % 4) as u32)), ..Reward::default() }
    } else {
        Reward { items: vec![(rare.to_owned(), (worth / price).max(1))], ..Reward::default() }
    });
    out
}

// ---- masts

/// Degrees the masts add to the settlement's weather.
pub fn temp_offset(camp: &Camp, now: u64) -> f32 {
    masts(camp, now).map(|c| match c {
        Curse::Cold => MAST_COLD,
        Curse::Heat => MAST_HEAT,
        Curse::Dread => 0.0,
    }).sum()
}

fn masts(camp: &Camp, now: u64) -> impl Iterator<Item = Curse> + '_ {
    camp.quest_board.list.iter().filter(move |q| q.state == State::Active && now < q.until).filter_map(|q| match q.kind {
        Kind::Mast { curse, .. } => Some(curse),
        _ => None,
    })
}

/// Gives everyone awake at home the dread of a standing mast.
pub fn dread(camp: &mut Camp, now: u64) {
    if !masts(camp, now).any(|c| c == Curse::Dread) {
        return;
    }
    for c in camp.colonists.iter_mut().filter(|c| c.on_caravan.is_none() && c.prisoner.is_none()) {
        c.thoughts.add(&MAST_DREAD, now, &c.traits);
    }
}
