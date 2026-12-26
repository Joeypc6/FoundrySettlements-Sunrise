//! #755: the alchemical brew of #89's industrial medicine: farmed herbal medicine and a Blood Magic slate.

use super::body::{HERBAL_MEDICINE, INDUSTRIAL_MEDICINE};
use super::fabrication::Product;

/// Proves Blood Magic is installed; one of `blueprint::MOD_BLOCKS`.
pub const BLOOD_MAGIC: &str = "bloodmagic:altar";
pub const SLATE: &str = "bloodmagic:blankslate";

pub(crate) const MEDICINE: Product = Product {
    id: "foundry_settlements:brewed_medicine",
    ingredients: &[(HERBAL_MEDICINE, 2), (SLATE, 1)],
    work_secs: 60,
    skill: 4,
    research: "foundry/medicine",
    requires: Some(BLOOD_MAGIC),
    craftable: true,
    makes: Some(INDUSTRIAL_MEDICINE),
    count: 1,
    also: &[],
};
