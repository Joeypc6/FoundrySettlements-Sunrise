use std::collections::HashMap;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DrawCue {
    pub started_at: u64,
    pub duration_ticks: u16,
    pub aim: [f64; 3],
}

#[derive(Clone, Debug)]
struct Draw {
    cue: DrawCue,
    weapon: String,
    target: u128,
}

#[derive(Clone, Debug, Default)]
pub struct Draws {
    active: HashMap<u128, Draw>,
    releases: HashMap<u128, String>,
}

impl Draws {
    pub fn record_release(&mut self, uuid: u128, outcome: String) {
        if !self.releases.contains_key(&uuid) && self.releases.len() >= 256 { self.releases.clear(); }
        self.releases.insert(uuid, outcome);
    }

    pub fn last_release(&self, uuid: u128) -> Option<&str> {
        self.releases.get(&uuid).map(String::as_str)
    }
    pub fn start(&mut self, uuid: u128, now: u64, duration_ticks: u16, weapon: &str, target: u128, aim: [f64; 3]) -> bool {
        if duration_ticks == 0 || self.active.contains_key(&uuid) { return false; }
        self.active.insert(uuid, Draw { cue: DrawCue { started_at: now, duration_ticks, aim }, weapon: weapon.to_owned(), target });
        true
    }

    pub fn get(&self, uuid: u128) -> Option<DrawCue> {
        self.active.get(&uuid).map(|draw| draw.cue)
    }

    pub fn target(&self, uuid: u128) -> Option<u128> {
        self.active.get(&uuid).map(|draw| draw.target)
    }

    pub fn matches(&self, uuid: u128, weapon: &str, target: u128) -> bool {
        self.active.get(&uuid).is_some_and(|draw| draw.weapon == weapon && draw.target == target)
    }

    pub fn aim(&mut self, uuid: u128, aim: [f64; 3]) {
        if let Some(draw) = self.active.get_mut(&uuid) { draw.cue.aim = aim; }
    }

    pub fn finish(&mut self, uuid: u128, now: u64) -> Option<DrawCue> {
        let draw = self.get(uuid)?;
        if now.checked_sub(draw.started_at)? < u64::from(draw.duration_ticks) { return None; }
        self.active.remove(&uuid).map(|draw| draw.cue)
    }

    pub fn cancel(&mut self, uuid: u128) -> Option<DrawCue> {
        self.active.remove(&uuid).map(|draw| draw.cue)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn draw_tracks_identity_and_aim_and_releases_once() {
        let mut draws = Draws::default();
        assert!(!draws.start(1, 10, 0, "bow", 7, [0.0; 3]));
        assert!(draws.start(1, 10, 20, "bow", 7, [0.0; 3]));
        assert!(!draws.start(1, 11, 20, "bow", 7, [0.0; 3]));
        assert!(draws.start(2, 12, 3, "bow", 8, [0.0; 3]));
        assert!(draws.finish(2, 15).is_some());
        assert!(draws.matches(1, "bow", 7));
        assert!(!draws.matches(1, "other", 7));
        assert!(!draws.matches(1, "bow", 8));
        draws.aim(1, [1.0, 2.0, 3.0]);
        assert_eq!(draws.get(1).unwrap().aim, [1.0, 2.0, 3.0]);
        assert_eq!(draws.finish(1, 29), None);
        assert_eq!(draws.finish(1, 9), None);
        assert!(draws.finish(1, 30).is_some());
        assert_eq!(draws.finish(1, 30), None);
    }

    #[test]
    fn cancelled_draw_cannot_release() {
        let mut draws = Draws::default();
        assert!(draws.start(1, 10, 20, "bow", 7, [0.0; 3]));
        assert!(draws.cancel(1).is_some());
        assert_eq!(draws.finish(1, 30), None);
        assert_eq!(draws.get(1), None);
    }

    #[test]
    fn last_release_is_replaced_and_bounded() {
        let mut draws = Draws::default();
        draws.record_release(1, "refused: no arrow".into());
        assert_eq!(draws.last_release(1), Some("refused: no arrow"));
        draws.record_release(1, "fired".into());
        assert_eq!(draws.last_release(1), Some("fired"));
        for id in 2..=257 { draws.record_release(id, "fired".into()); }
        assert!(draws.releases.len() <= 256);
        assert_eq!(draws.last_release(257), Some("fired"));
    }
}
