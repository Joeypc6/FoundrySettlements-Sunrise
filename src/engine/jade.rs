//! Jade's colonist and block lines (optional): the server sends translation markers; `core/jade_view.rs` says what.

#[cfg(feature = "jade")]
use crate::core::{hall::Txt, jade_view};
use mod_api::ClientHost;
#[cfg(feature = "jade")]
use mod_api::*;

#[cfg(feature = "jade")]
const COLONIST_OPTION: &str = "plugin_foundry_settlements.colonist";
#[cfg(feature = "jade")]
const BUILDING_OPTION: &str = "plugin_foundry_settlements.building";
#[cfg(feature = "jade")]
const ROOM_OPTION: &str = "plugin_foundry_settlements.room";
#[cfg(feature = "jade")]
const ANIMAL_OPTION: &str = "plugin_foundry_settlements.animal";

/// A core text as Jade's translation marker (nested texts nest).
#[cfg(feature = "jade")]
fn marker(t: &Txt) -> String {
    if t.key.is_empty() {
        return t.english();
    }
    let args: Vec<String> = t.args.iter().map(marker).collect();
    let refs: Vec<&str> = args.iter().map(String::as_str).collect();
    jade::tr(&t.key, &t.en, &refs)
}

#[cfg(feature = "jade")]
fn colonist_lines(host: &mut dyn ServerHost, _req: &jade::Request, e: EntityRef, lines: &mut Vec<jade::Line>) {
    if let Some(uuid) = e.uuid(host) {
        let event = super::state::with_state(|s| s.camps.iter().find_map(|c| jade_view::event_entity_line(c, uuid)));
        lines.extend(event.map(|t| jade::Line::text(marker(&t))));
    }
    let kind = super::kind_of(&*host, e);
    if crate::core::raids::raider(&kind).is_some() {
        let Some(uuid) = e.uuid(host) else { return };
        if super::state::with_state(|s| s.camps.iter().any(|c| c.raid_ai.fates.is_down(uuid))) {
            lines.push(jade::Line::text(marker(&Txt::from(crate::line!("message.foundry_settlements.jade_raider_downed", "Downed")))));
        }
        return;
    }
    if kind != super::COLONIST || !jade::plugin_on(&*host, COLONIST_OPTION) {
        return;
    }
    let Some(uuid) = e.uuid(host) else { return };
    let found = super::state::with_state(|s| {
        s.camps.iter().find_map(|camp| {
            let c = camp.colonists.iter().find(|c| c.uuid == uuid)?;
            let role = c.hired.map_or_else(|| crate::line!("message.foundry_settlements.colonist_word", "colonist"), |w| w.title_line());
            let down = camp.colonist_downed(c.id).then(|| {
                let cons = c.body.capacities().consciousness.min(1.0);
                if c.asleep && c.sickbed.is_some() {
                    crate::line!("message.foundry_settlements.jade_resting", "Resting in a hospital bed")
                } else {
                    crate::line!("message.foundry_settlements.jade_downed", "Downed (consciousness %s%%)", format!("{:.0}", cons * 100.0))
                }
            });
            Some(vec![
                down.unwrap_or_default(),
                jade_view::health_line(camp, c).unwrap_or_default(),
                jade_view::passion_line(&c.passions).unwrap_or_default(),
                c.backstory.line().unwrap_or_default(),
                c.backstory.incapable_line().unwrap_or_default(),
                crate::line!("message.foundry_settlements.jade_level", "Level %s %s of %s", c.level(), role, &camp.name),
                c.status.clone(),
                crate::line!("message.foundry_settlements.jade_needs", "Food %s, rest %s", format!("{:.0}", c.hunger), format!("{:.0}", c.rest)),
                crate::core::recreation::need_line(c),
                crate::core::people::mood_line(c.mood),
                super::citizens::visual_of(c).jade_line().unwrap_or_default(),
                c.hand.as_ref().map(|h| crate::core::part_spoil::jade_carrying(&h.item, h.rot, crate::core::part_spoil::HELD_PART_MULT)).unwrap_or_default(),
            ])
        })
    });
    for l in found.unwrap_or_default().iter().filter(|l| !l.is_empty()) {
        lines.push(jade::Line::text(marker(&Txt::from(l))));
    }
}

/// The public mob lines' facts: tags anyone can see, and whether a right-click would open a trade.
#[cfg(feature = "jade")]
fn mob_facts(host: &mut dyn ServerHost, player: u128, e: EntityRef, kind: &str) -> jade_view::MobFacts {
    use crate::core::animals::TAG_CORPSE;
    use crate::core::mobs::{TAG_LOOT, TAG_PASSING, TAG_RISEN, TAG_VISITOR};
    let corpse = super::animals::table::get(e.id().get()).corpse;
    let tags = e.tags(&*host);
    let has = |tag: &str| tags.as_ref().is_some_and(|t| t.contains(tag));
    let mut facts = jade_view::MobFacts { corpse: corpse || has(TAG_CORPSE), risen: has(TAG_RISEN), visitor: has(TAG_VISITOR), stolen: has(TAG_LOOT), hive_born: has(crate::core::infest::TAG_HIVE), passing: has(TAG_PASSING), ..Default::default() };
    facts.trades = !facts.corpse && trades(host, player, e, kind);
    facts
}

/// The witch's and the piglin's own click gates, read without seeding or restocking them.
#[cfg(feature = "jade")]
fn trades(host: &mut dyn ServerHost, player: u128, e: EntityRef, kind: &str) -> bool {
    use super::mobs::seller::{Game, Stored, Till};
    use crate::core::mobs::{TAG_NEUTRAL, piglins, witch};
    if (kind != witch::KIND && kind != piglins::PIGLIN) || host.player(player).is_none_or(|p| p.game_mode(&*host) == Some(GameMode::Spectator)) {
        return false;
    }
    if kind == witch::KIND {
        let tags = e.tags(&*host);
        let has = |tag: &str| tags.as_ref().is_some_and(|t| t.contains(tag));
        let (hostile, neutral) = (witch::hostile_tagged(has), has(TAG_NEUTRAL));
        let data = super::animals::mob_rule(&*host, kind);
        let open = super::state::with_state(|s| s.rules.witch_trader && witch::trades(data.as_ref(), s.rules.mobs.get(kind), hostile, neutral));
        if !open {
            return false;
        }
    } else if !super::mobs::piglins::may_trade(&*host, player, e, kind) {
        return false;
    }
    let now = e.level(&*host).and_then(|l| l.game_time(&*host)).unwrap_or(0).max(0) as u64;
    match Game.read(host, e) {
        Stored::Data(d) => jade_view::seller_ready(Some(&d), now),
        Stored::Absent => Game.def(host, kind).is_some_and(|d| d.seed(kind, 0).usable()),
        Stored::Bad => false,
    }
}

/// Stacks carried and pack slots of an animal that has a pack.
#[cfg(feature = "jade")]
fn pack_fill(data: &crate::core::animals::AnimalData, def: Option<&crate::core::animals::data::AnimalDef>) -> Option<(usize, u8)> {
    let slots = def.map_or(0, |d| crate::core::mobs::pack::effective_pack_slots(d, data.breed));
    (slots > 0).then(|| (super::state::with_state(|s| s.cargo.get(&data.pack_key).map_or(0, |c| c.stacks.len())), slots))
}

#[cfg(feature = "jade")]
fn animal_lines(host: &mut dyn ServerHost, req: &jade::Request, e: EntityRef, lines: &mut Vec<jade::Line>) {
    if !jade::plugin_on(&*host, ANIMAL_OPTION) {
        return;
    }
    let kind = super::kind_of(&*host, e);
    if kind == super::COLONIST || kind == "minecraft:player" {
        return;
    }
    let saved = super::animals::read(host, e);
    let def = super::animals::def(&*host, &kind);
    // A pet tamed the game's way has saved data but no owner in it: it is not wild.
    let kept = saved.as_ref().is_none_or(|d| d.owner.is_none()) && super::animals::tame::has_keeper(host, e, def.as_ref());
    let data = jade_view::card_data(saved, def.as_ref(), kept, super::animals::table::get(e.id().get()).mad);
    let mut facts = mob_facts(host, req.player, e, &kind);
    let mut found = Vec::new();
    if let Some(data) = data {
        let now = e.level(&*host).and_then(|l| l.game_time(&*host)).unwrap_or(0).max(0) as u64;
        let op = super::townhall::op_bypass(&*host, req.player);
        let details = super::state::with_state(|s| jade_view::owner_details(data.owner, req.player, op, &s.camps));
        let (owner_name, master_name, show_training) = match data.owner {
            Some(crate::core::animals::Owner::Player(uuid)) => {
                (details.then(|| host.players().profile_by_uuid(uuid).map(|p| p.name.to_owned())).flatten(), details.then(|| data.master).flatten().and_then(|m| match m {
                crate::core::animals::MasterRef::Player(id) => host.players().profile_by_uuid(id).map(|p| p.name.to_owned()),
                crate::core::animals::MasterRef::Colonist(_) => None,
                }), false)
            },
            Some(crate::core::animals::Owner::Colony(cid)) => crate::engine::state::with_state(|s| {
                let Some(camp) = s.camps.iter().find(|c| c.colony_id == cid) else { return (None, None, false) };
                let master_name = if details { data.master.and_then(|m| match m {
                    crate::core::animals::MasterRef::Player(id) => host.players().profile_by_uuid(id).map(|p| p.name.to_owned()),
                    crate::core::animals::MasterRef::Colonist(id) => camp.colonists.iter().find(|c| c.id == crate::core::ColonistId(id)).map(|c| c.name.clone()),
                }) } else { None };
                (details.then(|| camp.name.clone()), master_name, details)
            }),
            None => (None, None, false),
        };
        found = jade_view::lines(super::animals::table::get(e.id().get()), &data, def.as_ref().filter(|_| !kept), owner_name.as_deref(), master_name.as_deref(), details, show_training, now);
        facts.pack = details.then(|| pack_fill(&data, def.as_ref())).flatten();
        facts.colony_golem = crate::core::mobs::golems::is_golem(&kind) && matches!(data.owner, Some(crate::core::animals::Owner::Colony(_)));
    }
    found.extend(jade_view::mob_lines(facts));
    for l in found {
        if !l.is_empty() {
            lines.push(jade::Line::text(marker(&Txt::from(&l))));
        }
    }
}

/// Hut blocks, stations, order sites and rooms: the camp's lines for the block.
#[cfg(feature = "jade")]
fn block_lines(host: &mut dyn ServerHost, req: &jade::Request, lines: &mut Vec<jade::Line>) {
    if req.dimension != super::DIMENSION {
        return;
    }
    let show = jade_view::BlockShow { building: jade::plugin_on(&*host, BUILDING_OPTION), room: jade::plugin_on(&*host, ROOM_OPTION) };
    let mut found = super::state::with_state(|s| {
        let mut found: Vec<Txt> = s.camps.iter().flat_map(|c| jade_view::block_card(c, req.pos, show)).collect();
        found.extend(super::part_block::jade_lines(s, req.pos).into_iter().map(Txt::from));
        found.extend(s.camps.iter().find_map(|c| jade_view::event_block_line(c, req.pos)));
        found.extend(s.vaults.casket_line(req.pos).map(Txt::from));
        found.extend(s.camps.iter().find_map(|c| crate::core::infest::sites::jade_line(c, req.pos)).map(|l| Txt::from(&l)));
        found.extend(s.camps.iter().find_map(|c| crate::core::infest::ui::marked_line(c, req.pos)).map(|l| Txt::from(&l)));
        found.extend(jade_view::converter_line(&s.power, req.pos, &s.rules).map(Txt::from));
        found.extend(jade_view::power_line(&s.power, req.pos, &s.rules).map(Txt::from));
        found
    });
    // FILTH-FL1: kind and thickness of a filth block; FOOD3: crop growth & limiting condition.
    found.extend(super::filth::jade_line(host, req.pos).map(Txt::from));
    found.extend(super::crops::jade_lines(host, req.pos).into_iter().map(Txt::from));
    found.extend(super::infest::hive::jade_line(host, req.pos).map(|l| Txt::from(&l)));
    lines.extend(found.iter().map(|t| jade::Line::text(marker(t))));
}

/// The three toggles on Jade's Plugin Settings screen (the labels are lang keys).
#[cfg(feature = "jade")]
fn options() {
    jade::register_option(COLONIST_OPTION, "config.jade.plugin_foundry_settlements.colonist", true);
    jade::register_option(BUILDING_OPTION, "config.jade.plugin_foundry_settlements.building", true);
    jade::register_option(ROOM_OPTION, "config.jade.plugin_foundry_settlements.room", true);
    jade::register_option(ANIMAL_OPTION, "config.jade.plugin_foundry_settlements.animal", true);
}

/// Colonists are nitwits only to keep vanilla's villager brain idle: Jade's profession line says nothing.
#[cfg(feature = "jade")]
fn hide_profession(host: &dyn ClientHost, target: &jade::Target, lines: &mut Vec<jade::Line>) {
    if !matches!(target, jade::Target::Entity { kind, .. } if kind == super::COLONIST) {
        return;
    }
    let name = host.translate("entity.minecraft.villager.nitwit").unwrap_or_else(|| "nitwit".to_owned());
    let nitwit = jade::El::Text(format!("§f{name}"));
    lines.retain(|l| !l.els.iter().filter(|e| !matches!(e, jade::El::Priority(_))).eq([&nitwit]));
}

/// Registers the providers (idempotent; call from a server hook behind `if_installed!`).
#[cfg(feature = "jade")]
pub fn register() {
    options();
    jade::register_server_entity_at("foundry_settlements:colonist", jade::position::BODY, colonist_lines);
    jade::register_server_entity_at("foundry_settlements:animal_health", jade::position::BODY, animal_lines);
    jade::register_server(block_lines);
}

#[cfg(not(feature = "jade"))]
pub fn register() {}

/// The client's half, once: a player on a dedicated server needs the toggles too.
pub fn client_tick(host: &mut dyn ClientHost) {
    mod_api::if_installed!(host, jade, {
        static REGISTERED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
        if !REGISTERED.swap(true, std::sync::atomic::Ordering::Relaxed) {
            options();
            jade::add_tooltip_collected_callback(0, hide_profession);
        }
    });
}
