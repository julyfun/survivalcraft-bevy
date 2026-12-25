//! Weapon and tool settings for the current world form.
use super::*;
use sc_world::balance::{Balance, ItemStat, Number};

pub(super) struct BalanceWeaponDraft {
    pub id: u16,
    pub melee: String,
    pub hack: String,
    pub shovel: String,
    pub quarry: String,
    pub break_prob: String,
}

#[derive(Default)]
pub(super) struct WeaponList {
    pub selected: Option<u16>,
    pub editing: Option<BalanceWeaponDraft>,
    last_click: Option<Instant>,
}

impl WeaponList {
    pub fn background(&self, id: u16) -> BackgroundColor {
        BackgroundColor(if self.selected == Some(id) {
            Color::srgba_u8(50, 150, 35, 90)
        } else {
            Color::NONE
        })
    }

    pub fn select(&mut self, id: u16, now: Instant) -> bool {
        let double = self.selected == Some(id)
            && self
                .last_click
                .is_some_and(|at| now.duration_since(at).as_secs_f32() <= 0.45);
        self.selected = Some(id);
        self.last_click = (!double).then_some(now);
        double
    }
}

impl BalanceWeaponDraft {
    fn fields(&self) -> [(Field, &str); 5] {
        [
            (Field::BalanceMelee, &self.melee),
            (Field::BalanceHack, &self.hack),
            (Field::BalanceShovel, &self.shovel),
            (Field::BalanceQuarry, &self.quarry),
            (Field::BalanceBreakProb, &self.break_prob),
        ]
    }

    pub fn from_resolved(id: u16, resolved: &sc_world::balance::ResolvedBalance) -> Self {
        let value = |stat| resolved.item_value(id, stat).to_string();
        Self {
            id,
            melee: value(ItemStat::MeleePower),
            hack: value(ItemStat::HackPower),
            shovel: value(ItemStat::ShovelPower),
            quarry: value(ItemStat::QuarryPower),
            break_prob: value(ItemStat::BreakProbability),
        }
    }

    pub fn parse(&self) -> Result<[(ItemStat, Number); 5], String> {
        let num = |raw: &str| -> Result<Number, String> {
            let v: f32 = raw
                .trim()
                .parse()
                .map_err(|_| "Invalid number".to_owned())?;
            let n = Number::new(v)?;
            if n.get() < 0. {
                return Err("Must be non-negative".into());
            }
            Ok(n)
        };
        let bp = num(&self.break_prob)?;
        if !(0. ..=1.).contains(&bp.get()) {
            return Err("Break probability must be in [0, 1]".into());
        }
        Ok([
            (ItemStat::MeleePower, num(&self.melee)?),
            (ItemStat::HackPower, num(&self.hack)?),
            (ItemStat::ShovelPower, num(&self.shovel)?),
            (ItemStat::QuarryPower, num(&self.quarry)?),
            (ItemStat::BreakProbability, bp),
        ])
    }
}

fn item_label(id: u16, locale: &I18n) -> String {
    let value = u32::from(id);
    let name = sc_world::creative::catalog()
        .entries
        .iter()
        .find(|entry| entry.value == value)
        .map_or("", |entry| entry.name.as_str());
    locale.item_name(value, name)
}

pub(super) fn apply_edit(
    balance: &mut Balance,
    draft: &BalanceWeaponDraft,
    creatures: &sc_world::creatures::CreatureDefs,
) -> Result<(), String> {
    let parsed = draft.parse()?;
    let base = balance.preset();
    let resolved = Balance::Preset(base).resolve(creatures)?;
    let mut overrides = match balance {
        Balance::Preset(_) => sc_world::balance::Overrides::default(),
        Balance::Custom { overrides, .. } => std::mem::take(overrides),
    };
    for (stat, val) in parsed {
        if val.get() == resolved.item_value(draft.id, stat) {
            overrides.clear_item(draft.id, stat);
        } else {
            overrides.set_item(draft.id, stat, val);
        }
    }
    *balance = if overrides.is_empty() {
        Balance::Preset(base)
    } else {
        Balance::Custom { base, overrides }
    };
    Ok(())
}

pub(super) fn draw(
    p: &mut ChildSpawnerCommands,
    browser: &Browser,
    locale: &I18n,
    creatures: &sc_world::creatures::CreatureDefs,
    scroll: (MenuScroll, ScrollPosition),
) {
    let balance = &browser.form.balance;
    let Ok(resolved) = balance.resolve(creatures) else {
        list_hint(p, "ui-operation-failed");
        return;
    };
    p.spawn((frontend::list_panel(), scroll))
        .with_children(|p| {
            for (&id, tool) in resolved.miner.all() {
                // Keep edited tools accessible even when all powers are reset to one.
                if tool.power == [1.; 3]
                    && resolved.combat.block_power(id) <= 1.
                    && !balance
                        .overrides()
                        .is_some_and(|o| o.items.contains_key(&id))
                {
                    continue;
                }
                let draft = BalanceWeaponDraft::from_resolved(id, &resolved);
                let summary = draft
                    .fields()
                    .map(|(field, value)| format!("{}: {value}", locale.text(field.label_key())))
                    .join("    ");
                p.spawn((
                    Button,
                    Action::BalanceWeaponRow(id),
                    Node {
                        width: percent(100.),
                        flex_shrink: 0.,
                        padding: UiRect::axes(px(16.), px(10.)),
                        align_items: AlignItems::Center,
                        column_gap: px(16.),
                        ..default()
                    },
                    browser.balance_ui.background(id),
                ))
                .with_children(|p| {
                    p.spawn((
                        sc_ui_hud::inventory_ui::ItemIcon(u32::from(id)),
                        ImageNode::default(),
                        Node {
                            width: px(56.),
                            height: px(56.),
                            flex_shrink: 0.,
                            ..default()
                        },
                        Pickable::IGNORE,
                    ));
                    p.spawn((
                        Node {
                            flex_direction: FlexDirection::Column,
                            flex_grow: 1.,
                            min_width: px(0.),
                            ..default()
                        },
                        Pickable::IGNORE,
                    ))
                    .with_children(|p| {
                        p.spawn(text(&item_label(id, locale), 24.));
                        p.spawn((
                            text(&summary, 18.),
                            TextColor(Color::srgb_u8(160, 160, 160)),
                        ));
                    });
                })
                .observe(activate);
            }
        });
}

pub(super) fn spawn_edit_dialog(
    commands: &mut Commands,
    browser: &Browser,
    locale: &I18n,
    draft: &BalanceWeaponDraft,
) -> frontend::ModalDialog {
    let ro = browser.is_read_only();
    let name = item_label(draft.id, locale);
    let title = if ro {
        name
    } else {
        format!("{} - {name}", locale.text("ui-balance-edit-title"))
    };
    frontend::modal_dialog(
        commands,
        frontend::dialog_frame(Node {
            width: Val::Px(620.),
            max_width: Val::Percent(94.),
            padding: UiRect::all(Val::Px(20.)),
            flex_direction: FlexDirection::Column,
            align_items: AlignItems::Center,
            row_gap: Val::Px(10.),
            ..default()
        }),
        |p| {
            p.spawn((text(&title, 24.), TextLayout::justify(Justify::Center)));
            for (f, val) in draft.fields() {
                form_row(p, f.label_key(), |p| {
                    text_field(p, f, val, px(220.), !ro);
                });
            }
            p.spawn(Node {
                column_gap: Val::Px(16.),
                margin: UiRect::top(Val::Px(8.)),
                ..default()
            })
            .with_children(|p| {
                button(p, "ui-balance-save", 160., Action::SaveBalanceWeapon);
                button(p, "ui-balance-cancel", 160., Action::CloseBalanceEdit);
            });
        },
    )
}
