use super::camp::Camp;
use super::claims::{self, CLAIM_RADIUS, Claim, Founding};
use super::colony_distance::{check, min_blocks};
use super::rules::Rules;

fn claim_at(owner: u128, name: &str, p: [i32; 3]) -> Claim {
    let mut camp = Camp::new(owner, name, p);
    camp.hall = Some(p);
    Claim::of(&camp)
}

#[test]
fn defaults_are_128_blocks_and_eight_chunks() {
    let r = Rules::default();
    assert_eq!(min_blocks(&r), 128);
    assert_eq!(r.initial_colony_size, CLAIM_RADIUS);
    let list = vec![claim_at(1, "A", [0, 64, 0])];
    assert!(check(&list, 2, [127, 64, 0], &r).is_err());
    assert!(check(&list, 2, [128, 64, 0], &r).is_err(), "eight chunks still refuse (b)");
    assert!(check(&list, 2, [16 * 9, 64, 0], &r).is_ok());
}

#[test]
fn euclidean_distance_refuses_just_under_128_and_allows_128() {
    // initial size 1: rule (b) alone would allow 80+ blocks away, so (a) decides.
    let r = Rules { initial_colony_size: 1, ..Rules::default() };
    let list = vec![claim_at(1, "A", [0, 64, 0])];
    assert!(check(&list, 2, [127, 64, 0], &r).is_err());
    assert!(check(&list, 2, [128, 64, 0], &r).is_ok());
    // The vertical term counts: 100 across and 80 up is 128+ away.
    assert!(check(&list, 2, [100, 144, 0], &r).is_ok());
    assert!(check(&list, 2, [100, 64, 0], &r).is_err());
}

#[test]
fn claim_range_matches_today_at_defaults() {
    let r = Rules::default();
    let list = vec![claim_at(1, "A", [100, 64, 100])];
    let mut seed = 12345u64;
    let mut next = move || {
        seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        ((seed >> 33) % 400) as i32 - 200
    };
    for _ in 0..500 {
        let p = [100 + next(), 64, 100 + next()];
        let old = {
            let (a, b) = (claims::chunk(list[0].heart()), claims::chunk(p));
            (a[0] - b[0]).abs() <= 2 * CLAIM_RADIUS && (a[1] - b[1]).abs() <= 2 * CLAIM_RADIUS
        };
        assert_eq!(claims::founding(&list, 2, p, &r).is_err(), old, "{p:?}");
    }
}

#[test]
fn larger_other_radius_extends_the_refusal() {
    let r = Rules { min_colony_distance: 1, initial_colony_size: 1, ..Rules::default() };
    let mut big = claim_at(1, "A", [0, 64, 0]);
    // 5 chunks away: allowed with radius 4 (4 + 1 = 5 refuses at 5!), so use 6.
    assert!(check(&[big.clone()], 2, [16 * 6, 64, 0], &r).is_ok());
    big.radius = 8;
    assert!(check(&[big], 2, [16 * 6, 64, 0], &r).is_err());
}

#[test]
fn max_sites_comes_from_rules() {
    let list = vec![claim_at(1, "A", [0, 64, 0]), claim_at(1, "B", [2000, 64, 0])];
    let r = Rules { max_sites_per_owner: 2, ..Rules::default() };
    assert!(check(&list, 1, [4000, 64, 0], &r).is_err());
    assert!(check(&list, 3, [4000, 64, 0], &r).is_ok());
    let r = Rules { max_sites_per_owner: 3, ..Rules::default() };
    assert_eq!(claims::founding(&list, 1, [4000, 64, 0], &r), Ok(Founding::New));
}

#[test]
fn old_claims_without_radius_load_as_four() {
    let camp = Camp::new(1, "A", [0, 64, 0]);
    let mut json: serde_json::Value = serde_json::from_str(&super::camp::encode(&camp)).unwrap();
    json.as_object_mut().unwrap().remove("claim_radius");
    let old = super::camp::decode_all(&format!("[{json}]")).unwrap().remove(0);
    assert_eq!(Claim::of(&old).radius, 4);
}
