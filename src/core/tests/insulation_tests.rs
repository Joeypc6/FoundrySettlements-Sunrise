//! Unit tests for garment insulation (AP1).

use super::*;

fn g(kind: GarmentKind, m: Material, q: Quality) -> Garment {
    Garment::new(1, kind, m, q)
}
fn close(a: f32, b: f32) -> bool {
    (a - b).abs() < 0.005
}

#[test]
fn quality_insulation_column() {
    let want = [0.8, 0.9, 1.0, 1.1, 1.2, 1.5, 1.8];
    for (q, w) in Quality::ALL.into_iter().zip(want) {
        assert!(close(q.insulation(), w), "{q:?}");
    }
    assert_eq!(Quality::Awful.factor(), 0.5);
    assert_eq!(Quality::Legendary.factor(), 2.0);
}

#[test]
fn table_matches_spec() {
    use GarmentKind::*;
    // (kind, [cloth, wool, leather] x (cold, heat))
    let t: [(GarmentKind, [(f32, f32); 3]); 8] = [
        (Thermals, [(5.40, 1.80), (8.40, 1.20), (9.00, 1.20)]),
        (Shirt, [(4.68, 1.80), (7.28, 1.20), (7.80, 1.20)]),
        (Trousers, [(3.60, 1.44), (5.60, 0.96), (6.00, 0.96)]),
        (Jacket, [(14.40, 5.40), (22.40, 3.60), (24.00, 3.60)]),
        (Duster, [(10.80, 15.30), (16.80, 10.20), (18.00, 10.20)]),
        (Parka, [(36.00, 0.0), (56.00, 0.0), (60.00, 0.0)]),
        (Hat, [(1.80, 9.00), (2.80, 6.00), (3.00, 6.00)]),
        (Cap, [(9.00, 0.0), (14.00, 0.0), (15.00, 0.0)]),
    ];
    for (kind, row) in t {
        for (m, (c, h)) in Material::ALL.into_iter().zip(row) {
            let (gc, gh) = g(kind, m, Quality::Normal).insulation();
            assert!(close(gc, c) && close(gh, h), "{kind:?} {m:?}: {gc}/{gh} vs {c}/{h}");
        }
    }
}

#[test]
fn quality_scales_insulation_not_hp_curve() {
    let l = g(GarmentKind::Parka, Material::Wool, Quality::Legendary).insulation().0;
    let a = g(GarmentKind::Parka, Material::Wool, Quality::Awful).insulation().0;
    assert!(close(l / a, 2.25));
    assert!(close(l, 100.8) && close(a, 44.8));
}

#[test]
fn worn_out_and_tainted_do_not_change_insulation() {
    let fresh = g(GarmentKind::Jacket, Material::Leather, Quality::Good);
    let mut old = fresh.clone();
    old.hp = 1.0;
    old.tainted = true;
    assert_eq!(fresh.insulation(), old.insulation());
}

fn wool(kind: GarmentKind) -> Garment {
    g(kind, Material::Wool, Quality::Normal)
}

#[test]
fn total_sums_layers() {
    use GarmentKind::*;
    let worn = [wool(Thermals), wool(Shirt), wool(Trousers), wool(Parka), wool(Cap)];
    let (c, h) = total_insulation(&worn);
    assert!(close(c, 91.28), "{c}");
    assert!(close(h, 3.36), "{h}");
}

#[test]
fn comfort_range_bare_is_16_26() {
    assert_eq!(comfort_range(&[]), (16.0, 26.0));
}

#[test]
fn comfort_range_parka() {
    let (lo, hi) = comfort_range(&[wool(GarmentKind::Parka)]);
    assert!(close(lo, -40.0) && close(hi, 26.0));
}

#[test]
fn index_roundtrip() {
    for q in Quality::ALL {
        assert_eq!(Quality::from_index(q.index() as i32), q);
    }
    assert_eq!(Quality::from_index(-5), Quality::Awful);
    assert_eq!(Quality::from_index(99), Quality::Legendary);
}
