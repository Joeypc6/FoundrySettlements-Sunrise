use super::camp::Camp;
use super::claims::Claim;
use super::factions::FactionKind;
use super::recreation::roll;
use super::Pos;

pub type Boxed = (Pos, Pos);

/// What an event sets up once its structure stands.
#[derive(Clone, Copy, Debug)]
pub enum Then {
    Nothing,
    BanditCamp,
    SiegeCamp(u8),
    Fortress(FactionKind),
}

/// A structure waiting for the server tick to place it.
#[derive(Clone, Copy, Debug)]
pub struct Pending {
    pub then: Then,
    pub spot: Pos,
    pub size: Pos,
}

pub const DEFAULT_MIN_DISTANCE: u32 = 8;
pub const DEFAULT_MAX_DISTANCE: u32 = 32;
pub const MAX_DISTANCE: u32 = 64;
pub const ATTEMPTS: u64 = 12;
pub const MAX_VOLUME: i64 = 65_536;

const FORBIDDEN_BLOCKS: [&str; 6] = [
    "minecraft:command_block",
    "minecraft:chain_command_block",
    "minecraft:repeating_command_block",
    "minecraft:structure_block",
    "minecraft:jigsaw",
    "minecraft:test_block",
];

/// One `namespace:path` identifier in lowercase resource-location form; no tags, selectors, arguments or `..`.
pub fn is_resource_id(id: &str) -> bool {
    let Some((namespace, path)) = id.split_once(':') else {
        return false;
    };
    !namespace.is_empty()
        && !path.is_empty()
        && namespace
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b"_.-".contains(&b))
        && path
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b"_./-".contains(&b))
        && path.split('/').all(|part| !part.is_empty() && part != "." && part != "..")
}

/// Whether a template block (with or without `[properties]`) can run commands or reshape the world.
pub fn forbidden_block(state: &str) -> bool {
    let name = state.split('[').next().unwrap_or(state);
    FORBIDDEN_BLOCKS.contains(&name)
}

/// Whether the volume at `at` of `size` holds every cell, stays within `radius` blocks of `center` on x and z,
/// misses every protected box and passes `empty` for each of its cells.
pub fn safe_volume(at: Pos, size: Pos, center: Pos, radius: i32, protected: &[Boxed], mut empty: impl FnMut(Pos) -> bool) -> bool {
    if radius < 0 || size.iter().any(|&n| n <= 0) {
        return false;
    }
    if size
        .iter()
        .try_fold(1_i64, |n, &v| n.checked_mul(i64::from(v)))
        .is_none_or(|n| n > MAX_VOLUME)
    {
        return false;
    }
    let mut max = [0; 3];
    for i in 0..3 {
        let Some(m) = at[i].checked_add(size[i] - 1) else { return false };
        max[i] = m;
    }
    if [0, 2].into_iter().any(|i| {
        (i64::from(at[i]) - i64::from(center[i])).abs() > i64::from(radius)
            || (i64::from(max[i]) - i64::from(center[i])).abs() > i64::from(radius)
    }) {
        return false;
    }
    if protected.iter().any(|(lo, hi)| (0..3).all(|i| at[i] <= hi[i] && max[i] >= lo[i])) {
        return false;
    }
    for x in at[0]..=max[0] {
        for y in at[1]..=max[1] {
            for z in at[2]..=max[2] {
                if !empty([x, y, z]) {
                    return false;
                }
            }
        }
    }
    true
}

/// The `n`th candidate column around `center`: a ring between `min` and `max` blocks out.
pub fn candidate(center: Pos, min: u32, max: u32, seed: u64, n: u64) -> Pos {
    let r = roll(seed ^ n.wrapping_mul(0x9E37_79B9));
    let span = u64::from(max.saturating_sub(min)) + 1;
    let dist = i64::from(min) + (r % span) as i64;
    let angle = (roll(r) % 3600) as f64 / 3600.0 * std::f64::consts::TAU;
    let dx = (angle.cos() * dist as f64).round() as i32;
    let dz = (angle.sin() * dist as f64).round() as i32;
    [center[0].saturating_add(dx), center[1], center[2].saturating_add(dz)]
}

fn pad(lo: Pos, hi: Pos, by: i32) -> Boxed {
    let a = [lo[0].min(hi[0]), lo[1].min(hi[1]), lo[2].min(hi[2])];
    let b = [lo[0].max(hi[0]), lo[1].max(hi[1]), lo[2].max(hi[2])];
    (
        [a[0].saturating_sub(by), a[1].saturating_sub(by), a[2].saturating_sub(by)],
        [b[0].saturating_add(by), b[1].saturating_add(by), b[2].saturating_add(by)],
    )
}

/// Every area of the colony an event structure must stay clear of, one block padded.
pub fn protected_boxes(camp: &Camp) -> Vec<Boxed> {
    let mut out = Vec::new();
    out.extend(camp.rt.trade.structures.iter().map(|p| pad(p.spot, [0, 1, 2].map(|i| p.spot[i] + p.size[i] - 1), 1)));
    for order in &camp.orders {
        out.extend(order.held().map(|(lo, hi)| pad(lo, hi, 1)));
        let (lo, hi) = order.bounds();
        out.push(pad(lo, hi, 1));
    }
    out.extend(camp.zones.iter().map(|z| pad(z.min, z.max, 1)));
    out.extend(
        camp.workplaces
            .iter()
            .flat_map(|w| [pad(w.origin, w.origin, 4), pad(w.station, w.station, 2)]),
    );
    out.extend(camp.machines.iter().map(|m| pad(m.at, m.at, 2)));
    out.extend(camp.memorials.iter().map(|m| pad(m.at, m.at, 2)));
    if let Some(h) = camp.hall {
        out.push(pad(h, h, 4));
    }
    out
}

/// Whether the whole volume lies in the camp's own claim, so a structure never reaches onto a neighbour's land.
pub fn in_claim(camp: &Camp, at: Pos, size: Pos) -> bool {
    let claim = Claim::of(camp);
    let far = [at[0].saturating_add(size[0] - 1), at[1], at[2].saturating_add(size[2] - 1)];
    [[at[0], at[1], at[2]], [far[0], at[1], at[2]], [at[0], at[1], far[2]], far]
        .iter()
        .all(|&p| claim.holds(p))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resource_ids_are_one_plain_identifier() {
        for id in ["a:b", "example:sub/path-1", "foundry_settlements:events/raid.v2"] {
            assert!(is_resource_id(id), "{id}");
        }
        for id in [
            "a",
            ":b",
            "a:",
            "a:b c",
            "a:b\nkill",
            "#a:b",
            "a:b[x]",
            "a:../x",
            "a:b//c",
            "A:b",
            "a:b;c",
            "a:b{x}",
            "@a:b",
            "a:/b",
        ] {
            assert!(!is_resource_id(id), "{id}");
        }
    }

    #[test]
    fn command_and_jigsaw_blocks_are_forbidden() {
        assert!(forbidden_block("minecraft:command_block[facing=north]"));
        assert!(forbidden_block("minecraft:jigsaw"));
        assert!(forbidden_block("minecraft:structure_block"));
        assert!(!forbidden_block("minecraft:stone"));
        assert!(!forbidden_block("minecraft:command_blockish"));
    }

    #[test]
    fn volume_needs_every_cell_empty_and_clear_of_protected_boxes() {
        let at = [10, 64, 10];
        assert!(safe_volume(at, [2, 2, 2], at, 8, &[], |_| true));
        assert!(!safe_volume(at, [2, 2, 2], at, 8, &[], |p| p != [11, 65, 11]));
        assert!(!safe_volume(at, [2, 2, 2], at, 8, &[([11, 64, 11], [12, 70, 12])], |_| true));
        assert!(safe_volume(at, [2, 2, 2], at, 8, &[([12, 64, 12], [13, 70, 13])], |_| true));
    }

    #[test]
    fn volume_refuses_bad_sizes_radius_and_overflow() {
        let at = [10, 64, 10];
        assert!(!safe_volume(at, [2, 2, 2], at, -1, &[], |_| true));
        assert!(!safe_volume(at, [0, 2, 2], at, 8, &[], |_| true));
        assert!(!safe_volume(at, [2, 2, 2], [100, 64, 10], 8, &[], |_| true));
        assert!(!safe_volume([i32::MAX, 0, 0], [2, 1, 1], at, i32::MAX, &[], |_| true));
        assert!(!safe_volume(at, [41, 41, 41], at, 500, &[], |_| true));
    }

    #[test]
    fn candidates_stay_in_the_ring_and_vary() {
        let c = [0, 64, 0];
        let mut seen = std::collections::BTreeSet::new();
        for n in 0..ATTEMPTS {
            let p = candidate(c, 8, 32, 7, n);
            let d = f64::from(p[0] * p[0] + p[2] * p[2]).sqrt();
            assert!((7.0..=33.0).contains(&d), "{p:?} {d}");
            seen.insert(p);
        }
        assert!(seen.len() > 6);
    }

    #[test]
    fn protected_boxes_cover_the_hall_and_zones() {
        let mut camp = Camp::new(1, "T", [0, 64, 0]);
        camp.hall = Some([0, 64, 0]);
        camp.zones.push(super::super::camp::Zone::new(
            1,
            super::super::camp::ZoneKind::Farm,
            [10, 64, 10],
            [14, 64, 14],
        ));
        let boxes = protected_boxes(&camp);
        assert!(!safe_volume([12, 64, 12], [1, 1, 1], [12, 64, 12], 8, &boxes, |_| true));
        assert!(!safe_volume([2, 64, 2], [1, 1, 1], [2, 64, 2], 8, &boxes, |_| true));
        assert!(safe_volume([30, 64, 30], [1, 1, 1], [30, 64, 30], 8, &boxes, |_| true));
    }
}
