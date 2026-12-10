use super::modules::item_name;
use super::{Line, Pos};
use crate::line;
use std::collections::HashMap;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct OrderSupply {
    pub reserved: Vec<(Pos, String, u32)>,
    pub missing: Vec<(String, u32)>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct BuildSupply {
    by_order: HashMap<u32, OrderSupply>,
    totals: HashMap<(Pos, String), u32>,
}

impl BuildSupply {
    pub fn clear(&mut self) {
        self.by_order.clear();
        self.totals.clear();
    }

    pub fn set_order(&mut self, order_id: u32, reserved: Vec<(Pos, String, u32)>, missing: Vec<(String, u32)>) {
        self.release_order(order_id);
        for (pos, item, n) in &reserved {
            if *n > 0 {
                *self.totals.entry((*pos, item.clone())).or_default() += *n;
            }
        }
        if !reserved.is_empty() || !missing.is_empty() {
            self.by_order.insert(order_id, OrderSupply { reserved, missing });
        }
    }

    pub fn reserved_at(&self, pos: Pos, item: &str) -> u32 {
        self.totals.get(&(pos, item.to_owned())).copied().unwrap_or(0)
    }

    pub fn reserved_total(&self, item: &str) -> u32 {
        self.totals.iter().filter(|((_, reserved_item), _)| reserved_item == item).fold(0u32, |total, (_, count)| total.saturating_add(*count))
    }

    pub fn reserved_for_at(&self, order_id: u32, pos: Pos, item: &str) -> u32 {
        self.by_order
            .get(&order_id)
            .map_or(0, |s| s.reserved.iter().filter(|(p, k, _)| *p == pos && k == item).map(|(_, _, n)| *n).sum())
    }

    pub fn reserved_by_others(&self, order_id: u32, pos: Pos, item: &str) -> u32 {
        self.reserved_at(pos, item).saturating_sub(self.reserved_for_at(order_id, pos, item))
    }

    pub fn order_reserved(&self, order_id: u32, item: &str) -> u32 {
        self.by_order
            .get(&order_id)
            .map_or(0, |s| s.reserved.iter().filter(|(_, k, _)| k == item).map(|(_, _, n)| *n).sum())
    }

    pub fn order_missing(&self, order_id: u32) -> &[(String, u32)] {
        self.by_order.get(&order_id).map_or(&[], |s| s.missing.as_slice())
    }

    pub fn missing_items(&self) -> impl Iterator<Item = (&str, u32)> {
        self.by_order.values().flat_map(|order| order.missing.iter().map(|(item, count)| (item.as_str(), *count)))
    }

    /// Whether any order lacks logs or planks.
    pub fn missing_wood(&self) -> bool {
        self.by_order.values().any(|o| o.missing.iter().any(|(i, n)| *n > 0 && super::wood_permission::is_wood_item(i)))
    }

    pub fn is_waiting(&self, order_id: u32) -> bool {
        !self.order_missing(order_id).is_empty()
    }

    // Transfers up to `count` from order-level reservation at `(pos, item)` when a task takes over.
    pub fn consume(&mut self, order_id: u32, pos: Pos, item: &str, mut count: u32) -> u32 {
        let Some(entry) = self.by_order.get_mut(&order_id) else {
            return 0;
        };
        let mut taken = 0u32;
        for (p, k, n) in &mut entry.reserved {
            if count == 0 {
                break;
            }
            if *p == pos && k == item && *n > 0 {
                let d = (*n).min(count);
                *n -= d;
                count -= d;
                taken += d;
            }
        }
        if taken > 0 {
            entry.reserved.retain(|(_, _, n)| *n > 0);
            let empty = entry.reserved.is_empty() && entry.missing.is_empty();
            if empty {
                self.by_order.remove(&order_id);
            }
            self.dec_total(pos, item, taken);
        }
        taken
    }

    // Frees up to `count` reserved for `order_id` of `item` back to colony stock (used by B7 player contribution).
    pub fn release_material(&mut self, order_id: u32, item: &str, mut count: u32) -> u32 {
        let Some(entry) = self.by_order.get_mut(&order_id) else {
            return 0;
        };
        let mut freed = Vec::new();
        let mut total_freed = 0u32;
        for (p, k, n) in &mut entry.reserved {
            if count == 0 {
                break;
            }
            if k == item && *n > 0 {
                let d = (*n).min(count);
                *n -= d;
                count -= d;
                total_freed += d;
                freed.push((*p, d));
            }
        }
        if total_freed > 0 {
            entry.reserved.retain(|(_, _, n)| *n > 0);
        }
        if count > 0 {
            for (k, m) in &mut entry.missing {
                if count == 0 {
                    break;
                }
                if k == item && *m > 0 {
                    let d = (*m).min(count);
                    *m -= d;
                    count -= d;
                }
            }
            entry.missing.retain(|(_, m)| *m > 0);
        }
        let empty = entry.reserved.is_empty() && entry.missing.is_empty();
        if empty {
            self.by_order.remove(&order_id);
        }
        for (pos, d) in freed {
            self.dec_total(pos, item, d);
        }
        total_freed
    }

    pub fn release_order(&mut self, order_id: u32) {
        if let Some(old) = self.by_order.remove(&order_id) {
            for (pos, item, n) in old.reserved {
                self.dec_total(pos, &item, n);
            }
        }
    }

    fn dec_total(&mut self, pos: Pos, item: &str, n: u32) {
        let key = (pos, item.to_owned());
        if let Some(cur) = self.totals.get_mut(&key) {
            *cur = cur.saturating_sub(n);
            if *cur == 0 {
                self.totals.remove(&key);
            }
        }
    }
}

pub fn needs_line(missing: &[(String, u32)]) -> Option<Line> {
    let (item, n) = missing.first()?;
    if missing.len() > 1 {
        Some(line!(
            "ui.foundry_settlements.order_needs_more",
            "Needs %s %s, +%s more",
            *n,
            item_name(item),
            missing.len() - 1
        ))
    } else {
        Some(line!("screen.foundry_settlements.wo_needs", "Needs %s %s", *n, item_name(item)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn supply_tracks_reserves_consumes_and_releases_material() {
        let mut s = BuildSupply::default();
        let a = [1, 64, 0];
        let b = [2, 64, 0];
        s.set_order(1, vec![(a, "minecraft:oak_planks".into(), 4), (b, "minecraft:oak_planks".into(), 2)], vec![]);
        s.set_order(2, vec![(b, "minecraft:oak_planks".into(), 3)], vec![("minecraft:oak_planks".into(), 1)]);

        assert_eq!(s.reserved_at(a, "minecraft:oak_planks"), 4);
        assert_eq!(s.reserved_at(b, "minecraft:oak_planks"), 5);
        assert_eq!(s.reserved_by_others(1, b, "minecraft:oak_planks"), 3);
        assert_eq!(s.reserved_by_others(2, b, "minecraft:oak_planks"), 2);
        assert!(!s.is_waiting(1));
        assert!(s.is_waiting(2));

        assert_eq!(s.consume(1, a, "minecraft:oak_planks", 3), 3);
        assert_eq!(s.reserved_at(a, "minecraft:oak_planks"), 1);
        assert_eq!(s.order_reserved(1, "minecraft:oak_planks"), 3);

        assert_eq!(s.release_material(1, "minecraft:oak_planks", 2), 2);
        assert_eq!(s.reserved_at(a, "minecraft:oak_planks"), 0);
        assert_eq!(s.reserved_at(b, "minecraft:oak_planks"), 4);
        assert_eq!(s.order_reserved(1, "minecraft:oak_planks"), 1);

        s.release_order(1);
        assert_eq!(s.reserved_at(b, "minecraft:oak_planks"), 3);
        assert_eq!(s.order_reserved(1, "minecraft:oak_planks"), 0);
    }

    #[test]
    fn needs_line_formats_single_and_multiple_shortfalls() {
        assert_eq!(needs_line(&[]), None);
        let one = needs_line(&[("minecraft:oak_planks".into(), 6)]).unwrap();
        assert_eq!(one.to_english(), "Needs 6 oak planks");
        let two = needs_line(&[("minecraft:oak_planks".into(), 6), ("minecraft:cobblestone".into(), 2)]).unwrap();
        assert_eq!(two.to_english(), "Needs 6 oak planks, +1 more");
    }
}
