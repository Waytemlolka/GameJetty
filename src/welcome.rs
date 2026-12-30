//! Short, optional first-run tour. Reuses the same profile import as Settings.
use super::*;
use crate::{Language, Step, tr, tr_format};
use iced::widget::column;

impl App {
    pub(super) fn welcome(&self) -> El {
        let Panel::Welcome(step) = self.panel else {
            unreachable!()
        };
        let colors = self.colors();
        let (index, title, lead, content) = match step {
            Step::Welcome => (
                1,
                tr!("Добро пожаловать", "Welcome to GameJetty"),
                tr!(
                    "Соберите игры со всех своих аккаунтов Steam в одной библиотеке. Выберите язык и тему, чтобы начать.",
                    "Bring your Steam accounts together in one library. Choose a language and theme to get started."
                ),
                self.welcome_style(),
            ),
            Step::Profiles => (
                2,
                tr!("Подключите игры Steam", "Import your Steam games"),
                tr!(
                    "Загрузите личные и семейные игры, в том числе неустановленные. Для другого аккаунта смените профиль в Steam и вернитесь сюда.",
                    "Import the active account’s games, including shared and uninstalled titles. To add another account, sign in to it in Steam and return here."
                ),
                self.welcome_profiles(),
            ),
            Step::Library => (
                3,
                tr!("Как пользоваться библиотекой", "Find and play your games"),
                tr!(
                    "К этому знакомству можно вернуться в настройках, в разделе «О программе».",
                    "You can take this tour again from Settings → About."
                ),
                self.welcome_tips(),
            ),
        };
        let mut steps = row![].spacing(5).align_y(Center);
        for n in 1..=3 {
            let shade = if n <= index { 226 } else { colors.divider + 18 };
            steps = steps.push(
                container(space())
                    .width(22)
                    .height(4)
                    .style(move |_| surface(shade, 0, 2.)),
            );
        }
        let header = row![
            self.brand(),
            gap(),
            self.label(format!("{index} / 3"), 12., GRAY),
            steps
        ]
        .align_y(Center)
        .spacing(10);
        let body = column![
            self.bold(title, 23.).wrapping(text::Wrapping::Word),
            self.guide_text(lead),
            v(3.),
            content,
        ]
        .spacing(9)
        .width(Fill);
        let mut footer = row![].spacing(10).align_y(Center);
        if step != Step::Library {
            footer = footer.push(
                self.btn(
                    self.label(tr!("Пропустить", "Skip tour"), 13., GRAY),
                    Msg::Show(Panel::Closed),
                    0,
                    0,
                )
                .padding([9, 10]),
            );
        }
        footer = footer.push(gap());
        if step != Step::Welcome {
            let back = if step == Step::Library {
                Step::Profiles
            } else {
                Step::Welcome
            };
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
        let (next, label) = match step {
            Step::Welcome => (Panel::Welcome(Step::Profiles), tr!("Далее", "Next")),
            Step::Profiles => (Panel::Welcome(Step::Library), tr!("Далее", "Next")),
            Step::Library => (Panel::Closed, tr!("В библиотеку", "Open library")),
        };
        footer = footer.push(
            self.btn(
                row![
                    self.label(label, 14., 19).font(self.face(Weight::Semibold)),
                    icon("next", 14., 25)
                ]
                .spacing(8)
                .align_y(Center),
                Msg::Show(next),
                241,
                0,
            )
            .padding([9, 16]),
        );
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
        } else if active.is_none() {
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
            let name = self.caption(&label, 162., 14.);
            let active = Some(id) == info.active;
            let imported = info.reports.contains_key(&id);
            let detail = match (active, imported) {
                (true, true) => tr!("Активен · Игры загружены", "Active · Imported"),
                (true, false) => tr!("Сейчас в Steam", "Active in Steam"),
                (false, true) => tr!("Игры загружены", "Imported"),
                (false, false) => tr!("Ожидает входа", "Sign in to import"),
            };
            let mut item = row![
                icon("steam", 18., if active { WHITE } else { GRAY }),
                self.hint(
                    self.label(name, 14., WHITE).font(self.face(Weight::Medium)),
                    &label,
                    widget::tooltip::Position::Top
                ),
                gap(),
                self.label(detail, 12., 175)
            ]
            .align_y(Center)
            .spacing(8);
            if active && !self.local_only() && !local.importing && !local.scanning && !local.stale {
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
                    "Для импорта разрешите управление Steam в разделе «Основные».",
                    "Enable Steam controls in General to import games."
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

    fn welcome_tips(&self) -> El {
        let tip = |symbol, title, note| {
            let colors = self.colors();
            let tile = container(icon(symbol, 18., 226))
                .center(36)
                .style(move |_| surface(colors.selected, 0, CONTROL_RADIUS));
            row![
                tile,
                column![self.bold(title, 14.), self.guide_text(note)]
                    .spacing(3)
                    .width(Fill)
            ]
            .spacing(12)
            .align_y(Center)
        };
        column![
            tip("search",tr!("Найдите игру · Ctrl + K","Find a game · Ctrl + K"),
                tr!("Введите название или AppID. У каждой игры одна карточка, даже если доступ есть у нескольких аккаунтов.",
                "Search by title or AppID. Each game has one card, even when several accounts own it.")),
            tip("people",tr!("Выберите аккаунт", "Choose an account"),
                tr!("Нажмите на имя под обложкой. Если нужно сменить аккаунт для запуска, GameJetty попросит подтверждение.",
                "Select the name below the cover. GameJetty asks before switching Steam accounts to launch a game.")),
            tip("refresh",tr!("Обновите библиотеку", "Refresh your library"),
                tr!("F5 проверяет установки. После покупки или изменений в Steam Family откройте «Аккаунты» и обновите список игр.",
                "F5 checks installations. After purchases or Steam Family changes, go to Accounts and refresh your games."))
        ].spacing(14).into()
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
