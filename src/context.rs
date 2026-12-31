//! Same actions as cards and details, with a pointer-anchored menu.
use super::*;
use crate::tr;
use iced::widget::column;
const WIDTH: f32 = 234.;
fn origin(cursor: iced::Point, size: iced::Size, height: f32) -> iced::Padding {
    let edge = 7.;
    iced::Padding {
        left: cursor.x.clamp(edge, (size.width - WIDTH - edge).max(edge)),
        top: cursor.y.clamp(
            edge,
            (size.height - crate::frame::HEIGHT as f32 - height - edge).max(edge),
        ),
        ..Default::default()
    }
}
impl App {
    pub(super) fn show_entry(&self, f: Filter) -> bool {
        match f {
            Filter::Installed => self.prefs.sidebar_items[0],
            Filter::Missing => self.prefs.sidebar_items[1],
            Filter::Starred => self.prefs.sidebar_items[2],
            _ => true,
        }
    }
    pub(super) fn with_menu(&self, i: usize, child: El) -> El {
        if self.prefs.context_menus {
            mouse_area(child).on_right_press(Msg::Context(i)).into()
        } else {
            child
        }
    }
    pub(super) fn game_menu_items(&self, i: usize) -> Vec<(&'static str, &'static str, Msg)> {
        let game = &self.db.games[i];
        let mut rows = Vec::new();
        let action = self.game_action(i);
        if !matches!(action.2, Msg::Select(_)) {
            let ask = matches!(action.2, Msg::Show(Panel::Pick(_)));
            rows.push(action);
            if !ask
                && ((self.local.is_none() && game.profiles.len() > 1)
                    || (!self.local_only() && self.launch_users(i).len() > 1))
            {
                rows.push((
                    "people",
                    tr!("Выбрать аккаунт", "Choose account"),
                    Msg::Show(Panel::Pick(i)),
                ));
            }
        }
        let favorite = if self.db.starred(i) {
            tr!("Убрать из избранного", "Remove from favorites")
        } else {
            tr!("В избранное", "Add to favorites")
        };
        rows.extend([
            ("star", favorite, Msg::Star(game.id)),
            ("pin", self.pin_label(i), Msg::Pin(i)),
            (
                "folder",
                tr!("В коллекцию…", "Add to collection…"),
                Msg::Show(Panel::Groups(i)),
            ),
            (
                "info",
                tr!("Об игре", "Details"),
                Msg::Show(Panel::Details(i)),
            ),
        ]);
        if self.local.as_ref().is_some_and(|l| !l.inspect) {
            if self.can_change_art() {
                rows.push((
                    "picture",
                    tr!("Оформление…", "Artwork…"),
                    Msg::Show(Panel::Artwork(i)),
                ))
            }
            if !self.prefs.private && game.installed && !game.paths.is_empty() {
                rows.push(("drive", tr!("Открыть папку", "Open folder"), Msg::Folder(i)));
            }
            if game.external && self.can_manage_external() {
                if game.installed {
                    rows.push((
                        "edit",
                        tr!("Изменить ярлык…", "Edit shortcut…"),
                        Msg::External(Act::Edit(game.id)),
                    ))
                }
                rows.push((
                    "trash",
                    tr!("Убрать ярлык…", "Remove shortcut…"),
                    Msg::External(Act::ConfirmRemove(game.id)),
                ))
            }
            if !game.external && !self.local_only() && !self.db.showing_hidden() {
                rows.push((
                    "steam",
                    tr!("Магазин Steam ↗", "Steam Store ↗"),
                    Msg::Store(i),
                ));
                if game.installed && !self.downloads.busy(game.id) {
                    rows.push((
                        "drive",
                        tr!("Перенести через Steam…", "Move using Steam…"),
                        Msg::External(Act::Move(game.id)),
                    ));
                    rows.push((
                        "trash",
                        tr!("Удалить с ПК…", "Uninstall…"),
                        Msg::Uninstall(game.id),
                    ));
                }
            }
        }
        rows
    }
    pub(super) fn context_menu(&self, i: usize, pos: iced::Point) -> El {
        let colors = self.colors();
        let items = self.game_menu_items(i);
        let height = items.len() as f32 * 32. + 44.;
        let mut menu = column![
            container(
                self.label(
                    self.caption(&self.db.games[i].name, WIDTH - 34., 12.),
                    12.,
                    GRAY
                )
                .font(self.face(Weight::Semibold))
            )
            .center_y(32)
            .padding([0, 10])
        ];
        for (symbol, title, action) in items {
            let content = row![icon(symbol, 15., 198), self.label(title, 13., WHITE)]
                .spacing(10)
                .align_y(Center);
            menu = menu.push(
                self.btn(
                    container(content).padding([0, 10]).center_y(32),
                    action,
                    0,
                    0,
                )
                .width(Fill),
            );
        }
        let menu = container(menu)
            .width(WIDTH)
            .padding(6)
            .style(move |_| container::Style {
                shadow: iced::Shadow {
                    color: Color::BLACK.scale_alpha(0.52),
                    offset: iced::Vector::new(0., 6.),
                    blur_radius: 18.,
                },
                ..surface(colors.raised, colors.divider + 4, CONTROL_RADIUS + 6.)
            });
        container(opaque(menu))
            .padding(origin(pos, self.size, height))
            .into()
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn context_clamps_in_all_corners_of_minimum_window() {
        for x in [-2., 820.] {
            for y in [-50., 560.] {
                let padding = origin(iced::Point::new(x, y), iced::Size::new(820., 560.), 336.);
                assert!(padding.left >= 7. && padding.left + WIDTH <= 813.);
                assert!(padding.top >= 7. && padding.top + 336. <= 560. - 34. - 7.);
            }
        }
    }
}
