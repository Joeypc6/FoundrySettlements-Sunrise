use super::camp::Camp;
use super::kidnap;
use super::people::Memorial;
use super::ColonistId;

const TAKEN_KEYS: [&str; 5] = ["kidnapped_colonist", "kidnapped_friend", "kidnapped_family", "kidnapped_lover", "my_rival_lost"];

pub fn on_taken(camp: &mut Camp, taken: ColonistId, now: u64) {
    kidnap::on_taken(camp, taken, now);
}

pub fn refresh_held(camp: &mut Camp, now: u64) {
    kidnap::refresh_thoughts(camp, now);
}

pub fn on_home(camp: &mut Camp, id: ColonistId, now: u64, _from_outpost: bool) {
    kidnap::on_home(camp, id, now);
}

pub fn on_learned_death(camp: &mut Camp, record_id: u32, name: &str, now: u64) {
    let source = Some(record_id);
    for c in &mut camp.colonists {
        c.thoughts.list.retain(|t| !(t.source == source && TAKEN_KEYS.contains(&t.key.as_str())));
    }
    let (level, profession, remembered, apparel) = camp
        .kidnapped
        .iter()
        .find(|r| r.info.record_id == record_id)
        .map(|r| {
            let mem = r.colonist.memory.recent.iter().rev().take(5).map(|e| e.kind.describe().to_english()).collect();
            (r.colonist.level(), r.colonist.hired, mem, r.colonist.apparel.clone())
        })
        .unwrap_or_else(|| (0, None, Vec::new(), Default::default()));
    camp.memorials.push(Memorial {
        name: name.to_owned(),
        died: now,
        at: camp.hall.unwrap_or(camp.center),
        cause: "died in captivity".to_owned(),
        level,
        profession,
        remembered,
        apparel,
        buried: None,
    });
    super::kinship::on_death(camp, ColonistId(record_id));
}

pub fn on_learned_turned(camp: &mut Camp, record_id: u32, _now: u64) {
    let source = Some(record_id);
    for c in &mut camp.colonists {
        c.thoughts.list.retain(|t| !(t.source == source && TAKEN_KEYS.contains(&t.key.as_str())));
    }
}

pub fn clear_turned(_camp: &mut Camp, _record_id: u32) {}
