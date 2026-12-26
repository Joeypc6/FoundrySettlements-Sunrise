use super::golems;
use super::{GolemKind, MobClick};
use crate::core::camp::Camp;
use crate::core::claims::Claim;
use crate::core::permissions::Action;
use crate::core::screens::{Click, Live, Screen};
use crate::core::ui::build::Targets;
use crate::core::ui::paper::{Opt, PaperView, Row, Rows, Tile, Tone, targets};
use crate::core::ui::sheet::tab_of;
use crate::core::ui::view::{Body, Txt, View};

pub(crate) fn view(camp: &Camp, player: u128, live: &Live, scroll: u16) -> Option<(View, Targets)> {
    if !camp.admits(player) {
        return None;
    }
    let mut b = Rows::new(camp, player);
    crate::core::animals::ui_tab::pages(&mut b, 3);

    let manage = camp.can(player, Action::ManageHuts);
    let researched = camp.research.has(golems::RESEARCH);
    let claim = Claim::of(camp);
    let spot = live.viewer_pos.unwrap_or(camp.center);
    let in_claim = claim.holds(spot);
    let living = live.golems;
    let cap = golems::cap(camp);
    let pending = golems::pending_count(camp);
    let count_text = if pending > 0 {
        format!("{living} (+{pending})/{cap}")
    } else {
        format!("{living}/{cap}")
    };
    b.tiles(2, vec![(Tile::new(golems::IRON_ICON, Txt::key("screen.foundry_settlements.mobs_golems"), Txt::lit(count_text)), Click::Nothing)]);
    // The first thing in the way of an order.
    let why = |kind: GolemKind| {
        let key = if !researched {
            "screen.foundry_settlements.mobs_golems_need_research"
        } else if !in_claim {
            "screen.foundry_settlements.mobs_golems_outside"
        } else if !golems::can_order(camp, kind, living) {
            "screen.foundry_settlements.mobs_golems_full"
        } else {
            return None;
        };
        Some(Txt::key(key))
    };

    let iron_have = live.stock.get(golems::IRON_BLOCK).copied().unwrap_or(0);
    let snow_have = live.stock.get(golems::SNOW_BLOCK).copied().unwrap_or(0);
    let pumpkin_have = live.stock.get(golems::CARVED_PUMPKIN).copied().unwrap_or(0);

    for (kind, icon, title_key, sub) in [
        (
            GolemKind::Iron,
            golems::IRON_ICON,
            "screen.foundry_settlements.mobs_order_iron_golem",
            format!("{iron_have}/4, {pumpkin_have}/1"),
        ),
        (
            GolemKind::Snow,
            golems::SNOW_ICON,
            "screen.foundry_settlements.mobs_order_snow_golem",
            format!("{snow_have}/2, {pumpkin_have}/1"),
        ),
    ] {
        let why = why(kind);
        let order = Opt::new(Txt::key("screen.foundry_settlements.mobs_golems_order"), Click::Mob(MobClick::OrderGolem { kind, pos: spot }));
        let sub = why.clone().unwrap_or_else(|| Txt::lit(sub));
        b.entry(icon, Txt::key(title_key), sub, Tone::Muted, None, vec![order.ok_or(why.is_none(), why.unwrap_or_else(|| Txt::lit("")))]);
    }

    b.push(Row::Header(Txt::key("screen.foundry_settlements.mobs_golems_orders")));
    let open: Vec<_> = camp.golem_orders.iter().filter(|o| !o.done).collect();
    if open.is_empty() {
        b.empty(golems::IRON_ICON, "screen.foundry_settlements.mobs_golems_none", "screen.foundry_settlements.mobs_golems_none_hint");
    } else {
        for o in open {
            let (icon, title_key) = match o.kind {
                GolemKind::Iron => (golems::IRON_ICON, "job.foundry_settlements.build_iron_golem"),
                GolemKind::Snow => (golems::SNOW_ICON, "job.foundry_settlements.build_snow_golem"),
            };
            let cancel = Opt::new(Txt::key("screen.foundry_settlements.mobs_golems_cancel"), Click::Mob(MobClick::CancelGolem { id: o.id }));
            let at = Txt::lit(format!("{}, {}, {}", o.pos[0], o.pos[1], o.pos[2]));
            b.entry(icon, Txt::key(title_key), at, Tone::Muted, None, vec![cancel]);
        }
    }

    let title = Txt::key("screen.foundry_settlements.mobs_golems");
    let paper = PaperView {
        offer_base: 0,
        tab: tab_of(Screen::Golems),
        title: title.clone(),
        sub: Txt::lit(String::new()),
        row_h: 20,
        rows: b.rows,
        back: true,
    };
    let view = View {
        title,
        scroll,
        manage,
        edit_perms: camp.can(player, Action::EditPermissions),
        hidden_tabs: 0, extra_tabs: Vec::new(),
        body: Body::Letter(paper),
    };
    Some((view, targets(Screen::Golems, b.clicks)))
}

pub(crate) fn apply(camp: &mut Camp, screen: Screen, click: &MobClick) -> Option<Screen> {
    match click {
        MobClick::OrderGolem { kind, pos } => {
            let _ = golems::order(camp, *kind, *pos, 0);
            Some(screen)
        }
        MobClick::CancelGolem { id } => {
            let _ = golems::cancel(camp, *id);
            Some(screen)
        }
        _ => Some(screen),
    }
}
