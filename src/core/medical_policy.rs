//! MED: per-colonist and camp-default medicine allowance rules (issue #89).
//!
//! Controls which [`Medicine`] tier a doctor may use when tending or operating on a colonist:
//! - [`MedicinePolicy::NoCare`]: doctors skip this patient completely (no tending, no surgery).
//! - [`MedicinePolicy::NoMedicine`]: doctor care with bare hands only (no item consumed, no surgery).
//! - [`MedicinePolicy::Herbal`]: up to herbal medicine, falling back to bare hands.
//! - [`MedicinePolicy::Medicine`]: up to industrial medicine, falling back down through herbal to bare hands.
//! - [`MedicinePolicy::Advanced`]: up to advanced medicine, falling back down through lower tiers.
//! - [`MedicinePolicy::Smart`]: default severity-based escalation ladder (RC4).

use super::body::Medicine;
use super::line::Line;
use crate::line;
use serde::{Deserialize, Serialize};

/// Per-colonist or camp-default rule for which medicine tier a doctor may use.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum MedicinePolicy {
    /// Never tended or operated on.
    NoCare,
    /// Doctor care, bare hands only (no medicine item consumed).
    NoMedicine,
    /// Up to herbal medicine.
    Herbal,
    /// Up to industrial medicine.
    Medicine,
    /// Up to advanced medicine.
    Advanced,
    /// Auto-escalate by wound severity (default).
    #[default]
    Smart,
}

impl MedicinePolicy {
    pub const ALL: [MedicinePolicy; 6] = [
        MedicinePolicy::NoCare,
        MedicinePolicy::NoMedicine,
        MedicinePolicy::Herbal,
        MedicinePolicy::Medicine,
        MedicinePolicy::Advanced,
        MedicinePolicy::Smart,
    ];

    /// Canonical CLI/wire key.
    pub fn key(self) -> &'static str {
        match self {
            MedicinePolicy::NoCare => "no_care",
            MedicinePolicy::NoMedicine => "no_medicine",
            MedicinePolicy::Herbal => "herbal",
            MedicinePolicy::Medicine => "medicine",
            MedicinePolicy::Advanced => "advanced",
            MedicinePolicy::Smart => "smart",
        }
    }

    /// Parses a user-facing policy name (case-insensitive).
    pub fn parse(s: &str) -> Option<MedicinePolicy> {
        match s.trim().to_ascii_lowercase().as_str() {
            "no_care" | "nocare" | "off" => Some(MedicinePolicy::NoCare),
            "no_medicine" | "nomedicine" | "bare" | "hands" | "none" => Some(MedicinePolicy::NoMedicine),
            "herbal" => Some(MedicinePolicy::Herbal),
            "medicine" | "industrial" => Some(MedicinePolicy::Medicine),
            "advanced" => Some(MedicinePolicy::Advanced),
            "smart" | "auto" => Some(MedicinePolicy::Smart),
            _ => None,
        }
    }

    /// Cycles to the next policy (for UI buttons).
    pub fn next(self) -> MedicinePolicy {
        match self {
            MedicinePolicy::NoCare => MedicinePolicy::NoMedicine,
            MedicinePolicy::NoMedicine => MedicinePolicy::Herbal,
            MedicinePolicy::Herbal => MedicinePolicy::Medicine,
            MedicinePolicy::Medicine => MedicinePolicy::Advanced,
            MedicinePolicy::Advanced => MedicinePolicy::Smart,
            MedicinePolicy::Smart => MedicinePolicy::NoCare,
        }
    }

    /// Cycles back to the previous policy (right click).
    pub fn prev(self) -> MedicinePolicy {
        let i = Self::ALL.iter().position(|p| *p == self).unwrap_or(0);
        Self::ALL[(i + Self::ALL.len() - 1) % Self::ALL.len()]
    }

    /// The highest [`Medicine`] grade this policy allows; `None` for [`MedicinePolicy::NoCare`].
    pub fn max_medicine(self) -> Option<Medicine> {
        match self {
            MedicinePolicy::NoCare => None,
            MedicinePolicy::NoMedicine => Some(Medicine::None),
            MedicinePolicy::Herbal => Some(Medicine::Herbal),
            MedicinePolicy::Medicine => Some(Medicine::Medicine),
            MedicinePolicy::Advanced | MedicinePolicy::Smart => Some(Medicine::Advanced),
        }
    }

    /// Whether a doctor may tend using `grade` under this policy.
    pub fn allows(self, grade: Medicine) -> bool {
        match self {
            MedicinePolicy::NoCare => false,
            MedicinePolicy::NoMedicine => grade == Medicine::None,
            MedicinePolicy::Herbal => matches!(grade, Medicine::None | Medicine::Herbal),
            MedicinePolicy::Medicine => matches!(grade, Medicine::None | Medicine::Herbal | Medicine::Medicine),
            MedicinePolicy::Advanced | MedicinePolicy::Smart => true,
        }
    }

    /// Whether surgery is allowed with `grade` (surgery requires at least herbal medicine).
    pub fn allows_surgery(self, grade: Medicine) -> bool {
        grade != Medicine::None && self.allows(grade)
    }

    /// Localized label for UI and chat output.
    pub fn label(self) -> Line {
        match self {
            MedicinePolicy::NoCare => line!("screen.foundry_settlements.medicine_policy_no_care", "no care"),
            MedicinePolicy::NoMedicine => line!("screen.foundry_settlements.medicine_policy_no_medicine", "no medicine"),
            MedicinePolicy::Herbal => line!("screen.foundry_settlements.medicine_herbal", "herbal"),
            MedicinePolicy::Medicine => line!("screen.foundry_settlements.medicine_medicine", "medicine"),
            MedicinePolicy::Advanced => line!("screen.foundry_settlements.medicine_advanced", "advanced"),
            MedicinePolicy::Smart => line!("screen.foundry_settlements.medicine_policy_smart", "smart"),
        }
    }
}

/// Default medicine policy for newly captured prisoners.
pub fn default_prisoner_policy() -> MedicinePolicy {
    MedicinePolicy::Herbal
}

/// Animals are not tended until the colony asks for it.
pub fn default_animal_policy() -> MedicinePolicy {
    MedicinePolicy::NoCare
}

/// Who a camp-default medicine rule is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MedGroup {
    Colonist,
    Prisoner,
    Guest,
    Animal,
}

impl MedGroup {
    pub const ALL: [MedGroup; 4] = [MedGroup::Colonist, MedGroup::Prisoner, MedGroup::Guest, MedGroup::Animal];

    pub fn parse(s: &str) -> Option<MedGroup> {
        match s.trim().to_ascii_lowercase().as_str() {
            "colonist" | "colonists" => Some(MedGroup::Colonist),
            "prisoner" | "prisoners" => Some(MedGroup::Prisoner),
            "guest" | "guests" => Some(MedGroup::Guest),
            "animal" | "animals" => Some(MedGroup::Animal),
            _ => None,
        }
    }

    pub fn label(self) -> Line {
        match self {
            MedGroup::Colonist => line!("ui.foundry_settlements.medicine_group_colonist", "Colonists"),
            MedGroup::Prisoner => line!("ui.foundry_settlements.medicine_group_prisoner", "Prisoners"),
            MedGroup::Guest => line!("ui.foundry_settlements.medicine_group_guest", "Guests"),
            MedGroup::Animal => line!("ui.foundry_settlements.medicine_group_animal", "Animals"),
        }
    }
}

/// Whether the camp has unlocked industrial medicine crafting (`foundry/medicine`).
pub fn industrial_medicine_unlocked(camp: &super::camp::Camp) -> bool {
    camp.research.has("foundry/medicine") || camp.research.has("Medicine")
}
