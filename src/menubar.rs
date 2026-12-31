use super::*;
use crate::shortcuts::Action;
use crate::{
    CoverSize,
    frame::{BUTTON, HEIGHT, MENUS},
};
use iced::widget::column;

pub(crate) struct Command {
    title: &'static str,
    symbol: &'static str,
    shortcut: String,
    pub(crate) action: Msg,
    group: Option<&'static str>,
    checked: bool,
}
impl Command {
    fn new(title: &'static str, symbol: &'static str, action: Msg) -> Self {
        Self {
            title,
            symbol,
            action,
            shortcut: String::new(),
            group: None,
            checked: false,
        }
    }
    fn group(mut self, name: &'static str) -> Self {
        self.group = Some(name);
        self
    }
    fn key(mut self, key: &str) -> Self {
        self.shortcut = key.to_owned();
        self
    }
    fn checked(mut self, value: bool) -> Self {
        self.checked = value;
        self
    }
}

impl App {
    fn add_library_commands(&self, entries: &mut Vec<Command>) {
        if self.local.is_some() {
            entries.extend([
                Command::new(
                    crate::tr!("Аккаунты", "Accounts"),
                    "people",
                    Msg::Show(Panel::Steam),
                )
                .group(""),
                Command::new(
                    crate::tr!("Загрузки", "Downloads"),
                    "dl",
                    Msg::Show(Panel::Downloads),
                )
                .key(self.prefs.keys.get(Action::Downloads)),
                Command::new(
                    crate::tr!("Обновить библиотеку", "Refresh library"),
                    "refresh",
                    Msg::Refresh,
                )
                .key(self.prefs.keys.get(Action::Refresh)),
            ]);
        }
    }

    pub(crate) fn commands(&self, tab: usize) -> Vec<Command> {
        use Command as C;
        let about = || {
            C::new(
                crate::tr!("О GameJetty", "About GameJetty"),
                "info",
                Msg::Show(Panel::About),
            )
        };
        match tab {
            0 => {
                let mut entries = vec![
                    C::new(
                        crate::tr!("Настройки", "Settings"),
                        "settings",
                        Msg::Show(Panel::Options),
                    )
                    .key(self.prefs.keys.get(Action::Settings)),
                ];
                if self.can_manage_external() {
                    entries.push(C::new(
                        crate::tr!("Добавить стороннюю игру…", "Add a non-Steam game…"),
                        "plus",
                        Msg::External(crate::external::Act::Add),
                    ));
                }
                self.add_library_commands(&mut entries);
                entries.push(if self.local.is_some() {
                    about().group("")
                } else {
                    about()
                });
                let exit = C::new(crate::tr!("Выход", "Quit"), "exit", Msg::Quit).key("Alt + F4");
                if self.desktop.bridge.is_some() {
                    entries.push(
                        C::new(
                            crate::tr!("Свернуть в трей", "Minimize to tray"),
                            "shrink",
                            Msg::Park(crate::desktop::Reason::ToTray),
                        )
                        .group(""),
                    );
                    entries.push(exit);
                } else {
                    entries.push(exit.group(""));
                }
                entries
            }
            1 => {
                let mut entries = vec![
                    C::new(crate::tr!("Сетка", "Grid"), "grid", Msg::Layout(false))
                        .checked(!self.prefs.list),
                    C::new(crate::tr!("Список", "List"), "list", Msg::Layout(true))
                        .checked(self.prefs.list),
                ];
                for (title, size) in CoverSize::choices() {
                    let mut entry = C::new(title, "", Msg::CoverSize(size))
                        .checked(self.prefs.cover_size == size);
                    if size == CoverSize::Tiny {
                        entry = entry.group(crate::tr!("Размер обложек", "Cover size"))
                    }
                    entries.push(entry)
                }
                entries.push(
                    C::new(
                        crate::tr!("Быстрый запуск", "Quick launch"),
                        "clock",
                        Msg::Resume(usize::from(self.prefs.resume == 0)),
                    )
                    .group("")
                    .checked(self.prefs.resume != 0),
                );
                entries.push(C::new(
                    crate::tr!("Все разделы…", "All sections…"),
                    "sidebar",
                    Msg::Show(Panel::Navigation),
                ));
                entries.push(C::new(
                    crate::tr!("Настроить разделы…", "Customize sections…"),
                    "lib",
                    Msg::Show(Panel::Options),
                ));
                entries
            }
            2 => {
                let mut entries = vec![
                    C::new(
                        crate::tr!("Найти игру", "Find a game"),
                        "search",
                        Msg::Focus,
                    )
                    .key(self.prefs.keys.get(Action::Find)),
                    C::new(
                        crate::tr!("Создать коллекцию…", "Create collection…"),
                        "folder",
                        Msg::Show(Panel::New(None)),
                    ),
                    C::new(
                        crate::tr!("История запусков", "Launch history"),
                        "clock",
                        Msg::Show(Panel::LaunchHistory),
                    ),
                ];
                if self.can_manage_external() {
                    entries.push(C::new(
                        crate::tr!("Добавить стороннюю игру…", "Add a non-Steam game…"),
                        "plus",
                        Msg::External(crate::external::Act::Add),
                    ));
                }
                self.add_library_commands(&mut entries);
                entries
            }
            _ => {
                use crate::updates::GitHubPage;
                let mut entries = vec![
                    C::new(
                        crate::tr!("Знакомство с GameJetty", "GameJetty tour"),
                        "home",
                        Msg::Show(Panel::Welcome(crate::Step::Welcome)),
                    ),
                    C::new(
                        crate::tr!("Горячие клавиши", "Keyboard shortcuts"),
                        "keys",
                        Msg::Show(Panel::Keys),
                    ),
                ];
                if self.can_check_updates() && crate::updates::configured() {
                    entries.extend([
                        C::new(
                            crate::tr!("Сообщить об ошибке", "Report a bug"),
                            "issue",
                            Msg::GitHub(GitHubPage::Bug),
                        )
                        .group("GitHub"),
                        C::new(
                            crate::tr!("Предложить функцию", "Suggest a feature"),
                            "idea",
                            Msg::GitHub(GitHubPage::Feature),
                        ),
                        C::new(
                            crate::tr!("Страница проекта", "Project page"),
                            "code",
                            Msg::GitHub(GitHubPage::Project),
                        ),
                        C::new(
                            crate::tr!("История обновлений", "Release history"),
                            "clock",
                            Msg::GitHub(GitHubPage::Releases),
                        ),
                    ]);
                } else {
                    let why = if self.local_only() || self.local.is_none() {
                        crate::tr!(
                            "В этом режиме ссылки на GitHub отключены. Обратная связь и история обновлений доступны в обычном режиме с разрешённым управлением Steam.",
                            "GitHub links are disabled in this mode. For feedback and release history, open GameJetty in normal mode with Steam controls enabled."
                        )
                    } else if self.save_error || self.file.is_none() {
                        crate::tr!(
                            "Проверьте доступ к настройкам и перезапустите GameJetty.",
                            "Check access to preferences and restart GameJetty."
                        )
                    } else {
                        crate::tr!(
                            "В этой сборке адрес репозитория GitHub не задан.",
                            "This build has no GitHub repository configured."
                        )
                    };
                    entries.push(
                        C::new(
                            crate::tr!("GitHub недоступен", "GitHub unavailable"),
                            "code",
                            Msg::Show(Panel::Info(why)),
                        )
                        .group(""),
                    );
                }
                entries.push(about().group(""));
                entries
            }
        }
    }

    pub(super) fn bar(&self) -> El {
        let mut line = row![].align_y(Center);
        for (i, (title, width)) in [
            "GameJetty",
            crate::tr!("Вид", "View"),
            crate::tr!("Инструменты", "Tools"),
            crate::tr!("Справка", "Help"),
        ]
        .into_iter()
        .zip(MENUS)
        .enumerate()
        {
            let open = self.menu == Some(i);
            let name: El = if i == 0 {
                let mark = svg(svg::Handle::from_memory(
                    include_bytes!("../assets/brand.svg").as_slice(),
                ))
                .width(21)
                .height(21);
                let chevron = icon(
                    if open { "up" } else { "down" },
                    14.,
                    if open { WHITE } else { GRAY },
                );
                row![mark, self.bold(title, 14.), chevron]
                    .align_y(Center)
                    .spacing(5)
                    .into()
            } else {
                self.label(title, 14., if open { WHITE } else { 200 })
                    .into()
            };
            let tab = self.btn(
                container(name)
                    .center_x(width as f32)
                    .center_y(HEIGHT as f32),
                Msg::Menu(i),
                if open { self.colors().selected } else { 0 },
                0,
            );
            let mut area = mouse_area(tab);
            if self.menu.is_some() {
                area = area.on_enter(Msg::MenuHover(i))
            }
            line = line.push(area)
        }
        let zoom = if self.maximized {
            "restore"
        } else {
            "maximize"
        };
        line = line.push(gap());
        let colors = self.colors();
        for (name, msg) in [
            ("minimize", Msg::Park(crate::desktop::Reason::Minimize)),
            (zoom, Msg::Maximize),
            ("close", Msg::Park(crate::desktop::Reason::Close)),
        ] {
            let control = button(
                container(icon(name, 16., 227))
                    .center_x(BUTTON as f32)
                    .center_y(HEIGHT as f32),
            )
            .padding(0)
            .on_press(msg)
            .style(move |_, state| {
                // Inset the highlight without shrinking the native hit targets.
                const PAD: f32 = 3.;
                let fill = match (name, state) {
                    ("close", button::Status::Hovered) => Color::from_rgb8(190, 41, 48),
                    ("close", button::Status::Pressed) => Color::from_rgb8(163, 34, 41),
                    (_, button::Status::Hovered) => c(colors.selected),
                    (_, button::Status::Pressed) => c(colors.selected + 12),
                    _ => return button::Style::default(),
                };
                button::Style {
                    background: Some(fill.into()),
                    border: Border {
                        color: c(colors.shell),
                        width: PAD,
                        radius: (CONTROL_RADIUS + PAD).into(),
                    },
                    ..Default::default()
                }
            });
            line = line.push(control)
        }
        container(line).width(Fill).into()
    }
    pub(super) fn popup(&self, tab: usize) -> El {
        let colors = self.colors();
        let mut body = column![].spacing(1).padding(6);
        for (i, item) in self.commands(tab).into_iter().enumerate() {
            if let Some(title) = item.group {
                let divider = container(space())
                    .width(Fill)
                    .height(1)
                    .style(move |_| surface(colors.divider, 0, 0.));
                body = body.push(container(divider).padding([4, 8]));
                if !title.is_empty() {
                    body = body.push(container(self.label(title, 11., GRAY)).padding([4, 10]));
                }
            }
            let glyph: El = if item.symbol.is_empty() {
                space().width(16).into()
            } else {
                icon(item.symbol, 16., 202)
            };
            let end = if item.checked {
                icon("check", 15., WHITE)
            } else if matches!(item.action, Msg::GitHub(_)) {
                icon("outbound", 13., GRAY)
            } else {
                self.label(item.shortcut, 12., 167).into()
            };
            let line = row![glyph, self.label(item.title, 13., 235).width(Fill), end]
                .align_y(Center)
                .spacing(10);
            let focused = self.cursor == Some(i);
            let command = button(container(line).padding([0, 10]).center_y(32))
                .on_press(item.action)
                .padding(0)
                .width(Fill)
                .style(move |_, status| button::Style {
                    background: (focused || matches!(status, button::Status::Pressed))
                        .then_some(c(colors.selected).into()),
                    border: stroke(0, CONTROL_RADIUS),
                    ..Default::default()
                });
            body = body.push(mouse_area(command).on_enter(Msg::MenuItem(tab, i)));
        }
        let left = MENUS[..tab].iter().sum::<u32>().max(8);
        let popup = container(body)
            .width(if matches!(tab, 0 | 2) { 250 } else { 239 })
            .style(move |_| container::Style {
                shadow: iced::Shadow {
                    color: Color::BLACK.scale_alpha(0.45),
                    offset: iced::Vector::new(0., 6.),
                    blur_radius: 18.,
                },
                ..surface(colors.raised, colors.divider, PANEL_RADIUS)
            });
        row![space().width(left as f32), column![v(4.), opaque(popup)]].into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use iced::keyboard::key::Named;

    #[test]
    fn help_groups_feedback_and_project_links_in_both_languages() {
        let app = App {
            local: Some(crate::Local::default()),
            file: Some("unused".into()),
            ..App::default()
        };
        if !crate::updates::configured() {
            assert_eq!(app.commands(3).len(), 4);
            return;
        }
        for lang in [crate::Language::Russian, crate::Language::English] {
            crate::i18n::select(lang);
            let items = app.commands(3);
            assert_eq!(items.len(), 7);
            assert_eq!(items[2].group, Some("GitHub"));
            assert_eq!(
                items[2].title,
                crate::tr!("Сообщить об ошибке", "Report a bug")
            );
            assert_eq!(
                items[3].title,
                crate::tr!("Предложить функцию", "Suggest a feature")
            );
            use crate::updates::GitHubPage::*;
            for (entry, expected) in items[2..6].iter().zip([Bug, Feature, Project, Releases]) {
                assert!(matches!(entry.action, Msg::GitHub(page) if page == expected));
                assert!(!crate::icons::path(entry.symbol).is_empty());
            }
            assert!(matches!(items[6].action, Msg::Show(Panel::About)));
        }
    }

    #[test]
    fn offline_help_explains_blocked_links_and_keeps_the_search() {
        let mut app = App::default();
        for mode in ["demo", "local", "inspect", "write failure"] {
            if mode != "demo" {
                app.local = Some(crate::Local::default());
                app.file = Some("unused".into());
            }
            app.prefs.local_only = mode == "local";
            app.save_error = mode == "write failure";
            if mode == "inspect" {
                app.inspect();
            }
            let items = app.commands(3);
            assert!(
                items
                    .iter()
                    .all(|item| !matches!(item.action, Msg::GitHub(_)))
            );
            for msg in [
                Msg::Search("demo".into()),
                Msg::Menu(3),
                Msg::MenuKey(Named::ArrowDown),
                Msg::MenuKey(Named::ArrowDown),
                Msg::MenuKey(Named::ArrowDown),
                Msg::MenuKey(Named::Enter),
            ] {
                let _ = app.update(msg);
            }
            assert!(matches!(app.panel, Panel::Info(_)));
            assert!(app.menu.is_none());
            assert_eq!(app.query, "demo");
            let _ = app.update(Msg::Escape);
            let _ = app.update(Msg::Menu(3));
            let _ = app.update(Msg::GitHub(crate::updates::GitHubPage::Bug));
            assert!(app.menu.is_none());
            assert_eq!(app.panel, Panel::Closed);
        }
    }

    #[test]
    fn logo_menu_keyboard_opens_accounts_and_preserves_search() {
        let mut app = App {
            local: Some(crate::Local::default()),
            ..App::default()
        };
        for msg in [
            Msg::Search("demo".into()),
            Msg::ToggleMenu,
            Msg::MenuKey(Named::ArrowDown),
            Msg::MenuKey(Named::Enter),
        ] {
            let _ = app.update(msg);
        }
        assert_eq!(app.panel, Panel::Steam);
        assert!(app.menu.is_none());
        assert_eq!(app.query, "demo");
    }

    #[test]
    fn logo_menu_without_steam_or_tray_only_exposes_available_actions() {
        let app = App::default();
        let items = app.commands(0);
        assert!(matches!(
            items
                .iter()
                .map(|item| &item.action)
                .collect::<Vec<_>>()
                .as_slice(),
            [
                Msg::Show(Panel::Options),
                Msg::Show(Panel::About),
                Msg::Quit
            ]
        ));
    }
}
