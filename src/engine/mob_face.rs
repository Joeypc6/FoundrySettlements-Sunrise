//! What the skins of the drawn mobs show: the eyes, the ears and the painted texels of each model layer.

/// A side of the head box; its texels run right and down as seen from outside.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum On {
    Front,
    /// The animal's right side for its right eye or ear, its left side for the left one.
    Side,
    /// Seen from above, down towards the muzzle.
    Top,
}

/// Column, row, width and height of the feature on the animal's right, then of the one on its left.
pub(super) type Pair = [[u8; 4]; 2];

/// Read off the game's models and skins by `tools/make_mob_faces.py`, see [`super::mob_skins`].
#[derive(Debug, PartialEq)]
pub(super) struct Skin {
    /// The model layer without its namespace, such as `cow_baby#main`.
    pub layer: &'static str,
    pub eyes: (On, Pair),
    /// Where an ear is that is no box of its own, on the sides of the head.
    pub ears: Pair,
    /// Its ears are painted on the head; what stands beside such a head are horns.
    pub horned: bool,
    /// The robe that hides the upper legs.
    pub robe: Option<Robe>,
    /// The boxes no skin paints: a model part and the box's place in it.
    pub blank: &'static [(&'static str, u8)],
    /// The faces with holes, or with texels the body or the head hides; all others show all over.
    pub faces: &'static [Face],
}

/// The right and the left half of a [`Robe`] count as these boxes of its part.
pub(super) const ROBE: [u8; 2] = [64, 65];

/// A box of a model part that hangs over the legs below the waist, at `top`.
#[derive(Debug, PartialEq)]
pub(super) struct Robe {
    pub part: &'static str,
    pub nth: u8,
    pub top: f32,
}

/// The texels of one face that show, from the low corner of its box.
#[derive(Debug, PartialEq)]
pub(super) struct Face {
    pub part: &'static str,
    pub nth: u8,
    pub axis: u8,
    pub sign: i8,
    /// How many texels lie along the lower of the face's two axes.
    pub across: u8,
    /// The rows along the higher axis, the first texel in the lowest bit.
    pub rows: &'static [u64],
}

impl Skin {
    pub fn is_blank(&self, part: &str, nth: u8) -> bool {
        self.blank.contains(&(part, nth))
    }

    pub fn face(&self, part: &str, nth: u8, axis: usize, sign: f32) -> Option<&'static Face> {
        self.faces.iter().find(|f| {
            f.part == part
                && f.nth == nth
                && usize::from(f.axis) == axis
                && (f.sign < 0) == (sign < 0.0)
        })
    }

    /// Whether some face of the box has holes.
    pub fn has_holes(&self, part: &str, nth: u8) -> bool {
        self.faces.iter().any(|f| f.part == part && f.nth == nth)
    }
}

/// A person's face, for a layer the table lacks.
pub(super) static PERSON: Skin = Skin {
    layer: "",
    eyes: (On::Front, [[1, 4, 2, 1], [5, 4, 2, 1]]),
    ears: [[4, 4, 2, 2], [2, 4, 2, 2]],
    horned: false,
    robe: None,
    blank: &[],
    faces: &[],
};

/// The skin of a model layer such as `minecraft:cow_baby#main`.
pub(super) fn of(layer: &str) -> &'static Skin {
    let layer = crate::core::short(layer);
    super::mob_skins::SKINS
        .iter()
        .find(|s| s.layer == layer)
        .unwrap_or(&PERSON)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_eyes_are_where_the_skins_of_young_and_old_show_them() {
        for (layer, on, eyes) in [
            ("cow#main", On::Front, [[0, 3, 2, 1], [6, 3, 2, 1]]),
            ("fox_baby#main", On::Front, [[1, 2, 1, 1], [4, 2, 1, 1]]),
            ("horse_baby#main", On::Side, [[2, 1, 2, 1], [5, 1, 2, 1]]),
            ("donkey_baby#main", On::Side, [[3, 1, 1, 1], [5, 1, 1, 1]]),
            ("mule_baby#main", On::Side, [[3, 1, 1, 1], [5, 1, 1, 1]]),
            ("hoglin_baby#main", On::Top, [[1, 4, 2, 2], [7, 4, 2, 2]]),
            ("zoglin_baby#main", On::Top, [[1, 4, 2, 2], [7, 4, 2, 2]]),
            ("turtle_baby#main", On::Side, [[1, 1, 1, 1], [1, 1, 1, 1]]),
            (
                "armadillo_baby#main",
                On::Side,
                [[2, 0, 1, 1], [1, 0, 1, 1]],
            ),
            ("panda_baby#main", On::Front, [[1, 3, 1, 1], [5, 3, 1, 1]]),
        ] {
            assert_eq!(
                of(&format!("minecraft:{layer}")).eyes,
                (on, eyes),
                "{layer}"
            );
        }
        assert_eq!(of("cow#main").ears, [[1, 1, 3, 3], [2, 1, 3, 3]]);
        assert_eq!(of("minecraft:unknown#main"), &PERSON);
    }

    #[test]
    fn ears_no_skin_paints_are_known() {
        for layer in ["skeleton_horse#main", "skeleton_horse_baby#main"] {
            assert!(of(layer).is_blank("left_ear", 0) && of(layer).is_blank("right_ear", 0));
        }
        assert!(of("zombified_piglin#main").is_blank("right_ear", 0));
        assert!(!of("zombified_piglin#main").is_blank("left_ear", 0));
        assert!(of("zombified_piglin_baby#main").is_blank("right_ear_r1", 0));
        // Seven of the ten texels of an armadillo's ear are painted, five of the six of a young one's.
        for (layer, part, painted) in [
            ("armadillo#main", "left_ear_cube", 7),
            ("armadillo_baby#main", "left_ear", 5),
        ] {
            let face = of(layer).face(part, 0, 2, -1.0).unwrap();
            assert_eq!(
                face.rows.iter().map(|r| r.count_ones()).sum::<u32>(),
                painted,
                "{layer}"
            );
        }
    }

    #[test]
    fn a_table_entry_is_whole() {
        let mut layers = std::collections::HashSet::new();
        for skin in super::super::mob_skins::SKINS {
            assert!(layers.insert(skin.layer), "{} twice", skin.layer);
            for face in skin.faces {
                assert!(face.across <= 64 && face.axis < 3 && face.sign.abs() == 1);
                assert!(!skin.is_blank(face.part, face.nth));
                let over = |row: &u64| face.across < 64 && row >> face.across != 0;
                assert!(!face.rows.iter().any(over), "{} {face:?}", skin.layer);
            }
        }
    }
}
