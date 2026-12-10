use std::collections::HashMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DrawCue {
    pub started_at: u64,
    pub duration_ticks: u16,
}

#[derive(Default)]
pub struct Draws {
    active: HashMap<u128, DrawCue>,
}

impl Draws {
    pub fn start(&mut self, uuid: u128, now: u64, duration_ticks: u16) -> bool {
        if duration_ticks == 0 || self.active.contains_key(&uuid) { return false; }
        self.active.insert(uuid, DrawCue { started_at: now, duration_ticks });
        true
    }

    pub fn get(&self, uuid: u128) -> Option<DrawCue> {
        self.active.get(&uuid).copied()
    }

    pub fn finish(&mut self, uuid: u128, now: u64) -> Option<DrawCue> {
        let draw = self.get(uuid)?;
        if now.checked_sub(draw.started_at)? < u64::from(draw.duration_ticks) { return None; }
        self.active.remove(&uuid)
    }

    pub fn cancel(&mut self, uuid: u128) -> Option<DrawCue> {
        self.active.remove(&uuid)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn draw_has_explicit_boundaries_per_colonist() {
        let mut draws = Draws::default();
        assert!(!draws.start(1, 10, 0));
        assert!(draws.start(1, 10, 20));
        assert!(!draws.start(1, 15, 20));
        assert!(draws.start(2, 12, 3));
        assert_eq!(draws.get(1), Some(DrawCue { started_at: 10, duration_ticks: 20 }));
        assert_eq!(draws.finish(1, 29), None);
        assert_eq!(draws.finish(1, 9), None);
        assert_eq!(draws.finish(2, 15), Some(DrawCue { started_at: 12, duration_ticks: 3 }));
        assert!(draws.cancel(1).is_some());
        assert_eq!(draws.finish(1, 30), None);
        assert!(draws.start(1, 31, 2));
        assert!(draws.finish(1, 33).is_some());
        assert_eq!(draws.get(1), None);
    }
}
