//! MB2: what a mental break looks like. The contract between the break rules (MB1, `core::mind`)
//! and the renderer (`engine::citizens`): the rules say which break a colonist is in as a
//! [`BreakVisual`]; everything seen (particles, name tag, Jade line, pose, eyes, sound) is looked up
//! here, as plain data, so it is unit-tested without a game.

use super::line::Line;

/// The break a colonist is in, as the client sees it. `None` is no break. The numbers are what goes
/// over the wire (`as_u8` / `from_u8`); new types are only ever appended.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub enum BreakVisual {
    #[default]
    None,
    /// Minor: sad wander (also the dazed wander of a major break).
    Sad,
    /// Major: throws a tantrum, breaking what it can.
    Tantrum,
    /// Extreme: attacks people.
    Berserk,
    /// Extreme: the fire-starting spree.
    FireStarting,
    /// Extreme: frozen, lying down.
    Catatonic,
    /// Minor: food binge (also the bender).
    Binge,
    /// Minor / major: hiding in a room.
    Hiding,
    /// Minor: insulting spree.
    Insulting,
    /// Extreme: giving up and leaving.
    Leaving,
    /// Extreme: murderous rage at one target.
    Rage,
}

impl BreakVisual {
    /// Every type, `None` first.
    pub const ALL: [BreakVisual; 11] = [
        BreakVisual::None,
        BreakVisual::Sad,
        BreakVisual::Tantrum,
        BreakVisual::Berserk,
        BreakVisual::FireStarting,
        BreakVisual::Catatonic,
        BreakVisual::Binge,
        BreakVisual::Hiding,
        BreakVisual::Insulting,
        BreakVisual::Leaving,
        BreakVisual::Rage,
    ];

    pub fn as_u8(self) -> u8 {
        self as u8
    }

    /// An unknown number (a newer sender) is no break.
    pub fn from_u8(n: u8) -> BreakVisual {
        Self::ALL.get(n as usize).copied().unwrap_or(BreakVisual::None)
    }

    /// The word the debug command and the lang keys use.
    pub fn id(self) -> &'static str {
        match self {
            BreakVisual::None => "none",
            BreakVisual::Sad => "sad",
            BreakVisual::Tantrum => "tantrum",
            BreakVisual::Berserk => "berserk",
            BreakVisual::FireStarting => "fire",
            BreakVisual::Catatonic => "catatonic",
            BreakVisual::Binge => "binge",
            BreakVisual::Hiding => "hiding",
            BreakVisual::Insulting => "insulting",
            BreakVisual::Leaving => "leaving",
            BreakVisual::Rage => "rage",
        }
    }

    pub fn parse(word: &str) -> Option<BreakVisual> {
        let w = word.to_ascii_lowercase();
        Self::ALL.into_iter().find(|b| b.id() == w)
    }

    pub fn active(self) -> bool {
        self != BreakVisual::None
    }

    /// The type's name, translatable (`message.foundry_settlements.break_<id>`).
    pub fn label(self) -> Line {
        match self {
            BreakVisual::None => crate::line!("message.foundry_settlements.break_none", "none"),
            BreakVisual::Sad => crate::line!("message.foundry_settlements.break_sad", "sad wander"),
            BreakVisual::Tantrum => crate::line!("message.foundry_settlements.break_tantrum", "tantrum"),
            BreakVisual::Berserk => crate::line!("message.foundry_settlements.break_berserk", "berserk"),
            BreakVisual::FireStarting => crate::line!("message.foundry_settlements.break_fire", "fire-starting"),
            BreakVisual::Catatonic => crate::line!("message.foundry_settlements.break_catatonic", "catatonic"),
            BreakVisual::Binge => crate::line!("message.foundry_settlements.break_binge", "binge"),
            BreakVisual::Hiding => crate::line!("message.foundry_settlements.break_hiding", "hiding"),
            BreakVisual::Insulting => crate::line!("message.foundry_settlements.break_insulting", "insulting spree"),
            BreakVisual::Leaving => crate::line!("message.foundry_settlements.break_leaving", "giving up"),
            BreakVisual::Rage => crate::line!("message.foundry_settlements.break_rage", "murderous rage"),
        }
    }

    /// The Jade line while it lasts: "Mental break: <type>".
    pub fn jade_line(self) -> Option<Line> {
        self.active().then(|| crate::line!("message.foundry_settlements.break_jade", "Mental break: %s", self.label()))
    }

    /// The suffix of the name tag, "[<type>]".
    pub fn tag_suffix(self) -> Option<Line> {
        self.active().then(|| crate::line!("message.foundry_settlements.break_tag", "[%s]", self.label()))
    }

    /// Eyes drawn red (berserk and murderous rage).
    pub fn red_eyes(self) -> bool {
        matches!(self, BreakVisual::Berserk | BreakVisual::Rage)
    }

    /// Lies on its back (the model turns, as the recreation lying pose does).
    pub fn lying(self) -> bool {
        self == BreakVisual::Catatonic
    }

    /// Crouches (hiding).
    pub fn crouched(self) -> bool {
        self == BreakVisual::Hiding
    }

    /// The vanilla sound played when the break starts, with its pitch.
    pub fn start_sound(self) -> Option<(&'static str, f32)> {
        match self {
            BreakVisual::None | BreakVisual::Catatonic | BreakVisual::Hiding | BreakVisual::Sad | BreakVisual::Leaving | BreakVisual::Binge | BreakVisual::Insulting => None,
            BreakVisual::Tantrum => Some(("minecraft:entity.player.hurt", 0.7)),
            BreakVisual::Berserk | BreakVisual::Rage => Some(("minecraft:entity.player.hurt", 0.5)),
            BreakVisual::FireStarting => Some(("minecraft:item.flintandsteel.use", 1.0)),
        }
    }

    /// The particle effects played over the head while it lasts.
    pub fn fx(self) -> &'static [Fx] {
        const CLOUD: Fx = Fx { id: "minecraft:cloud", at: [0.0, 2.55, 0.0], spread: [0.25, 0.05, 0.25], speed: 0.0, count: 3, every: 4, tint: None };
        const RAIN: Fx = Fx { id: "minecraft:falling_water", at: [0.0, 2.4, 0.0], spread: [0.25, 0.0, 0.25], speed: 0.0, count: 2, every: 3, tint: None };
        const ANGRY: Fx = Fx { id: "minecraft:angry_villager", at: [0.0, 2.2, 0.0], spread: [0.3, 0.1, 0.3], speed: 0.0, count: 1, every: 10, tint: None };
        const ANGRY_MANY: Fx = Fx { id: "minecraft:angry_villager", at: [0.0, 2.2, 0.0], spread: [0.4, 0.2, 0.4], speed: 0.0, count: 2, every: 5, tint: None };
        const FLAME: Fx = Fx { id: "minecraft:flame", at: [0.0, 2.3, 0.0], spread: [0.25, 0.05, 0.25], speed: 0.01, count: 3, every: 3, tint: None };
        const SMOKE: Fx = Fx { id: "minecraft:large_smoke", at: [0.0, 2.5, 0.0], spread: [0.2, 0.05, 0.2], speed: 0.01, count: 1, every: 4, tint: None };
        const ZZZ: Fx = Fx { id: "minecraft:dust", at: [0.15, 1.1, 0.0], spread: [0.1, 0.1, 0.1], speed: 0.0, count: 1, every: 10, tint: Some([0.6, 0.6, 0.65, 1.2]) };
        const HEARTLESS: Fx = Fx { id: "minecraft:smoke", at: [0.0, 2.3, 0.0], spread: [0.2, 0.05, 0.2], speed: 0.0, count: 1, every: 8, tint: None };
        match self {
            BreakVisual::None => &[],
            BreakVisual::Sad | BreakVisual::Leaving => &[CLOUD, RAIN],
            BreakVisual::Tantrum => &[ANGRY],
            BreakVisual::Berserk | BreakVisual::Rage => &[ANGRY_MANY],
            BreakVisual::FireStarting => &[FLAME, SMOKE],
            BreakVisual::Catatonic => &[ZZZ],
            BreakVisual::Binge | BreakVisual::Hiding | BreakVisual::Insulting => &[HEARTLESS],
        }
    }
}

/// One particle effect over a colonist's feet position: `count` of vanilla particle `id` around
/// `at` (blocks, from the feet) every `every` ticks. `tint` is `[r, g, b, scale]` for dust.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fx {
    pub id: &'static str,
    pub at: [f64; 3],
    pub spread: [f64; 3],
    pub speed: f64,
    pub count: i32,
    pub every: u64,
    pub tint: Option<[f32; 4]>,
}

/// The golden glint over the head of an inspired colonist (#872).
pub const INSPIRED: Fx = Fx { id: "minecraft:wax_on", at: [0.0, 2.3, 0.0], spread: [0.2, 0.05, 0.2], speed: 0.0, count: 1, every: 20, tint: None };

/// A body part's x, y and z rotation, radians.
pub type Rot = [f32; 3];

/// The rotations a break puts on the parts of the model (`head`, `body`, `right_arm`, ...) at
/// animation time `age` (ticks), over the walk cycle: the slump of sadness, the flailing of rage.
/// Parts not named keep the walk cycle's.
pub fn pose_rots(b: BreakVisual, age: f32) -> Vec<(&'static str, Rot)> {
    let wave = |speed: f32| (age * speed).sin();
    match b {
        BreakVisual::None | BreakVisual::Catatonic => Vec::new(),
        // Head hung low, shoulders forward, arms hanging; a slow sway.
        BreakVisual::Sad | BreakVisual::Leaving => vec![
            ("head", [0.75 + 0.03 * wave(0.1), 0.0, 0.0]),
            ("body", [0.2, 0.0, 0.0]),
            ("right_arm", [0.15, 0.0, 0.08]),
            ("left_arm", [0.15, 0.0, -0.08]),
        ],
        // Fists flung up and down, stamping, the head thrown about.
        BreakVisual::Tantrum => vec![
            ("head", [0.15, 0.4 * wave(0.7), 0.0]),
            ("right_arm", [-2.2 + 0.9 * wave(0.9), 0.0, 0.5]),
            ("left_arm", [-2.2 - 0.9 * wave(0.9), 0.0, -0.5]),
            ("right_leg", [0.8 * wave(0.9), 0.0, 0.0]),
            ("left_leg", [-0.8 * wave(0.9), 0.0, 0.0]),
        ],
        // Leaning in, both arms swinging fast and wide, as attacking.
        BreakVisual::Berserk | BreakVisual::Rage => vec![
            ("head", [0.2, 0.0, 0.0]),
            ("body", [0.25, 0.0, 0.0]),
            ("right_arm", [-1.5 + 1.1 * wave(1.3), 0.0, 0.1]),
            ("left_arm", [-1.5 - 1.1 * wave(1.3), 0.0, -0.1]),
            ("right_leg", [1.1 * wave(1.3), 0.0, 0.0]),
            ("left_leg", [-1.1 * wave(1.3), 0.0, 0.0]),
        ],
        // Looking down at the lighter in its hand: the right arm held out, a flick now and then.
        BreakVisual::FireStarting => vec![
            ("head", [0.45, 0.0, 0.0]),
            ("right_arm", [-1.2 + 0.25 * wave(0.5), -0.2, 0.0]),
            ("left_arm", [-0.4, 0.2, 0.0]),
        ],
        // Hand to the mouth, over and over, the head bobbing with it.
        BreakVisual::Binge => vec![
            ("head", [0.2 + 0.15 * wave(0.6), 0.0, 0.0]),
            ("right_arm", [-1.7 + 0.5 * wave(0.6), -0.3, 0.0]),
            ("left_arm", [-1.4 - 0.4 * wave(0.6), 0.3, 0.0]),
        ],
        // Arms over the head, shrinking.
        BreakVisual::Hiding => vec![("head", [0.6, 0.0, 0.0]), ("right_arm", [-2.2, 0.3, 0.2]), ("left_arm", [-2.2, -0.3, -0.2])],
        // One arm out, pointing, jabbing; the head shaking with each word.
        BreakVisual::Insulting => vec![
            ("head", [0.0, 0.35 * wave(0.45), 0.0]),
            ("right_arm", [-1.55 + 0.25 * wave(0.9), 0.0, 0.0]),
            ("left_arm", [-0.3, 0.0, -0.4]),
        ],
    }
}

/// The `Look` pose a break forces (`core::recreation::Pose` as a number), if it does: lying for
/// catatonic. The break's own motion is [`pose_rots`].
pub fn forced_pose(b: BreakVisual) -> Option<u8> {
    b.lying().then_some(super::recreation::Pose::Lie as u8)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_round_trip_and_unknown_is_none() {
        for b in BreakVisual::ALL {
            assert_eq!(BreakVisual::from_u8(b.as_u8()), b);
            assert_eq!(BreakVisual::parse(b.id()), Some(b));
        }
        assert_eq!(BreakVisual::from_u8(200), BreakVisual::None);
        assert_eq!(BreakVisual::parse("Berserk"), Some(BreakVisual::Berserk));
        assert_eq!(BreakVisual::parse("nope"), None);
        // Appended-only: the wire numbers of the shipped types never move.
        assert_eq!(BreakVisual::Sad.as_u8(), 1);
        assert_eq!(BreakVisual::Rage.as_u8(), 10);
    }

    #[test]
    fn each_type_has_the_particles_the_plan_names() {
        let ids = |b: BreakVisual| b.fx().iter().map(|f| f.id).collect::<Vec<_>>();
        assert!(BreakVisual::None.fx().is_empty());
        assert_eq!(ids(BreakVisual::Sad), ["minecraft:cloud", "minecraft:falling_water"]);
        for b in [BreakVisual::Tantrum, BreakVisual::Berserk, BreakVisual::Rage] {
            assert_eq!(ids(b)[0], "minecraft:angry_villager");
        }
        assert!(ids(BreakVisual::FireStarting).contains(&"minecraft:flame"));
        assert!(ids(BreakVisual::FireStarting).contains(&"minecraft:large_smoke"));
        // Catatonic: grey motes.
        let z = BreakVisual::Catatonic.fx()[0];
        assert_eq!(z.id, "minecraft:dust");
        let [r, g, b, _] = z.tint.expect("grey tint");
        assert!((r - g).abs() < 0.1 && (g - b).abs() < 0.1);
        for b in BreakVisual::ALL {
            for f in b.fx() {
                assert!(f.every > 0 && f.count > 0, "{b:?}");
            }
            assert_eq!(b.active(), !b.fx().is_empty());
        }
    }

    #[test]
    fn name_tag_and_jade_lines_only_while_in_a_break() {
        assert!(BreakVisual::None.jade_line().is_none());
        assert!(BreakVisual::None.tag_suffix().is_none());
        for b in BreakVisual::ALL.into_iter().filter(|b| b.active()) {
            let jade = b.jade_line().expect("jade").to_english();
            assert!(jade.starts_with("Mental break: "), "{jade}");
            assert!(jade.ends_with(&b.label().to_english()), "{jade}");
            let tag = b.tag_suffix().expect("tag").to_english();
            assert!(tag.starts_with('[') && tag.ends_with(']'), "{tag}");
            // Every label is its own text.
            assert!(!b.label().to_english().is_empty());
        }
    }

    #[test]
    fn eyes_poses_and_sounds() {
        let red: Vec<_> = BreakVisual::ALL.into_iter().filter(|b| b.red_eyes()).collect();
        assert_eq!(red, [BreakVisual::Berserk, BreakVisual::Rage]);
        assert_eq!(forced_pose(BreakVisual::Catatonic), Some(3));
        assert_eq!(forced_pose(BreakVisual::Sad), None);
        assert!(BreakVisual::Hiding.crouched() && !BreakVisual::Sad.crouched());
        assert!(BreakVisual::Catatonic.start_sound().is_none());
        assert!(BreakVisual::Tantrum.start_sound().is_some());
        for b in BreakVisual::ALL {
            if let Some((id, _)) = b.start_sound() {
                assert!(!id.contains("villager"), "{b:?} must not play villager sound {id}");
            }
        }
    }

    #[test]
    fn colonist_entity_type_overrides_villager_sounds() {
        let raw = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/data/foundry_settlements/sunrise/entity_type/colonist.json"))
            .expect("colonist.json");
        let v: serde_json::Value = serde_json::from_str(&raw).expect("valid json");
        assert_eq!(v["sounds"]["ambient"], "none");
        assert_eq!(v["sounds"]["hurt"], "minecraft:entity.player.hurt");
        assert_eq!(v["sounds"]["death"], "minecraft:entity.player.death");
    }

    #[test]
    fn sad_slumps_and_rage_swings_faster_than_the_walk() {
        let get = |b, part: &str, age| pose_rots(b, age).into_iter().find(|(n, _)| *n == part).map(|(_, r)| r);
        // Sad: the head hangs low (about 40 degrees or more down), never raised.
        for age in [0.0, 13.0, 40.0, 77.0] {
            assert!(get(BreakVisual::Sad, "head", age).expect("head")[0] > 0.6);
        }
        // Rage: arms span a wider swing than the walk's 1.0 and move quicker than the walk's 0.6662 rate.
        let span = |b| {
            let v: Vec<f32> = (0..200).map(|t| get(b, "right_arm", t as f32 * 0.25).expect("arm")[0]).collect();
            v.iter().cloned().fold(f32::MIN, f32::max) - v.iter().cloned().fold(f32::MAX, f32::min)
        };
        assert!(span(BreakVisual::Berserk) > 2.0);
        assert!(span(BreakVisual::Rage) > 2.0);
        assert!(span(BreakVisual::Sad) < 0.01);
        // Catatonic and none add no motion of their own (lying is the forced pose).
        assert!(pose_rots(BreakVisual::None, 5.0).is_empty());
        assert!(pose_rots(BreakVisual::Catatonic, 5.0).is_empty());
        // Every moving type names real parts only.
        let parts = ["head", "body", "right_arm", "left_arm", "right_leg", "left_leg"];
        for b in BreakVisual::ALL {
            for (n, _) in pose_rots(b, 3.0) {
                assert!(parts.contains(&n), "{b:?} {n}");
            }
        }
    }
}
