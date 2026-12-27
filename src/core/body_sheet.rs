//! The body's lines on the body sheet's overview (BP1). RC4, C-downed and BP1-infection add their
//! own fns here, each with one call line in [`lines`].

use super::Line;
use super::body::{Body, BloodLoss, Damage, Flow, Injury, Kind, State};
use super::camp::{Camp, Colonist};
use super::operations::part_line;
use super::surgery::PartRef;
use crate::line;

/// One line of the body sheet's data: a part with where it hangs, its state and health. Unlike the
/// Operations page (limbs, senses, organs) the sheet lists every part, so fingers and toes are rows
/// under their hand or foot. The page that draws it is another lane's; this is the row model.
#[derive(Clone, Debug, PartialEq)]
pub struct SheetRow {
    pub part: PartRef,
    /// The hand or foot a finger or toe hangs off, the arm a hand hangs off ...
    pub parent: Option<PartRef>,
    /// How deep in the tree (0 for the head, torso, arms, legs).
    pub depth: u8,
    pub missing: bool,
    /// The prosthetic or bionic item standing in.
    pub fitted: Option<String>,
    /// Health share 0 to 1 (0 when missing).
    pub hp: f32,
    pub scar: f32,
}

impl SheetRow {
    /// "Left hand", "Left finger 3".
    pub fn label(&self) -> Line {
        match self.part.kind {
            Kind::Finger | Kind::Toe => line!("body.foundry_settlements.digit_n", "%s %s", part_line(self.part), (self.part.index + 1).to_string()),
            _ => part_line(self.part),
        }
    }
}

/// Every part of `body` as rows, each part followed by what hangs off it (hand, then its five fingers).
pub fn rows(body: &Body) -> Vec<SheetRow> {
    fn walk(body: &Body, i: usize, depth: u8, out: &mut Vec<SheetRow>) {
        let p = &body.parts[i];
        out.push(SheetRow {
            part: PartRef::of(body, i).expect("a part of the body"),
            parent: p.parent.and_then(|q| PartRef::of(body, q)),
            depth,
            missing: matches!(p.state, State::Missing),
            fitted: match &p.state {
                State::Fitted { item, .. } => Some(item.clone()),
                _ => None,
            },
            hp: if matches!(p.state, State::Missing) { 0.0 } else { body.eff_hp(i) },
            scar: if matches!(p.state, State::Natural) { p.scar } else { 0.0 },
        });
        for c in body.children(i) {
            walk(body, c, depth + 1, out);
        }
    }
    let mut out = Vec::new();
    for i in (0..body.parts.len()).filter(|&i| body.parts[i].parent.is_none()) {
        walk(body, i, 0, &mut out);
    }
    out
}

/// The blood-loss stage by name.
pub fn stage_line(stage: Option<BloodLoss>) -> Line {
    match stage {
        None => line!("screen.foundry_settlements.blood_loss_none", "None"),
        Some(BloodLoss::Minor) => line!("screen.foundry_settlements.blood_loss_minor", "Minor"),
        Some(BloodLoss::Moderate) => line!("screen.foundry_settlements.blood_loss_moderate", "Moderate"),
        Some(BloodLoss::Severe) => line!("screen.foundry_settlements.blood_loss_severe", "Severe"),
        Some(BloodLoss::Extreme) => line!("screen.foundry_settlements.blood_loss_extreme", "Extreme"),
    }
}

/// The whole body's bleeding, as the share of its blood lost a day at the present rate.
pub fn bleeding_line(body: &Body) -> Line {
    let rate = body.bleed_rate();
    if rate <= 0.0 {
        return line!("screen.foundry_settlements.bleeding_none", "None");
    }
    line!("screen.foundry_settlements.bleeding_rate", "%s%% a day", format!("{:.0}", (rate * 24.0 * 100.0).max(1.0)))
}

/// The name of a damage type, without a degree.
pub(crate) fn damage_line(kind: Damage) -> Line {
    match kind {
        Damage::Burn => line!("screen.foundry_settlements.damage_burn", "burn"),
        _ => wound_kind(&Injury::new(kind, 0.0, 0.0)),
    }
}

fn wound_kind(i: &Injury) -> Line {
    if i.stump_of.is_some() {
        return line!("screen.foundry_settlements.wound_stump", "stump");
    }
    match i.kind {
        Damage::Cut => line!("screen.foundry_settlements.wound_cut", "cut"),
        Damage::Stab => line!("screen.foundry_settlements.wound_stab", "stab"),
        Damage::Bullet => line!("screen.foundry_settlements.wound_bullet", "gunshot"),
        Damage::Blunt => line!("screen.foundry_settlements.wound_blunt", "bruise"),
        Damage::Burn => match super::burns::BurnDegree::of_severity(i.hp) {
            super::burns::BurnDegree::Minor => line!("screen.foundry_settlements.wound_burn_minor", "minor burn"),
            super::burns::BurnDegree::Moderate => line!("screen.foundry_settlements.wound_burn_moderate", "moderate burn"),
            super::burns::BurnDegree::Severe => line!("screen.foundry_settlements.wound_burn_severe", "severe burn"),
        },
        Damage::Bite => line!("screen.foundry_settlements.wound_bite", "bite"),
        Damage::Scratch => line!("screen.foundry_settlements.wound_scratch", "scratch"),
        Damage::Frostbite => line!("screen.foundry_settlements.wound_frostbite", "frostbite"),
        Damage::Bomb => line!("screen.foundry_settlements.wound_bomb", "blast wound"),
        Damage::Electric => line!("screen.foundry_settlements.wound_electric", "electric burn"),
    }
}

fn flow_line(flow: Flow) -> Line {
    match flow {
        Flow::Bleeding => line!("screen.foundry_settlements.flow_bleeding", "Bleeding"),
        Flow::Clotting => line!("screen.foundry_settlements.flow_clotting", "Clotting"),
        Flow::Clotted => line!("screen.foundry_settlements.flow_clotted", "Clotted"),
        Flow::Bandaged => line!("screen.foundry_settlements.flow_bandaged", "Bandaged"),
        Flow::Tended => line!("screen.foundry_settlements.flow_tended", "Tended"),
        Flow::Dry => line!("screen.foundry_settlements.flow_dry", "No blood"),
    }
}

/// Every wound: "Left arm: cut", what its blood is doing, and that as a word.
pub fn wounds(body: &Body) -> Vec<(Line, Flow, Line)> {
    wounds_detailed(body).into_iter().map(|(n, f, s, _)| (n, f, s)).collect()
}

pub fn wounds_detailed(body: &Body) -> Vec<(Line, Flow, Line, Option<Line>)> {
    rows(body)
        .iter()
        .filter_map(|r| r.part.resolve(body).map(|i| (r, i)))
        .flat_map(|(r, i)| body.parts[i].injuries.iter().map(move |w| (r, w)))
        .map(|(r, w)| {
            let part = w.stump_of.and_then(|lost| PartRef::of(body, lost)).map_or_else(|| r.label(), |part| SheetRow { part, ..r.clone() }.label());
            let kind = w.stump_of.and_then(|lost| body.parts.get(lost).map(|p| p.kind)).unwrap_or(r.part.kind);
            let name = if w.cracked {
                line!("screen.foundry_settlements.wound_cracked", "%s: %s, cracked", part, wound_kind(w))
            } else {
                line!("screen.foundry_settlements.wound_name", "%s: %s", part, wound_kind(w))
            };
            (name, w.flow(), flow_line(w.flow()), part_affects(kind))
        })
        .collect()
}

pub fn part_affects(kind: Kind) -> Option<Line> {
    Some(match kind {
        Kind::Brain => line!("ui.foundry_settlements.cap_consciousness", "Consciousness"),
        Kind::Heart => line!("ui.foundry_settlements.cap_blood_pumping", "Blood pumping"),
        Kind::Lung => line!("ui.foundry_settlements.cap_breathing", "Breathing"),
        Kind::Liver | Kind::Kidney => line!("ui.foundry_settlements.cap_filtration", "Blood filtration"),
        Kind::Eye => line!("ui.foundry_settlements.cap_sight", "Sight"),
        Kind::Ear => line!("ui.foundry_settlements.cap_hearing", "Hearing"),
        Kind::Leg | Kind::Foot | Kind::Toe | Kind::Spine => line!("ui.foundry_settlements.cap_moving", "Moving"),
        Kind::Arm | Kind::Hand | Kind::Finger => line!("ui.foundry_settlements.cap_manipulation", "Manipulation"),
        _ => return None,
    })
}

pub fn pain_level_line(body: &Body) -> Line {
    let pain = body.pain();
    if pain <= 0.0 {
        return line!("screen.foundry_settlements.pain_none", "None");
    }
    line!(
        "screen.foundry_settlements.pain_affects",
        "%s%% (%s)",
        format!("{:.0}", (pain * 100.0).max(1.0)),
        line!("ui.foundry_settlements.cap_consciousness", "Consciousness")
    )
}

pub fn illnesses(camp: &Camp, c: &Colonist) -> Vec<(Line, Line)> {
    let mut out = Vec::new();
    let now = camp.rt.last_tick.unwrap_or(0);
    for l in downed_lines(camp, c) {
        out.push((l, line!("ui.foundry_settlements.affects_incapacitated", "Incapacitated")));
    }
    for r in rows(&c.body) {
        let Some(i) = r.part.resolve(&c.body) else { continue };
        for w in &c.body.parts[i].injuries {
            let Some(f) = w.infection else { continue };
            let pct = format!("{:.0}", f.severity.clamp(0.0, 1.0) * 100.0);
            let label = if f.tended_left > 0.0 {
                line!("screen.foundry_settlements.part_infection_tended", "%s infection: %s%% (tended)", r.label(), pct)
            } else {
                line!("screen.foundry_settlements.part_infection", "%s infection: %s%%", r.label(), pct)
            };
            out.push((label, line!("ui.foundry_settlements.affects_pain_cons", "Pain, Consciousness")));
        }
    }
    if let Some(l) = disease_line(c) {
        out.push((l, line!("ui.foundry_settlements.affects_exposure", "Consciousness, Moving, Manipulation")));
    }
    out.extend(c.body.conditions.iter().map(|x| (x.sheet_line(), x.kind.affects())));
    if let Some(stage) = c.poison.as_ref().and_then(|p| super::poison::stage(p, now)) {
        out.push((
            line!("screen.foundry_settlements.food_poisoning", "Food poisoning (%s)", stage.line()),
            line!("ui.foundry_settlements.affects_move_work", "Moving, Manipulation"),
        ));
    }
    for l in super::exposure::lines(c) {
        if !matches!(l.key, "screen.foundry_settlements.temp_line" | "screen.foundry_settlements.comfort_line") {
            out.push((l, line!("ui.foundry_settlements.affects_exposure", "Consciousness, Moving, Manipulation")));
        }
    }
    for l in revival_lines(c) {
        out.push((l, line!("ui.foundry_settlements.affects_exposure", "Consciousness, Moving, Manipulation")));
    }
    if c.sick && out.is_empty() {
        out.push((
            line!("ui.foundry_settlements.illness_sick", "Sick"),
            line!("ui.foundry_settlements.affects_move_work", "Moving, Manipulation"),
        ));
    }
    out
}

/// Pain and consciousness; nothing while the body is unhurt.
pub fn lines(camp: &Camp, c: &Colonist) -> Vec<Line> {
    let mut out = pain_lines(c);
    out.extend(wound_lines(camp, c));
    out.extend(revival_lines(c));
    out.extend(disease_line(c));
    out.extend(c.body.conditions.iter().map(|x| x.sheet_line()));
    out.extend(downed_lines(camp, c));
    out.extend(hand_limit_line(camp, c));
    out
}

pub fn hand_limit_line(camp: &Camp, c: &Colonist) -> Option<Line> {
    let hands = super::hand_use::working_hands(&c.body, super::hand_use::threshold(&camp.rt.rules));
    match (hands.left, hands.right) {
        (true, true) => None,
        (false, false) => Some(line!("ui.foundry_settlements.hands_none", "No working hand: can't use tools or weapons")),
        _ => Some(line!("ui.foundry_settlements.hands_one", "Can't use a bow or shield: needs two hands")),
    }
}

fn disease_line(c: &Colonist) -> Option<Line> {
    let d = c.body.disease?;
    let severity = format!("{:.0}", d.severity.clamp(0.0, 1.0) * 100.0);
    let immunity = format!("{:.0}", d.immunity.clamp(0.0, 1.0) * 100.0);
    Some(if d.tended_left > 0.0 {
        line!("screen.foundry_settlements.disease_line_tended", "%s: %s%%, immunity %s%% (tended)", d.kind.line(), severity, immunity)
    } else {
        line!("screen.foundry_settlements.disease_line", "%s: %s%%, immunity %s%%", d.kind.line(), severity, immunity)
    })
}

/// Revival sickness and decay side effects, with severity percentages.
pub fn revival_lines(c: &Colonist) -> Vec<Line> {
    let mut out = Vec::new();
    if let Some(sick) = c.body.revival_sickness {
        let pct = format!("{:.0}", sick.severity() * 100.0);
        out.push(line!("screen.foundry_settlements.revival_sickness_line", "Revival sickness: %s%%", pct));
    }
    for eff in &c.body.revival_effects {
        out.push(eff.kind.sheet_line(eff.severity));
    }
    out
}

/// C-downed-colonists: "Downed: consciousness N% (blood N%)" or "Downed: cannot walk"; nothing when up.
pub fn downed_lines(camp: &Camp, c: &Colonist) -> Vec<Line> {
    use super::downed::{status_with, Why};
    if !camp.colonist_downed(c.id) {
        return Vec::new();
    }
    let st = status_with(&c.body, true);
    if st.is && st.why == Why::Legs {
        return vec![line!("screen.foundry_settlements.downed_legs", "Downed: cannot walk")];
    }
    let cons = c.body.capacities().consciousness.min(1.0);
    vec![line!(
        "screen.foundry_settlements.downed_line",
        "Downed: consciousness %s%% (blood %s%%)",
        format!("{:.0}", cons * 100.0),
        format!("{:.0}", c.body.blood.clamp(0.0, 1.0) * 100.0)
    )]
}

/// RC4 + MED: "Untended wounds: N" and the medicine the doctor would use under the colonist's policy.
pub fn wound_lines(camp: &Camp, c: &Colonist) -> Vec<Line> {
    use super::body::Medicine;
    use super::medical_policy::MedicinePolicy;
    let untended = c.body.untended_wounds();
    if c.body.is_unhurt() {
        return Vec::new();
    }
    if untended == 0 {
        let mut out = vec![line!("screen.foundry_settlements.untended_line", "Untended wounds: %s", "0")];
        out.extend(infection_lines(c));
        return out;
    }
    let policy = camp.medicine_policy_of(c);
    let grade = if policy == MedicinePolicy::NoCare {
        MedicinePolicy::NoCare.label()
    } else {
        match super::work::choose_medicine_for(&c.body, policy, &|_| 1).map_or(Medicine::None, |p| p.medicine) {
            Medicine::None => line!("screen.foundry_settlements.medicine_none", "none"),
            Medicine::Herbal => line!("screen.foundry_settlements.medicine_herbal", "herbal"),
            Medicine::Medicine => line!("screen.foundry_settlements.medicine_medicine", "medicine"),
            Medicine::Advanced => line!("screen.foundry_settlements.medicine_advanced", "advanced"),
        }
    };
    let mut out = vec![
        line!("screen.foundry_settlements.untended_line", "Untended wounds: %s", untended.to_string()),
        line!("screen.foundry_settlements.medicine_line", "Medicine: %s", grade),
    ];
    out.extend(infection_lines(c));
    out
}

/// BP1-infection: "Infection: 34%" (the worst one), "(tended)" while a tending holds. Nothing without one.
pub fn infection_lines(c: &Colonist) -> Vec<Line> {
    let worst = c.body.parts.iter().flat_map(|p| p.injuries.iter()).filter_map(|i| i.infection).max_by(|a, b| a.severity.total_cmp(&b.severity));
    let Some(f) = worst else { return Vec::new() };
    let pct = format!("{:.0}", f.severity.clamp(0.0, 1.0) * 100.0);
    if f.tended_left > 0.0 {
        vec![line!("screen.foundry_settlements.infection_tended_line", "Infection: %s%% (tended)", pct)]
    } else {
        vec![line!("screen.foundry_settlements.infection_line", "Infection: %s%%", pct)]
    }
}

/// "Pain N%" and "Consciousness N%", shown only when there is something to read.
pub fn pain_lines(c: &Colonist) -> Vec<Line> {
    let pain = c.body.pain();
    let caps = c.body.capacities();
    let mut out = Vec::new();
    if pain > 0.0 {
        out.push(line!("screen.foundry_settlements.pain_line", "Pain %s%%", format!("{:.0}", pain * 100.0)));
    }
    if caps.consciousness < 0.995 {
        out.push(line!("screen.foundry_settlements.consciousness_line", "Consciousness %s%%", format!("{:.0}", caps.consciousness.min(1.0) * 100.0)));
    }
    out
}
