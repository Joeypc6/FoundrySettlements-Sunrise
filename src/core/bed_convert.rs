//! Old worlds: the vanilla beds of finished colony buildings become the mod's single bed.
use super::camp::{Camp, Colonist, TaskKind};
use super::jobs::Action;
use super::{BlockView, Pos, World, manhattan};

pub const MOD_BED: &str = "foundry_settlements:single_bed";

pub fn is_vanilla_bed(id: &str) -> bool {
    id.starts_with("minecraft:") && id.ends_with("_bed")
}

/// The bed the colonist's current sleep stage lies on.
pub(crate) fn sleep_bed(c: &Colonist) -> Option<Pos> {
    match c.task.as_ref()?.stages.front()?.action {
        Action::Sleep { bed } => Some(bed),
        _ => None,
    }
}

enum Outcome {
    /// Handled; the pair's head and foot when a bed was actually written.
    Done(Option<(Pos, Pos)>),
    Wait,
}

fn vanilla_at(w: &dyn World, p: Pos) -> Option<(String, String)> {
    if !w.block(p).id().is_some_and(is_vanilla_bed) { return None; }
    Some((w.property(p, "part")?, w.property(p, "facing")?))
}

fn convert_at(w: &mut dyn World, at: Pos, slept: &[Pos]) -> Outcome {
    match w.block(at) {
        BlockView::Unloaded => return Outcome::Wait,
        BlockView::Block { id, .. } if is_vanilla_bed(&id) => {}
        _ => return Outcome::Done(None),
    }
    let Some((part, facing)) = vanilla_at(w, at) else { return Outcome::Wait };
    let Some(step) = super::beds::head_pos([0, 0, 0], "foot", &facing) else { return Outcome::Wait };
    let sign = if part == "foot" { 1 } else { -1 };
    let other = [at[0] + sign * step[0], at[1], at[2] + sign * step[2]];
    let other_part = if part == "foot" { "head" } else { "foot" };
    if w.block(other) == BlockView::Unloaded {
        return Outcome::Wait;
    }
    if !vanilla_at(w, other).is_some_and(|(p, f)| p == other_part && f == facing) {
        return Outcome::Done(None);
    }
    let occupied = [at, other].iter().any(|p| slept.contains(p) || w.property(*p, "occupied").as_deref() == Some("true"));
    if occupied {
        return Outcome::Wait;
    }
    let originals: Vec<(Pos, String, Vec<(String, String)>)> = [at, other].iter().filter_map(|p| w.full_state(*p).map(|(id, props)| (*p, id, props))).collect();
    let halves = [(at, part.as_str()), (other, other_part)];
    let write = |w: &mut dyn World| halves.iter().all(|(p, part)| {
        let props = [("facing".to_owned(), facing.clone()), ("part".to_owned(), (*part).to_owned()), ("occupied".to_owned(), "false".to_owned())];
        w.restore_block(*p, MOD_BED, &props)
    });
    let whole = |w: &dyn World| halves.iter().all(|(p, part)| w.block(*p).id() == Some(MOD_BED) && w.property(*p, "part").as_deref() == Some(*part));
    if !(write(w) && (whole(w) || (write(w) && whole(w)))) {
        for (p, id, props) in &originals {
            w.restore_block(*p, id, props);
        }
        return Outcome::Wait;
    }
    Outcome::Done(Some(if part == "head" { (at, other) } else { (other, at) }))
}

impl Camp {
    /// A vanilla bed on claimed land is never anyone's home.
    pub(crate) fn barred_bed(&self, w: &dyn World, p: Pos) -> bool {
        w.block(p)
            .id()
            .is_some_and(|id| is_vanilla_bed(super::blueprint::acts_as(id)))
            && super::claims::Claim::of(self).holds(p)
    }

    /// Beds someone is asleep in right now, whether or not they own them.
    pub(crate) fn lain_beds(&self) -> impl Iterator<Item = Pos> + '_ {
        self.colonists.iter().filter(|c| c.asleep).filter_map(sleep_bed)
    }

    /// A building bed still to be converted keeps its owner until then.
    pub(crate) fn awaits_conversion(&self, p: Pos) -> bool {
        self.orders.iter().any(|o| {
            o.blueprint
                .parts
                .iter()
                .enumerate()
                .any(|(k, part)| is_vanilla_bed(&part.block) && manhattan(o.part_pos(k), p) <= 1)
        })
    }

    /// Turns the vanilla beds of colony buildings into mod beds (same place and facing, claims kept) and renames
    /// them in the saved blueprints; a bed that cannot be changed yet (unloaded, slept in) is tried again next time.
    pub fn convert_vanilla_beds(&mut self, w: &mut dyn World) -> u32 {
        let work: Vec<(usize, usize, Pos)> = self.orders.iter().enumerate()
            .flat_map(|(i, o)| o.blueprint.parts.iter().enumerate().filter(|(_, p)| is_vanilla_bed(&p.block)).map(move |(k, _)| (i, k, o.part_pos(k)))).collect();
        if work.is_empty() { return 0; }
        let mut slept: Vec<Pos> = Vec::new();
        for c in &self.colonists {
            let task_bed = c.task.as_ref().filter(|t| matches!(t.kind, TaskKind::Sleep)).and_then(|t| t.stages.front().map(|s| s.at));
            slept.extend(task_bed);
            if c.asleep { slept.extend(c.bed); }
        }
        let mut converted = 0;
        for (i, k, at) in work {
            let Outcome::Done(pair) = convert_at(w, at, &slept) else { continue };
            if let Some((head, foot)) = pair {
                converted += 1;
                self.keep_claim_on(head, foot);
            }
            let part = &mut self.orders[i].blueprint.parts[k];
            part.block = MOD_BED.to_owned();
            part.item = MOD_BED.to_owned();
        }
        converted
    }

    /// A claim on the foot of the converted bed moves to its head, the claim point of the mod bed.
    fn keep_claim_on(&mut self, head: Pos, foot: Pos) {
        let mut taken = self.colonists.iter().any(|c| c.bed == Some(head));
        for c in self.colonists.iter_mut().filter(|c| c.bed == Some(foot)) {
            c.bed = if taken { None } else { Some(head) };
            taken = true;
        }
    }
}
