use super::camp::Camp;
use super::{Line, World};

pub fn pass(_camp: &mut Camp, _w: &mut dyn World, _now: u64) {}

pub fn queue_pay(camp: &mut Camp, record_id: u32, player: u128) -> Result<(), Line> {
    camp.rt.captivity.pay_queue.push((record_id, player));
    Ok(())
}
