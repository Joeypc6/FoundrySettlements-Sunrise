#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WoundKind { Frostbite, Cut, Burn, Infection, Bleeding, Scar }

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Surface { Skin, Clothing, Both }

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BodyArea { Limb, HeadOrTorso }

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WoundVisual {
    pub kind: WoundKind,
    pub severe: bool,
    pub tended: bool,
    pub seed: u8,
    pub area: BodyArea,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Layer { pub surface: Surface, pub sprite: &'static str }

pub fn layers(wound: WoundVisual, gore: bool) -> Vec<Layer> {
    use Surface::*;
    use WoundKind::*;
    let mut result = Vec::new();
    let n = usize::from(wound.seed % 3);
    let mut add = |surface, sprite| result.push(Layer { surface, sprite });
    if (wound.tended && matches!(wound.kind, Cut | Burn | Bleeding)) || (wound.kind == Bleeding && !gore) {
        let wrap = match (wound.area, gore && wound.kind == Bleeding) {
            (BodyArea::Limb, false) => "bandage_limb",
            (BodyArea::Limb, true) => "bandage_limb_blood",
            (BodyArea::HeadOrTorso, false) => "bandage_diagonal",
            (BodyArea::HeadOrTorso, true) => "bandage_diagonal_blood",
        };
        add(Both, wrap);
        return result;
    }
    match wound.kind {
        Frostbite => add(Skin, if wound.severe { "frost_severe" } else { "frost_mild" }),
        Scar => add(Skin, "faint_mark"),
        Infection => add(Skin, if wound.severe { "infection_severe" } else { "infection_mild" }),
        Cut => {
            add(Skin, if gore { ["cut_skin_0", "cut_skin_1", "cut_skin_2"][n] } else { "faint_mark" });
            add(Clothing, ["cut_cloth_0", "cut_cloth_1", "cut_cloth_2"][n]);
        }
        Burn => {
            let skin = if wound.severe { ["burn_severe_0", "burn_severe_1", "burn_severe_2"] } else { ["burn_mild_0", "burn_mild_1", "burn_mild_2"] };
            add(Skin, skin[n]);
            add(Clothing, ["burn_cloth_0", "burn_cloth_1", "burn_cloth_2"][n]);
        }
        Bleeding => {
            add(Skin, ["bleed_skin_0", "bleed_skin_1", "bleed_skin_2"][n]);
            add(Clothing, ["bleed_cloth_0", "bleed_cloth_1", "bleed_cloth_2"][n]);
        }
    }
    result
}

impl Layer {
    pub fn wraps_all_faces(self) -> bool { matches!(self.sprite, "bandage_limb" | "bandage_limb_blood" | "bandage_diagonal" | "bandage_diagonal_blood") }
}

pub fn texture_id(layer: Layer) -> String { format!("foundry_settlements:entity/citizen/wounds/{}", layer.sprite) }

#[cfg(test)]
mod tests {
    use super::*;
    fn w(kind: WoundKind) -> WoundVisual { WoundVisual { kind, severe: false, tended: false, seed: 0, area: BodyArea::Limb } }
    #[test]
    fn frost_and_infection_are_skin_only() {
        for kind in [WoundKind::Frostbite, WoundKind::Infection] {
            for severe in [false, true] {
                let mut visual = w(kind); visual.severe = severe;
                assert!(layers(visual, true).iter().all(|l| l.surface == Surface::Skin));
            }
        }
    }
    #[test]
    fn variants_are_stable_and_distinct_on_both_surfaces() {
        for kind in [WoundKind::Cut, WoundKind::Burn, WoundKind::Bleeding] {
            let mut visual = w(kind);
            let a = layers(visual, true);
            assert_eq!(a, layers(visual, true));
            visual.seed = 1; let b = layers(visual, true);
            visual.seed = 2; let c = layers(visual, true);
            assert_eq!((a[0].surface, a[1].surface), (Surface::Skin, Surface::Clothing));
            assert_ne!(a, b); assert_ne!(b, c); assert_ne!(a, c);
            visual.seed = 3; assert_eq!(a, layers(visual, true));
        }
    }
    #[test]
    fn no_gore_hides_blood_and_wraps_can_cover_clothes() {
        let mut visual = w(WoundKind::Bleeding);
        assert_eq!(layers(visual, false), [Layer { surface: Surface::Both, sprite: "bandage_limb" }]);
        visual.area = BodyArea::HeadOrTorso;
        assert_eq!(layers(visual, false)[0].sprite, "bandage_diagonal");
        visual.tended = true;
        assert_eq!(layers(visual, true)[0].sprite, "bandage_diagonal_blood");
        assert_eq!(layers(w(WoundKind::Cut), false)[0].sprite, "faint_mark");
    }
    #[test]
    fn healed_scar_is_skin_only_in_both_gore_modes() {
        for gore in [false, true] {
            assert_eq!(layers(w(WoundKind::Scar), gore), [Layer { surface: Surface::Skin, sprite: "faint_mark" }]);
        }
    }
    #[test]
    fn bandages_wrap_all_faces() {
        for area in [BodyArea::Limb, BodyArea::HeadOrTorso] {
            for gore in [false, true] {
                let mut visual = w(WoundKind::Bleeding); visual.area = area; visual.tended = true;
                assert!(layers(visual, gore)[0].wraps_all_faces());
            }
        }
        assert!(!layers(w(WoundKind::Cut), true)[0].wraps_all_faces());
    }
    #[test]
    fn every_selected_sprite_exists() {
        for kind in [WoundKind::Frostbite, WoundKind::Cut, WoundKind::Burn, WoundKind::Infection, WoundKind::Bleeding, WoundKind::Scar] {
            for severe in [false, true] { for tended in [false, true] { for gore in [false, true] {
                for area in [BodyArea::Limb, BodyArea::HeadOrTorso] { for seed in 0..3 {
                    let visual = WoundVisual { kind, severe, tended, seed, area };
                    for layer in layers(visual, gore) {
                        let path = format!("assets/foundry_settlements/textures/entity/citizen/wounds/{}.png", layer.sprite);
                        assert!(std::path::Path::new(&path).is_file(), "{}", path);
                    }
                } }
            } } }
        }
    }
}
