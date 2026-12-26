//! TS1-comfort: exposure to cold and heat. A colonist outside its comfort range (set by what it
//! wears, `garments::comfort_range`) builds up hypothermia or heatstroke; both slow it down, and at
//! 100 % they kill. Formulas are the colony-sim wiki's (Hypothermia, Heatstroke pages), converted so
//! one the colony sim day is one Minecraft day: one wiki "60-tick step" is 24 Foundry ticks, and a pass
//! of [`PASS_TICKS`] (5 steps) applies five steps at once. Thought magnitudes are unverified
//! Foundry choices (see `specs/TS1-comfort-health.md`).

use super::body::Capacities;
use serde::{Deserialize, Serialize};

/// Foundry ticks per exposure pass (five wiki steps of 24 ticks).
pub const PASS_TICKS: u32 = 120;
/// Wiki steps per pass.
const STEPS: f32 = 5.0;
/// The most unloaded time a single update counts (half a day).
pub const OFFLINE_CAP: u32 = 12_000;
/// Degrees beyond the comfort edge before hypothermia or heatstroke starts.
pub const MARGIN: f32 = 10.0;
/// Outside comfort by this much a colonist looks for shelter.
pub const SHELTER_BEYOND: f32 = 5.0;

/// Which exposure killed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cause {
    Hypothermia,
    Heatstroke,
}

impl Cause {
    /// The cause as it reads after "died of" (English).
    pub fn name(self) -> &'static str {
        match self {
            Cause::Hypothermia => "hypothermia",
            Cause::Heatstroke => "heatstroke",
        }
    }
}

/// What a pass found.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event {
    None,
    Died(Cause),
}

/// How bad an exposure is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Stage {
    None,
    Shivering,
    Minor,
    Serious,
    Extreme,
}

impl Stage {
    pub fn name(self) -> &'static str {
        match self {
            Stage::None => "none",
            Stage::Shivering => "initial",
            Stage::Minor => "minor",
            Stage::Serious => "serious",
            Stage::Extreme => "extreme",
        }
    }
}

/// A colonist's exposure, saved with it.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Exposure {
    /// Hypothermia severity, 0..1.
    #[serde(default)]
    pub hypo: f32,
    /// Heatstroke severity, 0..1.
    #[serde(default)]
    pub heat: f32,
    /// The temperature met at the last update (for the colonist page).
    #[serde(skip)]
    pub seen: Option<f32>,
    /// The tick of the last update (0: none yet).
    #[serde(default)]
    pub last: u64,
    /// Ticks not yet turned into passes.
    #[serde(default)]
    pub acc: u32,
    /// The worst degrees below / above the comfort range met while asleep tonight.
    #[serde(default)]
    pub night_below: f32,
    #[serde(default)]
    pub night_above: f32,
    #[serde(default)]
    pub was_asleep: bool,
    /// Serious stage already announced to the owner (cleared when it ends).
    #[serde(default)]
    pub told_hypo: bool,
    #[serde(default)]
    pub told_heat: bool,
}

/// The heatstroke curve (wiki points, linear between them).
pub fn curve(excess: f32) -> f32 {
    const PTS: [(f32, f32); 7] = [(0.0, 0.0), (25.0, 25.0), (50.0, 40.0), (100.0, 60.0), (200.0, 80.0), (400.0, 100.0), (4000.0, 1000.0)];
    if excess <= 0.0 {
        return 0.0;
    }
    for pair in PTS.windows(2) {
        let (a, b) = (pair[0], pair[1]);
        if excess <= b.0 {
            return a.1 + (b.1 - a.1) * (excess - a.0) / (b.0 - a.0);
        }
    }
    PTS[6].1
}

/// Hypothermia growth per wiki step for `below` degrees under the comfort minimum (0 within the margin).
pub fn growth_hypo(below: f32) -> f32 {
    if below <= MARGIN {
        return 0.0;
    }
    (0.00075f32).max((below - MARGIN) * 0.0000645)
}

/// Heatstroke growth per wiki step for `above` degrees over the comfort maximum (0 within the margin).
pub fn growth_heat(above: f32) -> f32 {
    if above <= MARGIN {
        return 0.0;
    }
    (0.000375f32).max(0.0000645 * curve(above - MARGIN))
}

/// Recovery per wiki step at severity `sev`.
pub fn recovery(sev: f32) -> f32 {
    (0.0015f32).max((0.015f32).min(0.027 * sev))
}

/// The stage of a severity.
pub fn stage(sev: f32) -> Stage {
    if sev > 0.62 {
        Stage::Extreme
    } else if sev > 0.35 {
        Stage::Serious
    } else if sev > 0.20 {
        Stage::Minor
    } else if sev > 0.04 {
        Stage::Shivering
    } else {
        Stage::None
    }
}

/// (consciousness cap/multiplier, manipulation x, moving x, pain +) of a stage.
fn effects(s: Stage, hypothermia: bool) -> (f32, f32, f32, f32) {
    let manip = |m: f32| if hypothermia { m } else { 1.0 };
    match s {
        Stage::None => (1.0, 1.0, 1.0, 0.0),
        Stage::Shivering => (0.95, manip(0.92), 1.0, 0.0),
        Stage::Minor => (0.90, manip(0.80), 0.90, 0.0),
        Stage::Serious => (0.80, manip(0.50), 0.70, 0.15),
        Stage::Extreme => (0.10, 1.0, 1.0, 0.30),
    }
}

/// Applies the exposure to `c` (the body's capacities) and returns the pain it adds. Takes the
/// worse stage of hypothermia and heatstroke per capacity.
pub fn apply(c: &mut Capacities, e: &Exposure) -> f32 {
    let h = effects(stage(e.hypo), true);
    let t = effects(stage(e.heat), false);
    let extreme = stage(e.hypo) == Stage::Extreme || stage(e.heat) == Stage::Extreme;
    let cons = h.0.min(t.0);
    let pain = h.3.max(t.3);
    if extreme {
        c.consciousness = c.consciousness.min(0.10);
    } else {
        c.consciousness *= cons;
        c.manipulation *= h.1.min(t.1);
        c.moving *= h.2.min(t.2);
    }
    pain
}

/// Raw thought value for `beyond` degrees outside comfort: -(1 + beyond/3), at most `cap` bad.
pub fn raw_beyond(beyond: f32, cap: i32) -> i32 {
    -((1 + (beyond / 3.0).floor() as i32).min(cap))
}

impl Exposure {
    /// Takes `ticks` since the last call and runs the passes they add up to. Time not loaded counts
    /// at most [`OFFLINE_CAP`].
    pub fn pass(&mut self, ambient: f32, comfort: (f32, f32), ticks: u32) -> Event {
        self.acc += ticks.min(OFFLINE_CAP);
        let mut event = Event::None;
        while self.acc >= PASS_TICKS {
            self.acc -= PASS_TICKS;
            let below = comfort.0 - ambient;
            let above = ambient - comfort.1;
            if below > MARGIN {
                self.hypo += STEPS * growth_hypo(below);
            } else if below <= 0.0 {
                self.hypo -= STEPS * recovery(self.hypo);
            }
            if above > MARGIN {
                self.heat += STEPS * growth_heat(above);
            } else if above <= 0.0 {
                self.heat -= STEPS * recovery(self.heat);
            }
            self.hypo = self.hypo.clamp(0.0, 1.0);
            self.heat = self.heat.clamp(0.0, 1.0);
            if self.hypo >= 1.0 {
                event = Event::Died(Cause::Hypothermia);
                break;
            }
            if self.heat >= 1.0 {
                event = Event::Died(Cause::Heatstroke);
                break;
            }
        }
        event
    }

    /// Notes the temperature while asleep and returns the "slept in the cold/heat" raw values (cold,
    /// hot) on waking, each 0 when there is none.
    pub fn sleep_watch(&mut self, asleep: bool, ambient: f32, comfort: (f32, f32)) -> (i32, i32) {
        let mut out = (0, 0);
        if asleep {
            if !self.was_asleep {
                self.night_below = 0.0;
                self.night_above = 0.0;
            }
            self.night_below = self.night_below.max(comfort.0 - ambient);
            self.night_above = self.night_above.max(ambient - comfort.1);
        } else if self.was_asleep {
            if self.night_below > 0.0 {
                out.0 = raw_beyond(self.night_below, 6);
            }
            if self.night_above > 0.0 {
                out.1 = raw_beyond(self.night_above, 6);
            }
            self.night_below = 0.0;
            self.night_above = 0.0;
        }
        self.was_asleep = asleep;
        out
    }

    /// The thermal thoughts to hold now: (key, raw). "Cold"/"Hot" outside comfort, "Freezing"/
    /// "Overheated" once the exposure shows (above 4 %).
    pub fn feel(&self, ambient: f32, comfort: (f32, f32)) -> Vec<(&'static str, i32)> {
        let mut out = Vec::new();
        let below = comfort.0 - ambient;
        let above = ambient - comfort.1;
        if below > 0.0 {
            out.push(("cold", raw_beyond(below, 10)));
        }
        if above > 0.0 {
            out.push(("hot", raw_beyond(above, 10)));
        }
        if self.hypo > 0.04 {
            out.push(("freezing", -10));
        }
        if self.heat > 0.04 {
            out.push(("overheated", -10));
        }
        out
    }

    /// Whether the colonist should walk to a room within comfort (outside it by over 5 degrees).
    pub fn seeks_shelter(&self, ambient: f32, comfort: (f32, f32)) -> bool {
        comfort.0 - ambient > SHELTER_BEYOND || ambient - comfort.1 > SHELTER_BEYOND
    }

    /// The worse of the two stages is at least serious.
    pub fn serious(&self) -> (bool, bool) {
        (stage(self.hypo) >= Stage::Serious, stage(self.heat) >= Stage::Serious)
    }

    /// Whether any exposure is on.
    pub fn any(&self) -> bool {
        self.hypo > 0.0 || self.heat > 0.0
    }
}

/// The colonist page's lines: the temperature met against the comfort range, and any exposure.
pub fn lines(c: &super::camp::Colonist) -> Vec<super::Line> {
    use crate::line;
    let mut out = Vec::new();
    let (lo, hi) = super::garments::comfort_range(c.apparel.worn());
    if let Some(t) = c.exposure.seen {
        out.push(line!("screen.foundry_settlements.temp_line", "Temperature %s C (comfort %s..%s C)", crate::core::line::signed(&format!("{t:.1}")), crate::core::line::signed(&format!("{lo:.0}")), crate::core::line::signed(&format!("{hi:.0}"))));
    } else {
        // Before the first temperature reading the comfort range (what the garments insulate) still shows.
        out.push(line!("screen.foundry_settlements.comfort_line", "Comfort %s..%s C", crate::core::line::signed(&format!("{lo:.0}")), crate::core::line::signed(&format!("{hi:.0}"))));
    }
    for (sev, key, en) in [(c.exposure.hypo, 0, "Hypothermia"), (c.exposure.heat, 1, "Heatstroke")] {
        if sev > 0.0 {
            let pct = format!("{:.0}", sev * 100.0);
            let st = stage(sev).name();
            out.push(if key == 0 {
                line!("screen.foundry_settlements.hypothermia_line", "Hypothermia %s%% (%s)", pct, st)
            } else {
                let _ = en;
                line!("screen.foundry_settlements.heatstroke_line", "Heatstroke %s%% (%s)", pct, st)
            });
        }
    }
    out.extend(super::hazards::ash_line(c.ash_sickness));
    out
}

#[cfg(test)]
#[path = "tests/exposure_tests.rs"]
mod tests;
