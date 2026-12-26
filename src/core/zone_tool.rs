use super::areas::{Cuboid, Target};
use super::camp::{Camp, MAX_ZONE_VOLUME, Zone, ZoneKind, overlaps};
use super::claims::Claim;
use super::{Line, Pos, Vec3};
use crate::line;
use serde::{Deserialize, Serialize};

pub const INVALID_COLOR: u32 = 0xFFFF_4040;
pub const REMOVE_CONFIRM_COLOR: u32 = 0xFFFF_4040;
pub const ZONE_REACH: f64 = 64.0;
pub const PAINT_COLOR: u32 = 0xFFFF_80C0;
pub const ERASE_COLOR: u32 = 0xFFFF_D060;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ZoneToolMode {
    Draw { kind: ZoneKind, first: Option<Pos> },
    Remove { pending: Option<u32> },
    Rename { pending: Option<u32> },
    /// #854: painting or erasing an area, box after box.
    Paint { target: Target, erase: bool, first: Option<Pos> },
    NameArea { id: u32 },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ZoneOutline {
    pub id: u32,
    #[serde(default)]
    pub name: Option<String>,
    pub kind: ZoneKind,
    pub min: Pos,
    pub max: Pos,
}

impl ZoneOutline {
    pub fn of(z: &Zone) -> Self {
        Self { id: z.id, name: z.name.clone(), kind: z.kind, min: z.min, max: z.max }
    }

    pub fn label(&self) -> String {
        self.name.clone().unwrap_or_else(|| format!("{} {}", self.kind.name(), self.id))
    }

    pub fn contains(&self, p: Pos) -> bool {
        (0..3).all(|i| p[i] >= self.min[i] && p[i] <= self.max[i])
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SyncPacket {
    pub session: u64,
    pub camp: Option<(String, String)>,
    pub active: Option<ZoneToolMode>,
    pub claim_heart: Pos,
    pub claim_radius: i32,
    pub zones: Vec<ZoneOutline>,
    /// The boxes of the area being painted.
    #[serde(default)]
    pub area: Vec<Cuboid>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ClientAction {
    ClickCorner { pos: Pos },
    ClickRemove { zone_id: Option<u32> },
    SelectZone { session: u64, zone_id: Option<u32> },
    Rename { session: u64, camp: (String, String), zone_id: u32, name: String },
    CancelRename { session: u64 },
    NameArea { session: u64, id: u32, name: String },
    Cancel,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ZoneError {
    OutsideClaim,
    TooBig { volume: i64, cap: i64 },
    Overlaps { id: u32, kind: ZoneKind },
}

impl ZoneError {
    pub fn line(&self) -> Line {
        match *self {
            ZoneError::OutsideClaim => line!("error.foundry_settlements.zone_outside_claim", "zone leaves your colony's claim"),
            ZoneError::TooBig { volume, cap } => {
                line!("error.foundry_settlements.zone_too_big", "zones hold at most %s blocks; this one has %s", cap, volume)
            }
            ZoneError::Overlaps { id, kind } => {
                line!("error.foundry_settlements.zone_overlaps", "overlaps %s zone #%s", kind.name(), id)
            }
        }
    }
}

pub fn clean_zone_name(input: &str) -> Option<String> {
    let value = input.trim();
    if value.is_empty() || value.encode_utf16().count() > 48 || value.chars().any(|c| c.is_control() || c == '\u{a7}' || matches!(c, '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')) {
        return None;
    }
    Some(value.to_owned())
}

pub fn rename_selected_zone(camp: &mut Camp, viewer: u128, expected: &(String, String), selected: Option<u32>, id: u32, name: &str) -> bool {
    if format!("{:032x}", camp.owner) != expected.0 || camp.name != expected.1 || selected != Some(id) || !camp.admits(viewer) || !camp.can(viewer, super::permissions::Action::ManageHuts) { return false; }
    let Some(name) = clean_zone_name(name) else { return false };
    let Some(zone) = camp.zones.iter_mut().find(|zone| zone.id == id) else { return false };
    zone.name = Some(name);
    true
}

pub fn can_select_zone(camp: &Camp, viewer: u128, id: u32) -> bool {
    camp.admits(viewer) && camp.can(viewer, super::permissions::Action::ManageHuts) && camp.zones.iter().any(|zone| zone.id == id)
}

pub fn snap_end(kind: ZoneKind, start: Pos, end: Pos) -> Pos {
    match kind {
        ZoneKind::Stockpile => [end[0], start[1], end[2]],
        _ => end,
    }
}

pub fn normalize_box(a: Pos, b: Pos) -> (Pos, Pos) {
    let min = [a[0].min(b[0]), a[1].min(b[1]), a[2].min(b[2])];
    let max = [a[0].max(b[0]), a[1].max(b[1]), a[2].max(b[2])];
    (min, max)
}

pub fn box_volume(min: Pos, max: Pos) -> i64 {
    (0..3).map(|i| (max[i] - min[i] + 1) as i64).product()
}

// Stockpiles scan container blocks on the floor, so clicking the top face of a non-container targets the cell above it.
pub fn aim_cell(kind: ZoneKind, hit_pos: Pos, hit_face: [i32; 3], is_container: bool) -> Pos {
    if kind == ZoneKind::Stockpile && !is_container && hit_face == [0, 1, 0] {
        [hit_pos[0], hit_pos[1] + 1, hit_pos[2]]
    } else {
        hit_pos
    }
}

// Restricted zones act as keep-out overlays over existing zones; productive zones must stay disjoint.
pub fn may_overlap(new_kind: ZoneKind, _existing_kind: ZoneKind) -> bool {
    matches!(new_kind, ZoneKind::Restricted)
}

pub fn zone_color(kind: ZoneKind) -> u32 {
    match kind {
        ZoneKind::Stockpile => 0xFF40_C8FF,
        ZoneKind::Farm => 0xFF60_E840,
        ZoneKind::Restricted => 0xFFFF_9030,
        ZoneKind::Forest => 0xFF20_A050,
        ZoneKind::Mine => 0xFFA0_80FF,
        ZoneKind::Pasture => 0xFFE8_D040,
    }
}

pub fn preview_color(kind: ZoneKind, ok: bool) -> u32 {
    if ok { zone_color(kind) } else { INVALID_COLOR }
}

/// The height the see-through layer of a zone lies at: on the floor under a stockpile, else on top of its blocks.
pub fn layer_height(kind: ZoneKind, min: Pos, max: Pos) -> f64 {
    match kind {
        ZoneKind::Stockpile => f64::from(min[1]) + 0.02,
        _ => f64::from(max[1]) + 1.02,
    }
}

pub fn claim_holds_box(claim_heart: Pos, claim_radius: i32, min: Pos, max: Pos) -> bool {
    let hc = super::claims::chunk(claim_heart);
    for [x, z] in [[min[0], min[2]], [min[0], max[2]], [max[0], min[2]], [max[0], max[2]]] {
        let c = super::claims::chunk([x, min[1], z]);
        if (hc[0] - c[0]).abs() > claim_radius || (hc[1] - c[1]).abs() > claim_radius {
            return false;
        }
    }
    true
}

pub fn validate_box_raw(claim_heart: Pos, claim_radius: i32, zones: &[ZoneOutline], kind: ZoneKind, start: Pos, end: Pos) -> Result<(Pos, Pos), ZoneError> {
    let snapped = snap_end(kind, start, end);
    let (min, max) = normalize_box(start, snapped);
    let volume = box_volume(min, max);
    if volume > MAX_ZONE_VOLUME {
        return Err(ZoneError::TooBig { volume, cap: MAX_ZONE_VOLUME });
    }
    if !claim_holds_box(claim_heart, claim_radius, min, max) {
        return Err(ZoneError::OutsideClaim);
    }
    for z in zones {
        if !may_overlap(kind, z.kind) && overlaps((min, max), (z.min, z.max)) {
            return Err(ZoneError::Overlaps { id: z.id, kind: z.kind });
        }
    }
    Ok((min, max))
}

pub fn validate_box(camp: &Camp, claim: &Claim, kind: ZoneKind, start: Pos, end: Pos) -> Result<(Pos, Pos), ZoneError> {
    let outlines: Vec<ZoneOutline> = camp.zones.iter().map(ZoneOutline::of).collect();
    validate_box_raw(claim.heart(), claim.radius, &outlines, kind, start, end)
}

pub fn validate_corner(camp: &Camp, claim: &Claim, kind: ZoneKind, pos: Pos) -> Result<(), ZoneError> {
    validate_box(camp, claim, kind, pos, pos).map(|_| ())
}

pub fn cancel_mode(mode: ZoneToolMode) -> Option<ZoneToolMode> {
    match mode {
        ZoneToolMode::Draw { kind, first: Some(_) } => Some(ZoneToolMode::Draw { kind, first: None }),
        ZoneToolMode::Draw { first: None, .. } => None,
        ZoneToolMode::Remove { pending: Some(_) } => Some(ZoneToolMode::Remove { pending: None }),
        ZoneToolMode::Remove { pending: None } => None,
        ZoneToolMode::Paint { target, erase, first: Some(_) } => Some(ZoneToolMode::Paint { target, erase, first: None }),
        ZoneToolMode::Rename { .. } | ZoneToolMode::Paint { first: None, .. } | ZoneToolMode::NameArea { .. } => None,
    }
}

pub fn pick_zone(zones: &[ZoneOutline], eye: Vec3, dir: Vec3, max_dist: f64, fallback_block: Option<Pos>) -> Option<u32> {
    let mut best: Option<(f64, u32)> = None;
    for z in zones {
        if let Some(t) = ray_aabb(eye, dir, z.min, z.max, max_dist) {
            if best.is_none_or(|(bt, _)| t < bt) {
                best = Some((t, z.id));
            }
        }
    }
    if let Some((_, id)) = best {
        return Some(id);
    }
    fallback_block.and_then(|p| zones.iter().find(|z| z.contains(p)).map(|z| z.id))
}

fn ray_aabb(origin: Vec3, dir: Vec3, min: Pos, max: Pos, max_dist: f64) -> Option<f64> {
    let mut tmin = 0.0f64;
    let mut tmax = max_dist;
    for i in 0..3 {
        let lo = min[i] as f64;
        let hi = max[i] as f64 + 1.0;
        if dir[i].abs() < 1e-9 {
            if origin[i] < lo || origin[i] > hi {
                return None;
            }
        } else {
            let inv = 1.0 / dir[i];
            let mut t1 = (lo - origin[i]) * inv;
            let mut t2 = (hi - origin[i]) * inv;
            if t1 > t2 {
                std::mem::swap(&mut t1, &mut t2);
            }
            tmin = tmin.max(t1);
            tmax = tmax.min(t2);
            if tmin > tmax {
                return None;
            }
        }
    }
    Some(tmin)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::claims::CLAIM_RADIUS;

    fn test_camp() -> (Camp, Claim) {
        let camp = Camp::new(1, "Ashford", [0, 64, 0]);
        let claim = Claim::of(&camp);
        (camp, claim)
    }

    #[test]
    fn stockpile_snaps_second_corner_to_first_y_and_other_zones_keep_height() {
        let (camp, claim) = test_camp();
        assert_eq!(snap_end(ZoneKind::Stockpile, [2, 64, 2], [6, 72, 8]), [6, 64, 8]);
        let (min, max) = validate_box(&camp, &claim, ZoneKind::Stockpile, [2, 64, 2], [6, 72, 8]).unwrap();
        assert_eq!(min, [2, 64, 2]);
        assert_eq!(max, [6, 64, 8]);

        for kind in [ZoneKind::Farm, ZoneKind::Restricted, ZoneKind::Forest, ZoneKind::Mine, ZoneKind::Pasture] {
            assert_eq!(snap_end(kind, [2, 60, 2], [4, 68, 4]), [4, 68, 4]);
            let (lo, hi) = validate_box(&camp, &claim, kind, [2, 60, 2], [4, 68, 4]).unwrap();
            assert_eq!((lo[1], hi[1]), (60, 68), "{kind:?} should keep its Y range");
        }
    }

    #[test]
    fn aim_cell_places_stockpile_above_floor_and_keeps_containers_and_other_zones() {
        assert_eq!(aim_cell(ZoneKind::Stockpile, [4, 63, 4], [0, 1, 0], false), [4, 64, 4]);
        assert_eq!(aim_cell(ZoneKind::Stockpile, [4, 64, 4], [0, 1, 0], true), [4, 64, 4]);
        assert_eq!(aim_cell(ZoneKind::Stockpile, [4, 64, 4], [1, 0, 0], false), [4, 64, 4]);
        assert_eq!(aim_cell(ZoneKind::Farm, [4, 63, 4], [0, 1, 0], false), [4, 63, 4]);
        assert_eq!(aim_cell(ZoneKind::Mine, [4, 62, 4], [0, 1, 0], false), [4, 62, 4]);
    }

    #[test]
    fn size_cap_matches_camp_add_zone() {
        let (mut camp, claim) = test_camp();
        // 64 * 64 * 1 = 4096 fits inside the default 9x9 chunk claim around [0, 64, 0] (-64..=79).
        let ok = validate_box(&camp, &claim, ZoneKind::Stockpile, [-32, 64, -32], [31, 64, 31]);
        assert!(ok.is_ok(), "exactly MAX_ZONE_VOLUME should fit");

        let too_big = validate_box(&camp, &claim, ZoneKind::Stockpile, [-32, 64, -32], [32, 64, 31]);
        assert_eq!(too_big, Err(ZoneError::TooBig { volume: 65 * 64, cap: MAX_ZONE_VOLUME }));

        let big_mine = validate_box(&camp, &claim, ZoneKind::Mine, [0, 50, 0], [15, 66, 15]);
        assert_eq!(big_mine, Err(ZoneError::TooBig { volume: 16 * 17 * 16, cap: MAX_ZONE_VOLUME }));
        assert!(camp.add_zone(ZoneKind::Mine, [0, 50, 0], [15, 66, 15]).is_err());
    }

    #[test]
    fn claim_edges_allow_boundary_and_reject_outside() {
        let (camp, claim) = test_camp();
        // Heart chunk is (0, 0), radius 4 => chunks -4..=4 => blocks -64..=79.
        let max_in = (CLAIM_RADIUS + 1) * 16 - 1;
        let min_in = -CLAIM_RADIUS * 16;
        assert!(validate_box(&camp, &claim, ZoneKind::Stockpile, [max_in - 2, 64, max_in - 2], [max_in, 64, max_in]).is_ok());
        assert!(validate_box(&camp, &claim, ZoneKind::Stockpile, [min_in, 64, min_in], [min_in + 2, 64, min_in + 2]).is_ok());
        assert_eq!(
            validate_box(&camp, &claim, ZoneKind::Stockpile, [max_in - 1, 64, 0], [max_in + 1, 64, 2]),
            Err(ZoneError::OutsideClaim)
        );
        assert_eq!(
            validate_box(&camp, &claim, ZoneKind::Farm, [min_in - 1, 63, 0], [min_in + 1, 63, 2]),
            Err(ZoneError::OutsideClaim)
        );
    }

    #[test]
    fn overlap_rules_refuse_productive_overlap_and_allow_restricted_overlay() {
        let (mut camp, claim) = test_camp();
        let stock_id = camp.add_zone(ZoneKind::Stockpile, [2, 64, 2], [6, 64, 6]).unwrap();

        assert_eq!(
            validate_box(&camp, &claim, ZoneKind::Stockpile, [5, 64, 5], [9, 64, 9]),
            Err(ZoneError::Overlaps { id: stock_id, kind: ZoneKind::Stockpile })
        );
        assert_eq!(
            validate_box(&camp, &claim, ZoneKind::Farm, [4, 63, 4], [8, 65, 8]),
            Err(ZoneError::Overlaps { id: stock_id, kind: ZoneKind::Stockpile })
        );
        // Adjacent non-overlapping zone is allowed.
        assert!(validate_box(&camp, &claim, ZoneKind::Stockpile, [7, 64, 2], [10, 64, 6]).is_ok());

        // Restricted may overlay an existing stockpile.
        assert!(validate_box(&camp, &claim, ZoneKind::Restricted, [3, 63, 3], [5, 66, 5]).is_ok());
        let res_id = camp.add_zone(ZoneKind::Restricted, [12, 60, 12], [15, 70, 15]).unwrap();
        assert_eq!(
            validate_box(&camp, &claim, ZoneKind::Pasture, [14, 64, 14], [18, 66, 18]),
            Err(ZoneError::Overlaps { id: res_id, kind: ZoneKind::Restricted })
        );
    }

    #[test]
    fn zone_names_are_saved_and_old_saves_get_default_labels() {
        let legacy = r#"{"id":7,"kind":"Stockpile","min":[0,64,0],"max":[1,64,1]}"#;
        let zone: Zone = serde_json::from_str(legacy).unwrap();
        assert_eq!(ZoneOutline::of(&zone).label(), "Stockpile 7");
        let mut camp = Camp::new(1, "home", [0, 64, 0]);
        camp.zones.push(zone);
        assert!(rename_selected_zone(&mut camp, 1, &(format!("{:032x}", 1u128), "home".to_owned()), Some(7), 7, "  Food storage  "));
        let serialized = serde_json::to_string(&camp.zones[0]).unwrap();
        let saved: Zone = serde_json::from_str(&serialized).unwrap();
        assert_eq!(ZoneOutline::of(&saved).label(), "Food storage");
    }

    #[test]
    fn rename_requires_permission_selection_and_existing_zone() {
        let mut camp = Camp::new(1, "home", [0, 64, 0]);
        let id = camp.add_zone(ZoneKind::Stockpile, [0, 64, 0], [1, 64, 1]).unwrap();
        assert!(!rename_selected_zone(&mut camp, 2, &(format!("{:032x}", 1u128), "home".to_owned()), Some(id), id, "No access"));
        assert!(!rename_selected_zone(&mut camp, 1, &(format!("{:032x}", 1u128), "home".to_owned()), None, id, "Stale"));
        assert!(!rename_selected_zone(&mut camp, 1, &(format!("{:032x}", 1u128), "home".to_owned()), Some(id + 1), id, "Wrong selection"));
        let mut other = Camp::new(1, "other", [200, 64, 0]);
        other.zones.push(Zone::new(id, ZoneKind::Stockpile, [200, 64, 0], [201, 64, 1]));
        assert!(!rename_selected_zone(&mut other, 1, &(format!("{:032x}", 1u128), "home".to_owned()), Some(id), id, "Wrong colony"));
        assert!(!rename_selected_zone(&mut camp, 1, &(format!("{:032x}", 1u128), "home".to_owned()), Some(id), id, "Bad\nname"));
        assert!(!rename_selected_zone(&mut camp, 1, &(format!("{:032x}", 1u128), "home".to_owned()), Some(id), id, &"x".repeat(49)));
        assert!(!rename_selected_zone(&mut camp, 1, &(format!("{:032x}", 1u128), "home".to_owned()), Some(id), id, "\u{202e}name"));
        assert!(camp.zones[0].name.is_none());
        camp.remove_zone(id);
        assert!(!rename_selected_zone(&mut camp, 1, &(format!("{:032x}", 1u128), "home".to_owned()), Some(id), id, "Deleted"));
    }

    #[test]
    fn rename_selection_accepts_any_existing_zone_for_managers() {
        let mut camp = Camp::new(1, "home", [0, 64, 0]);
        let stockpile = camp.add_zone(ZoneKind::Stockpile, [0, 64, 0], [1, 64, 1]).unwrap();
        let farm = camp.add_zone(ZoneKind::Farm, [4, 64, 4], [5, 64, 5]).unwrap();
        assert!(can_select_zone(&camp, 1, stockpile));
        assert!(can_select_zone(&camp, 1, farm));
        assert!(!can_select_zone(&camp, 2, stockpile));
        assert!(!can_select_zone(&camp, 1, u32::MAX));
        camp.remove_zone(stockpile);
        assert!(!can_select_zone(&camp, 1, stockpile));
        assert_eq!(cancel_mode(ZoneToolMode::Rename { pending: Some(farm) }), None);
    }

    #[test]
    fn a_zone_layer_lies_on_the_floor_of_a_stockpile_and_on_top_of_other_zones() {
        assert_eq!(layer_height(ZoneKind::Stockpile, [0, 64, 0], [3, 64, 3]), 64.02);
        assert_eq!(layer_height(ZoneKind::Farm, [0, 63, 0], [3, 63, 3]), 64.02);
        assert_eq!(layer_height(ZoneKind::Mine, [0, 50, 0], [3, 63, 3]), 64.02);
    }

    #[test]
    fn colors_are_distinct_per_kind_and_red_when_invalid() {
        let kinds = [ZoneKind::Stockpile, ZoneKind::Farm, ZoneKind::Restricted, ZoneKind::Forest, ZoneKind::Mine, ZoneKind::Pasture];
        let mut seen = std::collections::HashSet::new();
        for kind in kinds {
            let c = preview_color(kind, true);
            assert_eq!(c >> 24, 0xFF, "{kind:?} color opaque");
            assert_ne!(c, INVALID_COLOR, "{kind:?} color distinct from invalid red");
            assert!(seen.insert(c), "{kind:?} color duplicated");
            assert_eq!(preview_color(kind, false), INVALID_COLOR);
        }
    }

    #[test]
    fn cancel_steps_back_before_closing_and_pick_zone_selects_nearest() {
        assert_eq!(
            cancel_mode(ZoneToolMode::Draw { kind: ZoneKind::Stockpile, first: Some([1, 64, 1]) }),
            Some(ZoneToolMode::Draw { kind: ZoneKind::Stockpile, first: None })
        );
        assert_eq!(cancel_mode(ZoneToolMode::Draw { kind: ZoneKind::Stockpile, first: None }), None);
        assert_eq!(cancel_mode(ZoneToolMode::Remove { pending: Some(7) }), Some(ZoneToolMode::Remove { pending: None }));
        assert_eq!(cancel_mode(ZoneToolMode::Remove { pending: None }), None);

        let zones = vec![
            ZoneOutline { id: 1, name: None, kind: ZoneKind::Stockpile, min: [10, 64, 0], max: [12, 64, 2] },
            ZoneOutline { id: 2, name: None, kind: ZoneKind::Farm, min: [4, 64, 0], max: [6, 64, 2] },
        ];
        assert_eq!(pick_zone(&zones, [0.0, 64.5, 1.5], [1.0, 0.0, 0.0], 32.0, None), Some(2));
        assert_eq!(pick_zone(&zones, [0.0, 64.5, 1.5], [-1.0, 0.0, 0.0], 32.0, None), None);
        assert_eq!(pick_zone(&zones, [0.0, 64.5, 1.5], [-1.0, 0.0, 0.0], 32.0, Some([11, 64, 1])), Some(1));
    }
}
