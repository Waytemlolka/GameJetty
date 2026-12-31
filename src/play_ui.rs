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
            let line = if game.external {
                if game.installed {
                    crate::tr!("Сторонняя", "Non-Steam")
                } else {
                    crate::tr!("Нет файла", "Missing file")
                }
            } else if self.db.showing_hidden() {
                crate::tr!("Скрыто в Steam", "Hidden in Steam")
            } else if game.installed {
                crate::tr!("Только на ПК", "On this PC only")
            } else {
                crate::tr!("Нет доступа", "No access")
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
            .unwrap_or_else(|| crate::tr!("Выбрать", "Choose").into());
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
        if game.external {
            if !self.can_manage_external() {
                return ("info", crate::tr!("Подробнее", "Details"), Msg::Select(i));
            }
            if game.installed {
                return (
                    "play",
                    crate::tr!("Играть", "Play"),
                    Msg::External(Act::ConfirmRun(game.id)),
                );
            }
            return (
                "folder",
                crate::tr!("Указать файл", "Locate file"),
                Msg::External(Act::Edit(game.id)),
            );
        }
        if self.downloads.busy(game.id) {
            return (
                "dl",
                crate::tr!("Загрузки", "Downloads"),
                Msg::Show(Panel::Downloads),
            );
        }
        let action = if self.local.is_none() {
            Msg::Show(Panel::Demo(i))
        } else {
            let app = game.id;
            let users = self.launch_users(i);
            if self.local_only() || users.is_empty() {
                return ("info", crate::tr!("Подробнее", "Details"), Msg::Select(i));
            }
            let Some(user) = self.selected_from(i, &users) else {
                return (
                    "people",
                    crate::tr!("Выберите аккаунт", "Choose account"),
                    Msg::Show(Panel::Pick(i)),
                );
            };
            if game.installed {
                Msg::Play(app, user)
            } else {
                Msg::Install(app, user)
            }
        };
        if !game.installed {
            ("dl", crate::tr!("Установить", "Install"), action)
        } else if game.kind == 2 {
            ("play", crate::tr!("Открыть", "Open"), action)
        } else {
            ("play", crate::tr!("Играть", "Play"), action)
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
            crate::tr!("Аккаунт", "Account")
        } else {
            title
        };
        let label = self
            .label(title, if compact { 12. } else { 14. }, 17)
            .font(self.face(Weight::Semibold));
        let line = if w < 118. {
            row![label].align_y(Center)
        } else {
            row![icon(symbol, if compact { 13. } else { 15. }, 17), label]
                .align_y(Center)
                .spacing(if compact { 5 } else { 8 })
        };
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
        crate::motion::reveal(
            container(panel).align_bottom(h),
            g.id,
            g.installed,
            &action,
            self.prefs.animation.enabled(),
        )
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
                (true, 0) => crate::tr!("Личная копия", "Owned"),
                (true, _) => crate::tr!("Личная и Steam Family", "Owned and Steam Family"),
                _ => "Steam Family",
            };
            let note = if current {
                crate::tr_format!(
                    "{license}   ·   Сейчас в Steam",
                    "{license}   ·   Active in Steam"
                )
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
                self.avatar(user, 26., if access.own { "steam" } else { "people" }),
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
        if (self.panel == Panel::Details(i) || self.prefs.list && self.panel == Panel::Closed)
            && let Some(id) = selected
            && let Some(report) = local.info.reports.get(&id)
            && report
                .games
                .get(&self.db.games[i].id)
                .is_some_and(|a| a.family > 0)
        {
            let current = local.info.active == Some(id);
            let hint = if current {
                crate::tr!(
                    "Свободную копию Steam проверит при запуске.",
                    "Steam checks for a free copy at launch."
                )
            } else {
                crate::tr!(
                    "Для проверки Steam временно сменит аккаунт. Занятость копии проверяется при запуске.",
                    "Steam will switch accounts temporarily. Copy availability is checked at launch."
                )
            };
            let time = self.sync_time(report);
            let mut line = row![
                self.label(format!("{time}\n{hint}"), 12., GRAY)
                    .wrapping(text::Wrapping::Word)
                    .width(Fill)
            ]
            .spacing(8)
            .align_y(Center);
            if self.can_sync_all() {
                line = line.push(
                    self.btn(
                        self.label(crate::tr!("Проверить доступ", "Check access"), 13., WHITE),
                        Msg::VerifyAccess(i, id),
                        self.colors().raised,
                        self.colors().edge,
                    )
                    .padding([7, 9]),
                );
            }
            content = content.push(container(line).padding([4, 0]));
        }
        if self.save_error {
            content = content.push(
                self.label(
                    crate::tr!(
                        "Выбор сохранится только до выхода.",
                        "This choice is saved only for this session."
                    ),
                    12.,
                    GRAY,
                )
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
        let change = l.action == Action::Change;
        let remove = l.action == Action::Uninstall;
        let install = l.action == Action::Install;
        let (title, note): (&str, String) = match l.phase {
            Phase::Confirm if remove && l.quick => (
                crate::tr!("Удалить с этого компьютера?", "Uninstall from this PC?"),
                crate::tr!(
                    "Steam сразу удалит файлы игры для всех аккаунтов на этом ПК. Лицензия останется в библиотеке. Локальные данные и модификации могут быть потеряны. Это последнее подтверждение.",
                    "Steam will immediately remove the game files for every account on this PC. You’ll keep the license, but you may lose local data and mods. This is the final confirmation."
                ).into()
            ),
            Phase::Confirm if remove => (
                crate::tr!("Удалить с этого компьютера?", "Uninstall from this PC?"),
                crate::tr!(
                    "Steam удалит локальные файлы для всех аккаунтов на этом ПК. Лицензия останется в библиотеке. Несохранённые в облаке данные и модификации могут быть потеряны. Подтвердите удаление в Steam.",
                    "Steam will remove the local files for every account on this PC. You’ll keep the license, but you may lose mods and data that haven’t synced to the cloud. Confirm the uninstall in Steam."
                ).into()
            ),
            Phase::Confirm => {
                let from = l.original
                    .filter(|id| !self.prefs.hidden.contains(id))
                    .map(|id| self.user_label(id));
                let action = if let Some(user) = from {
                    crate::tr_format!(
                        "Сейчас в Steam — {user}. Для смены профиля Steam перезапустится. Текущие загрузки могут прерваться.",
                        "Steam is signed in as {user}. Switching accounts will restart Steam and may interrupt downloads."
                    )
                } else {
                    crate::tr!(
                        "Если Steam закрыт, GameJetty откроет его. Если вход уже начался, выберите нужный профиль в клиенте.",
                        "GameJetty will open Steam if necessary. If sign-in has already started, choose the correct account in Steam."
                    ).into()
                };
                if install && l.quick {
                    (crate::tr!("Сменить аккаунт для установки?", "Switch accounts to install?"),
                        crate::tr_format!(
                            "{action} После входа скачивание начнётся автоматически.",
                            "{action} The download will start automatically after sign-in."
                        ))
                } else if install {
                    (crate::tr!("Сменить аккаунт для установки?", "Switch accounts to install?"),
                        crate::tr_format!(
                            "{action} После входа выберите диск и подтвердите установку в Steam.",
                            "{action} After signing in, select a drive and confirm installation in Steam."
                        ))
                } else {
                    (crate::tr!("Перейти на другой аккаунт?", "Switch accounts?"),
                        crate::tr_format!(
                            "{action} У аккаунтов могут быть разные сохранения. Вход и Steam Guard выполняются в Steam.",
                            "{action} Saves can differ between accounts. Sign in and complete Steam Guard in Steam."
                        ))
                }
            }
            Phase::Cancelling => (
                crate::tr!("Отменяем действие…", "Cancelling…"),
                crate::tr!("Ждём завершения операции Steam.", "Waiting for Steam to finish.").into(),
            ),
            Phase::Switching => (
                crate::tr!("Переключаем Steam…", "Switching accounts…"),
                crate::tr!(
                    "Проверяем запущенные игры и ждём штатного завершения клиента.",
                    "Checking for running games and waiting for Steam to close."
                ).into(),
            ),
            Phase::Waiting => (
                crate::tr!("Ожидаем вход в Steam…", "Waiting for Steam sign-in…"),
                crate::tr!(
                    "При необходимости выберите нужный аккаунт и подтвердите Steam Guard. После входа GameJetty продолжит автоматически.",
                    "Select the intended account and approve Steam Guard if prompted. GameJetty will continue automatically after sign-in."
                ).into(),
            ),
            Phase::Checking if remove => (
                crate::tr!("Проверяем установку…", "Checking installation…"),
                crate::tr!(
                    "Убеждаемся, что игра не запущена.",
                    "Making sure the game isn’t running."
                ).into(),
            ),
            Phase::Checking if install && l.quick => (
                crate::tr!("Готовим установку…", "Preparing installation…"),
                crate::tr!(
                    "Проверяем доступ и отправляем запрос в Steam.",
                    "Checking access and sending a request to Steam."
                ).into(),
            ),
            Phase::Checking if install => (
                crate::tr!("Готовим установку…", "Preparing installation…"),
                crate::tr!(
                    "Проверяем доступ и открываем окно Steam.",
                    "Checking access and opening Steam."
                ).into(),
            ),
            Phase::Checking => (
                crate::tr!("Проверяем аккаунт…", "Checking account…"),
                crate::tr!(
                    "Проверяем профиль, доступ и установку игры.",
                    "Checking the profile, game access and installation."
                ).into(),
            ),
            Phase::Sent => (
                crate::tr!("Команда отправлена", "Request sent"),
                crate::tr!(
                    "Ждём подтверждения от Steam. Это окно можно закрыть.",
                    "Waiting for Steam to confirm. You can close this window."
                ).into(),
            ),
            Phase::Started if change=>(crate::tr!("Аккаунт выбран","Account selected"),crate::tr!("Steam подтвердил вход.","Steam confirmed sign-in.").into()),
            Phase::Started => (
                crate::tr!("Запущено в Steam", "Launched in Steam"),
                crate::tr!("Steam подтвердил запуск приложения.", "Steam confirmed the launch.").into(),
            ),
            Phase::Failed(msg) => (
                match l.action {
                    Action::Change=>crate::tr!("Смена аккаунта","Account switch"),
                    Action::Play => crate::tr!("Статус запуска", "Launch status"),
                    Action::Install => crate::tr!("Установка", "Installation"),
                    Action::Uninstall => crate::tr!("Удаление", "Uninstall"),
                },
                crate::launch::message(msg).into(),
            ),
        };
        let colors = self.colors();
        let card: El = if change {
            row![
                self.avatar(l.user, 36., "steam"),
                self.bold(self.user_label(l.user), 16.)
                    .wrapping(text::Wrapping::WordOrGlyph)
            ]
            .spacing(10)
            .align_y(Center)
            .into()
        } else {
            let Some(g) = self.db.games.get(l.index) else {
                return space().into();
            };
            let name = if remove {
                crate::tr_format!("На диске  ·  {}", "On disk  ·  {}", g.size)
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
            let cover = self.rounded_photo(&g.art.cover, 48, 72., CONTROL_RADIUS, colors.shell);
            row![cover, product].spacing(13).align_y(Center).into()
        };
        let mut info = column![
            self.bold(title, 19.),
            card,
            self.label(note, 14., 207).wrapping(text::Wrapping::Word)
        ]
        .spacing(15);
        let cancel = if l.phase.finished() || l.phase == Phase::Sent {
            crate::tr!("Закрыть", "Close")
        } else if l.phase == Phase::Confirm {
            crate::tr!("Отмена", "Cancel")
        } else {
            crate::tr!("Отменить", "Cancel")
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
                            crate::tr!("Удалить с ПК", "Uninstall")
                        } else if remove {
                            crate::tr!("Перейти к удалению", "Continue in Steam")
                        } else {
                            crate::tr!("Продолжить", "Continue")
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
