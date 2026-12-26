//! The colony's Power tab (#148): what each tier makes and uses, what is stored, and what is wrong.

use super::paper::{Pill, Rows, Tile, Tone};
use super::registry::{Group, TabDef, Window};
use super::view::Txt;
use crate::core::hall::{self, PowerView};
use crate::core::power::VoltageTier;
use crate::core::screens::Click;

/// Made, used and stored power as cards.
pub(super) fn overview(b: &mut Rows, p: &PowerView) {
    let share = |n: u64, of: u64| (n * 100).checked_div(of).unwrap_or(0).min(100) as u8;
    let card = |icon: &str, key: &str, value: String| Tile::new(icon, Txt::key(&format!("ui.foundry_settlements.{key}")), Txt::lit(value));
    let short = p.demand_eu > p.generation_eu;
    let used = card("minecraft:redstone_lamp", "power_used", format!("{} EU/t", p.demand_eu)).bar(if p.generation_eu == 0 && p.demand_eu > 0 { 100 } else { share(p.demand_eu.into(), p.generation_eu.into()) });
    b.tiles(3, vec![
        (card("minecraft:daylight_detector", "power_made", format!("{} EU/t", p.generation_eu)).tone(if short { Tone::Bad } else { Tone::Good }).bar(if p.generation_eu > 0 && p.demand_eu == 0 { 100 } else { share(p.generation_eu.into(), p.demand_eu.into()) }), Click::Nothing),
        (used.tone(if short { Tone::Bad } else { Tone::Ink }), Click::Nothing),
        (card("minecraft:redstone_block", "power_stored_short", format!("{} EU", p.stored_eu)).bar(share(p.stored_eu, p.capacity_eu)).tip(Txt::from(crate::line!("ui.foundry_settlements.power_stored", "Stored: %s of %s EU", p.stored_eu, p.capacity_eu))), Click::Nothing),
    ]);
}

/// The tab's lines, each with whether it is a warning.
pub fn lines(p: &PowerView) -> Vec<(hall::Txt, bool)> {
    let mut out: Vec<(hall::Txt, bool)> = Vec::new();
    for tier in [
        VoltageTier::Ulv,
        VoltageTier::Lv,
        VoltageTier::Mv,
        VoltageTier::Hv,
    ] {
        let [made, used] = p.tiers[tier as usize];
        if made > 0 || used > 0 {
            out.push((
                crate::line!(
                    "ui.foundry_settlements.power_tier",
                    "%s: makes %s EU/t, uses %s EU/t",
                    tier.name(),
                    made,
                    used
                )
                .into(),
                false,
            ));
        }
    }
    out.push((
        crate::line!(
            "ui.foundry_settlements.power_stored",
            "Stored: %s of %s EU",
            p.stored_eu,
            p.capacity_eu
        )
        .into(),
        false,
    ));
    out.extend(
        [hall::external_readout(p), hall::battery_readout(p)]
            .into_iter()
            .flatten()
            .map(|t| (t, false)),
    );
    let mut warnings: Vec<hall::Txt> = Vec::new();
    if p.demand_eu > p.generation_eu {
        warnings.push(
            crate::line!(
                "ui.foundry_settlements.power_overload",
                "Overload: machines need %s EU/t, sources make %s EU/t",
                p.demand_eu,
                p.generation_eu
            )
            .into(),
        );
    }
    if p.shed_count > 0 {
        warnings.push(
            crate::line!(
                "ui.foundry_settlements.power_brownout",
                "Brownout: %s machines are off",
                p.shed_count
            )
            .into(),
        );
    }
    if p.burnt_cables > 0 {
        warnings.push(
            crate::line!(
                "ui.foundry_settlements.power_burnt",
                "Burnt or broken cables waiting for an Electrician: %s",
                p.burnt_cables
            )
            .into(),
        );
    }
    if p.broken_machines > 0 {
        warnings.push(
            crate::line!(
                "ui.foundry_settlements.power_broken",
                "Wrecked machines waiting for repair: %s",
                p.broken_machines
            )
            .into(),
        );
    }
    if warnings.is_empty() {
        out.push((
            crate::line!("ui.foundry_settlements.power_fine", "No warnings").into(),
            false,
        ));
    }
    out.extend(warnings.into_iter().map(|t| (t, true)));
    out
}

pub const TAB: TabDef = TabDef::rows(
    Window::Colony,
    "foundry:colony/power",
    "minecraft:redstone",
    "ui.foundry_settlements.power_tab",
    997,
    17,
    |b, _| {
        let power = hall::power_view(b.camp);
        for (line, _) in lines(&power).into_iter().filter(|(_, warning)| *warning) {
            b.entry("minecraft:barrier", Txt::from(&line), Txt::lit(""), Tone::Bad, None, Vec::new());
        }
        if !lines(&power).iter().any(|(_, warning)| *warning) {
            b.pills(vec![Pill::new(Txt::key("ui.foundry_settlements.power_fine"), Tone::Good)]);
        }
        overview(b, &power);
        // Each tier's own balance.
        let tiers = [VoltageTier::Ulv, VoltageTier::Lv, VoltageTier::Mv, VoltageTier::Hv].into_iter().filter_map(|tier| {
            let [made, used] = power.tiers[tier as usize];
            let about = crate::line!("ui.foundry_settlements.power_tier", "%s: makes %s EU/t, uses %s EU/t", tier.name(), made, used);
            let tile = Tile::new("minecraft:lightning_rod", Txt::lit(tier.name().to_string()), Txt::ratio(used, made)).tone(if used > made { Tone::Bad } else { Tone::Ink });
            (made > 0 || used > 0).then(|| (tile.tip(Txt::from(about)), Click::Nothing))
        });
        b.tiles(4, tiers.collect());
        for extra in [hall::external_readout(&power), hall::battery_readout(&power)].into_iter().flatten() {
            b.entry("minecraft:redstone_block", Txt::from(&extra), Txt::lit(""), Tone::Muted, None, Vec::new());
        }
    },
)
.group(Group::Build)
.visible(|x| hall::power_view(x.camp).has_grid());
