//! BP1-infection: the colony sim wound infection (specs/BP1-infection.md). A new wound gets an infection
//! chance by damage kind and room cleanliness and a 6 to 18 hour timer; at zero the chance is rolled
//! (tending cuts it). An infection then races the immunity: severity climbs 0.84 a day (less while
//! tended), immunity 0.6441 a day; once immunity is ahead the severity recedes, at 1.0 the colonist
//! dies. The types live in `body.rs`; the rules are here.
//!
//! Numbers: the colony-sim wiki Infection (chances, 0.84 and 0.6441 a day, 0.53 x quality, 0.7 recede).
//! Day and hour counts are kept (not the colony sim ticks); the pain share (0.3 x severity) and the cleanliness
//! factors of rooms are speccer choices.
//!
//! BP2 (surgery) calls [`Body::add_infection_check`](super::body::Body::add_infection_check) on the
//! wound it makes, with [`base_chance`] and [`cleanliness_factor`].

use super::body::{Damage, Infection, Injury, Rng};

/// Pain one infection adds per point of severity.
pub const PAIN: f32 = 0.3;
/// An infection this far along counts as life-threatening for the doctor (RC4's medicine ladder).
pub const LIFE_THREATENING: f32 = 0.5;
/// A tending holds this many hours.
pub const TEND_HOURS: f32 = 12.0;
/// Severity a day while the immunity is behind.
pub const SEVERITY_PER_DAY: f32 = 0.84;
/// What a quality 1 tending takes off the severity a day.
pub const TEND_PER_DAY: f32 = 0.53;
/// Immunity a day while sick.
pub const IMMUNITY_PER_DAY: f32 = 0.6441;
/// Severity lost a day once the immunity is ahead.
pub const RECEDE_PER_DAY: f32 = 0.7;

/// Where the colonist stood when hurt.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    Unknown,
    Outdoors,
    Indoors,
    Sterile,
}

/// The room's share of the base chance.
pub fn cleanliness_factor(place: Place) -> f32 {
    match place {
        Place::Unknown | Place::Outdoors => 1.0,
        Place::Indoors => 0.5,
        Place::Sterile => 0.32,
    }
}

/// Base chance per new injury by damage kind.
pub fn base_chance(kind: Damage) -> f32 {
    match kind {
        Damage::Bite | Damage::Burn => 0.30,
        Damage::Cut | Damage::Stab | Damage::Bullet | Damage::Scratch | Damage::Bomb | Damage::Frostbite | Damage::Electric => 0.15,
        Damage::Blunt => 0.0,
    }
}

/// The chance a new wound gets infected: none on a stump, a surgery-free prosthetic (`fitted`).
pub fn roll_chance(kind: Damage, fitted: bool, stump: bool, cleanliness_factor: f32) -> f32 {
    if fitted || stump {
        return 0.0;
    }
    (base_chance(kind) * cleanliness_factor).clamp(0.0, 1.0)
}

/// Hours until the roll: 6 to 18.
pub fn timer(rng: &mut Rng) -> f32 {
    6.0 + 12.0 * rng.f32()
}

/// The chance at the roll: a tending cuts it from 0.85 (quality 0) to 0.05 (quality 1) of the base.
pub fn tended_p(p: f32, tended: Option<f32>) -> f32 {
    match tended {
        Some(q) => p * (0.85 - 0.8 * q.min(1.0)),
        None => p,
    }
}

/// The chance a wound's roll takes: its base, the tending, and the room it was tended in.
pub fn roll_p(inj: &Injury) -> f32 {
    tended_p(inj.infect_p, inj.tended) * inj.tend_room.unwrap_or(1.0)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InfectionEvent {
    None,
    Started,
    Cured,
    /// Severity reached 1.0 (the body's `death()` reads it).
    Lethal,
}

/// `hours` pass on one wound's infection fields: the timer, the roll, the course.
/// Shared by colonist [`Injury`] and player burns.
pub fn step_fields(
    infect_p: f32,
    tended: Option<f32>,
    tend_room: Option<f32>,
    infect_in: &mut Option<f32>,
    infection: &mut Option<Infection>,
    hours: f32,
    rng: &mut Rng,
) -> InfectionEvent {
    let mut event = InfectionEvent::None;
    if let Some(left) = *infect_in {
        if left > hours {
            *infect_in = Some(left - hours);
        } else {
            *infect_in = None;
            let p = tended_p(infect_p, tended) * tend_room.unwrap_or(1.0);
            if infection.is_none() && rng.chance(p) {
                *infection = Some(Infection { severity: 0.0, immunity: 0.0, tended_q: None, tended_left: 0.0 });
                event = InfectionEvent::Started;
            }
        }
        if event == InfectionEvent::Started {
            return event;
        }
    }
    let Some(mut f) = *infection else { return event };
    let h = hours / 24.0;
    let held = f.tended_left.min(hours).max(0.0);
    f.tended_left = (f.tended_left - hours).max(0.0);
    if f.immunity > f.severity {
        f.severity -= RECEDE_PER_DAY * h;
    } else {
        f.severity += SEVERITY_PER_DAY * h;
        f.severity -= TEND_PER_DAY * f.tended_q.unwrap_or(0.0).min(1.0) * held / 24.0;
    }
    f.immunity += IMMUNITY_PER_DAY * h;
    if f.severity <= 0.0 {
        *infection = None;
        return InfectionEvent::Cured;
    }
    *infection = Some(f);
    if f.severity >= 1.0 {
        InfectionEvent::Lethal
    } else {
        InfectionEvent::None
    }
}

/// `hours` pass on one wound: the timer, the roll, the course.
pub fn step(inj: &mut Injury, hours: f32, rng: &mut Rng) -> InfectionEvent {
    step_fields(inj.infect_p, inj.tended, inj.tend_room, &mut inj.infect_in, &mut inj.infection, hours, rng)
}

#[cfg(test)]
#[path = "tests/infection_tests.rs"]
mod tests;
