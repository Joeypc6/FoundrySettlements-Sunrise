//! Apparel layers (MINECOLONIES-PLAN.md "AP Apparel"). AP0: the underwear base layer.
//!
//! A colonist wears layers from the skin out: underwear (skin), middle (shirt, trousers, the job
//! outfit), outer (jacket, duster) and headgear. The skin layer is the plain undershirt and shorts
//! and is NOT stored: every colonist always wears it, so no code path (undressing, stripping tainted
//! clothes, death, a corpse or a memorial, a prisoner's uniform going on or off, a bad save) can
//! take it off. Only the layers above it are data.
//!
//! The citizen's own clothes texture (the job model MineColonies draws) counts as the middle layer
//! for colonists saved before AP0 ([`Apparel::legacy`]); new colonists start with nothing above the
//! underwear ([`Apparel::starting`]) until the tailor or the stock gives them clothes to put on.
//!
//! AP1-AP3: the clothes above the underwear are [`Garment`]s (`core::garments`), held here. A worn
//! garment makes its layer worn ([`Apparel::wears`]); the legacy layer flags stay for old saves.

use super::garments::{self, Garment};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

/// One apparel layer, innermost first.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Layer {
    /// The skin layer: undershirt and shorts. Always worn.
    Underwear,
    /// Shirt, trousers, the job outfit.
    Middle,
    /// Jacket, duster, parka.
    Outer,
    /// Hats and helmets (armour slots stay separate until AP1).
    Headgear,
}

impl Layer {
    /// Every layer, from the skin out.
    pub const ALL: [Layer; 4] = [Layer::Underwear, Layer::Middle, Layer::Outer, Layer::Headgear];
}

/// What a colonist wears above its underwear.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(from = "Stored")]
pub struct Apparel {
    /// Layers worn without a garment behind them (a pre-AP0 colonist's job outfit).
    above: BTreeSet<Layer>,
    /// The garments worn above the underwear.
    #[serde(default)]
    garments: Vec<Garment>,
}

/// The saved form: a loaded list never carries the underwear layer (it is dropped on load).
#[derive(Deserialize)]
struct Stored {
    above: BTreeSet<Layer>,
    #[serde(default)]
    garments: Vec<Garment>,
}

impl From<Stored> for Apparel {
    fn from(s: Stored) -> Self {
        let mut a = Apparel { above: s.above, garments: s.garments };
        a.above.remove(&Layer::Underwear);
        a
    }
}

impl Apparel {
    /// A new colonist: underwear only.
    pub fn starting() -> Self {
        Apparel { above: BTreeSet::new(), garments: Vec::new() }
    }

    /// A colonist saved before AP0: it keeps its job outfit (the citizen model's own clothes) over
    /// the underwear, so it looks as it did.
    pub fn legacy() -> Self {
        Apparel { above: BTreeSet::from([Layer::Middle]), garments: Vec::new() }
    }

    /// Whether `layer` is worn. The underwear always is.
    pub fn wears(&self, layer: Layer) -> bool {
        layer == Layer::Underwear || self.above.contains(&layer) || self.garments.iter().any(|g| layer_of(g) == Some(layer))
    }

    /// The garments worn.
    pub fn worn(&self) -> &[Garment] {
        &self.garments
    }

    pub fn worn_mut(&mut self) -> &mut Vec<Garment> {
        &mut self.garments
    }

    /// Puts a garment on (the caller has taken off whatever it clashes with).
    pub fn dress(&mut self, g: Garment) {
        self.garments.push(g);
    }

    /// Takes the garment `id` off; the underwear is not a garment and never comes off this way.
    pub fn undress(&mut self, id: u32) -> Option<Garment> {
        let i = self.garments.iter().position(|g| g.id == id)?;
        Some(self.garments.remove(i))
    }

    /// A body: every garment comes off, tainted ([`garments::strip_corpse`]). The underwear and any
    /// legacy layer flags stay until [`Apparel::strip`].
    pub fn strip_corpse(&mut self) -> Vec<Garment> {
        garments::strip_corpse(&mut self.garments)
    }

    /// The layers worn, skin first (the underwear is always first).
    pub fn layers(&self) -> Vec<Layer> {
        Layer::ALL.into_iter().filter(|l| self.wears(*l)).collect()
    }

    /// Puts a layer on. The underwear is already on.
    pub fn put_on(&mut self, layer: Layer) {
        if layer != Layer::Underwear {
            self.above.insert(layer);
        }
    }

    /// Takes a layer off; whether it came off. The underwear never does.
    pub fn take_off(&mut self, layer: Layer) -> bool {
        if layer == Layer::Underwear {
            return false;
        }
        let had = self.garments.len();
        self.garments.retain(|g| layer_of(g) != Some(layer));
        self.above.remove(&layer) || self.garments.len() != had
    }

    /// Strips everything that can come off (undressing, a corpse, tainted clothes); the layers
    /// removed, outermost first. The underwear stays.
    pub fn strip(&mut self) -> Vec<Layer> {
        let out: Vec<Layer> = Layer::ALL.into_iter().rev().filter(|l| *l != Layer::Underwear && self.wears(*l)).collect();
        self.above.clear();
        self.garments.clear();
        out
    }

    /// Whether nothing but the underwear is worn.
    pub fn underwear_only(&self) -> bool {
        self.above.is_empty() && self.garments.is_empty()
    }
}

/// The apparel layer a garment sits in (thermals are an under-layer: none of the drawn ones).
pub fn layer_of(g: &Garment) -> Option<Layer> {
    match g.layer {
        garments::Layer::Skin => None,
        garments::Layer::Middle => Some(Layer::Middle),
        garments::Layer::Outer => Some(Layer::Outer),
        garments::Layer::Headgear => Some(Layer::Headgear),
    }
}

impl Default for Apparel {
    /// The default is what a save without the field means: a colonist from before AP0.
    fn default() -> Self {
        Apparel::legacy()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_colonists_wear_underwear_only() {
        let a = Apparel::starting();
        assert_eq!(a.layers(), vec![Layer::Underwear]);
        assert!(a.underwear_only() && a.wears(Layer::Underwear) && !a.wears(Layer::Middle));
    }

    #[test]
    fn the_underwear_cannot_be_taken_off() {
        let mut a = Apparel::starting();
        assert!(!a.take_off(Layer::Underwear));
        a.put_on(Layer::Underwear);
        assert!(a.wears(Layer::Underwear));
        for l in Layer::ALL {
            a.put_on(l);
        }
        assert_eq!(a.layers(), Layer::ALL.to_vec());
        // Stripping takes every other layer, outermost first, and leaves the underwear.
        assert_eq!(a.strip(), vec![Layer::Headgear, Layer::Outer, Layer::Middle]);
        assert_eq!(a.layers(), vec![Layer::Underwear]);
        assert!(a.strip().is_empty());
        assert!(a.wears(Layer::Underwear));
        for l in Layer::ALL {
            a.take_off(l);
            assert!(a.wears(Layer::Underwear));
        }
    }

    #[test]
    fn layers_come_off_one_at_a_time() {
        let mut a = Apparel::legacy();
        a.put_on(Layer::Outer);
        assert!(a.take_off(Layer::Outer));
        assert!(!a.take_off(Layer::Outer));
        assert_eq!(a.layers(), vec![Layer::Underwear, Layer::Middle]);
    }

    #[test]
    fn old_saves_keep_their_clothes_and_a_bad_save_cannot_remove_the_underwear() {
        // A save without the field means the pre-AP0 default: clothed as before.
        assert!(Apparel::default().wears(Layer::Middle));
        // A saved list holding "underwear" (or none at all) still wears it, once.
        let a: Apparel = serde_json::from_str(r#"{"above":["underwear","outer"]}"#).unwrap();
        assert_eq!(a.layers(), vec![Layer::Underwear, Layer::Outer]);
        let a: Apparel = serde_json::from_str(r#"{"above":[]}"#).unwrap();
        assert!(a.underwear_only() && a.wears(Layer::Underwear));
        // New colonists round-trip as underwear only (not read back as the legacy default).
        let json = serde_json::to_string(&Apparel::starting()).unwrap();
        assert!(serde_json::from_str::<Apparel>(&json).unwrap().underwear_only());
        let json = serde_json::to_string(&Apparel::legacy()).unwrap();
        assert_eq!(serde_json::from_str::<Apparel>(&json).unwrap(), Apparel::legacy());
    }
}
