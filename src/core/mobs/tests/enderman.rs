use crate::core::mobs::enderman::blocks_claim_pickup;

#[test]
fn claim_blocks_enderman_pickup_only() {
    assert!(blocks_claim_pickup("minecraft:enderman", true, false, true));
    assert!(!blocks_claim_pickup("minecraft:enderman", false, false, true));
    assert!(!blocks_claim_pickup("minecraft:enderman", true, true, false));
    assert!(!blocks_claim_pickup("minecraft:zombie", true, false, true));
}
