use super::*;
use crate::launch::Phase;
use iced::widget::column;

impl App {
    pub(super) fn live_account(&self, i: usize, tile: Option<f32>) -> El {
        let full = tile.is_none();
        let users = self.launch_users(i);
        let id = self.selected_from(i, &users);
        let count = users.len();
        if count == 0 {
            let game = &self.db.games[i];
            let line = if self.db.filter == Filter::Hidden {
                "Скрыто в Steam"
            } else if game.installed {
                "Только на ПК"
            } else {
                "Нет доступа"
            };
            return hit(
                container(
                    row![icon("screen", 14., GRAY), self.label(line, 12., GRAY)]
                        .align_y(Center)
                        .spacing(6),
                )
                .center_y(18),
                Msg::Select(i),
            );
        }
        let family = users
            .iter()
            .any(|&(user, a)| Some(user) == id && !a.own && a.family > 0);
        let name = id
            .map(|id| self.user_label(id))
            .unwrap_or_else(|| "Выбрать".into());
        let size = if full { 13. } else { 12. };
        let mut row = row![
            icon(if family { "people" } else { "steam" }, 15., GRAY),
            self.label(
                self.caption(
                    &name,
                    tile.map_or(118., |w| {
                        // Icon, chevron and two gaps always stay visible.
                        let badge = if count > 1 {
                            12. + 7. * (count - 1).to_string().len() as f32
                        } else {
                            0.
                        };
                        (w - 38. - badge).max(16.)
                    }),
                    size
                ),
                size,
                if full { WHITE } else { GRAY }
            )
        ]
        .spacing(5)
        .align_y(Center);
        if count > 1 && !full {
            row = row.push(self.label(format!("+{}", count - 1), 11., GRAY));
        }
        row = row.push(icon("down", 12., GRAY));
        self.btn(
            container(row)
                .padding([0, if full { 10 } else { 0 }])
                .center_y(if full { 36 } else { 18 })
                .clip(true),
            Msg::Show(Panel::Pick(i)),
            if full { self.colors().raised } else { 0 },
            if full { 67 } else { 0 },
        )
        .into()
    }
    /// One dispatch path for the cover, details and recent game. Never infer
    /// ownership from a local installation or switch away from a saved user.
    pub(super) fn game_action(&self, i: usize) -> (&'static str, &'static str, Msg) {
        let game = &self.db.games[i];
        if self.downloads.busy(game.id) {
            return ("dl", "Загрузки", Msg::Show(Panel::Downloads));
        }
        let action = if self.local.is_none() {
            Msg::Show(Panel::Demo(i))
        } else {
            let app = game.id;
            let users = self.launch_users(i);
            if self.local_only() || users.is_empty() {
                return ("info", "Подробнее", Msg::Select(i));
            }
            let Some(user) = self.selected_from(i, &users) else {
                return ("people", "Выберите аккаунт", Msg::Show(Panel::Pick(i)));
            };
            if game.installed {
                Msg::Play(app, user)
            } else {
                Msg::Install(app, user)
            }
        };
        if !game.installed {
            ("dl", "Установить", action)
        } else if game.kind == 2 {
            ("play", "Открыть", action)
        } else {
            ("play", "Играть", action)
        }
    }

    pub(super) fn launch_button(&self, i: usize, width: impl Into<iced::Length>) -> El {
        let (symbol, title, action) = self.game_action(i);
        self.btn(
            container(
                row![
                    icon(symbol, 14., 18),
                    self.label(title, 14., 18).font(self.face(Weight::Semibold))
                ]
                .align_y(Center)
                .spacing(8),
            )
            .center_x(width)
            .center_y(36),
            action,
            242,
            0,
        )
        .into()
    }
    pub(super) fn cover_button(&self, i: usize, w: f32, h: f32) -> El {
        let (symbol, title, action) = self.game_action(i);
        let compact = w < 145.;
        let title = if matches!(action, Msg::Show(Panel::Pick(_))) && w < 180. {
            "Аккаунт"
        } else {
            title
        };
        let label = self
            .label(title, if compact { 12. } else { 14. }, 17)
            .font(self.face(Weight::Semibold));
        let line = row![icon(symbol, if compact { 13. } else { 15. }, 17), label]
            .align_y(Center)
            .spacing(if compact { 5 } else { 8 });
        let button = self.btn(
            container(line)
                .center_x(Fill)
                .center_y(if compact { 31 } else { 36 }),
            action.clone(),
            245,
            0,
        );
        let shade = iced::gradient::Linear::new(iced::Degrees(180.))
            .add_stop(0., Color::TRANSPARENT)
            .add_stop(1., Color::BLACK.scale_alpha(0.77));
        let panel = container(button)
            .padding(8)
            .align_bottom(if compact { 76 } else { 96 })
            .width(w)
            .style(move |_| container::Style {
                background: Some(iced::Gradient::Linear(shade).into()),
                border: stroke(0, COVER_RADIUS),
                ..Default::default()
            });
        let g = &self.db.games[i];
        crate::motion::reveal(container(panel).align_bottom(h), g.id, g.installed, &action)
    }
    pub(super) fn launch_choices(&self, i: usize) -> El {
        let Some(local) = &self.local else {
            return space().into();
        };
        let mut content = column![].spacing(5);
        let selected = self.selected_user(i);
        for (user, access) in self.launch_users(i) {
            let current = local.info.active == Some(user);
            let chosen = selected == Some(user);
            let license = match (access.own, access.family) {
                (true, 0) => "Личная копия",
                (true, _) => "Личная и Steam Family",
                _ => "Steam Family",
            };
            let note = if current {
                format!("{license}   ·   Сейчас в Steam")
            } else {
                license.into()
            };
            let text = column![
                self.label(self.user_label(user), 14., if chosen { WHITE } else { 216 })
                    .font(self.face(Weight::Semibold))
                    .wrapping(text::Wrapping::WordOrGlyph),
                self.label(note, 12., GRAY).wrapping(text::Wrapping::Word)
            ]
            .spacing(2)
            .width(Fill);
            let mut item = row![
                icon(if access.own { "steam" } else { "people" }, 17., 197),
                text
            ]
            .align_y(Center)
            .spacing(10);
            if chosen {
                item = item.push(icon("check", 16., WHITE));
            }
            content = content.push(
                self.btn(
                    item,
                    Msg::Choose(i, user),
                    if chosen {
                        self.colors().selected
                    } else {
                        self.colors().raised
                    },
                    if chosen { 116 } else { self.colors().divider },
                )
                .padding([8, 10])
                .width(Fill),
            );
        }
        if self.save_error {
            content = content.push(
                self.label("Выбор сохранится только до выхода.", 12., GRAY)
                    .wrapping(text::Wrapping::Word),
            );
        }
        content.into()
    }
    pub(super) fn launch_panel(&self) -> El {
        let Some(l) = &self.launch else {
            return space().into();
        };
        use crate::launch::Action;
        let g = &self.db.games[l.index];
        let remove = l.action == Action::Uninstall;
        let install = l.action == Action::Install;
        let (title,note):(&str,String)=match l.phase{
            Phase::Confirm if remove && l.quick => (
                "Удалить с этого компьютера?",
                "Steam сразу удалит файлы игры для всех аккаунтов на этом ПК. Лицензия останется в библиотеке. Локальные данные и модификации могут быть потеряны. Это последнее подтверждение.".into()
            ),
            Phase::Confirm if remove => (
                "Удалить с этого компьютера?",
                "Steam удалит локальные файлы для всех аккаунтов на этом ПК. Лицензия останется в библиотеке. Несохранённые в облаке данные и модификации могут быть потеряны. Подтвердите удаление в Steam.".into()
            ),
            Phase::Confirm => {
                let from=l.original.filter(|id|!self.prefs.hidden.contains(id)).map(|id|self.user_label(id));
                let action=if let Some(user)=from {format!("Сейчас в Steam — {user}. Для смены профиля Steam перезапустится. Текущие загрузки могут прерваться.")}else{"Если Steam закрыт, GameJetty откроет его. Если вход уже начался, выберите нужный профиль в клиенте.".into()};
                if install && l.quick { ("Сменить аккаунт для установки?",format!("{action} После входа скачивание начнётся автоматически.")) }
                else if install { ("Сменить аккаунт для установки?",format!("{action} После входа выберите диск и подтвердите установку в Steam.")) }else{
                    ("Перейти на другой аккаунт?",format!("{action} У аккаунтов могут быть разные сохранения. Вход и Steam Guard выполняются в Steam."))
                }
            }
            Phase::Cancelling=>("Отменяем действие…","Ждём завершения операции Steam.".into()),
            Phase::Switching=>("Переключаем Steam…","Проверяем запущенные игры и ждём штатного завершения клиента.".into()),
            Phase::Waiting=>("Ожидаем вход в Steam…","При необходимости выберите нужный аккаунт и подтвердите Steam Guard. После входа GameJetty продолжит автоматически.".into()),
            Phase::Checking if remove=>("Проверяем установку…","Убеждаемся, что игра не запущена.".into()),
            Phase::Checking if install && l.quick=>("Готовим установку…","Проверяем доступ и отправляем запрос в Steam.".into()),
            Phase::Checking if install=>("Готовим установку…","Проверяем доступ и открываем окно Steam.".into()),
            Phase::Checking=>("Проверяем аккаунт…","Проверяем профиль, доступ и установку игры.".into()),
            Phase::Sent=>("Команда отправлена","Ждём подтверждения от Steam. Это окно можно закрыть.".into()),
            Phase::Started=>("Запущено в Steam","Steam подтвердил запуск приложения.".into()),
            Phase::Failed(msg)=>(match l.action{ Action::Play=>"Статус запуска",Action::Install=>"Установка",Action::Uninstall=>"Удаление" },msg.into())
        };
        let name = if remove {
            format!("На диске  ·  {}", g.size)
        } else {
            self.user_label(l.user)
        };
        let product = column![
            self.bold(&g.name, 16.)
                .wrapping(text::Wrapping::WordOrGlyph),
            row![
                icon(if remove { "drive" } else { "steam" }, 15., GRAY),
                self.label(name, 14., 214)
                    .wrapping(text::Wrapping::WordOrGlyph)
            ]
            .spacing(7)
        ]
        .spacing(5);
        let colors = self.colors();
        let cover = self.rounded_photo(&g.art.cover, 48, 72., CONTROL_RADIUS, colors.shell);
        let mut info = column![
            self.bold(title, 19.),
            row![cover, product].spacing(13).align_y(Center),
            self.label(note, 14., 207).wrapping(text::Wrapping::Word)
        ]
        .spacing(15);
        let cancel = if l.phase.finished() || l.phase == Phase::Sent {
            "Закрыть"
        } else if l.phase == Phase::Confirm {
            "Отмена"
        } else {
            "Отменить"
        };
        let mut buttons = row![
            gap(),
            self.btn(self.label(cancel, 13., WHITE), Msg::CancelPlay, 0, 66)
                .padding([9, 14])
        ]
        .spacing(9);
        if l.phase == Phase::Confirm {
            buttons = buttons.push(
                self.btn(
                    self.label(
                        if remove && l.quick {
                            "Удалить с ПК"
                        } else if remove {
                            "Перейти к удалению"
                        } else {
                            "Продолжить"
                        },
                        13.,
                        14,
                    )
                    .font(self.face(Weight::Semibold)),
                    Msg::ConfirmPlay,
                    242,
                    0,
                )
                .padding([9, 16]),
            );
        }
        if !matches!(l.phase, Phase::Cancelling | Phase::Started) {
            info = info.push(buttons);
        }
        container(info)
            .width(434)
            .padding(21)
            .style(move |_| surface(colors.shell, colors.divider + 10, PANEL_RADIUS))
            .into()
    }
}
