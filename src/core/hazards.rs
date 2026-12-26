//! HAZARDS1 (#923): the hazards that hang over one settlement's own land: the hums, the stages of ash sickness
//! and the haze that dims solar panels.

use super::camp::{Camp, SOCIAL_EVERY};
use super::claims::Claim;
use super::event_scope::{Ground, Sky, owner_of};
use super::recreation::roll;
use super::thoughts::DEFAULT_MULT;
use super::{Line, Pos, World};
use crate::line;
use serde::{Deserialize, Serialize};

/// A hum without a duration of its own.
pub const HUM_TICKS: u64 = 24_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HumKind {
    Dread,
    Soothe,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HumTier {
    Low,
    Medium,
    High,
}

impl HumTier {
    /// Half of the hums are low, three in ten medium.
    pub fn rolled(seed: u64) -> HumTier {
        match roll(seed ^ 0x4875_6D21) % 10 {
            0..5 => HumTier::Low,
            5..8 => HumTier::Medium,
            _ => HumTier::High,
        }
    }
}

/// The mood of a hum.
pub fn hum_mood(kind: HumKind, tier: HumTier) -> i32 {
    match (kind, tier) {
        (HumKind::Dread, HumTier::Low) => -12,
        (HumKind::Dread, HumTier::Medium) => -22,
        (HumKind::Dread, HumTier::High) => -40,
        (HumKind::Soothe, HumTier::Low) => 8,
        (HumKind::Soothe, HumTier::Medium) => 14,
        (HumKind::Soothe, HumTier::High) => 20,
    }
}

impl HumKind {
    pub fn thought(self) -> &'static str {
        match self {
            HumKind::Dread => "eerie_hum",
            HumKind::Soothe => "calm_wind",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Hum {
    pub kind: HumKind,
    pub tier: HumTier,
    pub until: u64,
}

/// How far ash sickness has come (colonists and animals alike).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum AshStage {
    Mild,
    Moderate,
    Serious,
    Extreme,
}

impl AshStage {
    pub fn of(severity: f32) -> Option<AshStage> {
        match severity {
            s if s >= 0.8 => Some(AshStage::Extreme),
            s if s >= 0.6 => Some(AshStage::Serious),
            s if s >= 0.4 => Some(AshStage::Moderate),
            s if s >= super::ash_fall::FELT => Some(AshStage::Mild),
            _ => None,
        }
    }

    /// The share of consciousness left; an extreme case collapses.
    pub fn consciousness(self) -> f32 {
        match self {
            AshStage::Mild => 0.95,
            AshStage::Moderate => 0.85,
            AshStage::Serious => 0.7,
            AshStage::Extreme => 0.25,
        }
    }
}

/// The health page's and Jade's line.
pub fn ash_line(severity: f32) -> Option<Line> {
    let pct = format!("{:.0}", severity * 100.0);
    Some(match AshStage::of(severity)? {
        AshStage::Mild => line!("screen.foundry_settlements.ash_mild", "Ash sickness %s%% (mild)", pct),
        AshStage::Moderate => line!("screen.foundry_settlements.ash_moderate", "Ash sickness %s%% (moderate)", pct),
        AshStage::Serious => line!("screen.foundry_settlements.ash_serious", "Ash sickness %s%% (serious)", pct),
        AshStage::Extreme => line!("screen.foundry_settlements.ash_extreme", "Ash sickness %s%% (extreme)", pct),
    })
}

/// What a solar panel under `sky` gets: whether the sun reaches it, and whether only at the weak rate.
pub fn solar_light(open: bool, raining: bool, sky: Option<&Sky>) -> (bool, bool) {
    (open && !sky.is_some_and(|s| s.eclipse), raining || sky.is_some_and(Sky::hazy))
}

impl Camp {
    /// Whether this settlement's hazards reach `p`: its claim, or land near it that nobody else claims.
    pub(crate) fn hazard_reaches(&self, w: &dyn World, p: Pos) -> bool {
        owner_of(&[Ground::of(self)], [p[0], p[2]]).is_some() && !w.foreign_claim(p, Claim::of(self).heart())
    }

    /// The strongest hum of a kind replaces the weaker one.
    pub(crate) fn start_hum(&mut self, w: &dyn World, kind: HumKind, tier: HumTier, now: u64, span: u64) {
        self.trade.events.hums.push(Hum { kind, tier, until: now.saturating_add(span) });
        self.hum_step(w, now);
    }

    pub(crate) fn hum_step(&mut self, w: &dyn World, now: u64) {
        self.trade.events.hums.retain(|h| h.until > now);
        for kind in [HumKind::Dread, HumKind::Soothe] {
            let Some(hum) = self.trade.events.hums.iter().copied().filter(|h| h.kind == kind).max_by_key(|h| hum_mood(kind, h.tier).abs()) else { continue };
            for i in 0..self.colonists.len() {
                let c = &self.colonists[i];
                let here = c.prisoner.is_none() && w.colonist_pos(c.id).is_some_and(|p| self.hazard_reaches(w, p.map(|v| v.floor() as i32)));
                if here {
                    let span = SOCIAL_EVERY.min(hum.until - now);
                    self.colonists[i].thoughts.add_raw(kind.thought(), hum_mood(kind, hum.tier), span, 1, DEFAULT_MULT, now, None);
                }
            }
        }
    }
}
