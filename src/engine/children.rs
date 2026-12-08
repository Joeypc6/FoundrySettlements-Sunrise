//! KIDNAP K4: child entity scale synchronization (`minecraft:scale` attribute: 0.5 for children,
//! 1.0 for adults). Cached per entity UUID so unchanged scales cost no host call; `set_attribute_base`
//! fires no hooks and is safe under `with_state`.

use mod_api::{LivingRef, ServerHost};
use std::collections::HashMap;
use std::sync::Mutex;

pub const CHILD_SCALE: f64 = 0.5;
pub const ADULT_SCALE: f64 = 1.0;
const SCALE_ATTR: &str = "minecraft:scale";

static LAST_SCALE: Mutex<Option<HashMap<u128, bool>>> = Mutex::new(None);

pub(crate) fn apply_child_scale(
    cache: &mut HashMap<u128, bool>,
    uuid: u128,
    child: bool,
    live: Option<f64>,
    write: impl FnOnce(f64) -> bool,
) -> bool {
    let want = if child { CHILD_SCALE } else { ADULT_SCALE };
    let already_live = live.is_some_and(|v| (v - want).abs() < 0.01);
    if cache.get(&uuid) == Some(&child) && (live.is_none() || already_live) {
        return true;
    }
    if already_live {
        cache.insert(uuid, child);
        return true;
    }
    let ok = write(want);
    if ok {
        cache.insert(uuid, child);
    }
    ok
}

/// Applies the child (0.5) or adult (1.0) scale to a loaded colonist entity.
pub fn sync_scale(host: &mut dyn ServerHost, living: LivingRef, uuid: u128, child: bool) -> bool {
    let Ok(mut guard) = LAST_SCALE.lock() else { return false };
    let cache = guard.get_or_insert_with(HashMap::new);
    let live = living.attribute_base(&*host, SCALE_ATTR);
    apply_child_scale(cache, uuid, child, live, |want| living.set_attribute_base(host, SCALE_ATTR, want))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn child_scale_caches_and_transitions_cleanly() {
        let mut cache = HashMap::new();
        let mut writes = Vec::new();
        assert!(apply_child_scale(&mut cache, 1, true, Some(1.0), |v| {
            writes.push(v);
            true
        }));
        assert_eq!(writes, vec![CHILD_SCALE]);

        // Unchanged cached value with matching live attribute skips host write.
        assert!(apply_child_scale(&mut cache, 1, true, Some(CHILD_SCALE), |v| {
            writes.push(v);
            true
        }));
        assert_eq!(writes, vec![CHILD_SCALE]);

        // Growing up writes adult scale once.
        assert!(apply_child_scale(&mut cache, 1, false, Some(CHILD_SCALE), |v| {
            writes.push(v);
            true
        }));
        assert_eq!(writes, vec![CHILD_SCALE, ADULT_SCALE]);
    }
}
