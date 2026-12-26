use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, LazyLock, RwLock};
use super::camp::{Camp, Colonist};
use super::hall::Txt;
use crate::line;

static DATA: LazyLock<RwLock<Arc<Vec<Title>>>> = LazyLock::new(|| RwLock::new(Arc::new(built_in_titles())));

/// The loaded title table (the built-in one until a reload replaces it).
pub fn data() -> Arc<Vec<Title>> {
    Arc::clone(&DATA.read().unwrap_or_else(|e| e.into_inner()))
}

pub fn set_data(titles: Vec<Title>) {
    *DATA.write().unwrap_or_else(|e| e.into_inner()) = Arc::new(titles);
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct TitleProgress {
    pub counters: BTreeMap<String, u64>,
    pub last_action_day: BTreeMap<String, u64>,
    pub survival_ticks: u32,
    /// Ids already announced; `None` in a save from before announcements, so held titles stay quiet.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub announced: Option<BTreeSet<String>>,
}

impl TitleProgress {
    pub fn survive_tick(&mut self, day: u64) {
        self.survival_ticks = self.survival_ticks.saturating_add(1);
        if self.survival_ticks >= 24_000 {
            self.survival_ticks = 0;
            self.record("days_survived", 1, day);
        }
    }

    /// Titles earned for the first time; the first look only notes what is already held.
    pub fn announce<'a>(&mut self, titles: &'a [Title], day: u64) -> Vec<&'a Title> {
        let earned = earned_titles(titles, self, day);
        let first = self.announced.is_none();
        let seen = self.announced.get_or_insert_with(BTreeSet::new);
        let new = earned.into_iter().filter(|t| seen.insert(t.id.clone())).collect();
        if first { Vec::new() } else { new }
    }

    pub fn record(&mut self, counter: &str, amount: u64, day: u64) {
        let value = self.counters.entry(counter.to_owned()).or_default();
        *value = value.saturating_add(amount);
        if amount > 0 {
            let last = self.last_action_day.entry(counter.to_owned()).or_default();
            *last = (*last).max(day);
        }
    }
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Title {
    pub id: String,
    pub lang_key: String,
    pub priority: i32,
    pub condition: Threshold,
    #[serde(default)]
    pub lose: Option<Inactivity>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Threshold {
    pub counter: String,
    pub at_least: u64,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Inactivity {
    pub counter: String,
    pub days: u64,
}

pub fn parse_titles(json: &str) -> Result<Vec<Title>, String> {
    let titles: Vec<Title> = serde_json::from_str(json).map_err(|e| e.to_string())?;
    let mut ids = BTreeSet::new();
    for title in &titles {
        if title.id.trim().is_empty() || title.lang_key.trim().is_empty()
            || title.condition.counter.trim().is_empty() || title.condition.at_least == 0
            || title.lose.as_ref().is_some_and(|loss| loss.counter.trim().is_empty() || loss.days == 0)
        {
            return Err(format!("invalid title: {}", title.id));
        }
        if !ids.insert(&title.id) {
            return Err(format!("duplicate title: {}", title.id));
        }
    }
    Ok(titles)
}

pub fn built_in_titles() -> Vec<Title> {
    parse_titles(include_str!("../../data/foundry_settlements/titles/titles.json"))
        .expect("built-in titles must be valid")
}

pub fn earned_titles<'a>(titles: &'a [Title], progress: &TitleProgress, day: u64) -> Vec<&'a Title> {
    let mut earned: Vec<_> = titles.iter().filter(|title| {
        let earned = progress.counters.get(&title.condition.counter).copied().unwrap_or(0)
            >= title.condition.at_least;
        let lost = title.lose.as_ref().is_some_and(|loss| {
            progress.last_action_day.get(&loss.counter)
                .map_or(true, |last| day.saturating_sub(*last) >= loss.days)
        });
        earned && !lost
    }).collect();
    earned.sort_by(|a, b| b.priority.cmp(&a.priority).then_with(|| a.id.cmp(&b.id)));
    earned
}

impl Camp {
    /// The one name the nameplate, Jade, colonist window and rosters show: the name and the top title.
    pub fn shown_name(&self, c: &Colonist) -> Txt {
        let Some(title) = self.shown_title(c) else { return Txt::lit(c.name.clone()) };
        let mut shown = Txt::from(line!("message.foundry_settlements.titled_name", "%s %s", &c.name, ""));
        shown.args[1] = title;
        shown
    }

    /// The title shown with the colonist's name.
    pub fn shown_title(&self, c: &Colonist) -> Option<Txt> {
        let titles = data();
        let day = self.rt.last_tick.unwrap_or(0) / 24_000;
        let title = earned_titles(&titles, &c.title_progress, day).first().copied()?;
        Some(Txt { key: title.lang_key.clone(), en: title.id.clone(), args: Vec::new() })
    }

    /// Newly earned titles as (colonist name, title).
    pub fn new_titles<'a>(&mut self, titles: &'a [Title], day: u64) -> Vec<(String, &'a Title)> {
        let mut out = Vec::new();
        for c in &mut self.colonists {
            out.extend(c.title_progress.announce(titles, day).into_iter().map(|t| (c.name.clone(), t)));
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn built_in_table_is_valid_and_has_ten_distinct_titles() {
        let titles = built_in_titles();
        assert_eq!(titles.len(), 10);
    }

    #[test]
    fn threshold_priority_ties_and_loss_are_deterministic() {
        let titles = parse_titles(r#"[
            {"id":"z","lang_key":"z","priority":5,"condition":{"counter":"work","at_least":2}},
            {"id":"a","lang_key":"a","priority":5,"condition":{"counter":"work","at_least":2},"lose":{"counter":"work","days":3}},
            {"id":"top","lang_key":"top","priority":10,"condition":{"counter":"other","at_least":1}}
        ]"#).unwrap();
        let mut progress = TitleProgress::default();
        progress.record("work", 1, 2);
        assert!(earned_titles(&titles, &progress, 2).is_empty());
        progress.record("work", 1, 3);
        assert_eq!(earned_titles(&titles, &progress, 3).iter().map(|t| t.id.as_str()).collect::<Vec<_>>(), ["a", "z"]);
        progress.record("other", 1, 3);
        assert_eq!(earned_titles(&titles, &progress, 6).iter().map(|t| t.id.as_str()).collect::<Vec<_>>(), ["top", "z"]);
        progress.record("work", 1, 6);
        assert_eq!(earned_titles(&titles, &progress, 6)[1].id, "a");
    }

    #[test]
    fn titles_are_announced_once_also_across_save_and_reload() {
        let titles = built_in_titles();
        let mut progress = TitleProgress::default();
        assert!(progress.announce(&titles, 0).is_empty());
        progress.record("patients_treated", 20, 1);
        assert_eq!(progress.announce(&titles, 1).iter().map(|t| t.id.as_str()).collect::<Vec<_>>(), ["doctor"]);
        assert!(progress.announce(&titles, 1).is_empty());
        let mut loaded: TitleProgress = serde_json::from_str(&serde_json::to_string(&progress).unwrap()).unwrap();
        assert!(loaded.announce(&titles, 1).is_empty());
        loaded.record("raiders_downed", 20, 2);
        assert_eq!(loaded.announce(&titles, 2).iter().map(|t| t.id.as_str()).collect::<Vec<_>>(), ["fighter"]);
    }

    #[test]
    fn a_save_with_titles_already_earned_stays_quiet() {
        let titles = built_in_titles();
        let mut old: TitleProgress = serde_json::from_str(r#"{"counters":{"patients_treated":25}}"#).unwrap();
        assert!(old.announce(&titles, 5).is_empty());
        old.record("raiders_downed", 20, 5);
        assert_eq!(old.announce(&titles, 5).iter().map(|t| t.id.as_str()).collect::<Vec<_>>(), ["fighter"]);
    }

    #[test]
    fn progress_round_trips_and_defaults_old_fields() {
        let mut progress: TitleProgress = serde_json::from_str("{}").unwrap();
        assert_eq!(progress, TitleProgress::default());
        progress.record("work", 2, 4);
        progress.record("work", 3, 2);
        let loaded: TitleProgress = serde_json::from_str(&serde_json::to_string(&progress).unwrap()).unwrap();
        assert_eq!(loaded, progress);
        assert_eq!(loaded.counters["work"], 5);
        assert_eq!(loaded.last_action_day["work"], 4);
    }

    #[test]
    fn built_in_title_keys_exist_in_both_languages() {
        let en: serde_json::Value = serde_json::from_str(include_str!("../../assets/foundry_settlements/lang/en_us.json")).unwrap();
        let de: serde_json::Value = serde_json::from_str(include_str!("../../assets/foundry_settlements/lang/de_de.json")).unwrap();
        for title in built_in_titles() {
            assert!(en.get(&title.lang_key).and_then(|v| v.as_str()).is_some());
            assert!(de.get(&title.lang_key).and_then(|v| v.as_str()).is_some());
        }
    }
    #[test]
    fn built_in_titles_are_the_ten_named_titles_with_thresholds() {
        let titles = built_in_titles();
        let mut ids: Vec<_> = titles.iter().map(|t| t.id.as_str()).collect();
        ids.sort_unstable();
        assert_eq!(ids, ["builder", "cook", "doctor", "farmer", "fighter", "hunter", "survivor", "tamer", "trader", "warden"]);
        let thresholds: Vec<_> = titles.iter().map(|t| (t.id.as_str(), t.condition.counter.as_str(), t.condition.at_least)).collect();
        for (id, counter, at_least) in [
            ("doctor", "patients_treated", 20),
            ("fighter", "raiders_downed", 20),
            ("builder", "blocks_built", 100),
            ("cook", "meals_cooked", 50),
            ("farmer", "crops_harvested", 100),
            ("hunter", "animals_hunted", 30),
            ("tamer", "animals_tamed", 10),
            ("trader", "trades_made", 25),
            ("warden", "prisoners_recruited", 10),
            ("survivor", "days_survived", 30),
        ] {
            assert!(thresholds.contains(&(id, counter, at_least)), "{id} threshold");
        }
    }
    #[test]
    fn survivor_title_requires_thirty_completed_days() {
        let titles = built_in_titles();
        let mut progress = TitleProgress::default();
        progress.record("days_survived", 29, 29);
        progress.survival_ticks = 23_999;
        assert!(!earned_titles(&titles, &progress, 29).iter().any(|t| t.id == "survivor"));
        progress.survive_tick(30);
        assert!(earned_titles(&titles, &progress, 30).iter().any(|t| t.id == "survivor"));
    }
    #[test]
    fn rejects_invalid_or_duplicate_definitions() {
        let entry = r#"{"id":"a","lang_key":"key","priority":1,"condition":{"counter":"x","at_least":1}}"#;
        assert!(parse_titles(&format!("[{entry},{entry}]")).is_err());
        assert!(parse_titles(&format!("[{}]", entry.replace("\"at_least\":1", "\"at_least\":0"))).is_err());
        assert!(parse_titles(&format!("[{}]", entry.replace("\"counter\":\"x\"", "\"counter\":\"\""))).is_err());
    }
}
