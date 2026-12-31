//! Optional first-run tour. Reuses the same profile import as Settings.
use super::*;
use crate::{Language, Step, tr, tr_format};
use iced::widget::column;

impl Step {
    fn title(self) -> &'static str {
        match self {
            Self::Welcome => tr!("Добро пожаловать", "Welcome to GameJetty"),
            Self::Profiles => tr!("Подключите игры Steam", "Import your Steam games"),
            Self::Library => tr!("Поиск и запуск", "Find and play"),
            Self::Actions => tr!("Действия с игрой", "Game actions"),
            Self::Organize => tr!("Ваша библиотека", "Your library"),
            Self::Custom => tr!("Обложки и ярлыки", "Covers and shortcuts"),
            Self::Tray => tr!("Окна и трей", "Windows and tray"),
            Self::Privacy => tr!("Приватность и данные", "Privacy and data"),
        }
    }
    fn lead(self) -> &'static str {
        match self {
            Self::Welcome => tr!(
                "Соберите игры со всех своих аккаунтов Steam в одной библиотеке. Выберите язык и тему, чтобы начать.",
                "Bring your Steam accounts together in one library. Choose a language and theme to get started."
            ),
            Self::Profiles => tr!(
                "Добавьте личные и семейные игры, включая те, которые ещё не установлены.",
                "Import owned and shared games, including those you haven’t installed."
            ),
            Self::Library => tr!(
                "У каждой игры одна карточка, даже если доступ есть у нескольких аккаунтов.",
                "Each game has one card, even when several accounts have access."
            ),
            Self::Actions => tr!(
                "Наведите курсор на обложку для запуска или установки. Нажмите на саму обложку, чтобы узнать подробности.",
                "Hover to play or install. Select the cover to open game details."
            ),
            Self::Organize => tr!(
                "Задайте стартовый раздел в «Настройки → Основные». Выбор профиля при открытии не меняет вход в Steam.",
                "Pick a start page under Settings → General. Opening a profile leaves your Steam login unchanged."
            ),
            Self::Custom => tr!(
                "Настройте вид сетки для всей библиотеки или выберите картинку для одной игры.",
                "Change the grid for your entire library or pick artwork for an individual game."
            ),
            Self::Tray => tr!(
                "Кнопка «−» сворачивает окно на панель задач. Для кнопки «×» в основных настройках выберите выход или трей.",
                "The minimize button sends GameJetty to the taskbar. Set × to quit or hide to the tray in General."
            ),
            Self::Privacy => tr!(
                "Открыть это знакомство снова можно через меню «Справка».",
                "Come back to this tour any time from the Help menu."
            ),
        }
    }
}
impl App {
    pub(super) fn welcome(&self) -> El {
        let Panel::Welcome(step) = self.panel else {
            unreachable!()
        };
        let colors = self.colors();
        let content = match step {
            Step::Welcome => self.welcome_style(),
            Step::Profiles => self.welcome_profiles(),
            _ => self.welcome_tips(step),
        };
        let mut steps = row![].align_y(Center);
        for page in Step::ALL {
            let shade = if page == step {
                242
            } else if page.index() < step.index() {
                149
            } else {
                colors.divider + 22
            };
            let bar = container(space())
                .width(if step == page { 29 } else { 17 })
                .height(4)
                .style(move |_| surface(shade, 0, 2.));
            steps = steps.push(
                self.hint(
                    self.btn(bar, Msg::Show(Panel::Welcome(page)), 0, 0)
                        .padding([9, 3]),
                    page.title(),
                    widget::tooltip::Position::Bottom,
                ),
            );
        }
        let header = row![
            self.brand(),
            gap(),
            self.label(
                format!("{} / {}", step.index() + 1, Step::ALL.len()),
                12.,
                GRAY
            ),
            steps
        ]
        .align_y(Center)
        .spacing(10);
        let quick = step == Step::Welcome && self.can_sync_all();
        let lead = if quick {
            tr!(
                "«Подключить Steam» запустит клиент, по очереди войдёт в сохранённые профили и вернёт исходный. В дальнейшем автоматически обновляется только активный профиль.",
                "Connect Steam to start the client, switch through saved accounts and return to the original. Only the active account refreshes automatically later."
            )
        } else {
            step.lead()
        };
        let body = column![
            self.bold(step.title(), 23.).wrapping(text::Wrapping::Word),
            self.guide_text(lead),
            v(3.),
            content,
        ]
        .spacing(9)
        .width(Fill);
        let mut footer = row![].spacing(10).align_y(Center);
        if self.sync.active() {
            footer = footer.push(
                self.btn(
                    self.label(tr!("Остановить", "Stop import"), 13., WHITE),
                    Msg::StopSync,
                    colors.raised,
                    colors.edge,
                )
                .padding([9, 14]),
            );
        } else {
            if step.next().is_some() {
                footer = footer.push(
                    self.btn(
                        self.label(
                            if step == Step::Profiles
                                && matches!(
                                    self.sync.stage,
                                    Some(crate::autosync::Event::Done(Ok(())))
                                )
                            {
                                tr!("В библиотеку", "Open library")
                            } else {
                                tr!("Пропустить", "Skip tour")
                            },
                            13.,
                            GRAY,
                        ),
                        Msg::Show(Panel::Closed),
                        0,
                        0,
                    )
                    .padding([9, 10]),
                );
            }
            footer = footer.push(gap());
            if quick {
                footer = footer.push(
                    self.btn(
                        self.label(tr!("Вручную", "Manual setup"), 13., 210),
                        Msg::Show(Panel::Welcome(Step::Profiles)),
                        0,
                        0,
                    )
                    .padding([9, 10]),
                );
            }
            if let Some(back) = step.previous() {
                footer = footer.push(
                    self.btn(
                        self.label(tr!("Назад", "Back"), 13., 210),
                        Msg::Show(Panel::Welcome(back)),
                        0,
                        colors.divider + 12,
                    )
                    .padding([9, 16]),
                );
            }
            let (next, label) = match step.next() {
                Some(page) => (Panel::Welcome(page), tr!("Далее", "Next")),
                None => (Panel::Closed, tr!("В библиотеку", "Open library")),
            };
            let (action, label) = if quick {
                (Msg::SyncAll, tr!("Подключить Steam", "Connect Steam"))
            } else {
                (Msg::Show(next), label)
            };
            footer = footer.push(
                self.btn(
                    row![
                        self.label(label, 14., 19).font(self.face(Weight::Semibold)),
                        icon("next", 14., 25)
                    ]
                    .spacing(8)
                    .align_y(Center),
                    action,
                    241,
                    0,
                )
                .padding([9, 16]),
            );
        }
        let divider = container(space())
            .width(Fill)
            .height(1)
            .style(move |_| surface(colors.edge, 0, 0.));
        let body = rail(container(body).width(Fill).padding(iced::Padding {
            right: 10.,
            ..Default::default()
        }))
        .width(Fill)
        .height(Fill)
        .id("welcome");
        container(column![header, smooth(body), divider, footer].spacing(16))
            .padding([20, 24])
            .width(550)
            .height((self.size.height - crate::frame::HEIGHT as f32 - 40.).clamp(360., 478.))
            .style(move |_| container::Style {
                shadow: iced::Shadow {
                    color: Color::BLACK.scale_alpha(0.5),
                    offset: iced::Vector::new(0., 8.),
                    blur_radius: 24.,
                },
                ..surface(colors.dialog, colors.divider + 16, HERO_RADIUS)
            })
            .into()
    }
    fn guide_text(&self, s: &str) -> El {
        self.label(s, 14., 183)
            .wrapping(text::Wrapping::WordOrGlyph)
            .into()
    }
    fn welcome_style(&self) -> El {
        let colors = self.colors();
        let lang = |l, label| {
            let active = self.prefs.language == l;
            self.btn(
                self.label(label, 13., if active { WHITE } else { GRAY })
                    .font(self.face(Weight::Medium)),
                Msg::Language(l),
                if active { colors.selected } else { 0 },
                0,
            )
            .padding([7, 15])
        };
        let picker = container(
            row![
                lang(Language::Russian, "Русский"),
                lang(Language::English, "English")
            ]
            .spacing(2),
        )
        .padding(3)
        .style(move |_| surface(colors.raised, colors.edge, CONTROL_RADIUS + 3.));
        let language = row![self.bold(tr!("Язык", "Language"), 14.), gap(), picker].align_y(Center);
        let theme = |t: Appearance, title| {
            let p = t.colors();
            let active = self.prefs.appearance == t;
            let block = |w: f32, h: f32, shade: u8| {
                container(space())
                    .width(w)
                    .height(h)
                    .style(move |_| surface(shade, 0, 3.))
            };
            let nav = column![
                block(28., 5., 190),
                v(3.),
                block(38., 8., p.selected + 18),
                block(30., 4., p.divider + 30),
                block(23., 4., p.divider + 30)
            ]
            .spacing(5);
            let mut games = row![].spacing(5);
            for tint in [92, 54, 113, 70] {
                games = games.push(
                    container(space())
                        .width(Fill)
                        .height(33)
                        .style(move |_| surface(tint, 0, 4.)),
                );
            }
            let main = container(
                column![row![block(48., 5., 95), gap(), block(15., 5., 150)], games].spacing(7),
            )
            .padding(8)
            .width(Fill)
            .style(move |_| surface(p.library, p.edge, 7.));
            let sample = container(row![nav, main].align_y(Center).spacing(11))
                .padding(9)
                .width(Fill)
                .style(move |_| surface(p.shell, p.edge, 8.));
            let radio = if active {
                icon("check", 16., WHITE)
            } else {
                space().width(16).height(16).into()
            };
            self.btn(
                column![
                    sample,
                    row![
                        self.label(title, 13., if active { WHITE } else { 190 }),
                        gap(),
                        radio
                    ]
                    .align_y(Center)
                ]
                .spacing(8),
                Msg::Appearance(t),
                colors.raised,
                if active { 192 } else { colors.divider },
            )
            .width(Fill)
            .padding(9)
        };
        column![
            language,
            self.bold(tr!("Тема", "Theme"), 14.),
            row![
                theme(Appearance::Dark, tr!("Тёмно-серая", "Dark gray")),
                theme(Appearance::Oled, "OLED Black")
            ]
            .spacing(12)
        ]
        .spacing(10)
        .into()
    }
    fn welcome_profiles(&self) -> El {
        let Some(local) = &self.local else {
            return self.guide_text(tr!("В деморежиме используются примеры. Для подключения Steam запустите GameJetty в обычном режиме.",
                "This demo uses sample accounts. Start GameJetty normally to connect Steam."));
        };
        let colors = self.colors();
        let info = &local.info;
        if self.sync.active() {
            return self.sync_box();
        }
        let mut profiles: Vec<_> = self.prefs.visible(&info.profiles).collect();
        profiles.sort_by_key(|p| info.active != Some(p.id));
        let active = profiles.first().filter(|p| Some(p.id) == info.active);
        let status = if local.scanning {
            tr!("Ищем аккаунты…", "Looking for accounts…")
        } else if local.stale {
            tr!("Обновите список аккаунтов", "Refresh the account list")
        } else if !info.found {
            tr!(
                "Steam не найден на этом ПК",
                "Steam was not found on this PC"
            )
        } else if self.local_only() {
            tr!("Включён режим просмотра", "Viewing local data only")
        } else if active.is_none() && !self.can_sync_all() {
            tr!(
                "Войдите в видимый аккаунт Steam",
                "Sign in to a visible Steam account"
            )
        } else {
            tr!("Аккаунты на этом ПК", "Accounts on this PC")
        };
        let mut body =
            column![row![self.bold(status, 14.), gap(), self.refresh_button()].align_y(Center)]
                .spacing(5);
        if self.can_sync_all() || self.sync.stage.is_some() || self.sync.refreshing() {
            body = body.push(self.sync_box());
        }
        if !info.found && !local.scanning {
            body = body.push(self.guide_text(tr!("Установите и откройте Steam, затем нажмите «Обновить». Можно пропустить этот шаг и загрузить игры позже в настройках аккаунтов.",
                "Install and open Steam, then select Refresh. You can also skip this step and import games later in Accounts.")));
        }
        if let Some(note) = local.import_notice() {
            body = body.push(
                self.label(note, 13., WHITE)
                    .wrapping(text::Wrapping::WordOrGlyph),
            );
        }
        for profile in profiles {
            let id = profile.id;
            let label = self.user_label(id);
            let name = self.caption(&label, 153., 14.);
            let active = Some(id) == info.active;
            let imported = info.reports.contains_key(&id);
            let detail = match (active, imported) {
                _ if info.reports.get(&id).is_some_and(|r| r.unresolved != 0) => {
                    tr!("Неполный список", "Partial list")
                }
                (true, true) => tr!("Активен · Игры загружены", "Active · Imported"),
                (true, false) => tr!("Сейчас в Steam", "Active in Steam"),
                (false, true) => tr!("Игры загружены", "Imported"),
                (false, false) => tr!("Ожидает входа", "Sign in to import"),
            };
            let detail = self.sync_detail(id).unwrap_or(detail);
            let mut item = row![
                icon("steam", 18., if active { WHITE } else { GRAY }),
                self.hint(
                    self.label(name, 14., WHITE).font(self.face(Weight::Medium)),
                    &label,
                    widget::tooltip::Position::Top
                ),
                gap(),
                self.label(detail, 12., 175).wrapping(text::Wrapping::Word)
            ]
            .align_y(Center)
            .spacing(8);
            if active
                && !self.local_only()
                && !local.importing
                && !local.scanning
                && !local.stale
                && !self.sync.refreshing()
            {
                let action = if imported {
                    tr!("Обновить", "Refresh")
                } else {
                    tr!("Загрузить игры", "Import games")
                };
                item = item.push(
                    self.btn(
                        self.label(action, 13., WHITE),
                        Msg::Import(id),
                        colors.selected,
                        colors.divider + 22,
                    )
                    .padding([6, 10]),
                );
            }
            body = body.push(
                container(item)
                    .width(Fill)
                    .center_y(39)
                    .padding([0, 10])
                    .style(move |_| surface(colors.raised, colors.edge, CONTROL_RADIUS)),
            );
        }
        if info.found {
            let hint = if self.local_only() {
                tr!(
                    "Для импорта разрешите управление в «Настройки → Steam».",
                    "Enable controls in Settings → Steam to import games."
                )
            } else {
                tr!(
                    "Вход и Steam Guard остаются в Steam. Клиент запишет лицензии в журнал, а GameJetty сохранит на ПК ID игр и тип доступа.",
                    "Sign in and use Steam Guard only in Steam. Steam logs the license list during import. GameJetty saves game IDs and access types on this PC."
                )
            };
            body = body.push(self.label(hint, 12., GRAY).wrapping(text::Wrapping::Word));
        }
        body.into()
    }

    fn welcome_tips(&self, step: Step) -> El {
        use crate::shortcuts::Action;
        let colors = self.colors();
        let tip = |symbol, title: &str, note: &str, key: Option<Action>| {
            let tile = container(icon(symbol, 18., 226))
                .center(36)
                .style(move |_| surface(colors.selected, 0, CONTROL_RADIUS));
            let mut heading = row![self.bold(title, 14.)].spacing(10).align_y(Center);
            if let Some(action) = key {
                let key = self.prefs.keys.get(action);
                if !key.is_empty() {
                    heading = heading.push(
                        container(self.label(key, 11., 200))
                            .padding([1, 6])
                            .style(move |_| surface(colors.raised, colors.divider + 22, 5.)),
                    );
                }
            }
            row![
                tile,
                column![heading, self.guide_text(note)]
                    .spacing(3)
                    .width(Fill)
            ]
            .spacing(12)
            .align_y(Center)
        };
        let items = match step {
            Step::Welcome | Step::Profiles => unreachable!(),
            Step::Library => column![
                tip(
                    "search",
                    tr!("Найдите игру", "Find a game"),
                    tr!(
                        "Введите название или AppID. Поиск работает внутри выбранного раздела.",
                        "Search for a title or AppID within the current section."
                    ),
                    Some(Action::Find)
                ),
                tip(
                    "people",
                    tr!("Выберите аккаунт", "Choose an account"),
                    tr!(
                        "Нажмите на имя под обложкой. Приоритет задаётся в «Настройки → Steam». Смену профиля нужно подтвердить.",
                        "Select the name under a cover. Set account priority in Settings → Steam. Confirm before switching."
                    ),
                    None
                ),
                tip(
                    "refresh",
                    tr!("Проверьте доступ", "Check access"),
                    tr!(
                        "«Обновить» проверяет установки. После покупки или изменений в Steam Family обновите игры в разделе «Аккаунты». Там появится сводка изменений.",
                        "Refresh checks installations. After purchases or Steam Family changes, refresh the game list in Accounts and review the changes there."
                    ),
                    Some(Action::Refresh)
                )
            ],
            Step::Actions => {
                let option = |value, label| {
                    let selected = self.prefs.context_menus == value;
                    self.btn(
                        self.label(label, 13., if selected { WHITE } else { GRAY }),
                        Msg::ContextMenus(value),
                        if selected { colors.selected } else { 0 },
                        0,
                    )
                    .padding([6, 14])
                };
                let choices = container(
                    row![
                        option(true, tr!("Вкл", "On")),
                        option(false, tr!("Выкл", "Off"))
                    ]
                    .spacing(2),
                )
                .padding(3)
                .style(move |_| surface(colors.raised, colors.edge, CONTROL_RADIUS + 3.));
                column![
                    row![
                        self.bold(tr!("Меню по правому клику", "Right-click menu"), 14.),
                        gap(),
                        choices
                    ]
                    .align_y(Center),
                    tip(
                        "menu",
                        tr!("Быстрые действия", "Quick actions"),
                        tr!(
                            "Правый клик на игре открывает избранное, коллекции и оформление. Выбор можно изменить в настройках библиотеки.",
                            "Right-click a game for favorites, collections and artwork. You can change this in Library settings."
                        ),
                        None
                    ),
                    tip(
                        "dl",
                        tr!("Установка и удаление", "Installs and removals"),
                        tr!(
                            "Ход загрузки и скорость видны внизу в «Загрузках». Для удаления откройте карточку и подтвердите действие. Перенос между дисками доступен в Steam.",
                            "Open Downloads at the bottom for progress and speed. Confirm removals from game details. Move games between drives in Steam."
                        ),
                        Some(Action::Downloads)
                    )
                ]
            }
            Step::Organize => column![
                tip(
                    "filter",
                    tr!("Отдельные фильтры", "Independent filters"),
                    tr!(
                        "Откройте аккаунт и выберите «Steam Family» и «Не установлено». Остальные разделы не изменятся. Фильтры действуют до выхода.",
                        "Select an account, then Steam Family and Not installed. Other sections stay unchanged. Filters reset on exit."
                    ),
                    None
                ),
                tip(
                    "star",
                    tr!("Избранное и коллекции", "Favorites and collections"),
                    tr!(
                        "Нажмите звезду на обложке. Для новой коллекции нажмите «+» слева, затем добавьте игры.",
                        "Use the star on a cover to mark a favorite. Select + in the sidebar to create a collection and add games."
                    ),
                    Some(Action::Favorites)
                ),
                tip(
                    "sidebar",
                    tr!("Боковая панель", "Sidebar"),
                    tr!(
                        "В основных настройках скройте лишние пункты. Через «Вид → Все разделы» можно открыть их снова.",
                        "Hide unused shortcuts in General. View → All sections keeps everything within reach."
                    ),
                    None
                )
            ],
            Step::Custom => column![
                tip(
                    "grid",
                    tr!("Сетка и список", "Grid and list"),
                    tr!(
                        "Выберите режим в меню «Вид». В настройках библиотеки можно включить ползунок размера обложек.",
                        "Use View to switch layouts. Enable the cover size slider in Library settings."
                    ),
                    Some(Action::View)
                ),
                tip(
                    "picture",
                    tr!("Свои картинки", "Custom artwork"),
                    tr!(
                        "Откройте «Оформление» в карточке. Выберите JPG или PNG для обложки и баннера. Оригинал можно вернуть.",
                        "Open Artwork in game details. Choose a JPG or PNG for the cover and banner. Restore the original any time."
                    ),
                    None
                ),
                tip(
                    "plus",
                    tr!("Сторонние игры", "Non-Steam games"),
                    tr!(
                        "В меню «Инструменты» добавьте игру через её EXE. Выбирайте только знакомые файлы. Удаление ярлыка оставит игру на диске.",
                        "Use Tools to add a game from a trusted EXE. Removing the shortcut leaves the game on disk."
                    ),
                    None
                )
            ],
            Step::Tray => column![
                tip(
                    "play",
                    tr!("Быстрый запуск из трея", "Playing from the tray"),
                    tr!(
                        "Нажмите правой кнопкой на значок. Запустите игру из недавних или избранного.",
                        "Right-click the icon to play installed games from Recents or Favorites."
                    ),
                    None
                ),
                tip(
                    "steam",
                    tr!("Когда скрывать Steam", "When to hide Steam"),
                    tr!(
                        "Выберите события в «Настройки → Steam». Открытое вручную окно останется до следующего события.",
                        "Select Hide Steam to tray events in Settings → Steam. A window you opened stays visible until the next event."
                    ),
                    None
                ),
                tip(
                    "screen",
                    tr!("Вход в Windows", "Windows startup"),
                    tr!(
                        "В «Основных» выберите окно или трей. GameJetty запускает Steam только по команде.",
                        "In General, choose to start in a window or in the tray. GameJetty only starts Steam when an action requires it."
                    ),
                    Some(Action::Settings)
                )
            ],
            Step::Privacy => column![
                tip(
                    "people",
                    tr!("Режим приватности", "Privacy mode"),
                    tr!(
                        "В разделе «Внешний вид» скройте имена и аватары, коды друзей и пути. Названия коллекций останутся видны.",
                        "Hide names, avatars, friend codes and paths under Appearance. Collection names stay visible."
                    ),
                    Some(Action::HideNames)
                ),
                tip(
                    "drive",
                    tr!("Резервная копия", "Backup"),
                    tr!(
                        "В разделе «Данные» сохраните избранное и коллекции. Перед объединением проверьте содержимое копии. Для ярлыков заново выберите EXE.",
                        "Back up favorites and collections under Data. Preview before merging. Select the EXE again for imported shortcuts."
                    ),
                    None
                ),
                tip(
                    "keys",
                    tr!("Свои сочетания", "Custom shortcuts"),
                    tr!(
                        "В «Горячих клавишах» выберите действие и нажмите новое сочетание. Esc отменяет ввод.",
                        "In Shortcuts, choose an action and press a new combination. Press Esc to cancel."
                    ),
                    None
                )
            ],
        };
        items.spacing(14).into()
    }
    pub(super) fn update_notice(&self) -> El {
        let colors = self.colors();
        let version = self.releases.version().unwrap_or_default();
        let body = row![
            icon("dl", 18., 210),
            self.btn(
                self.bold(
                    tr_format!(
                        "Доступна GameJetty v{version}",
                        "GameJetty v{version} is available"
                    ),
                    14.
                )
                .wrapping(text::Wrapping::WordOrGlyph),
                Msg::Show(Panel::About),
                0,
                0
            )
            .padding(6)
            .width(Fill),
            self.square("close", Msg::DismissUpdate, false, 28.)
        ]
        .spacing(6)
        .align_y(Center);
        container(body)
            .width(328)
            .padding(10)
            .style(move |_| surface(colors.raised, colors.divider + 25, PANEL_RADIUS))
            .into()
    }
}
