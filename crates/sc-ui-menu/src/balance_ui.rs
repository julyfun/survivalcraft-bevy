//! Weapon/tool custom balance list and edit modal dialogs.
use super::*;
use sc_world::balance::{Balance, ItemStat, Number};

#[derive(Clone, Debug, Default)]
pub(super) struct BalanceWeaponDraft {
    pub id: u16,
    pub melee: String,
    pub hack: String,
    pub shovel: String,
    pub quarry: String,
    pub break_prob: String,
}

#[derive(Clone, Debug, Default)]
pub(super) enum BalanceDialog {
    #[default]
    Closed,
    List {
        selected: Option<u16>,
        last_click: Option<(u16, Instant)>,
    },
    Edit {
        selected: Option<u16>,
        draft: BalanceWeaponDraft,
    },
}

impl BalanceDialog {
    pub fn editing(&self) -> Option<&BalanceWeaponDraft> {
        match self {
            Self::Edit { draft, .. } => Some(draft),
            _ => None,
        }
    }

    pub fn editing_mut(&mut self) -> Option<&mut BalanceWeaponDraft> {
        match self {
            Self::Edit { draft, .. } => Some(draft),
            _ => None,
        }
    }

    pub fn selected(&self) -> Option<u16> {
        match self {
            Self::List { selected, .. } | Self::Edit { selected, .. } => *selected,
            Self::Closed => None,
        }
    }

    pub fn close_step(&mut self) -> bool {
        match self {
            Self::Edit { selected, .. } => {
                *self = Self::List {
                    selected: *selected,
                    last_click: None,
                };
                true
            }
            Self::List { .. } => {
                *self = Self::Closed;
                true
            }
            Self::Closed => false,
        }
    }
}

impl BalanceWeaponDraft {
    pub fn from_resolved(id: u16, resolved: &sc_world::balance::ResolvedBalance) -> Self {
        let miner = resolved.miner.all().get(&id);
        Self {
            id,
            melee: resolved.combat.block_power(id).to_string(),
            hack: miner.map_or(0., |p| p.power[2]).to_string(),
            shovel: miner.map_or(0., |p| p.power[0]).to_string(),
            quarry: miner.map_or(0., |p| p.power[1]).to_string(),
            break_prob: resolved.item_damage.break_probability(id).to_string(),
        }
    }

    pub fn parse(&self) -> Result<[(ItemStat, Number); 5], String> {
        let num = |raw: &str| -> Result<Number, String> {
            let v: f32 = raw.trim().parse().map_err(|_| "Invalid number".to_owned())?;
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

pub(super) fn weapon_ids(resolved: &sc_world::balance::ResolvedBalance) -> Vec<u16> {
    let mut ids: Vec<u16> = resolved
        .miner
        .all()
        .iter()
        .filter(|&(&id, p)| {
            id == 23 || p.power != [1., 1., 1.] || resolved.combat.block_power(id) > 1.
        })
        .map(|(&id, _)| id)
        .collect();
    ids.sort_unstable();
    ids.dedup();
    ids
}

fn item_label(id: u16, locale: &I18n) -> String {
    let key = format!("item-{id}-name");
    let localized = locale.text(&key);
    if localized == key {
        format!("#{id}")
    } else {
        format!("{localized} (#{id})")
    }
}

pub(super) fn apply_edit(balance: &mut Balance, draft: &BalanceWeaponDraft) -> Result<(), String> {
    let parsed = draft.parse()?;
    let Balance::Custom { base, overrides } = balance else {
        return Err("Not in custom balance mode".into());
    };
    let base_resolved = Balance::Preset(*base).resolve(None)?;
    let base_draft = BalanceWeaponDraft::from_resolved(draft.id, &base_resolved);
    let base_parsed = base_draft.parse()?;
    for ((stat, val), (_, base_val)) in parsed.into_iter().zip(base_parsed) {
        if val == base_val {
            overrides.clear_item(draft.id, stat);
        } else {
            overrides.set_item(draft.id, stat, val);
        }
    }
    Ok(())
}

pub(super) fn spawn_weapons_dialog(
    commands: &mut Commands,
    browser: &Browser,
    locale: &I18n,
) -> frontend::ModalDialog {
    let resolved = browser.form.balance.resolve(None).ok();
    let selected_id = browser.balance_ui.selected();
    let ids = resolved.as_ref().map_or_else(Vec::new, weapon_ids);
    frontend::modal_list_dialog(
        commands,
        (Text::new(""), Localized("ui-balance-weapons-title")),
        620.,
        420.,
        |p| {
            let Some(resolved) = resolved.as_ref() else {
                return;
            };
            for id in ids {
                let selected = selected_id == Some(id);
                let d = BalanceWeaponDraft::from_resolved(id, resolved);
                let summary = format!(
                    "M:{}  H:{}  S:{}  Q:{}  B:{}",
                    d.melee, d.hack, d.shovel, d.quarry, d.break_prob
                );
                p.spawn((
                    Button,
                    Action::BalanceWeaponRow(id),
                    Node {
                        width: Val::Percent(100.),
                        height: Val::Px(56.),
                        flex_shrink: 0.,
                        padding: UiRect::horizontal(Val::Px(12.)),
                        justify_content: JustifyContent::SpaceBetween,
                        align_items: AlignItems::Center,
                        ..default()
                    },
                    BackgroundColor(if selected {
                        Color::srgba_u8(50, 150, 35, 90)
                    } else {
                        Color::NONE
                    }),
                ))
                .with_children(|p| {
                    p.spawn((text(&item_label(id, locale), 20.), Pickable::IGNORE));
                    p.spawn((
                        text(&summary, 16.),
                        TextColor(Color::srgb_u8(180, 180, 180)),
                        Pickable::IGNORE,
                    ));
                })
                .observe(activate);
            }
        },
    )
}

pub(super) fn spawn_edit_dialog(
    commands: &mut Commands,
    browser: &Browser,
    locale: &I18n,
    draft: &BalanceWeaponDraft,
) -> frontend::ModalDialog {
    let ro = browser.is_read_only();
    let title = format!("{} - {}", locale.text("ui-balance-edit-title"), item_label(draft.id, locale));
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
            let fields = [
                (Field::BalanceMelee, draft.melee.as_str()),
                (Field::BalanceHack, draft.hack.as_str()),
                (Field::BalanceShovel, draft.shovel.as_str()),
                (Field::BalanceQuarry, draft.quarry.as_str()),
                (Field::BalanceBreakProb, draft.break_prob.as_str()),
            ];
            for (f, val) in fields {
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
