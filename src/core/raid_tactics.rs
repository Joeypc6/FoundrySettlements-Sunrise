//! RAID2 (#852): how a raid goes about it. The settlement's raid points unlock the archetypes and weigh them;
//! [`raid_sappers`](super::raid_sappers), [`raid_siege`](super::raid_siege) and
//! [`raid_pods`](super::raid_pods) carry them out, and a split raid only differs in where and when it starts.

use super::camp::Camp;
use super::line::Line;
use super::raids::Active;
use super::{Pos, raid_run};
use crate::line;
use serde::{Deserialize, Serialize};

/// How long the parts of a split raid gather before they charge together: one to two real minutes.
pub const MUSTER_MIN: u64 = 1_200;
pub const MUSTER_MAX: u64 = 2_400;
/// The fewest raiders worth splitting.
pub const SPLIT_FROM: u32 = 8;
/// The most sides a split raid comes from.
const SIDES: u32 = 3;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Tactic {
    #[default]
    Assault,
    /// Digs through the walls on a way that keeps out of the guard towers' reach.
    Sappers,
    /// Shells the settlement from a camp of its own.
    Siege,
    /// Lands inside the settlement.
    Skyfall,
    /// Comes from several sides at once.
    Split,
}

impl Tactic {
    pub const ALL: [Tactic; 5] = [Tactic::Assault, Tactic::Sappers, Tactic::Siege, Tactic::Skyfall, Tactic::Split];

    pub fn key(self) -> &'static str {
        match self {
            Tactic::Assault => "assault",
            Tactic::Sappers => "sappers",
            Tactic::Siege => "siege",
            Tactic::Skyfall => "skyfall",
            Tactic::Split => "split",
        }
    }

    pub fn from_key(key: &str) -> Option<Tactic> {
        Tactic::ALL.into_iter().find(|t| t.key() == key)
    }

    pub fn title(self) -> Line {
        match self {
            Tactic::Assault => line!("raid.foundry_settlements.tactic_assault", "Open Assault"),
            Tactic::Sappers => line!("raid.foundry_settlements.tactic_sappers", "Sapper Breachers"),
            Tactic::Siege => line!("raid.foundry_settlements.tactic_siege", "Artillery Siege"),
            Tactic::Skyfall => line!("raid.foundry_settlements.tactic_skyfall", "Skyfall Drop Assault"),
            Tactic::Split => line!("raid.foundry_settlements.tactic_split", "Multi-Front Split Raid"),
        }
    }

    /// The raid points from which it may come, and its weight at full strength.
    fn odds(self) -> (u32, u32) {
        match self {
            Tactic::Assault => (0, 50),
            Tactic::Split => (480, 20),
            Tactic::Sappers => (600, 16),
            Tactic::Skyfall => (900, 12),
            Tactic::Siege => (1_200, 12),
        }
    }

    /// Its weight for a raid of `points`: half where it unlocks, all of it at twice that.
    pub fn weight(self, points: u32) -> u32 {
        let (from, full) = self.odds();
        match points {
            p if p < from => 0,
            _ if from == 0 => full,
            p => full * p.min(2 * from) / (2 * from),
        }
    }

    /// The share of the planned raiders that come, in percent: who lands behind the walls needs fewer.
    pub fn share(self) -> u32 {
        if self == Tactic::Skyfall { 75 } else { 100 }
    }

    /// Spawn points a raid of `amount` asks for.
    pub fn points_wanted(self, amount: u32) -> u32 {
        let usual = super::raids::spawn_points_wanted(amount);
        match self {
            Tactic::Assault => usual,
            Tactic::Split => usual.clamp(2, SIDES),
            // One camp, one tunnel, one drop.
            Tactic::Sappers | Tactic::Siege | Tactic::Skyfall => 1,
        }
    }
}

/// The archetype of a raid of `points`, among those `may` allows.
pub fn choose(points: u32, roll: u64, may: impl Fn(Tactic) -> bool) -> Tactic {
    let open = Tactic::ALL.map(|t| (t, if may(t) { t.weight(points) } else { 0 }));
    let mut left = roll % u64::from(open.iter().map(|o| o.1).sum::<u32>().max(1));
    for (tactic, weight) in open {
        if left < u64::from(weight) {
            return tactic;
        }
        left -= u64::from(weight);
    }
    Tactic::Assault
}

/// Whether the world's rules and caps let a raid of `amount` come this way to `camp`.
pub(super) fn allowed(camp: &Camp, tactic: Tactic, amount: u32) -> bool {
    let rules = camp.rt.raid_settings;
    match tactic {
        Tactic::Assault => true,
        _ if !rules.tactics => false,
        Tactic::Sappers => rules.break_blocks && rules.breach_blocks > 0,
        Tactic::Siege => rules.break_blocks && camp.has_room(super::scheduler::Cap::Sieges, camp.sieges()),
        Tactic::Skyfall => true,
        Tactic::Split => amount >= SPLIT_FROM,
    }
}

/// Whether `a` and `b` lie at least 60 degrees apart as seen from `heart`.
pub fn apart(heart: Pos, a: Pos, b: Pos) -> bool {
    let from = |p: Pos| [f64::from(p[0] - heart[0]), f64::from(p[2] - heart[2])];
    let (a, b) = (from(a), from(b));
    a[0] * b[0] + a[1] * b[1] <= 0.5 * a[0].hypot(a[1]) * b[0].hypot(b[1])
}

/// What the settlement is told of the way this raid comes, besides the usual warning.
pub(super) fn notice(camp: &Camp, raid: &Active) -> Option<Line> {
    let from = raid.points.first()?.spawn;
    let side = raid_run::direction(camp.hall.unwrap_or(camp.center), from);
    let name = camp.name.clone();
    Some(match raid.tactic {
        Tactic::Assault => return None,
        Tactic::Sappers => line!("message.foundry_settlements.raid_sappers", "Sapper Breachers are among them: they keep away from your guard towers and dig straight through the walls!"),
        Tactic::Siege => line!("message.foundry_settlements.raid_siege", "An Artillery Siege is being set up to the %s of %s. Storm it or break its mortars and supplies!", side, name),
        Tactic::Skyfall => {
            let at = raid.landing.as_ref()?.spots.first()?;
            line!("message.foundry_settlements.raid_skyfall", "Skyfall Drop Assault! Raiders will land around %s, %s, %s in half a minute. Thick roofs keep them out.", at[0], at[1], at[2])
        }
        Tactic::Split => line!("message.foundry_settlements.raid_split", "Multi-Front Split Raid! They gather on %s sides of %s and charge together in a minute or two. Man your posts!", raid.points.len(), name),
    })
}

/// For `/foundry debug raid state`.
pub fn status(raid: &Active, now: u64) -> Line {
    let siege = raid.siege.as_ref();
    let next = [raid.charge_at, siege.map_or(0, |s| s.next), raid.landing.as_ref().map_or(0, |l| l.at)].into_iter().max().unwrap_or(0);
    line!(
        "message.foundry_settlements.raid_tactic_state",
        "%s: %s blocks breached, %s mortars, %s supply crates, %s salvos left, next step in %s ticks.",
        raid.tactic.title(),
        raid.breached,
        siege.map_or(0, |s| s.mortars.len()),
        siege.map_or(0, |s| s.crates.len()),
        siege.map_or(0, |s| s.shells),
        next.saturating_sub(now)
    )
}
