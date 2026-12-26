use crate::core::camp::Camp;
use crate::core::mobs::MobClick;
use crate::core::permissions::Action;
use crate::core::screens::{Click, Live, Screen};
use crate::core::short;
use crate::core::ui::build::Targets;
use crate::core::ui::paper::{PaperView, Row, RowButton, Rows, Tone, targets};
use crate::core::ui::sheet::NO_TAB;
use crate::core::ui::view::{Body, Txt, View};

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PackLive {
    pub uuid: u128,
    pub name: String,
    pub slots: u8,
    pub stacks: Vec<(String, u32)>,
    /// The viewer's filled inventory slots: slot, item, count.
    pub inventory: Vec<(u32, String, u32)>,
}

pub(crate) fn view(camp: &Camp, uuid: u128, player: u128, live: &Live, scroll: u16) -> Option<(View, Targets)> {
    let pack = live.pack.as_ref().filter(|p| p.uuid == uuid && p.slots > 0)?;
    let mut b = Rows::new(camp, player);
    let manage = camp.can(player, Action::ManageHuts);
    rows(&mut b, pack, manage);
    let title = Txt::Template {
        en: "%s - %s".into(),
        args: vec![Txt::lit(&pack.name), Txt::key("screen.foundry_settlements.mobs_pack")],
    };
    let sub = Txt::Key {
        key: "message.foundry_settlements.mobs_jade_pack".into(),
        args: vec![Txt::lit(pack.stacks.len().to_string()), Txt::lit(pack.slots.to_string())],
    };
    let paper = PaperView { offer_base: 0,
        tab: NO_TAB,
        title: title.clone(),
        sub,
        row_h: 20,
        rows: b.rows,
        back: false,
    };
    let view = View {
        title,
        scroll,
        manage: camp.can(player, Action::ManageHuts),
        edit_perms: camp.can(player, Action::EditPermissions),
        hidden_tabs: 0, extra_tabs: Vec::new(),
        body: Body::Letter(paper),
    };
    Some((view, targets(Screen::Animal(uuid), b.clicks)))
}

/// The pack rows, shared with the animal window.
pub(crate) fn rows(b: &mut Rows, pack: &PackLive, manage: bool) {
    let uuid = pack.uuid;
    b.push(Row::Header(Txt::key("screen.foundry_settlements.mobs_pack")));
    if pack.stacks.is_empty() {
        b.empty("minecraft:chest", "screen.foundry_settlements.nothing", "screen.foundry_settlements.mobs_pack_hint");
    } else {
        for (slot, (item, count)) in pack.stacks.iter().enumerate() {
            let click = Click::Mob(MobClick::PackUnload { uuid, slot });
            let btn = RowButton {
                label: Txt::key("screen.foundry_settlements.mobs_pack_unload"),
                tip: None,
                right: false,
                enabled: manage,
                marked: false,
            };
            let row = Row::Goods {
                icon: item.clone(),
                title: Txt::lit(short(item).replace('_', " ")),
                sub: Txt::lit(String::new()),
                value: Txt::lit(format!("x{count}")),
                tone: Tone::Ink,
                tip: None,
                buttons: vec![btn],
            };
            b.act(row, click);
        }
    }
    if pack.inventory.is_empty() {
        return;
    }
    let room = pack.stacks.len() < usize::from(pack.slots);
    b.push(Row::Header(Txt::key("screen.foundry_settlements.mobs_pack_inventory")));
    for (slot, item, count) in &pack.inventory {
        let load = RowButton { label: Txt::key("screen.foundry_settlements.mobs_pack_load"), tip: None, right: false, enabled: manage && room, marked: false };
        let row = Row::Goods {
            icon: item.clone(),
            title: Txt::lit(short(item).replace('_', " ")),
            sub: Txt::lit(String::new()),
            value: Txt::lit(format!("x{count}")),
            tone: Tone::Ink,
            tip: None,
            buttons: vec![load],
        };
        b.act(row, Click::Mob(MobClick::PackLoad { uuid, slot: *slot, item: item.clone() }));
    }
}

pub(crate) fn apply(_camp: &mut Camp, screen: Screen, _click: &MobClick) -> Option<Screen> {
    Some(screen)
}
