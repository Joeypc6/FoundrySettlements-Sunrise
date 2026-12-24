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
    /// Where an ear is that is no box of its own.
    pub ears: (On, Pair),
    /// The box of the head those are on.
    pub ear_box: u8,
    /// The texels of a nose and a jaw beside the eyes, on the front of a head without a snout.
    pub nose: Option<[u8; 4]>,
    pub jaw: Option<[u8; 4]>,
    /// Its ears are painted on the head; what stands beside such a head are horns.
    pub horned: bool,
    /// The robe that hides the upper legs.
    pub robe: Option<Robe>,
    /// The boxes no skin paints: a model part and the box's place in it.
    pub blank: &'static [(&'static str, u8)],
    /// The cloth and the skin the marks of a part lie on, where there is more than its box.
    pub planes: &'static [Plane],
    /// The faces with holes, or with texels the body or the head hides; all others show all over.
    pub faces: &'static [Face],
    /// The faces with painted texels a player cannot see for another part.
    pub open: &'static [Open],
    /// Where on the box of another part the marks of a part without its own go.
    pub zones: &'static [Zone],
}

/// The right and the left half of a [`Robe`] count as these boxes of its part.
pub(super) const ROBE: [u8; 2] = [64, 65];

/// The head box as the mark of its right and of its left eye sees it: with that eye.
pub(super) const EYED: [u8; 2] = [96, 97];

/// All the cloth and skin of a part, whose [`Plane`]s count from [`PLANE`] up.
pub(super) const WHOLE: u8 = 127;
pub(super) const PLANE: u8 = 128;

/// A box of a model part that hangs over the legs below the waist, at `top`.
#[derive(Debug, PartialEq)]
pub(super) struct Robe {
    pub part: &'static str,
    pub nth: u8,
    pub top: f32,
}

/// One box of cloth or skin among several of a part, numbered from [`PLANE`] up.
#[derive(Debug, PartialEq)]
pub(super) struct Plane {
    pub part: &'static str,
    pub nth: u8,
    pub min: [f32; 3],
    pub max: [f32; 3],
}

/// The texels of a face a player sees from many sides, its rows running down the axis `down`.
#[derive(Debug, PartialEq)]
pub(super) struct Open {
    pub part: &'static str,
    pub nth: u8,
    pub axis: u8,
    pub sign: i8,
    pub down: (u8, i8),
    /// Seen from outside, the left texel in the lowest bit.
    pub rows: &'static [u64],
}

/// The texels of a face that are of the body plan part `of`, such as the base of a skull of a neck.
#[derive(Debug, PartialEq)]
pub(super) struct Zone {
    pub of: &'static str,
    pub nth: u8,
    pub axis: u8,
    pub sign: i8,
    /// Column, row, width and height as the face is seen, its rows running down at rest.
    pub at: [u8; 4],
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

    /// The seen texels of a face whose rows run down `down`; `None` when all painted ones are.
    pub fn open(
        &self,
        part: &str,
        nth: u8,
        (axis, sign): (usize, f32),
        down: (usize, f32),
    ) -> Option<&'static Open> {
        self.open.iter().find(|o| {
            o.part == part
                && o.nth == nth
                && usize::from(o.axis) == axis
                && (o.sign < 0) == (sign < 0.0)
                && usize::from(o.down.0) == down.0
                && (o.down.1 < 0) == (down.1 < 0.0)
        })
    }
}

/// A person's face, for a layer the table lacks.
pub(super) static PERSON: Skin = Skin {
    layer: "",
    eyes: (On::Front, [[1, 4, 2, 1], [5, 4, 2, 1]]),
    ears: (On::Side, [[4, 4, 2, 2], [2, 4, 2, 2]]),
    ear_box: 0,
    nose: None,
    jaw: None,
    horned: false,
    robe: None,
    blank: &[],
    planes: &[],
    faces: &[],
    open: &[],
    zones: &[],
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
        assert_eq!(
            of("cow#main").ears,
            (On::Side, [[1, 1, 3, 3], [2, 1, 3, 3]])
        );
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
            for (at, plane) in skin.planes.iter().enumerate() {
                let own = skin.planes[..at].iter().filter(|p| p.part == plane.part);
                assert_eq!(usize::from(plane.nth), usize::from(PLANE) + own.count());
                assert!((0..3).all(|i| plane.min[i] < plane.max[i]));
            }
            for open in skin.open {
                let key = (open.part, open.nth, open.axis, open.sign, open.down);
                let twin = |o: &&Open| (o.part, o.nth, o.axis, o.sign, o.down) == key;
                assert_eq!(skin.open.iter().filter(twin).count(), 1, "{key:?}");
                assert!(open.axis < 3 && open.down.0 < 3 && open.axis != open.down.0);
                assert!(open.sign.abs() == 1 && open.down.1.abs() == 1);
                assert!(!skin.is_blank(open.part, open.nth));
            }
            for zone in skin.zones {
                let key = (zone.of, zone.nth, zone.axis, zone.sign);
                let twin = |z: &&Zone| (z.of, z.nth, z.axis, z.sign) == key;
                assert_eq!(skin.zones.iter().filter(twin).count(), 1, "{key:?}");
                assert!(["head", "neck", "torso"].contains(&zone.of));
                assert!(zone.axis < 3 && zone.sign.abs() == 1);
                assert!(zone.at[2] > 0 && zone.at[3] > 0, "{} {key:?}", skin.layer);
            }
        }
    }
}
