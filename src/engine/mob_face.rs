//! Where the eyes and ears of each drawn mob are painted, in texels of its head box.

/// A side of the head box; its texels run right and down as seen from outside.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum On {
    Front,
    /// The animal's own right side; its left one is the mirror image.
    Side,
    /// Seen from above, down towards the muzzle.
    Top,
}

/// Column, row, width and height on a side of `of` texels, for the feature on the animal's right.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Region {
    pub on: On,
    pub of: [f32; 2],
    pub at: [f32; 4],
}

impl Region {
    /// The rectangle on a side of `size` texels (a young one's is smaller), on the animal's left or right.
    pub fn on_side(&self, size: [f32; 2], left: bool) -> [f32; 4] {
        let span = |i: usize| {
            let scale = size[i] / self.of[i];
            (
                (self.at[i] * scale).round(),
                (self.at[i + 2] * scale).round().max(1.0),
            )
        };
        let ((x, w), (y, h)) = (span(0), span(1));
        let x = if left { (size[0] - x - w).round() } else { x };
        let inside = |v: f32, room: f32| v.min(room.floor()).max(0.0);
        [inside(x, size[0] - w), inside(y, size[1] - h), w, h]
    }
}

/// The eyes and ears of a kind; `ear` is `None` when they are boxes of their own.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Face {
    head: [f32; 3],
    eye: (On, [f32; 4]),
    ear: Option<(On, [f32; 4])>,
}

impl Face {
    fn region(&self, (on, at): (On, [f32; 4]), [w, h, d]: [f32; 3]) -> Region {
        let of = match on {
            On::Front => [w, h],
            On::Side => [d, h],
            On::Top => [w, d],
        };
        Region { on, of, at }
    }

    pub fn eye(&self) -> Region {
        self.region(self.eye, self.head)
    }

    /// Where a person's ear is when the kind has none painted.
    pub fn ear(&self) -> Region {
        self.ear.map_or_else(
            || self.region((On::Side, [4.0, 4.0, 2.0, 2.0]), [8.0; 3]),
            |ear| self.region(ear, self.head),
        )
    }

    pub fn ears_are_painted(&self) -> bool {
        self.ear.is_some()
    }
}

/// The face of a kind, by its short name, read off the game's models and skins.
pub(super) fn of(kind: &str) -> Face {
    use On::{Front, Side, Top};
    let (head, eye, ear): ([u8; 3], (On, [u8; 4]), Option<(On, [u8; 4])>) = match kind {
        "cow" | "mooshroom" => ([8, 8, 6], (Front, [0, 3, 2, 1]), Some((Side, [1, 1, 3, 3]))),
        "pig" => ([8, 8, 8], (Front, [0, 3, 2, 1]), Some((Side, [4, 2, 3, 3]))),
        "sheep" => ([6, 6, 8], (Front, [0, 2, 2, 1]), Some((Side, [4, 1, 3, 3]))),
        "goat" => ([5, 7, 10], (Side, [3, 2, 1, 1]), None),
        "wolf" => ([6, 6, 4], (Front, [0, 2, 2, 1]), None),
        "cat" | "ocelot" => ([5, 4, 5], (Front, [0, 1, 2, 1]), None),
        "fox" => ([8, 6, 6], (Front, [0, 3, 2, 1]), None),
        "polar_bear" => ([7, 7, 7], (Front, [1, 3, 1, 1]), None),
        "panda" => ([13, 10, 9], (Front, [2, 4, 2, 1]), None),
        "camel" => ([7, 14, 7], (Side, [5, 1, 2, 1]), None),
        "creeper" => ([8, 8, 8], (Front, [1, 2, 2, 2]), None),
        "turtle" => ([6, 5, 6], (Side, [3, 2, 2, 1]), None),
        "rabbit" => ([5, 5, 5], (Front, [1, 1, 1, 2]), None),
        "horse" | "donkey" | "mule" | "zombie_horse" | "skeleton_horse" => {
            ([6, 5, 7], (Side, [3, 1, 2, 1]), None)
        }
        "llama" | "trader_llama" => ([8, 18, 6], (Front, [1, 1, 2, 2]), None),
        "hoglin" | "zoglin" => ([14, 6, 19], (Top, [0, 7, 2, 2]), None),
        "ravager" => ([16, 20, 16], (Front, [2, 13, 4, 1]), None),
        "sniffer" => ([13, 18, 11], (Side, [6, 5, 3, 1]), None),
        "armadillo" => ([3, 5, 2], (Side, [1, 2, 1, 1]), None),
        "piglin" | "piglin_brute" | "zombified_piglin" => ([10, 8, 8], (Front, [2, 3, 1, 1]), None),
        "enderman" => ([8, 8, 8], (Front, [0, 4, 3, 1]), Some((Side, [4, 4, 2, 2]))),
        "iron_golem" => ([8, 10, 8], (Front, [1, 5, 2, 2]), None),
        "villager" | "wandering_trader" | "witch" | "pillager" | "vindicator" | "evoker"
        | "illusioner" | "zombie_villager" => (
            [8, 10, 8],
            (Front, [1, 6, 2, 1]),
            Some((Side, [4, 6, 2, 2])),
        ),
        "chicken" => ([4, 6, 3], (Front, [0, 1, 1, 1]), None),
        "parrot" => ([2, 3, 2], (Side, [1, 0, 1, 1]), None),
        _ => ([8, 8, 8], (Front, [1, 4, 2, 1]), Some((Side, [4, 4, 2, 2]))),
    };
    let texels = |(on, at): (On, [u8; 4])| (on, at.map(f32::from));
    Face {
        head: head.map(f32::from),
        eye: texels(eye),
        ear: ear.map(texels),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_left_feature_mirrors_the_right_one_and_a_small_head_keeps_it_inside() {
        let ear = of("cow").ear();
        assert_eq!(
            (ear.on, ear.on_side([6.0, 8.0], false)),
            (On::Side, [1.0, 1.0, 3.0, 3.0])
        );
        assert_eq!(ear.on_side([6.0, 8.0], true), [2.0, 1.0, 3.0, 3.0]);
        let eye = of("cow").eye();
        assert_eq!(
            (eye.on, eye.on_side([8.0, 8.0], true)),
            (On::Front, [6.0, 3.0, 2.0, 1.0])
        );
        for region in [ear, eye, of("panda").eye(), of("hoglin").eye()] {
            for size in [[1.0, 1.0], [3.0, 2.0], [6.1, 5.0]] {
                for left in [false, true] {
                    let [x, y, w, h] = region.on_side(size, left);
                    assert!(
                        x >= 0.0 && y >= 0.0 && w >= 1.0 && h >= 1.0,
                        "{region:?} {size:?}"
                    );
                    assert!(
                        x + w <= size[0] + 1.0 && y + h <= size[1] + 1.0,
                        "{region:?} {size:?}"
                    );
                }
            }
        }
    }
}
