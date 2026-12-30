use super::*;
use crate::{
    launch::Action,
    transfers::{Phase, Transfer},
};
use iced::{Length, widget::column};

fn bytes(n: u64) -> String {
    let (unit, scale) = match n {
        0..=999 => return crate::tr_format!("{n} Б", "{n} B"),
        1000..=999_999 => (crate::tr!("КБ", "KB"), 1e3),
        1_000_000..=999_999_999 => (crate::tr!("МБ", "MB"), 1e6),
        _ => (crate::tr!("ГБ", "GB"), 1e9),
    };
    let amount = format!("{:.1} {unit}", n as f64 / scale);
    if crate::i18n::english() {
        amount
    } else {
        amount.replace('.', ",")
    }
}
fn time_left(s: u64) -> String {
    match s {
        0..=59 => crate::tr_format!("{s} с", "{s} s"),
        60..=3599 => crate::tr_format!("{} мин {} с", "{} min {} s", s / 60, s % 60),
        _ => crate::tr_format!("{} ч {} мин", "{} h {} min", s / 3600, s / 60 % 60),
    }
}
fn phase(p: Phase) -> &'static str {
    match p {
        Phase::Downloading => crate::tr!("Скачивание", "Downloading"),
        Phase::Preparing => crate::tr!("Подготовка", "Preparing"),
        Phase::Staging => crate::tr!("Установка", "Installing"),
        Phase::Verifying => crate::tr!("Проверка файлов", "Verifying files"),
        Phase::Removing => crate::tr!("Удаление", "Uninstalling"),
        Phase::Queued => crate::tr!("В очереди", "Queued"),
        Phase::Paused => crate::tr!("На паузе", "Paused"),
    }
}
pub(super) fn short_status(status: &str) -> &str {
    if status == phase(Phase::Verifying) {
        crate::tr!("Проверка", "Verifying")
    } else if status.ends_with('%') {
        status.split_whitespace().next_back().unwrap_or(status)
    } else {
        status
    }
}
fn percent(t: &Transfer) -> Option<u8> {
    t.total
        .filter(|&n| n > 0)
        .map(|total| ((u128::from(t.done) * 100 / u128::from(total)).min(100)) as u8)
}
fn rate(t: &Transfer) -> String {
    t.speed.map_or_else(
        || crate::tr!("Замеряем…", "Measuring…").into(),
        |speed| crate::tr_format!("{}/с", "{}/s", bytes(speed)),
    )
}
fn eta(t: &Transfer) -> String {
    t.eta
        .map_or_else(|| "".into(), |s| format!("≈ {}", time_left(s)))
}
fn bar(n: u8, width: impl Into<Length>, h: f32) -> El {
    widget::progress_bar(0.0..=100.0, f32::from(n))
        .length(width)
        .girth(h)
        .style(|_| widget::progress_bar::Style {
            background: c(65).into(),
            bar: c(234).into(),
            border: stroke(0, 3.),
        })
        .into()
}
fn pending(p: &crate::downloads::Pending) -> &'static str {
    let a = p.action;
    if p.quick {
        return if a == Action::Uninstall {
            crate::tr!("Удаление…", "Uninstalling…")
        } else {
            crate::tr!("Начинаем загрузку…", "Starting download…")
        };
    }
    if a == Action::Uninstall {
        crate::tr!("Подтвердите удаление в Steam", "Confirm uninstall in Steam")
    } else {
        crate::tr!(
            "Подтвердите установку в Steam",
            "Confirm installation in Steam"
        )
    }
}

impl App {
    fn active_download(&self) -> Option<&Transfer> {
        self.downloads
            .items
            .iter()
            .find(|t| self.transfer_visible(t.id))
    }
    pub(super) fn download_status(&self, id: u32) -> Option<String> {
        if let Some(t) = self.downloads.items.iter().find(|t| t.id == id) {
            return Some(match percent(t) {
                Some(n) if t.phase == Phase::Downloading => {
                    crate::tr_format!("Загрузка {n}%", "Downloading {n}%")
                }
                Some(n) if t.phase == Phase::Staging => {
                    crate::tr_format!("Установка {n}%", "Installing {n}%")
                }
                _ => phase(t.phase).into(),
            });
        }
        self.downloads
            .waiting
            .contains_key(&id)
            .then(|| crate::tr!("Ждём Steam", "Waiting for Steam").into())
    }
    pub(super) fn cover_progress(&self, id: u32, w: f32, h: f32, status: &str) -> El {
        let status = if w < 147. {
            short_status(status)
        } else {
            status
        };
        let mut body = column![
            row![icon("dl", 13., 221), self.label(status, 11., WHITE)]
                .align_y(Center)
                .spacing(4)
        ]
        .spacing(5)
        .align_x(Center);
        if let Some(n) = self
            .downloads
            .items
            .iter()
            .find(|t| t.id == id && matches!(t.phase, Phase::Downloading | Phase::Staging))
            .and_then(percent)
        {
            body = body.push(bar(n, w - 30., 3.));
        }
        let tag = self
            .btn(body, Msg::Show(Panel::Downloads), 26, 60)
            .padding([6, 8]);
        container(tag)
            .align_right(w)
            .align_bottom(h)
            .padding(7)
            .into()
    }
    fn download_title(&self, id: u32, max: f32) -> String {
        let title = self
            .db
            .games
            .iter()
            .find(|g| g.id == id)
            .map_or("Steam", |g| g.name.as_str());
        self.caption(title, max, 13.)
    }
    pub(super) fn download_footer(&self) -> El {
        let mut line = row![icon("dl", 15., 210)].align_y(Center).spacing(8);
        let small = self.size.width < 1080.;
        let limit = if small { 105. } else { 160. };
        if let Some(t) = self.active_download() {
            line = line.push(
                self.label(self.download_title(t.id, limit), 12., WHITE)
                    .font(self.face(Weight::Semibold)),
            );
            if let Some(n) = percent(t) {
                line = line
                    .push(bar(n, if small { 64 } else { 94 }, 4.))
                    .push(self.label(format!("{n}%"), 12., WHITE));
            }
            if t.phase == Phase::Downloading {
                line = line
                    .push(self.label(rate(t), 12., 213))
                    .push(self.label(eta(t), 12., 183));
            } else {
                line = line.push(self.label(phase(t.phase), 12., 202));
            }
        } else if let Some((&id, action)) = self
            .downloads
            .waiting
            .iter()
            .find(|(id, _)| self.transfer_visible(**id))
        {
            line = line
                .push(self.label(self.download_title(id, limit), 12., WHITE))
                .push(self.label(pending(action), 12., 192));
        } else {
            let title = if self.downloads.error.is_some() {
                crate::tr!("Проверьте загрузки", "Check downloads")
            } else {
                crate::tr!("Загрузки", "Downloads")
            };
            line = line.push(self.label(title, 12., 204));
        }
        let btn = self.btn(
            container(line).center_y(27).padding([0, 10]),
            Msg::Show(Panel::Downloads),
            0,
            0,
        );
        widget::tooltip(
            btn,
            container(self.label(crate::tr!("Открыть загрузки", "Open downloads"), 12., WHITE))
                .padding(7)
                .style(|_| surface(34, 54, CONTROL_RADIUS)),
            widget::tooltip::Position::Top,
        )
        .gap(4)
        .delay(iced::time::Duration::from_millis(450))
        .into()
    }
    fn progress_text(&self, t: &Transfer, compact: bool) -> El {
        let amount = if let Some(total) = t.total {
            crate::tr_format!("{} из {}", "{} of {}", bytes(t.done), bytes(total))
        } else if t.done > 0 {
            bytes(t.done)
        } else {
            String::new()
        };
        if compact && t.phase == Phase::Downloading {
            let speed = row![
                self.label(rate(t), 12., 224),
                gap(),
                self.label(eta(t), 12., 195)
            ]
            .align_y(Center);
            return if amount.is_empty() {
                speed.into()
            } else {
                column![self.label(amount, 12., 195), speed]
                    .spacing(5)
                    .into()
            };
        }
        let mut stats = row![self.label(amount, 12., 195), gap()]
            .align_y(Center)
            .spacing(10);
        if t.phase == Phase::Downloading {
            stats = stats
                .push(self.label(rate(t), 12., 224))
                .push(self.label(eta(t), 12., 195));
        }
        stats.into()
    }
    pub(super) fn download_in_card(&self, id: u32) -> El {
        let mut body = column![
            row![
                icon("dl", 15., 210),
                self.label(self.download_status(id).unwrap_or_default(), 13., WHITE)
                    .font(self.face(Weight::Semibold)),
                gap(),
                self.label(crate::tr!("Загрузки", "Downloads"), 12., 186),
                icon("next", 13., 192)
            ]
            .spacing(6)
            .align_y(Center)
        ]
        .spacing(8);
        if let Some(t) = self.downloads.items.iter().find(|t| t.id == id) {
            if let Some(n) = percent(t) {
                body = body.push(bar(n, Fill, 4.))
            }
            if t.phase == Phase::Downloading || t.total.is_some() {
                body = body.push(self.progress_text(t, true));
            }
        }
        self.btn(body, Msg::Show(Panel::Downloads), self.colors().raised, 59)
            .padding(10)
            .width(Fill)
            .into()
    }
    fn download_row(&self, id: u32, status: &str, item: Option<&Transfer>, waiting: bool) -> El {
        let Some(g) = self.db.games.iter().find(|g| g.id == id) else {
            return space().into();
        };
        let mut top = row![
            self.bold(self.download_title(id, 254.), 14.),
            gap(),
            self.label(status, 12., 198)
        ]
        .align_y(Center)
        .spacing(8);
        if let Some(n) = item.and_then(percent) {
            top = top.push(self.bold(format!("{n}%"), 14.));
        }
        let mut body = column![top].width(Fill).spacing(8);
        if let Some(t) = item {
            if let Some(n) = percent(t) {
                body = body.push(bar(n, Fill, 5.));
            }
            if t.total.is_some() || t.phase == Phase::Downloading || t.done > 0 {
                body = body.push(self.progress_text(t, false));
            }
        }
        if waiting {
            body = body.push(
                self.btn(
                    self.label(crate::tr!("Убрать ожидание", "Dismiss"), 12., 210),
                    Msg::ForgetWaiting(id),
                    0,
                    65,
                )
                .padding([4, 8]),
            );
        }
        let colors = self.colors();
        let art = self.rounded_photo(&g.art.head, 88, 42., CONTROL_RADIUS, colors.raised);
        container(row![art, body].spacing(13).align_y(Center))
            .style(move |_| surface(colors.raised, colors.divider, PANEL_RADIUS))
            .width(Fill)
            .padding(12)
            .into()
    }
    pub(super) fn downloads_page(&self) -> El {
        let mut body = column![].spacing(8);
        let mut count = 0;
        for t in self
            .downloads
            .items
            .iter()
            .filter(|t| self.transfer_visible(t.id))
        {
            body = body.push(self.download_row(t.id, phase(t.phase), Some(t), false));
            count += 1;
        }
        for (&id, a) in &self.downloads.waiting {
            if self.transfer_visible(id) {
                body = body.push(self.download_row(id, pending(a), None, !a.quick));
                count += 1;
            }
        }
        if count == 0 {
            body = body.push(
                container(
                    column![
                        icon("dl", 26., 166),
                        self.bold(
                            crate::tr!("Сейчас загрузок нет", "No active downloads"),
                            16.
                        ),
                        self.label(
                            if self.local.is_none() {
                                crate::tr!(
                                    "Здесь видны загрузки и установки Steam.",
                                    "Steam downloads and installations appear here."
                                )
                            } else if self.local_only() {
                                crate::tr!(
                                    "Команды Steam отключены. Здесь доступен только просмотр.",
                                    "Steam controls are off. Downloads are read-only."
                                )
                            } else {
                                crate::tr!(
                                    "Для установки откройте карточку игры в библиотеке.",
                                    "To install a game, open it in your library."
                                )
                            },
                            13.,
                            GRAY
                        )
                    ]
                    .align_x(Center)
                    .spacing(9),
                )
                .center_x(Fill)
                .padding(22),
            );
        }
        let mut header = false;
        for &(id, result) in &self.downloads.recent {
            if !self.transfer_visible(id) {
                continue;
            }
            if !header {
                body = body.push(v(5.)).push(self.label(
                    crate::tr!("В этом сеансе", "This session"),
                    13.,
                    GRAY,
                ));
                header = true;
            }
            body = body.push(self.download_row(id, crate::downloads::message(result), None, false));
        }
        let help = if self.local.is_none() {
            crate::tr!(
                "Демонстрационные данные. Steam не используется.",
                "Demo data. Steam is inactive in this mode."
            )
        } else if self.downloads.waiting.values().any(|p| !p.quick) {
            crate::tr!(
                "Подтвердите действие в Steam. Если передумали, отмените его там. Убрать ожидание можно без отмены загрузки.",
                "Confirm or cancel in Steam. Dismissing a pending request here won’t cancel the download."
            )
        } else if !self.downloads.waiting.is_empty() {
            crate::tr!(
                "Ждём ответ Steam. Когда операция начнётся, статус обновится автоматически.",
                "Waiting for Steam. The status will update automatically when the operation starts."
            )
        } else if count > 0 {
            crate::tr!(
                "Средняя скорость и время до конца скачивания обновляются по данным Steam с задержкой. Пауза и отмена доступны в Steam.",
                "Average speed and time remaining may lag behind Steam. Pause or cancel in Steam."
            )
        } else {
            crate::tr!(
                "Время установки зависит от диска и размера игры.",
                "Installation time depends on your drive and the game size."
            )
        };
        body = body.push(v(5.));
        if let Some(err) = self.downloads.error {
            body = body.push(
                self.label(crate::downloads::message(err), 13., 220)
                    .wrapping(text::Wrapping::Word),
            );
        }
        let mut foot = row![
            self.label(help, 12., GRAY)
                .wrapping(text::Wrapping::Word)
                .width(Fill)
        ]
        .align_y(Center)
        .spacing(20);
        if self.local.is_some() && !self.local_only() {
            foot = foot.push(
                self.btn(
                    row![
                        icon("steam", 16., 218),
                        self.label(crate::tr!("Загрузки Steam", "Steam downloads"), 13., WHITE),
                        icon("next", 13., 184)
                    ]
                    .spacing(7)
                    .align_y(Center),
                    Msg::OpenDownloads,
                    0,
                    62,
                )
                .padding([8, 12]),
            );
        }
        body.push(foot).width(Fill).into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn amounts_percent_and_estimates_are_not_invented() {
        let mut t = Transfer {
            id: 5,
            phase: Phase::Downloading,
            done: 7,
            total: None,
            speed: None,
            eta: None,
        };
        assert_eq!(percent(&t), None);
        assert_eq!(rate(&t), "Замеряем…");
        assert_eq!(eta(&t), "");
        t.total = Some(8);
        t.speed = Some(12_300_000);
        t.eta = Some(75);
        assert_eq!(percent(&t), Some(87));
        assert_eq!(short_status("Загрузка 87%"), "87%");
        assert_eq!(short_status("Проверка файлов"), "Проверка");
        assert_eq!(rate(&t), "12,3 МБ/с");
        assert_eq!(eta(&t), "≈ 1 мин 15 с");
        assert_eq!(time_left(3700), "1 ч 1 мин");
        t.total = Some(0);
        assert_eq!(percent(&t), None);
    }
}
