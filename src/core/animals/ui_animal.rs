//! The animal window and the hut Animals page (spec 7.2, 7.3). U2.

use super::data::AnimalDef;
use super::herd::SlaughterOrder;
use super::{AnimalClick, AnimalData, MasterRef, Order, Owner, Trainable, gather, jobs, tame, train};
use crate::core::camp::Camp;
use crate::core::claims::Claim;
use crate::core::{Pos, Work};
use crate::core::permissions::Action;
use crate::core::screens::{Click, Live, Screen};
use crate::core::ui::build::Targets;
use crate::core::ui::paper::{Opt, PaperView, Row, Rows, Tile, Tone, targets};
use crate::core::ui::sheet::NO_TAB;
use crate::core::ui::view::{Body, Txt, View};

/// The most colonists the master picker lists.
const MASTER_CHOICES: usize = 40;
/// The most animals the hut page lists, to stay within `MAX_PAPER_ROWS`.
pub(crate) const HUT_ANIMALS: usize = 35;

/// A herd kind, the herder hut it belongs to and whether it can be trained.
#[derive(Clone, Debug, Default)]
pub struct HerdKind {
    pub kind: String,
    pub home: String,
    pub trains: bool,
}

/// What the server knows of the loaded animal the window shows.
#[derive(Clone, Debug, Default)]
pub struct AnimalLive {
    pub uuid: u128,
    pub kind: String,
    pub name: String,
    pub data: AnimalData,
    pub def: AnimalDef,
    pub baby: bool,
    pub downed: bool,
    pub health: Option<(f32, f32)>,
    pub now: u64,
    pub hunger_on: bool,
    pub training_on: bool,
    /// The viewer bypasses colony permissions.
    pub op: bool,
    pub slaughter_armed: bool,
    pub release_armed: bool,
}

/// Whether `player` may see this animal (`None`: no), and if so whether they may give it orders (spec 4.3).
pub(crate) fn access(camp: &Camp, player: u128, op: bool, data: &AnimalData) -> Option<bool> {
    if data.corpse.is_some() {
        return None;
    }
    match data.owner? {
        Owner::Colony(id) if id == camp.colony_id => {
            let manage = op || camp.can(player, Action::ManageHuts);
            (manage || camp.admits(player)).then_some(manage)
        }
        Owner::Colony(_) => None,
        Owner::Player(owner) => (op || owner == player).then_some(true),
    }
}

/// Whether a click may act on the animal as it is now; a window left open outlives release, gifts and trades.
pub(crate) fn may_click(camp: &Camp, player: u128, op: bool, data: &AnimalData) -> bool {
    access(camp, player, op, data) == Some(true)
}

/// Whether a player animal may be given to `camp`'s colony by `player`.
pub(crate) fn may_give(camp: &Camp, player: u128, op: bool, data: &AnimalData) -> bool {
    matches!(data.owner, Some(Owner::Player(owner)) if op || owner == player) && camp.colony_id != 0 && camp.can(player, Action::ManageHuts)
}

/// Whether `player` may order `camp`'s colonists to slaughter this player-owned animal (spec 4.3).
pub(crate) fn may_order_slaughter(camp: &Camp, player: u128, op: bool, data: &AnimalData, def: Option<&AnimalDef>) -> bool {
    may_give(camp, player, op, data) && data.corpse.is_none() && super::herd::may_slaughter(data, def)
}

/// Sets or takes back the slaughter order for a player-owned animal standing at `pos`; true if the camp changed.
pub(crate) fn toggle_slaughter_order(camp: &mut Camp, player: u128, op: bool, uuid: u128, pos: Pos, data: &AnimalData, def: Option<&AnimalDef>) -> bool {
    let Some(Owner::Player(owner)) = data.owner else { return false };
    if let Some(at) = camp.player_slaughter.iter().position(|o| o.uuid == uuid) {
        if !(op || owner == player) {
            return false;
        }
        camp.player_slaughter.remove(at);
        return true;
    }
    if !may_order_slaughter(camp, player, op, data, def) || !Claim::of(camp).holds(pos) {
        return false;
    }
    camp.player_slaughter.push(SlaughterOrder { uuid, owner });
    true
}

/// Whether a master picked in the window exists: nobody, the picker or a colonist.
pub(crate) fn may_master(camp: &Camp, player: u128, master: Option<MasterRef>) -> bool {
    match master {
        None => true,
        Some(MasterRef::Player(uuid)) => uuid == player,
        Some(MasterRef::Colonist(id)) => camp.colonists.iter().any(|c| c.id.0 == id && c.prisoner.is_none()),
    }
}

/// Whether a plain click mounts the animal; `saddled` and `harnessed` are what it wears.
pub(crate) fn rideable(kind: &str, saddled: bool, harnessed: bool) -> bool {
    match kind {
        "minecraft:pig" | "minecraft:strider" => saddled,
        "minecraft:happy_ghast" => harnessed,
        "minecraft:skeleton_horse" | "minecraft:zombie_horse" | "minecraft:camel_husk" | "minecraft:nautilus" | "minecraft:zombie_nautilus" => true,
        _ => tame::needs_vanilla_tame_flag(kind),
    }
}

/// What makes an empty-hand click somebody else's.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct EmptyHand {
    pub rideable: bool,
    pub vanilla_sits: bool,
    pub leashed_by_clicker: bool,
    pub allay_holds_item: bool,
    pub offhand_lead_or_tag: bool,
}

impl EmptyHand {
    pub(crate) fn passes(self) -> bool {
        self.rideable || self.vanilla_sits || self.leashed_by_clicker || self.allay_holds_item || self.offhand_lead_or_tag
    }
}

/// Whether Give and Release must clear a vanilla owner; merging NBT without one would only reload the entity.
pub(crate) fn needs_owner_reset(vanilla_owner: Option<u128>) -> bool {
    vanilla_owner.is_some()
}

/// The trainables a kind can ever learn.
pub(crate) fn learnable(def: &AnimalDef) -> [bool; 4] {
    let mut obedient = AnimalData::default();
    obedient.training[Trainable::Obedience.index()] = train::steps(Trainable::Obedience);
    Trainable::ALL.map(|t| train::can_learn(def, &obedient, t))
}

/// The row's Train button: asks for everything the kind can learn, or for nothing.
pub(crate) fn toggle_training(def: &AnimalDef, data: &mut AnimalData) {
    data.train_want = if data.train_want.contains(&true) { [false; 4] } else { learnable(def) };
}

fn key(name: &str) -> Txt {
    Txt::key(&format!("screen.foundry_settlements.{name}"))
}

/// An option of the animal's window: whether it may be pressed is the caller's rule (a player's own animal needs no
/// colony right).
fn option(label: Txt, tip: Option<Txt>, click: Click, enabled: bool, marked: bool) -> Opt {
    Opt { ok: enabled, tip, ..Opt::new(label, click).marked(marked).anyone() }
}

fn owner_name(camp: &Camp, player: u128, data: &AnimalData) -> Txt {
    match data.owner {
        Some(Owner::Player(uuid)) if uuid == player => key("animal_you"),
        Some(Owner::Player(_)) => key("animal_other_player"),
        _ => Txt::lit(camp.name.clone()),
    }
}

fn master_name(camp: &Camp, player: u128, master: MasterRef) -> Txt {
    match master {
        MasterRef::Player(uuid) if uuid == player => key("animal_you"),
        MasterRef::Player(_) => key("animal_other_player"),
        MasterRef::Colonist(id) => camp.colonists.iter().find(|c| c.id.0 == id).map_or_else(|| key("herd_unavailable"), |c| Txt::lit(c.name.clone())),
    }
}

fn state_rows(b: &mut Rows, camp: &Camp, player: u128, a: &AnimalLive) {
    let state = if a.downed {
        "animal_downed"
    } else if a.health.is_some_and(|(h, m)| h < m) {
        "animal_hurt"
    } else {
        "animal_fine"
    };
    let tone = if state == "animal_fine" { Tone::Good } else { Tone::Bad };
    let share = a.health.map_or(100, |(h, m)| (h / m.max(0.1) * 100.0).round().clamp(0.0, 100.0) as u8);
    let health = a.health.map_or_else(|| key("herd_unavailable"), |(h, m)| Txt::lit(format!("{h:.1}/{m:.1}")));
    let card = |icon: &str, name: &str, value: Txt| Tile::new(icon, key(name), value);
    let mut cards = vec![
        card("minecraft:golden_apple", "animal_health", health).tone(tone).bar(share).tip(key(state)),
        card("minecraft:wheat", "herd_food", Txt::lit(format!("{:.1}", a.data.food))),
        card(&super::ui_tab::egg(&a.kind), "animal_age", key(if a.baby { "herd_young" } else { "herd_adult" })),
        card("minecraft:name_tag", "animal_owner", owner_name(camp, player, &a.data)),
    ];
    if let Some(bonded) = a.data.bonded {
        cards.push(card("minecraft:poppy", "animal_bonded", master_name(camp, player, bonded)));
    }
    for (idx, product) in a.def.products().iter().enumerate() {
        if product.result.is_empty() || product.interval == 0 {
            continue;
        }
        let wait = a.data.next_product.get(idx).copied().unwrap_or(0).saturating_sub(a.now);
        let ready = gather::is_due(idx, product, &a.data, &a.def, a.baby, a.hunger_on, a.now);
        let right = if ready {
            key("animal_product_ready")
        } else if wait == 0 {
            key("herd_unavailable")
        } else {
            Txt::Key { key: "screen.foundry_settlements.animal_product_in".into(), args: vec![Txt::lit(wait.div_ceil(1200).to_string())] }
        };
        cards.push(Tile::new(&product.result, Txt::item(&product.result), right).tone(if ready { Tone::Good } else { Tone::Ink }));
    }
    b.tiles(3, cards.into_iter().map(|t| (t, Click::Nothing)).collect());
}

fn order_rows(b: &mut Rows, a: &AnimalLive, manage: bool) {
    let orders = [(Order::Follow, "animals_follow"), (Order::Stay, "animals_stay"), (Order::Free, "animals_free")];
    let options = orders.map(|(order, name)| option(key(name), None, Click::Animal(AnimalClick::SetOrder { uuid: a.uuid, order }), manage, a.data.order == order));
    b.choice(key("animal_orders"), None, options.into());
}

fn master_rows(b: &mut Rows, camp: &Camp, player: u128, a: &AnimalLive, manage: bool) {
    let colonists = camp.colonists.iter().filter(|c| c.prisoner.is_none()).map(|c| MasterRef::Colonist(c.id.0));
    let choices = [None, Some(MasterRef::Player(player))].into_iter().chain(colonists.take(MASTER_CHOICES).map(Some));
    let options = choices.map(|master| {
        let label = master.map_or_else(|| key("animal_master_none"), |m| master_name(camp, player, m));
        option(label, None, Click::Animal(AnimalClick::SetMaster { uuid: a.uuid, master }), manage, a.data.master == master)
    });
    b.choice(key("animal_master"), None, options.collect());
}

fn training_rows(b: &mut Rows, a: &AnimalLive, manage: bool) {
    b.push(Row::Header(key("animals_train")));
    for trainable in Trainable::ALL {
        let done = a.data.training[trainable.index()];
        let want = a.data.train_want[trainable.index()];
        let can = train::can_learn(&a.def, &a.data, trainable);
        let line = trainable.line();
        let lead = Txt::Template { en: "%s %s/%s".into(), args: vec![Txt::from(line), Txt::lit(done.to_string()), Txt::lit(train::steps(trainable).to_string())] };
        let tip = (!can && !want).then(|| key("animal_train_cannot"));
        let label = key(if want { "animal_train_on" } else { "animal_train_off" });
        b.choice(lead, None, vec![option(label, tip, Click::Animal(AnimalClick::ToggleTraining { uuid: a.uuid, trainable }), manage && (can || want), want)]);
    }
}

fn action_rows(b: &mut Rows, camp: &Camp, player: u128, a: &AnimalLive, manage: bool) {
    let uuid = a.uuid;
    let caravan = camp.animal_on_caravan(uuid);
    let mut acts = Vec::new();
    if matches!(a.data.owner, Some(Owner::Colony(_))) {
        let row = camp.herd.iter().find(|r| r.uuid == uuid);
        let marked = row.is_some_and(|r| r.marks.slaughter);
        let tip = a.data.bonded.is_some().then(|| key("herd_bonded_confirm"));
        let label = key(if a.slaughter_armed { "animal_slaughter_again" } else { "animals_slaughter" });
        acts.push(option(label, tip, Click::Animal(AnimalClick::Slaughter { uuid }), manage && row.is_some() && (marked || !caravan && super::herd::may_slaughter(&a.data, Some(&a.def))), marked));
    } else {
        if may_give(camp, player, a.op, &a.data) {
            acts.push(option(key("animals_give"), Some(key("animal_give_tip")), Click::Animal(AnimalClick::GiveToColony { uuid }), true, false));
        }
        let marked = camp.player_slaughter.iter().any(|o| o.uuid == uuid);
        if marked || may_order_slaughter(camp, player, a.op, &a.data, Some(&a.def)) {
            let tip = a.data.bonded.is_some().then(|| key("herd_bonded_confirm"));
            let label = key(if a.slaughter_armed { "animal_slaughter_again" } else { "animals_slaughter" });
            acts.push(option(label, tip, Click::Animal(AnimalClick::Slaughter { uuid }), manage, marked));
        }
    }
    let label = key(if a.release_armed { "animal_release_again" } else { "animals_release" });
    acts.push(option(label, Some(key("animal_release_tip")), Click::Animal(AnimalClick::Release { uuid }), manage && !caravan, a.release_armed));
    b.choice(key("animal_actions"), None, acts);
}

fn paper_view(camp: &Camp, player: u128, manage: bool, title: Txt, sub: Txt, rows: Vec<Row>, back: bool, scroll: u16) -> View {
    let paper = PaperView { offer_base: 0, tab: NO_TAB, title: title.clone(), sub, row_h: 18, rows, back };
    View { title, scroll, manage, edit_perms: camp.can(player, Action::EditPermissions), hidden_tabs: 0, extra_tabs: Vec::new(), body: Body::Letter(paper) }
}

/// One animal's window, with the Pack page's rows for a pack animal.
pub(crate) fn view(camp: &Camp, uuid: u128, player: u128, live: &Live, scroll: u16) -> Option<(View, Targets)> {
    let Some(a) = live.animal.as_ref().filter(|a| a.uuid == uuid) else {
        return crate::core::mobs::ui_pack::view(camp, uuid, player, live, scroll);
    };
    let manage = access(camp, player, a.op, &a.data)?;
    let colony = matches!(a.data.owner, Some(Owner::Colony(_)));
    let mut b = Rows::new(camp, player);
    state_rows(&mut b, camp, player, a);
    order_rows(&mut b, a, manage);
    if colony {
        if camp.herd.iter().any(|r| r.uuid == uuid) {
            crate::core::ui::areas::animal_row(&mut b, uuid, crate::core::ui::areas::animal_label());
        }
        master_rows(&mut b, camp, player, a, manage);
        if a.training_on {
            training_rows(&mut b, a, manage);
        }
    }
    action_rows(&mut b, camp, player, a, manage);
    if let Some(pack) = live.pack.as_ref().filter(|p| p.uuid == uuid && p.slots > 0) {
        crate::core::mobs::ui_pack::rows(&mut b, pack, manage);
    }
    let view = paper_view(camp, player, manage, Txt::lit(a.name.clone()), Txt::entity(&a.kind), b.rows, colony, scroll);
    Some((view, targets(Screen::Animal(uuid), b.clicks)))
}

/// The herder hut's Animals page: the colony's animals of the kinds this hut keeps.
pub(crate) fn hut_view(camp: &Camp, wp: u32, player: u128, live: &Live, scroll: u16) -> Option<(View, Targets)> {
    if !camp.admits(player) {
        return None;
    }
    let hut = camp.workplaces.iter().find(|w| w.id == wp && w.work == Work::Ranch)?;
    let manage = camp.can(player, Action::ManageHuts);
    let herd: Vec<_> = camp
        .herd
        .iter()
        .filter(|a| a.data.owner == Some(Owner::Colony(camp.colony_id)))
        .filter_map(|a| live.herd_homes.iter().find(|h| h.kind == a.kind && jobs::hut_matches(hut, &h.home)).map(|h| (a, h.trains)))
        .collect();
    let mut b = Rows::new(camp, player);
    for &(animal, trains) in herd.iter().take(HUT_ANIMALS) {
        let current = live.herd.iter().find(|l| l.uuid == animal.uuid && l.data.owner == animal.data.owner && l.data.corpse.is_none());
        let data = current.map_or(&animal.data, |l| &l.data);
        let uuid = animal.uuid;
        let health = current.and_then(|l| l.health);
        let mut about: Vec<Txt> = health.map(|(h, m)| Txt::lit(format!("{h:.0}/{m:.0} HP"))).into_iter().collect();
        about.push(Txt::Template { en: "%s: %s".into(), args: vec![key("herd_food"), Txt::lit(format!("{:.1}", data.food))] });
        let loaded = current.is_some();
        if !loaded {
            about.insert(0, key("herd_away"));
        }
        let may = manage && loaded;
        let mut acts = vec![
            option(key("animals_open"), None, Click::Open(Screen::Animal(uuid)), loaded, false),
            Opt { ok: may, ..super::ui_tab::order_option(uuid, data.order).anyone() },
        ];
        let wanted = data.train_want.contains(&true);
        if live.herd_training_on {
            acts.push(option(key("animals_train"), None, Click::Animal(AnimalClick::Train { uuid }), may && (trains || wanted), wanted));
        }
        let tip = data.bonded.is_some().then(|| key("herd_bonded_confirm"));
        acts.push(option(key("animals_slaughter"), tip, Click::Animal(AnimalClick::Slaughter { uuid }), may && (animal.marks.slaughter || !camp.animal_on_caravan(uuid) && !data.never_butcher), animal.marks.slaughter));
        let armed = live.release_armed.contains(&uuid);
        let label = key(if armed { "animal_release_again" } else { "animals_release" });
        acts.push(option(label, Some(key("animal_release_tip")), Click::Animal(AnimalClick::Release { uuid }), may && !camp.animal_on_caravan(uuid), armed));
        let weak = health.is_some_and(|(h, m)| h < m);
        let title = super::ui_tab::named_kind(&animal.name, &animal.kind);
        b.entry(&super::ui_tab::egg(&animal.kind), title, super::ui_tab::joined(about), if weak { Tone::Bad } else { Tone::Muted }, None, acts);
    }
    if herd.len() > HUT_ANIMALS {
        let more = (herd.len() - HUT_ANIMALS).to_string();
        b.push(Row::text(Txt::Key { key: "screen.foundry_settlements.animal_more".into(), args: vec![Txt::lit(more)] }, Tone::Muted));
    }
    if b.rows.is_empty() {
        b.empty("minecraft:lead", "screen.foundry_settlements.hut_animals_none", "screen.foundry_settlements.hut_animals_none_hint");
    }
    let title = Txt::from(crate::line!("screen.foundry_settlements.hut_title", "%s - level %s", crate::core::building::title(hut.building_id()), hut.tier));
    let view = paper_view(camp, player, manage, title, key("animals_title"), b.rows, true, scroll);
    Some((view, targets(Screen::HutAnimals(wp), b.clicks)))
}
