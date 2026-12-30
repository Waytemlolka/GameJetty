use super::*;
use crate::{Step, i18n::Language, tr, tr_format};
use iced::widget::column;

fn sections() -> [(Panel, &'static str, &'static str); 6] {
    [
        (Panel::Options, "settings", tr!("Основные", "General")),
        (
            Panel::Appearance,
            "appearance",
            tr!("Внешний вид", "Appearance"),
        ),
        (Panel::Steam, "people", tr!("Аккаунты", "Accounts")),
        (Panel::Library, "lib", tr!("Библиотека", "Library")),
        (Panel::Privacy, "drive", tr!("Данные", "Data")),
        (Panel::About, "info", tr!("О программе", "About")),
    ]
}

fn line(shade: u8) -> El {
    container(space())
        .width(Fill)
        .height(1)
        .style(move |_| surface(shade, 0, 0.))
        .into()
}

impl App {
    pub(super) fn settings_window(&self) -> El {
        let colors = self.colors();
        let mut nav = column![
            container(self.bold(tr!("Настройки", "Settings"), 19.)).padding([8, 10]),
            v(9.)
        ]
        .spacing(3);
        let mut heading = "";
        for (page, symbol, title) in sections() {
            let active = self.panel == page
                || page == Panel::Privacy
                    && matches!(self.panel, Panel::Erase(_) | Panel::Archive(..));
            let tint = if active { WHITE } else { 194 };
            if active {
                heading = title;
            }
            let item = row![
                icon(symbol, 17., tint),
                self.label(title, 14., tint).font(self.face(if active {
                    Weight::Semibold
                } else {
                    Weight::Normal
                }))
            ]
            .spacing(10)
            .align_y(Center);
            nav = nav.push(
                self.btn(
                    container(item).center_y(36).padding([0, 10]),
                    Msg::Show(page),
                    if active { colors.selected } else { 0 },
                    0,
                )
                .width(Fill),
            );
        }
        let note = if self.save_error && self.file.is_none() {
            tr!(
                "Ошибка чтения settings.json. Проверьте файл и перезапустите GameJetty.",
                "Could not read settings.json. Check the file and restart GameJetty."
            )
        } else if self.local.as_ref().is_some_and(|l| l.inspect) {
            tr!(
                "Только просмотр. Настройки не сохраняются.",
                "Read-only mode. Settings will not be saved."
            )
        } else if self.library_error {
            tr!(
                "Избранное и коллекции не сохранены. Изменения действуют до выхода.",
                "Favorites and collections could not be saved. Changes will be lost on exit."
            )
        } else if self.save_error {
            tr!(
                "Не удалось сохранить настройки. Изменения действуют до выхода.",
                "Could not save settings. Changes will be lost on exit."
            )
        } else if self.local.is_some() {
            tr!(
                "Настройки сохраняются на этом ПК.",
                "Settings are saved on this PC."
            )
        } else {
            tr!(
                "Деморежим. Изменения действуют до выхода.",
                "Demo mode. Changes will be lost on exit."
            )
        };
        nav = nav.push(space().height(Fill)).push(
            container(
                self.label(
                    note,
                    12.,
                    if self.save_error || self.library_error {
                        WHITE
                    } else {
                        157
                    },
                )
                .wrapping(text::Wrapping::Word),
            )
            .padding([7, 10]),
        );
        let wide = self.size.width >= 950.;
        let left = container(nav)
            .width(if wide { 206 } else { 186 })
            .height(Fill)
            .padding([14, 10]);
        let head = row![
            self.bold(heading, 21.),
            gap(),
            self.square("close", Msg::Show(Panel::Closed), false, 30.)
        ]
        .align_y(Center);
        let body = match self.panel {
            Panel::Options | Panel::Appearance | Panel::Library => self.choices_page(),
            Panel::Steam => self.accounts_page(),
            Panel::Privacy => self.data_page(),
            Panel::Erase(which) => self.confirm_erase_page(which),
            Panel::Archive(id, page) => self.archive_page(id, page),
            Panel::About => self.about_page(),
            _ => unreachable!(),
        };
        let margin = if wide { 28. } else { 20. };
        let scroll = rail(container(body).width(Fill).padding(iced::Padding {
            top: 8.,
            bottom: 18.,
            left: margin,
            right: margin,
        }))
        .width(Fill)
        .height(Fill)
        .id("settings");
        let scroll = smooth(if self.dropdown.is_some() {
            scroll.on_scroll(|_| Msg::Dismiss)
        } else {
            scroll
        });
        let right = container(column![
            container(head).padding([0., margin]).height(42),
            scroll
        ])
        .padding(iced::Padding {
            top: 18.,
            bottom: 10.,
            ..Default::default()
        })
        .width(Fill)
        .height(Fill)
        .style(move |_| surface(colors.dialog, colors.edge, PANEL_RADIUS - 1.));
        container(row![left, right].height(Fill))
            .width((self.size.width - 44.).min(888.))
            .height((self.size.height - crate::frame::HEIGHT as f32 - 44.).min(518.))
            .padding(1)
            .style(move |_| container::Style {
                shadow: iced::Shadow {
                    color: Color::BLACK.scale_alpha(0.5),
                    offset: iced::Vector::new(0., 8.),
                    blur_radius: 24.,
                },
                ..surface(colors.shell, colors.divider + 12, PANEL_RADIUS)
            })
            .into()
    }
    fn description(&self, note: &str) -> El {
        self.label(note, 13., GRAY)
            .wrapping(text::Wrapping::WordOrGlyph)
            .into()
    }
    fn data_action(&self, label: &str, msg: Msg) -> El {
        self.btn(
            self.label(label, 13., 226),
            msg,
            0,
            self.colors().edge.max(54),
        )
        .padding([6, 10])
        .into()
    }
    fn data_page(&self) -> El {
        use crate::storage::Scope;
        let Some(local) = &self.local else {
            return self.description(tr!(
                "В деморежиме GameJetty не читает Steam и не сохраняет изменения.",
                "In demo mode, GameJetty does not read Steam data or save changes."
            ));
        };
        let divider = self.colors().divider;
        let mut body = column![].spacing(10);
        if let Some(note) = self.privacy_note {
            body = body.push(self.label(note, 13., WHITE).wrapping(text::Wrapping::Word));
        }
        let mode = if local.inspect {
            tr!("Только просмотр", "Read-only mode")
        } else if self.local_only() {
            tr!("Только локальные данные", "Local data only")
        } else {
            tr!("Управление Steam включено", "Steam controls enabled")
        };
        let mut mode_row = row![self.section_label("steam", mode)]
            .align_y(Center)
            .spacing(8);
        if !local.inspect {
            mode_row = mode_row
                .push(gap())
                .push(self.data_action(tr!("Настроить", "Configure"), Msg::Show(Panel::Options)));
        }
        let explanation = if local.inspect {
            tr!(
                "Изменения не сохраняются. Чтобы управлять Steam, откройте GameJetty в обычном режиме.",
                "Changes will not be saved. Restart GameJetty in normal mode to control Steam."
            )
        } else if self.local_only() {
            tr!(
                "Для обновления списков, установки и запуска игр разрешите управление Steam в разделе «Основные».",
                "Enable Steam controls in General to refresh accounts, install games and play."
            )
        } else {
            tr!(
                "Библиотеки и настройки хранятся на этом ПК. По вашей команде клиент Steam может подключаться к сети и вести свой журнал.",
                "Libraries and settings stay on this PC. Steam may go online and record activity when you use it."
            )
        };
        body = body
            .push(mode_row)
            .push(self.description(explanation))
            .push(v(2.))
            .push(self.section_label("people", tr!("Данные профилей", "Account data")))
            .push(line(divider));
        let saved = self.saved_users();
        if saved.is_empty() {
            body = body.push(self.description(if local.scanning {
                tr!("Идёт проверка…", "Checking…")
            } else {
                tr!("Сохранённых данных профилей нет.", "No saved account data.")
            }));
        }
        for id in saved {
            let hidden = self.prefs.hidden.contains(&id);
            let name = if hidden {
                tr!("Скрытый профиль", "Hidden account").into()
            } else if self.profile(id).is_some() {
                self.user_label(id)
            } else {
                self.prefs
                    .aliases
                    .get(&id)
                    .cloned()
                    .unwrap_or_else(|| tr!("Профиль Steam", "Steam account").into())
            };
            let status = if local.info.damaged.contains(&id) {
                tr!("Не удалось прочитать файл", "Could not read file").into()
            } else if hidden {
                tr!("Скрыт в GameJetty", "Hidden in GameJetty").into()
            } else if let Some(r) = self.archive(id) {
                tr_format!(
                    "Нет входа  ·  {} поз.",
                    "Signed out  ·  Items · {}",
                    r.games.len()
                )
            } else if let Some(r) = local.info.reports.get(&id) {
                tr_format!(
                    "{} поз.  ·  {}",
                    "Items · {}  ·  {}",
                    r.games.len(),
                    super::age(r.age_seconds)
                )
            } else {
                tr!("Сохранены настройки", "Settings saved").into()
            };
            let title = column![
                self.label(name, 14., WHITE)
                    .wrapping(text::Wrapping::WordOrGlyph),
                self.label(format!("•••• {:04}  ·  {status}", id % 10000), 12., GRAY)
                    .wrapping(text::Wrapping::Word)
            ]
            .width(Fill)
            .spacing(3);
            let mut item = row![title].spacing(8).align_y(Center);
            if self.archive(id).is_some() {
                item = item.push(self.data_action(
                    tr!("Список AppID", "View AppIDs"),
                    Msg::Show(Panel::Archive(id, 0)),
                ));
            }
            if !local.inspect {
                item = item.push(self.data_action(
                    tr!("Забыть…", "Forget…"),
                    Msg::Show(Panel::Erase(Scope::Profile(id))),
                ));
            }
            body = body.push(item).push(line(divider));
        }
        if !local.inspect {
            let actions = row![
                self.section_label("drive", tr!("Все данные GameJetty", "All GameJetty data")),
                gap(),
                self.data_action(
                    tr!("Очистить…", "Clear…"),
                    Msg::Show(Panel::Erase(Scope::All))
                )
            ]
            .spacing(10)
            .align_y(Center);
            body = body.push(v(2.)).push(actions).push(self.description(
                tr!("Очистка удалит настройки, списки игр, избранное и коллекции. Файлы Steam и установленные игры сохранятся.", "This removes preferences, game lists, favorites and collections. Your Steam files and installed games will stay on this PC."),
            ));
        }
        body.into()
    }
    fn confirm_erase_page(&self, which: crate::storage::Scope) -> El {
        use crate::storage::Scope;
        let (heading, details, verb) = match which {
            Scope::All => (
                tr!("Очистить данные GameJetty?", "Clear GameJetty data?").into(),
                tr!(
                    "Будут удалены настройки, локальные списки игр всех профилей, избранное и коллекции. GameJetty закроется. При следующем открытии программа заново найдёт профили и установленные игры.",
                    "This will delete your preferences, offline game lists for all accounts, favorites and collections. GameJetty will close and detect accounts and installed games again on next launch."
                ),
                tr!("Очистить и выйти", "Clear and exit"),
            ),
            Scope::Profile(id) => (
                tr_format!(
                    "Забыть профиль •••• {:04}?",
                    "Forget account •••• {:04}?",
                    id % 10_000
                ),
                tr!(
                    "Будут удалены локальный список игр, имя и настройки запуска этого профиля. Избранное, коллекции и другие аккаунты сохранятся. Профиль останется виден, пока он есть в Steam.",
                    "This removes the local game list, nickname and launch preferences for this account. It stays in Steam. Your favorites, collections and other accounts will be kept."
                ),
                tr!("Забыть профиль", "Forget account"),
            ),
        };
        let mut body = column![
            self.bold(heading, 18.)
                .wrapping(text::Wrapping::WordOrGlyph),
            self.description(details),
            self.description(tr!(
                "Это действие нельзя отменить. Файлы Steam и сами игры останутся на месте.",
                "This cannot be undone. Your Steam files and installed games will stay on this PC."
            )),
            line(self.colors().divider)
        ]
        .spacing(14);
        // Keep destructive confirmation away from the original right-aligned trigger.
        let mut actions = row![].align_y(Center);
        if let Some(note) = self.erase_obstacle(which) {
            body = body.push(self.description(note));
        } else {
            actions = actions.push(
                self.btn(self.label(verb, 13., WHITE), Msg::Erase(which), 54, 79)
                    .padding([7, 13]),
            );
        }
        body.push(
            actions
                .push(gap())
                .push(self.data_action(tr!("Отмена", "Cancel"), Msg::Show(Panel::Privacy))),
        )
        .into()
    }
    fn archive_page(&self, id: u64, page: usize) -> El {
        const PER_PAGE: usize = 24;
        let Some(saved) = self.archive(id) else {
            return self.description(tr!(
                "Список недоступен. Вернитесь в раздел «Данные».",
                "The list is unavailable. Go back to Data."
            ));
        };
        let pages = saved.games.len().div_ceil(PER_PAGE).max(1);
        let page = page.min(pages - 1);
        let mut nav = row![
            self.data_action(tr!("К данным", "Back to Data"), Msg::Show(Panel::Privacy)),
            gap()
        ]
        .align_y(Center)
        .spacing(10);
        if page > 0 {
            nav =
                nav.push(self.square("prev", Msg::Show(Panel::Archive(id, page - 1)), false, 28.));
        }
        nav = nav.push(self.label(format!("{} / {pages}", page + 1), 13., GRAY));
        if page + 1 < pages {
            nav =
                nav.push(self.square("next", Msg::Show(Panel::Archive(id, page + 1)), false, 28.));
        }
        let mut body=column![
            nav,
            self.bold(tr_format!("Снимок •••• {:04}  ·  {}", "Snapshot •••• {:04}  ·  {}",id%10000,super::age(saved.age_seconds)),15.),
            self.description(tr!("Steam не подтвердил профиль. В локальном списке могут быть скрытые позиции. Для запуска войдите в Steam и обновите библиотеку.", "Steam could not confirm this account. This list may include hidden titles. Sign in to Steam and refresh your library to play.")),
            line(self.colors().divider)
        ].spacing(10);
        for (app, access) in saved.games.iter().skip(page * PER_PAGE).take(PER_PAGE) {
            let label = match (access.own, access.family > 0) {
                (true, true) => tr!("Своя и Steam Family", "Owned and Steam Family"),
                (true, false) => tr!("Своя", "Owned"),
                _ => "Steam Family",
            };
            body = body.push(row![
                self.label(format!("AppID {app}"), 13., 215),
                gap(),
                self.label(label, 13., GRAY)
            ]);
        }
        body.into()
    }
    fn about_page(&self) -> El {
        let colors = self.colors();
        let badge = container(self.label(concat!("v", env!("CARGO_PKG_VERSION")), 13., 217))
            .padding([4, 9])
            .style(move |_| surface(colors.selected, 0, 12.));
        let product = row![
            self.brand(),
            badge,
            gap(),
            self.label("Windows  ·  Rust", 13., GRAY)
        ]
        .align_y(Center)
        .spacing(10);
        let note = if self.local.is_some() {
            tr!(
                "Здесь собраны личные и семейные игры из локальных списков Steam. В карточке игры можно выбрать аккаунт для запуска. Результат сверки GJCheck доступен в разделе «Аккаунты».",
                "Explore your own games and those shared by Steam Family. Choose a launch account on the game page. See Accounts for GJCheck results."
            )
        } else {
            tr!(
                "В деморежиме используются вымышленные игры и аккаунты. GameJetty не сканирует Steam.",
                "Demo mode uses fictional games and accounts. GameJetty does not scan Steam."
            )
        };
        column![
            container(product)
                .padding([14, 16])
                .width(Fill)
                .style(move |_| surface(colors.raised, colors.edge, PANEL_RADIUS)),
            self.description(note),
            self.data_action(
                tr!("Пройти знакомство", "Take the tour"),
                Msg::Show(Panel::Welcome(Step::Welcome))
            ),
            line(colors.edge),
            self.update_options(),
            line(colors.edge),
            self.section_label("appearance", tr!("Шрифты", "Fonts")),
            self.description(tr!(
                "Geist и Inter распространяются по лицензии SIL Open Font License 1.1.",
                "Geist and Inter are licensed under the SIL Open Font License 1.1."
            ))
        ]
        .spacing(14)
        .into()
    }
    fn update_options(&self) -> El {
        use crate::releases::Status;
        use crate::updates::Error;
        let mut body = column![].spacing(8);
        let mut heading = row![
            self.section_label("refresh", tr!("Обновления", "Updates")),
            gap()
        ]
        .align_y(Center);
        if !self.can_check_updates() {
            return body.push(heading).push(self.description(
                if self.local_only() || self.local.is_none() {
                    tr!("Проверка доступна в обычном режиме с разрешённым управлением Steam.", "To check for updates, open GameJetty in normal mode with Steam controls enabled.")
                } else {
                    tr!("Проверьте доступ к настройкам и перезапустите GameJetty.", "Check access to preferences and restart GameJetty.")
                }
            )).into();
        }
        let status = &self.releases.status;
        if *status != Status::Checking {
            heading = heading.push(self.data_action(
                tr!("Проверить обновления", "Check for updates"),
                Msg::CheckUpdates,
            ));
        }
        body = body.push(heading);
        let note = match status {
            Status::Idle if !crate::updates::configured() => tr!(
                "Проверка станет доступна после подключения репозитория GameJetty на GitHub.",
                "Update checks will be available once the GameJetty GitHub repository is linked."
            ),
            Status::Idle => tr!(
                "Проверять новые версии на GitHub можно вручную или при запуске.",
                "Check GitHub for new versions manually or at startup."
            ),
            Status::Checking => tr!("Проверяем GitHub…", "Checking GitHub…"),
            Status::Current => tr!("У вас последняя версия.", "GameJetty is up to date."),
            Status::Failed(Error::Unconfigured) => tr!(
                "Адрес релизов ещё не задан. Запрос не отправлен.",
                "No release repository is configured. No request was sent."
            ),
            Status::Failed(Error::Unavailable) => tr!(
                "GitHub или релиз недоступен. Попробуйте позже.",
                "GitHub or the release is unavailable. Try again later."
            ),
            Status::Failed(Error::Invalid) => tr!(
                "Не удалось прочитать версию релиза.",
                "Could not read the release version."
            ),
            Status::Available(version) => {
                body = body.push(
                    row![
                        self.bold(
                            tr_format!("Доступна v{version}", "Version {version} available"),
                            14.
                        ),
                        gap(),
                        self.data_action(
                            tr!("Открыть на GitHub", "View on GitHub"),
                            Msg::ReleasePage
                        )
                    ]
                    .align_y(Center),
                );
                tr!(
                    "Загрузите обновление со страницы релизов.",
                    "Download the update from the releases page."
                )
            }
        };
        let auto = self.prefs.auto_updates;
        let toggle = self.data_action(
            if auto {
                tr!("Вкл", "On")
            } else {
                tr!("Выкл", "Off")
            },
            Msg::AutoUpdates(!auto),
        );
        body.push(self.description(note))
            .push(row![self.label(tr!("Уведомлять при запуске", "Notify at startup"), 14., WHITE), gap(),toggle].align_y(Center))
            .push(self.description(tr!(
                "Не чаще раза в сутки. GitHub видит ваш IP. Данные Steam не отправляются. Установка только вручную.",
                "At most once a day. GitHub sees your IP address. No Steam data is sent. Installation is manual."
            ))).into()
    }
    pub(super) fn friend_button(&self, id: u64) -> El {
        let copied = self.copied_friend == Some(id);
        let (symbol, caption, hint) = if copied {
            (
                "check",
                tr!("Готово", "Copied"),
                tr!("Код друга скопирован", "Friend code copied"),
            )
        } else {
            (
                "copy",
                tr!("Код друга", "Friend code"),
                tr!("Скопировать код друга", "Copy friend code"),
            )
        };
        let wide = self.size.width >= 950.;
        let colors = self.colors();
        let mut content = row![icon(symbol, 15., 218)].align_y(Center).spacing(6);
        if wide {
            content = content.push(self.label(caption, 13., 218));
        }
        let button = self.btn(
            container(content)
                .center_x(if wide { 100 } else { 30 })
                .center_y(28),
            Msg::CopyFriendCode(id),
            if copied { colors.selected } else { 0 },
            colors.divider + 9,
        );
        widget::tooltip(
            button,
            container(self.label(hint, 12., WHITE))
                .padding(7)
                .style(move |_| surface(colors.raised, colors.divider + 9, CONTROL_RADIUS)),
            widget::tooltip::Position::Top,
        )
        .gap(4)
        .delay(iced::time::Duration::from_millis(300))
        .into()
    }

    fn accounts_page(&self) -> El {
        let Some(local) = &self.local else {
            return self.description(tr!("В деморежиме используются примеры аккаунтов. Чтобы увидеть свои профили Steam, откройте GameJetty в обычном режиме.", "This demo uses sample accounts. Start GameJetty in normal mode to see your Steam accounts."));
        };
        let colors = self.colors();
        let mut body = column![].spacing(9);
        let status = if local.scanning {
            tr!("Идёт сканирование…", "Scanning…").into()
        } else if local.stale {
            tr!(
                "Не удалось обновить. Показаны предыдущие данные.",
                "Refresh failed. Showing previous data."
            )
            .into()
        } else if !local.info.found {
            tr!("Steam не найден", "Steam not found").into()
        } else {
            tr_format!(
                "Установлено на ПК   ·   {}",
                "Installed on this PC   ·   {}",
                self.db.count(Filter::Installed)
            )
        };
        body = body.push(
            row![
                self.label(status, 13., GRAY)
                    .width(Fill)
                    .wrapping(text::Wrapping::Word),
                self.refresh_button()
            ]
            .align_y(Center)
            .spacing(10),
        );
        if !local.info.archives.is_empty() || !local.info.damaged.is_empty() {
            body = body.push(self.data_action(
                tr!(
                    "Недоступные профили и файлы",
                    "Unavailable accounts and files"
                ),
                Msg::Show(Panel::Privacy),
            ));
        }
        if self.local_only() {
            body = body.push(self.data_action(
                tr!("Только локальные данные", "Local data only"),
                Msg::Show(Panel::Privacy),
            ));
        } else if let Some(active) = local
            .info
            .active
            .and_then(|id| self.profile(id))
            .filter(|p| !self.prefs.hidden.contains(&p.id))
        {
            let name = self.prefs.name(active);
            let action = if local.importing {
                tr!("Получаем игры…", "Fetching games…")
            } else if local.info.reports.contains_key(&active.id) {
                tr!("Обновить игры", "Refresh games")
            } else {
                tr!("Загрузить игры", "Import games")
            };
            let button = self
                .btn(
                    container(
                        self.label(format!("{action}  ·  {name}"), 14., WHITE)
                            .wrapping(text::Wrapping::WordOrGlyph),
                    )
                    .center_x(Fill)
                    .padding(8),
                    Msg::Import(active.id),
                    colors.selected,
                    colors.divider + 17,
                )
                .width(Fill);
            let hint = tr!(
                "Steam выполнит licenses_print и запишет ответ в свой журнал. GameJetty сохранит на ПК только AppID и тип доступа.",
                "Steam will run licenses_print and log the results. GameJetty only saves AppIDs and access types on this PC."
            );
            body = body
                .push(button)
                .push(self.label(hint, 12., GRAY).wrapping(text::Wrapping::Word));
        } else {
            body = body.push(self.label(
                tr!(
                    "Войдите в видимый аккаунт Steam для загрузки игр.",
                    "Sign in to a visible Steam account to import games."
                ),
                13.,
                219,
            ))
        }
        if let Some(note) = local.import_notice() {
            body = body.push(
                self.label(note, 13., WHITE)
                    .wrapping(text::Wrapping::WordOrGlyph),
            )
        }
        body = body
            .push(self.steam_profiles(false))
            .push(v(2.))
            .push(self.description(tr!("В профиле видны личные и семейные игры. В «Ещё на ПК» отдельно посчитаны установки без подтверждённого доступа. Steam учитывает их в GJCheck.", "Accounts show owned and shared games. Other installations without confirmed access count separately toward GJCheck.")));
        if !local.info.folders.is_empty() {
            body = body
                .push(v(4.))
                .push(self.section_label("drive", tr!("Папки библиотек", "Library folders")));
        }
        for path in &local.info.folders {
            body = body.push(
                row![
                    icon("folder", 16., GRAY),
                    self.label(path.display().to_string(), 13., 204)
                        .wrapping(text::Wrapping::WordOrGlyph)
                ]
                .spacing(9),
            )
        }
        if local.info.problems > 0 {
            body = body.push(
                self.label(
                    tr_format!(
                        "Пропущено недоступных или неполных записей: {}",
                        "Skipped incomplete or unavailable entries · {}",
                        local.info.problems
                    ),
                    13.,
                    GRAY,
                )
                .wrapping(text::Wrapping::Word),
            )
        }

        body.into()
    }
}

const PICKER_WIDTH: f32 = 186.;
const PICKER_HEIGHT: f32 = 30.;
const ITEM_HEIGHT: f32 = 34.;
const MENU_PAD: f32 = 5.;
const MENU_EXTRA_WIDTH: f32 = 30.;

fn menu_height(items: usize) -> f32 {
    MENU_PAD * 2. + ITEM_HEIGHT * items as f32
}

// The menu starts directly above its picker. Choose a side using the actual
// visible rectangle, which already includes the scroll offset and window scale.
fn menu_offset(menu: iced::Rectangle, viewport: iced::Rectangle) -> iced::Vector {
    let below = menu.height + PICKER_HEIGHT + MENU_PAD;
    let fits_below = menu.y + below + menu.height + MENU_PAD <= viewport.y + viewport.height;
    iced::Vector::new(0., if fits_below { below } else { -MENU_PAD })
}

struct Setting {
    group: Option<(&'static str, &'static str)>,
    name: &'static str,
    hint: &'static str,
    values: Vec<(&'static str, Msg)>,
    active: usize,
}

impl Setting {
    fn new(
        name: &'static str,
        hint: &'static str,
        values: impl IntoIterator<Item = (&'static str, Msg)>,
        active: usize,
    ) -> Self {
        Self {
            group: None,
            name,
            hint,
            values: values.into_iter().collect(),
            active,
        }
    }
    fn group(mut self, icon: &'static str, title: &'static str) -> Self {
        self.group = Some((icon, title));
        self
    }
    fn visibility(name: &'static str, hint: &'static str, shown: bool, action: Msg) -> Self {
        Self::new(
            name,
            hint,
            [
                (tr!("Показывать", "Show"), action.clone()),
                (tr!("Скрывать", "Hide"), action),
            ],
            usize::from(!shown),
        )
    }
}

impl App {
    fn setting_rows(&self) -> Vec<Setting> {
        let p = &self.prefs;
        match self.panel {
            Panel::Appearance => vec![
                Setting::new(
                    tr!("Тема", "Theme"),
                    tr!(
                        "Цвет фона библиотеки и меню.",
                        "Background colors for the library and menus."
                    ),
                    [
                        (
                            tr!("Тёмно-серая", "Dark gray"),
                            Msg::Appearance(Appearance::Dark),
                        ),
                        ("OLED Black", Msg::Appearance(Appearance::Oled)),
                    ],
                    usize::from(p.appearance == Appearance::Oled),
                ),
                Setting::new(
                    tr!("Шрифт", "Font"),
                    tr!(
                        "Для меню, названий игр и подписей.",
                        "Used for menus, titles and labels."
                    ),
                    [
                        ("Geist", Msg::Typeface(Typeface::Geist)),
                        ("Inter", Msg::Typeface(Typeface::Inter)),
                    ],
                    usize::from(p.typeface == Typeface::Inter),
                ),
                Setting::new(
                    tr!("Размер интерфейса", "Interface density"),
                    tr!(
                        "Высота строк и отступы между элементами.",
                        "Row height and spacing between items."
                    ),
                    [
                        (tr!("Компактный", "Compact"), Msg::Density(Density::Compact)),
                        (
                            tr!("Стандартный", "Standard"),
                            Msg::Density(Density::Standard),
                        ),
                    ],
                    usize::from(!self.compact()),
                ),
            ],
            Panel::Options => {
                let mut rows = vec![
                    Setting::new(
                        tr!("Язык", "Language"),
                        tr!("Меняется сразу во всём приложении.", "Applies immediately throughout the app."),
                        [
                            ("Русский", Msg::Language(Language::Russian)),
                            ("English", Msg::Language(Language::English)),
                        ],
                        usize::from(p.language == Language::English),
                    ).group("settings", tr!("Интерфейс", "Interface")),
                    Setting::new(
                        tr!("Управление Steam", "Steam controls"),
                        tr!("В локальном режиме доступны просмотр и коллекции. Команды Steam и проверка обновлений отключены.", "Local mode lets you browse and manage collections. Steam commands and update checks are off."),
                        [
                            (tr!("Разрешено", "Enabled"), Msg::LocalOnly(false)),
                            (tr!("Только локально", "Local only"), Msg::LocalOnly(true)),
                        ],
                        usize::from(self.local_only()),
                    ).group("steam", "Steam"),
                    Setting::new(
                        tr!("Установка и удаление", "Install and uninstall"),
                        tr!("Быстрая установка начинается сразу. Удаление нужно подтвердить в GameJetty.", "Quick installs start immediately. Confirm uninstall requests in GameJetty."),
                        [
                            (tr!("Быстро", "Quick"), Msg::QuickStorage(true)),
                            (tr!("Через Steam", "Via Steam"), Msg::QuickStorage(false)),
                        ],
                        usize::from(!p.quick_storage),
                    ),
                    Setting::new(
                        tr!("Сворачивать Steam в трей", "Minimize Steam to tray"),
                        tr!("При открытии GameJetty и после команд, если управление Steam разрешено.", "On startup and after commands when Steam controls are enabled."),
                        [
                            (tr!("Вкл", "On"), Msg::SteamTray(true)),
                            (tr!("Выкл", "Off"), Msg::SteamTray(false)),
                        ],
                        usize::from(!p.steam_tray),
                    ),
                    Setting::new(
                        tr!("Кнопка «×»", "Close button (×)"),
                        tr!("Кнопка «−» всегда сворачивает окно на панель задач.", "The minimize button (−) always sends the window to the taskbar."),
                        [
                            (tr!("В трей", "To tray"), Msg::CloseTray(true)),
                            (tr!("Выйти", "Exit"), Msg::CloseTray(false)),
                        ],
                        usize::from(!p.close_to_tray),
                    ).group("screen", tr!("Окно и запуск игр", "Window and game launch")),
                    Setting::new(
                        tr!("После запуска игры", "After launching a game"),
                        tr!("Что делать с окном GameJetty, когда Steam подтвердит запуск.", "What to do with GameJetty once Steam confirms the launch."),
                        [
                            (tr!("На панель задач", "To taskbar"), Msg::MinimizeAfterGame(true)),
                            (tr!("Оставить окно", "Keep open"), Msg::MinimizeAfterGame(false)),
                        ],
                        usize::from(!p.minimize_after_game),
                    ),
                    Setting::new(
                        tr!("Быстрый запуск", "Quick launch"),
                        tr!("Последняя игра над разделом «Все игры».", "Show the last game above All games."),
                        [
                            (tr!("Скрыть", "Hide"), Msg::Resume(0)),
                            (tr!("Строка", "Compact row"), Msg::Resume(1)),
                            (tr!("Баннер", "Banner"), Msg::Resume(2)),
                        ],
                        p.resume,
                    ),
                    Setting::visibility(
                        tr!("Видимость панели", "Sidebar visibility"),
                        tr!("В узком окне панель открывается кнопкой у поиска.", "In narrow windows, use the button next to search."),
                        p.sidebar,
                        Msg::Sidebar(!p.sidebar),
                    ).group("sidebar", tr!("Боковая панель", "Sidebar")),
                ];
                for (i, hint) in [
                    tr!(
                        "Все игры, установленные и избранное.",
                        "All games, installed games and favorites."
                    ),
                    tr!("Папки с выбранными играми.", "Folders of selected games."),
                    tr!("Профили и их библиотеки.", "Accounts and their libraries."),
                ]
                .into_iter()
                .enumerate()
                {
                    rows.push(Setting::visibility(
                        group_names()[i],
                        hint,
                        p.enabled[i],
                        Msg::Toggle(i),
                    ));
                }
                rows
            }
            Panel::Library => {
                let mut order = vec![
                    (
                        tr!("Сначала недавние", "Most recent"),
                        Msg::Order(Sort::Recent),
                    ),
                    (tr!("По названию", "Name"), Msg::Order(Sort::Name)),
                ];
                if self.local.is_none() {
                    order.push((tr!("По времени", "Playtime"), Msg::Order(Sort::Hours)))
                }
                vec![
                    Setting::new(
                        tr!("Режим просмотра", "Library view"),
                        tr!(
                            "Сетка обложек или список с описанием.",
                            "Cover grid or list with details."
                        ),
                        [
                            (tr!("Сетка", "Grid"), Msg::Layout(false)),
                            (tr!("Список", "List"), Msg::Layout(true)),
                        ],
                        usize::from(p.list),
                    ),
                    Setting::new(
                        tr!("Размер обложек", "Cover size"),
                        tr!(
                            "Выбор размера включает сетку.",
                            "Selecting a size switches to grid view."
                        ),
                        [
                            (tr!("Маленькие", "Small"), Msg::CoverSize(CoverSize::Small)),
                            (tr!("Обычные", "Medium"), Msg::CoverSize(CoverSize::Normal)),
                            (tr!("Крупные", "Large"), Msg::CoverSize(CoverSize::Large)),
                        ],
                        match p.cover_size {
                            CoverSize::Small => 0,
                            CoverSize::Normal => 1,
                            CoverSize::Large => 2,
                        },
                    ),
                    Setting::new(
                        tr!("Сортировка", "Sort order"),
                        tr!(
                            "В каком порядке показывать игры.",
                            "How to order games and apps."
                        ),
                        order,
                        match self.db.sort {
                            Sort::Recent => 0,
                            Sort::Name => 1,
                            Sort::Hours => 2,
                        },
                    ),
                ]
            }
            _ => vec![],
        }
    }

    pub(crate) fn dropdown_key(
        &mut self,
        index: usize,
        key: iced::keyboard::key::Named,
    ) -> iced::Task<Msg> {
        use iced::keyboard::key::Named;
        if let Some(setting) = self.setting_rows().get(index) {
            let count = setting.values.len();
            let pos = self.cursor.filter(|&i| i < count).unwrap_or(setting.active);
            match key {
                Named::ArrowUp => self.cursor = Some((pos + count - 1) % count),
                Named::ArrowDown => self.cursor = Some((pos + 1) % count),
                Named::Enter => {
                    return self.update(if pos == setting.active {
                        Msg::Dismiss
                    } else {
                        setting.values[pos].1.clone()
                    });
                }
                _ => (),
            }
        }
        iced::Task::none()
    }

    fn option_label(&self, (title, action): &(&'static str, Msg)) -> El {
        let mut line = row![].align_y(Center).spacing(7);
        let mut label = self.label(*title, 13., WHITE);
        match action {
            Msg::Appearance(theme) => {
                let palette = theme.colors();
                let swatch = container(
                    container(space())
                        .width(13)
                        .height(11)
                        .style(move |_| surface(palette.library, 60, 3.)),
                )
                .align_right(25)
                .center_y(18)
                .padding([0, 3])
                .style(move |_| surface(palette.shell + 14, 81, 5.));
                line = line.push(swatch)
            }
            Msg::Typeface(font) => {
                let family = Font::with_name(match font {
                    Typeface::Geist => "Geist",
                    Typeface::Inter => "Inter",
                });
                line = line.push(self.label("Aa", 13., GRAY).font(family));
                label = label.font(family);
            }
            Msg::Layout(list) => {
                line = line.push(icon(if *list { "list" } else { "grid" }, 15., GRAY))
            }
            Msg::Order(_) => line = line.push(icon("sort", 14., GRAY)),
            _ => (),
        }
        line.push(label).into()
    }
    fn selector(&self, setting: &Setting, index: usize) -> El {
        let colors = self.colors();
        let open = self.dropdown == Some(index);
        let target = row![
            self.option_label(&setting.values[setting.active]),
            gap(),
            icon(if open { "up" } else { "down" }, 13., GRAY)
        ]
        .align_y(Center);
        let picker = container(target)
            .padding([0, 12])
            .center_y(PICKER_HEIGHT)
            .width(PICKER_WIDTH)
            .style(move |_| {
                surface(
                    if open { colors.selected } else { colors.dialog },
                    if open { 118 } else { colors.divider + 10 },
                    PICKER_HEIGHT / 2.,
                )
            });
        let mut control = stack![picker];
        if open {
            control = control.push(self.dropdown_menu(setting));
        }
        let caption = column![
            self.label(setting.name, 14., WHITE)
                .font(self.face(Weight::Medium))
                .wrapping(text::Wrapping::WordOrGlyph),
            self.description(setting.hint)
        ]
        .spacing(3)
        .width(Fill);
        // Keep the entire row clickable. With natural height a wrapped hint
        // keeps the same breathing room as a one-line hint at any DPI.
        self.btn(
            row![caption, control].spacing(14).align_y(Center),
            Msg::Dropdown(index),
            if open { colors.hover } else { 0 },
            0,
        )
        .padding([if self.compact() { 9. } else { 12. }, 13.])
        .width(Fill)
        .into()
    }

    fn dropdown_menu(&self, setting: &Setting) -> El {
        let colors = self.colors();
        let mut menu = column![].padding(MENU_PAD);
        for (i, option) in setting.values.iter().enumerate() {
            let active = i == setting.active;
            let mut item = row![self.option_label(option), gap()].align_y(Center);
            if active {
                item = item.push(icon("check", 15., WHITE))
            }
            let selected = self.cursor == Some(i);
            let button = self
                .btn(
                    container(item).center_y(ITEM_HEIGHT).padding([0, 10]),
                    if active {
                        Msg::Dismiss
                    } else {
                        option.1.clone()
                    },
                    if selected { colors.selected } else { 0 },
                    0,
                )
                .width(Fill);
            menu = menu.push(button)
        }
        let menu = container(menu)
            .width(PICKER_WIDTH + MENU_EXTRA_WIDTH)
            .style(move |_| container::Style {
                shadow: iced::Shadow {
                    color: Color::BLACK.scale_alpha(0.55),
                    offset: iced::Vector::new(0., 6.),
                    blur_radius: 14.,
                },
                ..surface(colors.raised, colors.divider + 2, CONTROL_RADIUS + MENU_PAD)
            });
        // Pin relative to the picker itself, so headers, text wrapping and
        // scrolling never need to be reconstructed from a row number.
        widget::pin(widget::float(opaque(menu)).translate(menu_offset))
            .x(-MENU_EXTRA_WIDTH)
            .y(-menu_height(setting.values.len()))
            .into()
    }
    fn section_label(&self, symbol: &str, title: &str) -> El {
        row![
            icon(symbol, 16., 201),
            self.label(title, 15., WHITE)
                .font(self.face(Weight::Semibold))
        ]
        .align_y(Center)
        .spacing(8)
        .into()
    }
    fn choice_group(&self, rows: widget::Column<'static, Msg>) -> El {
        let colors = self.colors();
        container(rows)
            .padding(1)
            .width(Fill)
            .style(move |_| surface(colors.raised, colors.edge, CONTROL_RADIUS + 1.))
            .into()
    }
    fn choices_page(&self) -> El {
        let settings = self.setting_rows();
        let mut base = column![].width(Fill).spacing(9);
        match self.panel {
            Panel::Appearance => {
                base = base.push(self.description(tr!(
                    "Выберите тему, шрифт и размер элементов.",
                    "Choose a theme, font and interface density."
                )))
            }
            Panel::Library => {
                base = base.push(self.description(tr!(
                    "Выберите, как показывать игры и программы.",
                    "Choose how games and apps are displayed."
                )))
            }
            _ => (),
        }
        let mut group = column![];
        for (i, setting) in settings.iter().enumerate() {
            if let Some((symbol, title)) = setting.group {
                if i > 0 {
                    base = base.push(self.choice_group(group)).push(v(2.));
                    group = column![];
                }
                base = base.push(self.section_label(symbol, title));
            } else if i > 0 {
                group = group.push(container(line(self.colors().edge)).padding([0, 13]));
            }
            group = group.push(self.selector(setting, i));
        }
        base = base.push(self.choice_group(group));
        if self.panel == Panel::Appearance {
            base = base.push(v(2.)).push(self.theme_sample());
        }
        if self.panel == Panel::Options && !self.prefs.enabled.contains(&true) {
            base = base.push(self.description(tr!(
                "Чтобы вернуть панель, включите хотя бы один раздел.",
                "To restore the sidebar, enable at least one section."
            )));
        }
        if self.dropdown.is_some() {
            stack![
                base,
                opaque(
                    mouse_area(space().width(Fill).height(Fill))
                        .on_press(Msg::Dismiss)
                        .on_right_press(Msg::Dismiss)
                )
            ]
            .into()
        } else {
            base.into()
        }
    }
    fn theme_sample(&self) -> El {
        let palette = self.colors();
        let sample = column![
            self.label(tr!("Аа Бб   Aa Bb   123", "Aa Bb   123"), 20., WHITE)
                .font(self.face(Weight::Semibold)),
            self.label(tr!("Пример оформления", "Appearance preview"), 13., GRAY)
        ]
        .spacing(6);
        let mut tiles = row![].spacing(6);
        for shade in [79, 52, 101, 64, 86] {
            tiles = tiles.push(
                container(space())
                    .width(Fill)
                    .height(39)
                    .style(move |_| surface(shade, 0, 6.)),
            );
        }
        let strip = |width: f32, shade: u8| {
            container(space())
                .width(width)
                .height(4)
                .style(move |_| surface(shade, 0, 2.))
        };
        let nav = column![
            strip(30., 166),
            v(1.),
            strip(38., 102),
            strip(27., 78),
            strip(33., 78)
        ]
        .spacing(7);
        let grid = container(
            column![
                row![strip(48., 116), gap(), strip(14., 88)].align_y(Center),
                tiles
            ]
            .spacing(8),
        )
        .width(Fill)
        .padding(10)
        .style(move |_| surface(palette.library, palette.edge, COVER_RADIUS));
        container(
            row![
                container(sample).width(iced::Length::FillPortion(1)),
                nav,
                grid
            ]
            .spacing(18)
            .align_y(Center),
        )
        .padding([12, 18])
        .width(Fill)
        .style(move |_| surface(palette.shell, palette.edge, PANEL_RADIUS))
        .into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use iced::keyboard::key::Named;

    #[test]
    fn headings_leave_contiguous_keyboard_targets() {
        let mut app = App::default();
        let _ = app.update(Msg::Show(Panel::Options));
        let rows = app.setting_rows();
        let groups: Vec<_> = rows
            .iter()
            .enumerate()
            .filter_map(|(i, row)| row.group.map(|(_, title)| (i, title)))
            .collect();
        assert_eq!(
            groups,
            [
                (0, "Интерфейс"),
                (1, "Steam"),
                (4, "Окно и запуск игр"),
                (7, "Боковая панель")
            ]
        );
        assert_eq!(rows.len(), 11);
        for (i, row) in rows.iter().enumerate() {
            let _ = app.update(Msg::Dropdown(i));
            let _ = app.update(Msg::MenuKey(Named::ArrowUp));
            assert_eq!(
                app.cursor,
                Some((row.active + row.values.len() - 1) % row.values.len())
            );
            let _ = app.update(Msg::Escape);
            assert_eq!(app.dropdown, None);
        }
    }

    #[test]
    fn menu_stays_next_to_control_in_scrolled_viewport() {
        let viewport = iced::Rectangle {
            x: 220.,
            y: 145.,
            width: 540.,
            height: 382.,
        };
        let bottom = viewport.y + viewport.height;
        for items in [2, 3] {
            let h = menu_height(items);
            for y in [
                viewport.y - 5.,
                viewport.y + 110.,
                bottom - 90.,
                bottom - 26.,
            ] {
                let menu = iced::Rectangle {
                    x: 515.,
                    y: y - h,
                    width: PICKER_WIDTH + 30.,
                    height: h,
                };
                let delta = menu_offset(menu, viewport);
                let top = menu.y + delta.y;
                assert!(top >= viewport.y && top + h <= bottom);
                assert!(top > y + PICKER_HEIGHT || top + h < y);
                assert_eq!(delta.x, 0.);
            }
        }
    }

    #[test]
    fn dropdown_cancel_accept_and_section_visibility() {
        let mut app = App::default();
        for msg in [
            Msg::Show(Panel::Appearance),
            Msg::Dropdown(0),
            Msg::MenuKey(Named::ArrowDown),
            Msg::Escape,
        ] {
            let _ = app.update(msg);
        }
        assert_eq!(app.dropdown, None);
        assert_eq!(app.panel, Panel::Appearance);
        assert_eq!(app.prefs.appearance, Appearance::Dark);
        for msg in [
            Msg::Dropdown(0),
            Msg::MenuKey(Named::ArrowUp),
            Msg::MenuKey(Named::Enter),
        ] {
            let _ = app.update(msg);
        }
        assert_eq!(app.prefs.appearance, Appearance::Oled);
        assert_eq!(app.dropdown, None);
        let _ = app.update(Msg::Show(Panel::Options));
        let accounts = app
            .setting_rows()
            .iter()
            .position(|row| row.name == group_names()[2])
            .unwrap();
        for msg in [Msg::Dropdown(accounts), Msg::MenuKey(Named::Enter)] {
            let _ = app.update(msg);
        }
        assert!(app.prefs.enabled[2]);
        for msg in [
            Msg::Dropdown(accounts),
            Msg::MenuKey(Named::ArrowDown),
            Msg::MenuKey(Named::Enter),
        ] {
            let _ = app.update(msg);
        }
        assert!(!app.prefs.enabled[2]);
        let _ = app.update(Msg::Escape);
        assert_eq!(app.panel, Panel::Closed);
    }
    #[test]
    fn each_setting_can_change_and_stay_in_its_page() {
        let mut app = App::default();
        for page in [Panel::Options, Panel::Appearance, Panel::Library] {
            let _ = app.update(Msg::Show(page));
            for i in 0..app.setting_rows().len() {
                let initial = app.setting_rows()[i].active;
                for msg in [
                    Msg::Dropdown(i),
                    Msg::MenuKey(Named::ArrowDown),
                    Msg::MenuKey(Named::Enter),
                ] {
                    let _ = app.update(msg);
                }
                assert_ne!(app.setting_rows()[i].active, initial);
                assert_eq!(app.dropdown, None);
                assert_eq!(app.panel, page);
            }
        }
    }
}
