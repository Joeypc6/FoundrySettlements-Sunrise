use super::golems;
use super::{GolemKind, MobClick};
use crate::core::camp::Camp;
use crate::core::claims::Claim;
use crate::core::permissions::Action;
use crate::core::screens::{Click, Live, Screen};
use crate::core::ui::build::Targets;
use crate::core::ui::paper::{PaperView, Row, RowButton, Rows, Tone, targets};
use crate::core::ui::sheet::NO_TAB;
use crate::core::ui::view::{Body, Txt, View};

pub(crate) fn view(camp: &Camp, player: u128, live: &Live, scroll: u16) -> Option<(View, Targets)> {
    if !camp.admits(player) {
        return None;
    }
    let mut b = Rows::new(camp, player);
    for (to, key) in [
        (Screen::Animals(0), "screen.foundry_settlements.animals_herd"),
        (Screen::Animals(1), "screen.foundry_settlements.animals_wild"),
        (Screen::Animals(2), "screen.foundry_settlements.animals_pens"),
    ] {
        b.button(None, Txt::key(key), None, Click::Open(to), true, false);
    }
    b.button(None, Txt::key("screen.foundry_settlements.mobs_golems"), None, Click::Open(Screen::Golems), true, true);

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
    b.push(Row::pair(Txt::key("screen.foundry_settlements.mobs_golems"), Txt::lit(count_text)));
    if !researched {
        b.push(Row::text(Txt::key("screen.foundry_settlements.mobs_golems_need_research"), Tone::Muted));
    } else if !in_claim {
        b.push(Row::text(Txt::key("screen.foundry_settlements.mobs_golems_outside"), Tone::Muted));
    }

    let iron_have = live.stock.get(golems::IRON_BLOCK).copied().unwrap_or(0);
    let snow_have = live.stock.get(golems::SNOW_BLOCK).copied().unwrap_or(0);
    let pumpkin_have = live.stock.get(golems::CARVED_PUMPKIN).copied().unwrap_or(0);

    for (kind, icon, title_key, sub) in [
        (
            GolemKind::Iron,
            golems::IRON_BLOCK,
            "screen.foundry_settlements.mobs_order_iron_golem",
            format!("{iron_have}/4, {pumpkin_have}/1"),
        ),
        (
            GolemKind::Snow,
            golems::SNOW_BLOCK,
            "screen.foundry_settlements.mobs_order_snow_golem",
            format!("{snow_have}/2, {pumpkin_have}/1"),
        ),
    ] {
        let enabled = manage && in_claim && golems::can_order(camp, kind, living);
        let btn = RowButton {
            label: Txt::key("screen.foundry_settlements.mobs_golems_order"),
            tip: None,
            right: false,
            enabled,
            marked: false,
        };
        let row = Row::Goods {
            icon: icon.into(),
            title: Txt::key(title_key),
            sub: Txt::lit(sub),
            value: Txt::lit(String::new()),
            tone: Tone::Ink,
            tip: None,
            buttons: vec![btn],
        };
        b.act(row, Click::Mob(MobClick::OrderGolem { kind, pos: spot }));
    }

    b.push(Row::Header(Txt::key("screen.foundry_settlements.mobs_golems_orders")));
    let open: Vec<_> = camp.golem_orders.iter().filter(|o| !o.done).collect();
    if open.is_empty() {
        b.push(Row::text(Txt::key("screen.foundry_settlements.nothing"), Tone::Muted));
    } else {
        for o in open {
            let (icon, title_key) = match o.kind {
                GolemKind::Iron => (golems::IRON_BLOCK, "job.foundry_settlements.build_iron_golem"),
                GolemKind::Snow => (golems::SNOW_BLOCK, "job.foundry_settlements.build_snow_golem"),
            };
            let btn = RowButton {
                label: Txt::key("screen.foundry_settlements.mobs_golems_cancel"),
                tip: None,
                right: false,
                enabled: manage,
                marked: false,
            };
            let row = Row::Goods {
                icon: icon.into(),
                title: Txt::key(title_key),
                sub: Txt::lit(format!("{}, {}, {}", o.pos[0], o.pos[1], o.pos[2])),
                value: Txt::lit(String::new()),
                tone: Tone::Ink,
                tip: None,
                buttons: vec![btn],
            };
            b.act(row, Click::Mob(MobClick::CancelGolem { id: o.id }));
        }
    }

    let title = Txt::key("screen.foundry_settlements.mobs_golems");
    let paper = PaperView {
        offer_base: 0,
        tab: NO_TAB,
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
