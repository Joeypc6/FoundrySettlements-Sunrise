//! PVP1: server-authoritative colony opt-in and raid eligibility.

use serde::{Deserialize, Serialize};

use super::{camp::Camp, line::Line, rules::Rules};
use crate::line;

pub const TICKS_PER_MINUTE: u64 = 20 * 60;
pub const TICKS_PER_HOUR: u64 = 60 * TICKS_PER_MINUTE;

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ColonyPvpState {
    pub pvp_opt_in: bool,
    pub opt_in_changed_at: u64,
    pub last_member_online_at: u64,
    pub last_raided_at: Option<u64>,
    pub last_launched_raid_at: Option<u64>,
}

impl ColonyPvpState {
    pub fn set_opt_in(&mut self, enabled: bool, now: u64, raid_in_progress: bool, rules: &Rules) -> Result<(), Refusal> {
        if !enabled && self.pvp_opt_in {
            if raid_in_progress {
                return Err(Refusal::OptInLockedDuringRaid);
            }
            let lock = rules.pvp_offline_grace_minutes.max(0) as u64 * TICKS_PER_MINUTE;
            if now.saturating_sub(self.opt_in_changed_at) < lock {
                return Err(Refusal::OptInGraceActive);
            }
        }
        if self.pvp_opt_in != enabled {
            self.pvp_opt_in = enabled;
            self.opt_in_changed_at = now;
        }
        Ok(())
    }

    pub fn note_member_online(&mut self, now: u64) {
        self.last_member_online_at = now;
    }

    pub fn note_raid_launched(&mut self, now: u64) {
        self.last_launched_raid_at = Some(now);
    }

    pub fn note_raid_received(&mut self, now: u64) {
        self.last_raided_at = Some(now);
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    ServerDisabled,
    AttackerOptedOut,
    DefenderOptedOut,
    SameOwner,
    Allied,
    DefenderOffline,
    AttackerCooldown,
    DefenderCooldown,
    DefenderAlreadyRaided,
    OptInLockedDuringRaid,
    OptInGraceActive,
}

impl Refusal {
    pub fn line(self) -> Line {
        match self {
            Self::ServerDisabled => line!("message.foundry_settlements.pvp_server_disabled", "Colony PvP raids are disabled by the server."),
            Self::AttackerOptedOut => line!("message.foundry_settlements.pvp_attacker_opted_out", "Your colony has not opted in to PvP raids."),
            Self::DefenderOptedOut => line!("message.foundry_settlements.pvp_defender_opted_out", "That colony has not opted in to PvP raids."),
            Self::SameOwner => line!("message.foundry_settlements.pvp_same_owner", "You cannot raid a colony owned by the same player."),
            Self::Allied => line!("message.foundry_settlements.pvp_allied", "You cannot raid an allied colony."),
            Self::DefenderOffline => line!("message.foundry_settlements.pvp_defender_offline", "That colony is protected while its owner and officers are offline."),
            Self::AttackerCooldown => line!("message.foundry_settlements.pvp_attacker_cooldown", "Your colony is still on its outgoing raid cooldown."),
            Self::DefenderCooldown => line!("message.foundry_settlements.pvp_defender_cooldown", "That colony is still protected by its recent raid cooldown."),
            Self::DefenderAlreadyRaided => line!("message.foundry_settlements.pvp_defender_already_raided", "That colony already has an active PvP raid."),
            Self::OptInLockedDuringRaid => line!("message.foundry_settlements.pvp_opt_in_locked", "PvP opt-in cannot be changed during an active or incoming raid."),
            Self::OptInGraceActive => line!("message.foundry_settlements.pvp_opt_in_grace", "PvP opt-in cannot be disabled during its protection grace period."),
        }
    }
}

pub struct Eligibility<'a> {
    pub rules: &'a Rules,
    pub attacker: &'a Camp,
    pub defender: &'a Camp,
    pub defender_owner_or_officer_online: bool,
    pub allied: bool,
    pub defender_has_active_raid: bool,
    pub now: u64,
}

pub fn eligibility(input: Eligibility<'_>) -> Result<(), Refusal> {
    let Eligibility { rules, attacker, defender, defender_owner_or_officer_online, allied, defender_has_active_raid, now } = input;
    if !rules.pvp_raids_enabled {
        return Err(Refusal::ServerDisabled);
    }
    if !attacker.pvp.pvp_opt_in {
        return Err(Refusal::AttackerOptedOut);
    }
    if !defender.pvp.pvp_opt_in {
        return Err(Refusal::DefenderOptedOut);
    }
    if attacker.owner == defender.owner {
        return Err(Refusal::SameOwner);
    }
    if allied {
        return Err(Refusal::Allied);
    }
    let grace = rules.pvp_offline_grace_minutes.max(0) as u64 * TICKS_PER_MINUTE;
    if rules.pvp_offline_protection
        && !defender_owner_or_officer_online
        && now.saturating_sub(defender.pvp.last_member_online_at) > grace
    {
        return Err(Refusal::DefenderOffline);
    }
    if defender_has_active_raid {
        return Err(Refusal::DefenderAlreadyRaided);
    }
    if cooldown_active(attacker.pvp.last_launched_raid_at, now, rules.pvp_attacker_cooldown_hours) {
        return Err(Refusal::AttackerCooldown);
    }
    if cooldown_active(defender.pvp.last_raided_at, now, rules.pvp_target_cooldown_hours) {
        return Err(Refusal::DefenderCooldown);
    }
    Ok(())
}

fn cooldown_active(last: Option<u64>, now: u64, hours: i32) -> bool {
    last.is_some_and(|at| now < at.saturating_add(hours.max(0) as u64 * TICKS_PER_HOUR))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn camps() -> (Camp, Camp, Rules) {
        let mut attacker = Camp::new(1, "Ashford", [0, 64, 0]);
        let mut defender = Camp::new(2, "Brook", [100, 64, 0]);
        attacker.pvp.pvp_opt_in = true;
        defender.pvp.pvp_opt_in = true;
        let mut rules = Rules::default();
        rules.pvp_raids_enabled = true;
        (attacker, defender, rules)
    }

    fn request<'a>(rules: &'a Rules, attacker: &'a Camp, defender: &'a Camp, now: u64) -> Eligibility<'a> {
        Eligibility { rules, attacker, defender, defender_owner_or_officer_online: true, allied: false, defender_has_active_raid: false, now }
    }

    #[test]
    fn server_and_both_colonies_must_opt_in() {
        let (mut attacker, mut defender, mut rules) = camps();
        rules.pvp_raids_enabled = false;
        assert_eq!(eligibility(request(&rules, &attacker, &defender, 0)), Err(Refusal::ServerDisabled));
        rules.pvp_raids_enabled = true;
        attacker.pvp.pvp_opt_in = false;
        assert_eq!(eligibility(request(&rules, &attacker, &defender, 0)), Err(Refusal::AttackerOptedOut));
        attacker.pvp.pvp_opt_in = true;
        defender.pvp.pvp_opt_in = false;
        assert_eq!(eligibility(request(&rules, &attacker, &defender, 0)), Err(Refusal::DefenderOptedOut));
    }

    #[test]
    fn offline_grace_allows_recent_logout_and_then_protects_the_colony() {
        let (attacker, mut defender, rules) = camps();
        defender.pvp.last_member_online_at = 10;
        let offline = |now| Eligibility { defender_owner_or_officer_online: false, ..request(&rules, &attacker, &defender, now) };
        assert_eq!(eligibility(offline(10 + 15 * TICKS_PER_MINUTE)), Ok(()));
        assert_eq!(eligibility(offline(11 + 15 * TICKS_PER_MINUTE)), Err(Refusal::DefenderOffline));
    }

    #[test]
    fn attacker_and_target_cooldowns_have_distinct_refusals() {
        let (mut attacker, mut defender, rules) = camps();
        attacker.pvp.last_launched_raid_at = Some(100);
        assert_eq!(eligibility(request(&rules, &attacker, &defender, 101)), Err(Refusal::AttackerCooldown));
        attacker.pvp.last_launched_raid_at = None;
        defender.pvp.last_raided_at = Some(100);
        assert_eq!(eligibility(request(&rules, &attacker, &defender, 101)), Err(Refusal::DefenderCooldown));
    }

    #[test]
    fn ownership_alliances_and_active_raids_refuse_the_target() {
        let (mut attacker, mut defender, rules) = camps();
        defender.owner = attacker.owner;
        assert_eq!(eligibility(request(&rules, &attacker, &defender, 0)), Err(Refusal::SameOwner));
        defender.owner = 2;
        let allied = Eligibility { allied: true, ..request(&rules, &attacker, &defender, 0) };
        assert_eq!(eligibility(allied), Err(Refusal::Allied));
        let active = Eligibility { defender_has_active_raid: true, ..request(&rules, &attacker, &defender, 0) };
        assert_eq!(eligibility(active), Err(Refusal::DefenderAlreadyRaided));
    }

    #[test]
    fn opt_in_is_saved_and_cannot_be_disabled_during_raid_or_grace() {
        let rules = Rules::default();
        let mut state = ColonyPvpState::default();
        assert!(!state.pvp_opt_in);
        state.set_opt_in(true, 100, false, &rules).unwrap();
        assert_eq!(state.set_opt_in(false, 100 + 1, true, &rules), Err(Refusal::OptInLockedDuringRaid));
        assert_eq!(state.set_opt_in(false, 100 + 1, false, &rules), Err(Refusal::OptInGraceActive));
        state.set_opt_in(false, 100 + 15 * TICKS_PER_MINUTE, false, &rules).unwrap();
        assert!(!state.pvp_opt_in);
        let camp = Camp::new(1, "Legacy", [0, 64, 0]);
        let mut json = serde_json::to_value(camp).unwrap();
        json.as_object_mut().unwrap().remove("pvp");
        let restored: Camp = serde_json::from_value(json).unwrap();
        assert_eq!(restored.pvp, ColonyPvpState::default());
    }
}
