//! A downed or crawling colonist lies in vanilla's swimming pose (`EntityRef::set_pose`, sunrise#8291), which
//! `entity_size` answers with a low box (`World::set_downed_body`). The server sets the pose and the clients are
//! sent it; each side answers for its own copy from the event alone, so a dedicated server's players see and
//! pick the same low box. `entity_size` takes no state lock.

use mod_api::{EntityRef, EntitySizeEvent, Pose, ServerHost};

/// Width, height and eye height of a body on the ground (vanilla's swimming box).
const SIZE: [f32; 3] = [0.6, 0.6, 0.4];

/// What to set on a colonist whose pose reads `now`, lying on the ground or not; `None` leaves it. A body lying
/// still keeps a sleeping pose, a crawler is always face down, and only the pose this mod gave is taken back.
pub fn pose_for(prone: bool, crawling: bool, now: Option<&str>) -> Option<Pose> {
    match (prone, now?) {
        (true, "swimming") => None,
        (true, "sleeping") if !crawling => None,
        (true, _) => Some(Pose::Swimming),
        (false, "swimming") => Some(Pose::Standing),
        (false, _) => None,
    }
}

/// A body that can be posed: a colonist's entity in game.
pub trait Body {
    fn pose_name(&self) -> Option<&'static str>;
    fn set(&mut self, pose: Pose);
}

/// A colonist's entity.
pub struct Mob<'a> {
    pub host: &'a mut dyn ServerHost,
    pub entity: EntityRef,
}

impl Body for Mob<'_> {
    fn pose_name(&self) -> Option<&'static str> {
        self.entity.pose(&*self.host)
    }

    fn set(&mut self, pose: Pose) {
        let _ = self.entity.set_pose(self.host, pose, false);
    }
}

/// Marks a body this mod laid down to lie still (not a crawler): its boxes turn with its head, as it is drawn
/// (`hitscan::box_yaw`). A downed colonist keeps its AI, so nothing else tells the two apart.
pub const LAID: &str = "foundry_laid_down";

/// Sets or takes back [`LAID`].
pub fn mark(host: &mut dyn ServerHost, entity: EntityRef, laid: bool) {
    let has = entity.tags(&*host).is_some_and(|t| t.contains(LAID));
    if laid && !has {
        let _ = entity.add_tag(host, LAID);
    } else if !laid && has {
        let _ = entity.remove_tag(host, LAID);
    }
}

/// Lays a body down or stands it up. The game resolves its box again for the new pose, which is when
/// `entity_size` is asked, so a body already in the world shrinks and grows with it.
pub fn lie(body: &mut impl Body, prone: bool, crawling: bool) {
    if let Some(pose) = pose_for(prone, crawling, body.pose_name()) {
        body.set(pose);
    }
}

/// The box `pose` gives an entity; `None` keeps the game's. `colonist` (a colonist or raider) is asked only for the lying pose.
fn low_box(pose: Pose, colonist: impl FnOnce() -> bool) -> Option<[f32; 3]> {
    (matches!(pose, Pose::Swimming) && colonist()).then_some(SIZE)
}

/// `Hooks::entity_size`.
pub fn size(host: &dyn mod_api::Host, event: &mut EntitySizeEvent<'_>) {
    let entity = event.entity;
    let colonist = || {
        entity.kind(host).and_then(|k| k.id(host)).is_some_and(|n| {
            n.as_str() == super::COLONIST || crate::core::raids::raider(n.as_str()).is_some() || n.as_str() == crate::core::turned::ENTITY
        })
    };
    if let Some(size) = low_box(event.pose, colonist) {
        *event.size = size;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_downed_colonist_takes_the_swimming_pose_and_gives_it_back() {
        assert!(matches!(pose_for(true, false, Some("standing")), Some(Pose::Swimming)));
        assert!(matches!(pose_for(true, false, Some("crouching")), Some(Pose::Swimming)));
        assert!(pose_for(true, false, Some("swimming")).is_none(), "written once");
        assert!(pose_for(true, false, Some("sleeping")).is_none(), "a bed keeps its pose");
        assert!(matches!(pose_for(false, false, Some("swimming")), Some(Pose::Standing)));
        assert!(pose_for(false, false, Some("sleeping")).is_none());
        assert!(pose_for(false, false, Some("standing")).is_none());
        assert!(pose_for(true, false, None).is_none(), "a stale handle");
    }

    #[test]
    fn a_crawler_is_always_face_down() {
        assert!(matches!(pose_for(true, true, Some("sleeping")), Some(Pose::Swimming)), "down while asleep, then crawling");
        assert!(matches!(pose_for(true, true, Some("standing")), Some(Pose::Swimming)));
        assert!(matches!(pose_for(true, true, Some("crouching")), Some(Pose::Swimming)));
        assert!(pose_for(true, true, Some("swimming")).is_none());
        assert!(pose_for(true, true, None).is_none());
    }

    #[test]
    fn every_change_between_sleeping_downed_crawling_and_standing() {
        let mut body = Spawned { pose: "sleeping", size: STANDING, asked: 0 };
        lie(&mut body, true, false);
        assert_eq!((body.pose, body.asked), ("sleeping", 0), "downed in bed stays as it is");
        lie(&mut body, true, true);
        assert_eq!((body.pose, body.size), ("swimming", SIZE), "crawling out of the sleeping pose");
        lie(&mut body, true, false);
        assert_eq!(body.pose, "swimming", "stopping a crawl keeps the body down");
        lie(&mut body, false, false);
        assert_eq!(body.pose, "standing");
        lie(&mut body, true, true);
        assert_eq!(body.pose, "swimming", "crawling from standing");
    }

    /// A villager's own box.
    const STANDING: [f32; 3] = [0.6, 1.95, 1.62];

    /// A colonist already in the world. As the game's `Entity.setPose` does, a new pose resolves the box again
    /// and asks `entity_size`; nothing else asks it.
    struct Spawned {
        pose: &'static str,
        size: [f32; 3],
        asked: u32,
    }

    impl Body for Spawned {
        fn pose_name(&self) -> Option<&'static str> {
            Some(self.pose)
        }

        fn set(&mut self, pose: Pose) {
            self.pose = if matches!(pose, Pose::Swimming) { "swimming" } else { "standing" };
            self.asked += 1;
            self.size = low_box(pose, || true).unwrap_or(STANDING);
        }
    }

    #[test]
    fn a_spawned_colonist_shrinks_when_the_pose_is_set_and_grows_back() {
        let mut colonist = Spawned { pose: "standing", size: STANDING, asked: 0 };
        lie(&mut colonist, false, false);
        assert_eq!((colonist.size, colonist.asked), (STANDING, 0), "a standing colonist is left alone");
        lie(&mut colonist, true, false);
        assert_eq!(colonist.size, SIZE, "downed after it spawned: low at once");
        lie(&mut colonist, true, false);
        assert_eq!(colonist.asked, 1, "the pose is written once, not every pass");
        lie(&mut colonist, false, false);
        assert_eq!((colonist.pose, colonist.size), ("standing", STANDING));
    }

    #[test]
    fn the_low_box_follows_the_pose_the_game_asks_for() {
        assert_eq!(low_box(Pose::Swimming, || true), Some(SIZE));
        assert_eq!(low_box(Pose::Swimming, || false), None, "a swimming player or another mob keeps its box");
        assert_eq!(low_box(Pose::Standing, || panic!("the type is not read for other poses")), None);
        assert_eq!(low_box(Pose::Sleeping, || true), None);
    }
}
