//! RM1 adapter: the log of changed blocks the rooms rescan from (pushed by the game's place and
//! break hooks, which can run while the camps' state is borrowed, so it has a lock of its own), and the
//! `/foundry rooms` report.

use crate::core::Pos;
use crate::core::camp::Camp;
use crate::core::rooms::ChangeLog;
use std::sync::Mutex;

static CHANGED: Mutex<ChangeLog> = Mutex::new(ChangeLog::new());

/// A block was placed or broken at `p`.
pub fn changed(p: Pos) {
    super::iron_doors::block_changed(p);
    CHANGED.lock().unwrap_or_else(|e| e.into_inner()).push(p);
}

/// The changes since a settlement's last look; `read` is its place in the log.
pub fn since(read: &mut u64) -> Vec<Pos> {
    CHANGED.lock().unwrap_or_else(|e| e.into_inner()).since(read)
}

/// The rooms within `radius` blocks of `near`, one line each: role, size, stats, cost of its scan.
pub fn report(camp: &Camp, near: Pos, radius: u32) -> Vec<String> {
    let mut rooms: Vec<_> = camp.rt.rooms.rooms.iter().filter(|r| crate::core::manhattan(r.centre(), near) <= radius).collect();
    rooms.sort_by_key(|r| crate::core::manhattan(r.centre(), near));
    let mut lines = vec![format!("{} rooms within {radius} blocks ({} in the camp, {} scans)", rooms.len(), camp.rt.rooms.rooms.len(), camp.rt.rooms.scans)];
    for r in rooms.iter().take(14) {
        let who: Vec<&str> = camp.colonists.iter().filter(|c| c.bed.is_some_and(|b| r.has_bed(b))).map(|c| c.name.as_str()).collect();
        let c = r.centre();
        let cost = camp.rt.rooms.costs.get(&r.building).copied().unwrap_or_default();
        lines.push(format!(
            "{} at {} {} {}{}: area {}, impressiveness {:.0} ({}), wealth {:.0}, beauty {:.1}, space {:.1}, clean {:.2}, doors {}; scan {} cells / {} queries",
            r.role.name(),
            c[0],
            c[1],
            c[2],
            if who.is_empty() { String::new() } else { format!(" of {}", who.join(", ")) },
            r.floor,
            r.stats.impressiveness,
            crate::core::rooms::impressiveness_name(r.stats.impressiveness),
            r.stats.wealth,
            r.stats.beauty,
            r.stats.space,
            r.stats.cleanliness,
            r.doors.len().div_ceil(2),
            cost.cells,
            cost.queries,
        ));
    }
    lines
}
