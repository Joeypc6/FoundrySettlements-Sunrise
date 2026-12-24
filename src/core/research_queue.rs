//! RES3: the research queue, saved in the camp's research state.

use super::camp::Camp;
use super::research_text;
use super::research_tree as rt;
use super::{Line, World};
use crate::line;

pub const MAX_QUEUE: usize = 32;

fn prerequisites(node: &rt::TreeNode) -> impl Iterator<Item = &str> {
    node.parent
        .iter()
        .chain(&node.research_reqs)
        .map(String::as_str)
}

fn missing(camp: &Camp, node: &'static rt::TreeNode, order: &mut Vec<&'static str>) {
    let id = node.id.as_str();
    let r = &camp.research;
    if r.done.contains(id)
        || order.contains(&id)
        || r.queue.iter().any(|q| q == id)
        || r.active.iter().any(|a| a.id == id)
    {
        return;
    }
    for p in prerequisites(node).filter_map(|p| rt::tree().node(p)) {
        missing(camp, p, order);
    }
    order.push(id);
}

/// Queues a topic behind every missing topic before it.
pub fn add(camp: &mut Camp, id: &str) -> Result<(), Line> {
    let node = rt::find(id)
        .ok_or_else(|| line!("message.foundry_settlements.no_topic", "No such topic."))?;
    if camp.research.done.contains(&node.id) {
        return Err(line!(
            "screen.foundry_settlements.research_is_done",
            "Researched"
        ));
    }
    if camp.research.active.iter().any(|a| a.id == node.id) {
        return Err(line!("error.foundry_settlements.research_running", "%s is already being researched", research_text::node(node)));
    }
    if rt::hidden(camp, node) {
        return Err(line!("error.foundry_settlements.research_needs_ae2", "Needs the AE2 mod"));
    }
    let mut order = Vec::new();
    missing(camp, node, &mut order);
    if camp.research.queue.len() + order.len() > MAX_QUEUE {
        return Err(line!(
            "error.foundry_settlements.research_queue_full",
            "The research queue is full"
        ));
    }
    camp.research
        .queue
        .extend(order.into_iter().map(str::to_owned));
    Ok(())
}

/// Takes a topic out, with every queued topic that needed it.
pub fn remove(camp: &mut Camp, id: &str) {
    let mut removed = vec![id.to_owned()];
    camp.research.queue.retain(|queued| {
        let gone = queued == id
            || rt::tree()
                .node(queued)
                .is_some_and(|n| prerequisites(n).any(|p| removed.iter().any(|r| r == p)));
        if gone {
            removed.push(queued.clone());
        }
        !gone
    });
}

/// Starts the first queued topic when nothing is being researched; one that can't start yet waits.
pub fn run(camp: &mut Camp, w: &mut dyn World, now: u64) {
    camp.research.queue_wait = None;
    loop {
        let r = &mut camp.research;
        r.queue.retain(|id| {
            rt::tree().node(id).is_some()
                && !r.done.contains(id)
                && !r.active.iter().any(|a| &a.id == id)
        });
        if !r.active.is_empty() {
            return;
        }
        let Some(id) = r.queue.first().cloned() else {
            return;
        };
        if let Err(why) = rt::start(camp, w, &id, now) {
            camp.research.queue_wait = Some(why);
            return;
        }
    }
}
