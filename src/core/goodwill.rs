//! FACTIONS-EVO F2: what the player and the camp do that moves goodwill, outside trade and prison.

use super::camp::{Camp, block_of};
use super::events::{Rescue, Role};
use super::factions::{Status, Why};
use super::permissions::Action;
use super::traders::{Called, DAY, EMERALD};
use super::{Line, Pos, World, manhattan};
use crate::line;

/// The clothes a downed crash survivor is stripped of **[Foundry choice]**.
const SURVIVOR_CLOTHES: [&str; 2] = ["minecraft:leather_chestplate", "minecraft:leather_leggings"];

/// Who a faction holds to account for a death.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Killer {
    /// Every camp that player owns or manages.
    Player(u128),
    /// The camp of that colonist.
    Colonist(u128),
}

fn answers_for(camp: &Camp, killer: Killer) -> bool {
    match killer {
        Killer::Player(p) => camp.can(p, Action::ManageHuts),
        Killer::Colonist(uuid) => camp.by_uuid(uuid).is_some(),
    }
}

/// A lead trader or a guest was killed by a player or colonist (call before the camp forgets them):
/// the trader costs [`Why::KillTrader`], a visitor of an allied faction [`Why::KillVisitor`].
/// Whether the dead one belonged to a faction.
pub fn member_killed(camps: &mut [Camp], uuid: u128, killer: Killer, now: u64) -> bool {
    let found = camps.iter().find_map(|c| {
        if let Some(car) = c.trade.caravan.as_ref().filter(|car| car.uuid == uuid) {
            return Some((car.faction, Why::KillTrader));
        }
        if let Some(car) = c.trade.caravan.as_ref().filter(|car| car.pack_animals.contains(&uuid)) {
            return Some((car.faction, Why::KillVisitor));
        }
        c.trade.guests.iter().find(|g| g.uuid == uuid).and_then(|g| g.faction).map(|f| (f, Why::KillVisitor))
    });
    let Some((faction, why)) = found else { return false };
    for camp in camps.iter_mut().filter(|c| answers_for(c, killer)) {
        let counts = why != Why::KillVisitor || camp.factions.get(faction).is_some_and(|f| f.status == Status::Ally);
        if counts {
            camp.move_goodwill(faction, why, now);
        }
    }
    true
}

/// A player stripped someone in the camp at `home`: their other camps hear of it too.
pub fn stripped_elsewhere(camps: &mut [Camp], player: u128, home: Pos, faction: u8, now: u64) {
    for camp in camps.iter_mut().filter(|c| c.center != home && answers_for(c, Killer::Player(player))) {
        camp.move_goodwill(faction, Why::StripDowned, now);
    }
}

/// A downed person of a faction, who can be stripped.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Downed {
    Guest(u128),
    Prisoner(super::ColonistId),
}

impl Camp {
    /// Records a fixed goodwill row and tells the camp what changed.
    fn move_goodwill(&mut self, faction: u8, why: Why, now: u64) {
        let applied = self.factions.record(faction, why, now);
        if applied.delta == 0.0 {
            return;
        }
        let Some(name) = self.factions.get(faction).map(|f| f.name.clone()) else { return };
        self.rt.jail.notes.push(line!("message.foundry_settlements.goodwill_moved", "%s: %s goodwill (%s).", name, crate::core::line::signed(&format!("{:+.0}", applied.delta)), why.title()));
    }

    /// Emeralds from the stockpile sent as a gift; the goodwill gained.
    pub fn send_gift(&mut self, w: &mut dyn World, faction: u8, emeralds: u32, now: u64) -> Result<f32, Line> {
        let f = self.factions.get(faction).ok_or_else(|| line!("message.foundry_settlements.gift_nobody", "There is no such faction."))?;
        if f.locked() {
            return Err(line!("message.foundry_settlements.faction_locked", "%s never changes its mind.", f.name.clone()));
        }
        let stockpiles = self.rt.stockpiles.clone();
        let held = |p: &Pos| {
            let kept = self.rt.reserved.get(&(*p, EMERALD.to_owned())).copied().unwrap_or(0);
            w.container(*p).and_then(|c| c.get(EMERALD).copied()).unwrap_or(0).saturating_sub(kept)
        };
        let free: Vec<(Pos, u32)> = stockpiles.iter().map(|p| (*p, held(p))).collect();
        if free.iter().map(|(_, n)| n).sum::<u32>() < emeralds {
            return Err(line!("message.foundry_settlements.cant_afford", "The stockpile does not hold %s emeralds.", emeralds));
        }
        let mut left = emeralds;
        for (p, n) in free {
            if left > 0 && n > 0 {
                left -= w.stock_take(p, EMERALD, left.min(n)).min(left);
            }
        }
        Ok(self.factions.gift(faction, emeralds - left, now))
    }

    /// Asks `faction` for a caravan: -15 goodwill, once per 4 days; it sets out within a day.
    pub fn call_caravan(&mut self, faction: u8, now: u64) -> Result<(), Line> {
        let f = self.factions.get(faction).ok_or_else(|| line!("message.foundry_settlements.gift_nobody", "There is no such faction."))?;
        let name = f.name.clone();
        if self.trade.called.is_some() {
            return Err(line!("message.foundry_settlements.call_waiting", "A caravan you called is still on its way."));
        }
        if f.kind.trader_kinds().is_empty() || !self.factions.call(faction, now) {
            return Err(line!("message.foundry_settlements.call_refused", "%s will not send a caravan now.", name));
        }
        let at = now + DAY / 12 + super::recreation::roll(self.seed() ^ now) % (DAY - DAY / 12);
        self.trade.called = Some(Called { faction, at });
        Ok(())
    }

    /// The nearest downed faction member within `reach` of `at` who still has clothes to take.
    pub fn downed_member_near(&self, w: &dyn World, at: Pos, reach: u32) -> Option<Downed> {
        let guests = self.trade.guests.iter().filter_map(|g| {
            let down = matches!(g.role, Role::Survivor { rescue: Rescue::Down | Rescue::Resting { .. }, .. });
            let pos = block_of(w.guest_pos(g.uuid)?);
            (down && !g.stripped && g.faction.is_some()).then_some((manhattan(pos, at), Downed::Guest(g.uuid)))
        });
        let prisoners = self.colonists.iter().filter_map(|c| {
            let p = c.prisoner.as_ref().filter(|_| self.rt.downed.contains(&c.id) && !c.stripped)?;
            let pos = block_of(w.colonist_pos(c.id)?);
            p.faction_id().filter(|_| !p.was_colonist).map(|_| (manhattan(pos, at), Downed::Prisoner(c.id)))
        });
        guests.chain(prisoners).filter(|(d, _)| *d <= reach).min_by_key(|(d, _)| *d).map(|(_, who)| who)
    }

    /// Takes a downed member's clothes (they fall beside them); their faction minds. Their name.
    pub fn strip_member(&mut self, w: &mut dyn World, who: Downed, now: u64) -> Option<(String, u8)> {
        let (name, faction) = match who {
            Downed::Guest(uuid) => {
                let at = block_of(w.guest_pos(uuid)?);
                let g = self.trade.guests.iter_mut().find(|g| g.uuid == uuid && !g.stripped)?;
                let faction = g.faction?;
                g.stripped = true;
                let found = (g.name.clone(), faction);
                for item in SURVIVOR_CLOTHES {
                    w.drop_item(at, item);
                }
                found
            }
            Downed::Prisoner(id) => {
                let at = block_of(w.colonist_pos(id)?);
                let i = self.index(id)?;
                if self.colonists[i].stripped {
                    return None;
                }
                let faction = self.colonists[i].prisoner.as_ref()?.faction_id()?;
                self.colonists[i].stripped = true;
                for item in super::prison::UNIFORM {
                    w.drop_item(at, item);
                }
                w.undress(id);
                (self.colonists[i].name.clone(), faction)
            }
        };
        self.move_goodwill(faction, Why::StripDowned, now);
        Some((name, faction))
    }
}

