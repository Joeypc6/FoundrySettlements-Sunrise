//! Which overlay sprites a wound shows (`tools/make_wound_layers.py` draws them), one sprite pixel to one model texel.

use super::wound_runs::RUNS;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WoundKind { Frostbite, Cut, Burn, Infection, Bleeding, Scar, BurnScar }

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Surface { Skin, Clothing, Both }

/// How large a wound is drawn: on a finger or in the face, on a limb, on a torso.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Size { Tiny, Small, Large }

impl Size {
    pub const ALL: [Size; 3] = [Size::Tiny, Size::Small, Size::Large];

    /// The texels a wound takes, width and height; its place is picked for these.
    pub fn canvas(self) -> [f32; 2] {
        match self { Size::Tiny => [2.0, 2.0], Size::Small => [3.0, 4.0], Size::Large => [6.0, 6.0] }
    }
    /// Rows of running blood under the canvas.
    fn run(self) -> f32 {
        match self { Size::Tiny => 2.0, Size::Small => 3.0, Size::Large => 4.0 }
    }
    fn name(self) -> &'static str {
        match self { Size::Tiny => "tiny", Size::Small => "small", Size::Large => "large" }
    }
    fn variants(self) -> u8 {
        if self == Size::Tiny { 1 } else { 3 }
    }
    /// The largest size up to `self` that fits a face of `face` texels.
    pub fn fitting(self, face: [f32; 2]) -> Size {
        let fits = |s: Size| s.canvas()[0] <= face[0] + 1e-3 && s.canvas()[1] <= face[1] + 1e-3;
        [Size::Large, Size::Small].into_iter().find(|&s| s as u8 <= self as u8 && fits(s)).unwrap_or(Size::Tiny)
    }
}

/// How a sprite lies on its part.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shape {
    /// On the wound's canvas.
    Decal,
    /// The canvas and the run of blood under it.
    Run,
    /// The canvas and two texels all round, under the wound.
    Halo,
    /// A tile over the whole frostbitten part.
    Frost,
    /// The bandage tile round the part.
    Wrap,
    /// On the canvas, over the bandage.
    Stain,
}

impl Shape {
    /// Where a sprite starts from the canvas, and its size.
    pub fn frame(self, size: Size) -> ([f32; 2], [f32; 2]) {
        const HALO: f32 = 2.0;
        let [w, h] = size.canvas();
        match self {
            Shape::Run => ([0.0; 2], [w, h + size.run()]),
            Shape::Halo => ([-HALO; 2], [w + 2.0 * HALO, h + 2.0 * HALO]),
            _ => ([0.0; 2], [w, h]),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WoundVisual {
    pub kind: WoundKind,
    pub severe: bool,
    pub tended: bool,
    pub seed: u8,
    pub size: Size,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Layer { pub surface: Surface, pub sprite: String, pub shape: Shape }

pub fn layers(wound: WoundVisual, gore: bool) -> Vec<Layer> {
    use Surface::*;
    use WoundKind::*;
    let mut result = Vec::new();
    let size = wound.size.name();
    let n = wound.seed % wound.size.variants();
    let mut add = |surface, shape, sprite: String| result.push(Layer { surface, sprite, shape });
    if (wound.tended && matches!(wound.kind, Cut | Burn | Bleeding)) || (wound.kind == Bleeding && !gore) {
        add(Both, Shape::Wrap, "bandage".to_owned());
        if gore && (wound.kind == Bleeding || (wound.kind == Cut && wound.severe)) {
            add(Both, Shape::Stain, format!("stain_{size}_{n}"));
        }
        return result;
    }
    let depth = |mild: &str, deep: &str| format!("{}_{size}_{n}", if wound.severe { deep } else { mild });
    let level = if wound.severe { "severe" } else { "mild" };
    match wound.kind {
        Frostbite => add(Skin, Shape::Frost, format!("frost_{level}")),
        Scar => add(Skin, Shape::Decal, format!("scar_cut_{size}_{n}")),
        BurnScar => add(Skin, Shape::Decal, format!("scar_burn_{size}_{n}")),
        Infection => add(Skin, Shape::Halo, format!("infection_{}{level}_{size}", if gore { "" } else { "faint_" })),
        Cut => {
            add(Skin, Shape::Decal, if gore { depth("cut_skin", "cut_deep") } else { format!("scar_cut_{size}_{n}") });
            add(Clothing, Shape::Decal, depth("cut_cloth", "cut_cloth_deep"));
        }
        Burn => {
            add(Skin, Shape::Decal, if gore { depth("burn_skin", "burn_deep") } else { format!("burn_faint_{size}_{n}") });
            add(Clothing, Shape::Decal, if gore { depth("burn_cloth", "burn_cloth_deep") } else { format!("burn_cloth_{size}_{n}") });
        }
        Bleeding => {
            add(Skin, Shape::Run, depth("bleed_skin", "bleed_deep"));
            add(Clothing, Shape::Run, depth("bleed_cloth", "bleed_cloth_deep"));
        }
    }
    result
}

/// Where blood drips from a run laid with its upper left at `at` on a face of `face` texels: under the lowest texel that `shows`.
/// A tiny one can be laid turned over (`mirror`).
pub fn drip(run: &str, at: [f32; 2], face: [f32; 2], mirror: bool, shows: impl Fn([f32; 2]) -> bool) -> Option<[f32; 2]> {
    let (_, rows) = RUNS.iter().find(|(sprite, _)| *sprite == run)?;
    let across = |column: u32| if mirror { 1.0 - column as f32 } else { column as f32 };
    let on = |v: f32, side: f32| v > -1e-3 && v + 1.0 < side + 1e-3;
    rows.iter().enumerate().rev().map(|(row, columns)| (at[1] + row as f32, columns)).filter(|(y, _)| on(*y, face[1])).find_map(|(y, columns)| {
        let x = (0..8u32).filter(|&column| (*columns >> column) & 1 == 1).map(|column| at[0] + across(column)).find(|x| on(*x, face[0]) && shows([*x, y]))?;
        Some([x + 0.5, y + 1.0])
    })
}

pub fn texture_id(sprite: &str) -> String { format!("foundry_settlements:entity/citizen/wounds/{sprite}") }

#[cfg(test)]
mod tests {
    use super::*;
    const KINDS: [WoundKind; 7] = [WoundKind::Frostbite, WoundKind::Cut, WoundKind::Burn, WoundKind::Infection, WoundKind::Bleeding, WoundKind::Scar, WoundKind::BurnScar];
    fn w(kind: WoundKind) -> WoundVisual { WoundVisual { kind, severe: false, tended: false, seed: 0, size: Size::Small } }
    /// Width and height from the PNG header.
    fn png(sprite: &str) -> [f32; 2] {
        let path = format!("{}/assets/foundry_settlements/textures/entity/citizen/wounds/{sprite}.png", env!("CARGO_MANIFEST_DIR"));
        let bytes = std::fs::read(&path).unwrap_or_else(|e| panic!("{path}: {e}"));
        let side = |at: usize| u32::from_be_bytes(bytes[at..at + 4].try_into().unwrap()) as f32;
        [side(16), side(20)]
    }
    #[test]
    fn frost_and_infection_are_skin_only_and_get_worse() {
        for kind in [WoundKind::Frostbite, WoundKind::Infection] {
            for gore in [false, true] {
                let mild = layers(w(kind), gore);
                let severe = layers(WoundVisual { severe: true, ..w(kind) }, gore);
                assert!(mild.iter().chain(&severe).all(|l| l.surface == Surface::Skin));
                assert_ne!(mild[0].sprite, severe[0].sprite);
            }
        }
    }
    #[test]
    fn variants_are_stable_and_distinct_on_both_surfaces() {
        for kind in [WoundKind::Cut, WoundKind::Burn, WoundKind::Bleeding] {
            for severe in [false, true] {
                let of = |seed| layers(WoundVisual { severe, seed, ..w(kind) }, true);
                let (a, b, c) = (of(0), of(1), of(2));
                assert_eq!((a[0].surface, a[1].surface), (Surface::Skin, Surface::Clothing));
                assert_ne!(a, b); assert_ne!(b, c); assert_ne!(a, c);
                assert_eq!(a, of(3));
            }
            assert_ne!(layers(w(kind), true), layers(WoundVisual { severe: true, ..w(kind) }, true), "{kind:?}: a deep wound looks worse");
        }
    }
    #[test]
    fn no_gore_shows_no_blood_or_open_flesh() {
        assert_eq!(layers(w(WoundKind::Bleeding), false), [Layer { surface: Surface::Both, sprite: "bandage".into(), shape: Shape::Wrap }]);
        for kind in KINDS {
            for (severe, tended) in [(false, false), (true, false), (true, true)] {
                for layer in layers(WoundVisual { severe, tended, ..w(kind) }, false) {
                    assert!(!["cut_skin", "cut_deep", "burn_skin", "burn_deep", "bleed", "stain", "burn_cloth_deep", "infection_mild", "infection_severe"].iter().any(|red| layer.sprite.starts_with(red)), "{layer:?}");
                }
            }
        }
        assert_eq!(layers(w(WoundKind::Cut), false)[0].sprite, "scar_cut_small_0");
    }
    #[test]
    fn blood_drips_from_the_lowest_texel_of_the_run_that_shows() {
        // The run of this cut is in its fifth column down to its ninth row.
        assert_eq!(drip("bleed_skin_large_1", [0.0, 0.0], [8.0, 12.0], false, |_| true), Some([4.5, 9.0]));
        // Where the skin has a hole there, it ends above.
        assert_eq!(drip("bleed_skin_large_1", [0.0, 0.0], [8.0, 12.0], false, |at| at != [4.0, 8.0]), Some([4.5, 8.0]));
        // Cut off by the lower edge of the face, the second and the fifth column end there: the first of them drips.
        assert_eq!(drip("bleed_skin_large_1", [2.0, 6.0], [8.0, 12.0], false, |_| true), Some([3.5, 12.0]));
        assert_eq!(drip("cut_skin_large_1", [0.0, 0.0], [8.0, 12.0], false, |_| true), None);
        for severe in [false, true] {
            for size in Size::ALL {
                for seed in 0..3 {
                    for layer in layers(WoundVisual { severe, seed, size, ..w(WoundKind::Bleeding) }, true) {
                        let rows = RUNS.iter().find(|r| r.0 == layer.sprite).expect(&layer.sprite).1;
                        let [width, height] = png(&layer.sprite);
                        assert_eq!(rows.len() as f32, height);
                        for room in [height, height - 1.0, height - 2.0] {
                            let [x, y] = drip(&layer.sprite, [1.0, 0.0], [1.0 + width, room], false, |_| true).unwrap();
                            assert!((rows[y as usize - 1] >> (x - 1.5) as u32) & 1 == 1, "{} {x} {y}", layer.sprite);
                            assert!(rows[y as usize..room as usize].iter().all(|r| *r == 0), "{}", layer.sprite);
                        }
                    }
                }
            }
        }
    }
    #[test]
    fn a_tended_wound_wears_a_bandage_and_a_deep_one_stains_it() {
        let tended = |kind, severe, gore| layers(WoundVisual { severe, tended: true, ..w(kind) }, gore).into_iter().map(|l| l.shape).collect::<Vec<_>>();
        assert_eq!(tended(WoundKind::Cut, false, true), [Shape::Wrap]);
        assert_eq!(tended(WoundKind::Cut, true, true), [Shape::Wrap, Shape::Stain]);
        assert_eq!(tended(WoundKind::Cut, true, false), [Shape::Wrap]);
        assert_eq!(tended(WoundKind::Burn, true, true), [Shape::Wrap]);
        assert_eq!(tended(WoundKind::Infection, true, true), [Shape::Halo]);
    }
    #[test]
    fn healed_scars_are_skin_only_and_tell_a_burn_from_a_cut() {
        for gore in [false, true] {
            let (cut, burn) = (layers(w(WoundKind::Scar), gore), layers(w(WoundKind::BurnScar), gore));
            assert_eq!((cut.len(), cut[0].surface, burn.len(), burn[0].surface), (1, Surface::Skin, 1, Surface::Skin));
            assert_ne!(cut[0].sprite, burn[0].sprite);
        }
    }
    #[test]
    fn a_size_shrinks_to_the_face_it_is_on() {
        assert_eq!(Size::Large.fitting([8.0, 12.0]), Size::Large);
        assert_eq!(Size::Large.fitting([4.0, 12.0]), Size::Small);
        assert_eq!(Size::Small.fitting([8.0, 12.0]), Size::Small);
        assert_eq!(Size::Small.fitting([3.0, 3.0]), Size::Tiny);
    }
    #[test]
    fn every_selected_sprite_exists_at_the_size_it_is_drawn() {
        for kind in KINDS {
            for (severe, tended, gore) in (0..8).map(|b| (b & 1 != 0, b & 2 != 0, b & 4 != 0)) {
                for size in Size::ALL {
                    for seed in 0..16 {
                        for layer in layers(WoundVisual { kind, severe, tended, seed, size }, gore) {
                            let drawn = if matches!(layer.shape, Shape::Frost | Shape::Wrap) { [16.0; 2] } else { layer.shape.frame(size).1 };
                            assert_eq!(png(&layer.sprite), drawn, "{}", layer.sprite);
                        }
                    }
                }
            }
        }
        assert_eq!(png("pad"), [4.0, 2.0]);
    }
    #[test]
    fn no_wound_sprite_lies_unused() {
        let mut used: std::collections::HashSet<String> = ["pad".to_owned()].into();
        for kind in KINDS {
            for (severe, tended, gore) in (0..8).map(|b| (b & 1 != 0, b & 2 != 0, b & 4 != 0)) {
                for size in Size::ALL {
                    for seed in 0..3 {
                        used.extend(layers(WoundVisual { kind, severe, tended, seed, size }, gore).into_iter().map(|l| l.sprite));
                    }
                }
            }
        }
        let dir = format!("{}/assets/foundry_settlements/textures/entity/citizen/wounds", env!("CARGO_MANIFEST_DIR"));
        for file in std::fs::read_dir(dir).unwrap() {
            let name = file.unwrap().path().file_stem().unwrap().to_string_lossy().into_owned();
            assert!(used.contains(&name), "{name}");
        }
    }
}
