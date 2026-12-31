use super::*;
use crate::{history::local_time, tr};
use iced::widget::column;

impl App {
    pub(super) fn history_page(&self) -> El {
        let colors = self.colors();
        let paused = self.prefs.pause_history;
        let intro = tr!(
            "Последние 50 запусков через GameJetty. История хранится только на этом ПК.",
            "The last 50 launches through GameJetty. History stays on this PC."
        );
        let mut page =
            column![self.label(intro, 13., GRAY).wrapping(text::Wrapping::Word)].spacing(7);
        if self.local.as_ref().is_some_and(|l| !l.inspect) {
            let toggle = self
                .btn(
                    self.label(
                        if paused {
                            tr!("Возобновить", "Resume")
                        } else {
                            tr!("Приостановить", "Pause")
                        },
                        13.,
                        WHITE,
                    ),
                    Msg::PauseHistory(!paused),
                    colors.raised,
                    colors.edge,
                )
                .padding([6, 11]);
            let mut controls = row![
                self.label(
                    if paused {
                        tr!("Запись на паузе", "History paused")
                    } else {
                        tr!("Запись включена", "Recording enabled")
                    },
                    13.,
                    WHITE
                ),
                gap(),
                toggle
            ]
            .align_y(Center)
            .spacing(8);
            if !self.prefs.history.is_empty() {
                controls = controls.push(
                    self.btn(
                        self.label(tr!("Очистить…", "Clear…"), 13., GRAY),
                        Msg::Show(Panel::ClearHistory),
                        0,
                        colors.edge,
                    )
                    .padding([6, 11]),
                );
            }
            page = page.push(controls);
        }
        let mut empty = true;
        for entry in &self.prefs.history {
            let Some(game) = self.history_game(entry) else {
                continue;
            };
            empty = false;
            let user = entry
                .user
                .map(|id| self.user_label(id))
                .unwrap_or_else(|| tr!("На этом ПК", "On this PC").to_owned());
            let name = column![
                self.fitted_title(&game.name, 296., 14.),
                self.label(self.caption(&user, 296., 12.), 12., GRAY)
            ]
            .spacing(2)
            .width(Fill);
            let item = row![
                icon(if game.external { "screen" } else { "steam" }, 18., 194),
                name,
                self.label(local_time(entry.when), 12., GRAY)
            ]
            .align_y(Center)
            .spacing(10);
            page = page.push(
                container(item)
                    .width(Fill)
                    .padding([8, 12])
                    .style(move |_| surface(colors.raised, colors.edge, CONTROL_RADIUS + 2.)),
            );
        }
        if empty {
            page = page.push(
                container(self.label(
                    tr!("Нет запусков для отображения.", "No launches to show."),
                    14.,
                    GRAY,
                ))
                .center_x(Fill)
                .center_y(84),
            );
        }
        page.into()
    }

    pub(super) fn clear_history_page(&self) -> El {
        let colors = self.colors();
        column![
            self.label(tr!(
                "Удалить все записи GameJetty, включая запуски со скрытых аккаунтов? Данные Steam сохранятся.",
                "Delete all GameJetty records, including launches on hidden accounts? Steam data will be preserved."
            ), 14., WHITE).wrapping(text::Wrapping::Word),
            row![
                gap(),
                self.btn(
                    self.label(tr!("Отмена", "Cancel"), 13., GRAY),
                    Msg::Show(Panel::LaunchHistory),
                    0, 0,
                ).padding([7, 11]),
                self.btn(
                    self.label(tr!("Очистить", "Clear history"), 13., WHITE),
                    Msg::ClearHistory,
                    colors.selected, colors.edge,
                ).padding([7, 11])
            ].spacing(7).align_y(Center)
        ].spacing(16).into()
    }
}
