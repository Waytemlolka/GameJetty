use super::*;
use crate::{autosync::Event, launch, licenses::ImportError, tr, tr_format};
use iced::widget::column;

impl App {
    pub(super) fn sync_detail(&self, id: u64) -> Option<&'static str> {
        match self.sync.results.get(&id)? {
            Event::Manual(_) => Some(tr!("Нужен вход в Steam", "Sign in manually")),
            Event::Read(_, Err(ImportError::Incomplete)) => {
                Some(tr!("Неполный ответ", "Incomplete response"))
            }
            Event::Read(_, Err(_)) => Some(tr!("Не обновлено", "Not updated")),
            _ => None,
        }
    }

    pub(super) fn sync_box(&self) -> El {
        let p = self.colors();
        let mut body = column![].spacing(8);
        let mut action = None;
        let completed = self
            .sync
            .results
            .values()
            .filter(|v| matches!(v, Event::Read(_, Ok(_))))
            .count();
        let total = self.sync.total;
        if self.sync.active() {
            let stage = match self.sync.stage {
                Some(Event::Restoring) => tr!(
                    "Возвращаем исходный аккаунт…",
                    "Restoring the original account…"
                )
                .into(),
                _ if self.sync.stopping() => {
                    tr!("Завершаем текущий шаг…", "Finishing current step…").into()
                }
                Some(Event::Connecting) => {
                    tr!("Ожидаем вход в Steam…", "Waiting for Steam sign-in…").into()
                }
                Some(Event::Switching(id)) => tr_format!(
                    "Переключаем Steam · {}",
                    "Switching Steam · {}",
                    self.user_label(id)
                ),
                Some(Event::Reading(id)) => {
                    tr_format!("Получаем игры · {}", "Importing · {}", self.user_label(id))
                }
                _ => tr!("Обновляем библиотеку…", "Updating library…").to_owned(),
            };
            let done = self.sync.results.len();
            let percent = done as f32 / total.max(1) as f32;
            let bar = widget::progress_bar(0.0..=1.0, percent)
                .girth(5.)
                .style(move |_| widget::progress_bar::Style {
                    background: c(p.selected).into(),
                    bar: c(222).into(),
                    border: stroke(0, 4.),
                });
            body=body.push(row![self.label(stage,14.,WHITE).width(Fill).wrapping(text::Wrapping::WordOrGlyph),
                self.label(format!("{done} / {total}"),13.,GRAY)].spacing(8).align_y(Center))
                .push(bar)
                .push(self.label(tr!("Если Steam запросит вход или Steam Guard, подтвердите его в самом Steam.",
                    "If prompted, sign in or confirm Steam Guard in Steam."),12.,GRAY).wrapping(text::Wrapping::Word));
            if self.panel == Panel::Steam && !self.sync.stopping() {
                action = Some((Msg::StopSync, tr!("Остановить", "Stop import")));
            }
            for (&id, &event) in &self.sync.results {
                let detail = match event {
                    Event::Read(_, Ok(n)) => {
                        tr_format!("Получено игр · {n}", "Games received · {n}")
                    }
                    _ => self.sync_detail(id).unwrap_or_default().to_owned(),
                };
                body = body.push(
                    row![
                        icon("steam", 15., GRAY),
                        self.label(self.caption(&self.user_label(id), 168., 13.), 13., WHITE),
                        gap(),
                        self.label(detail, 12., GRAY)
                    ]
                    .spacing(8)
                    .align_y(Center),
                );
            }
        } else if self.sync.refreshing() {
            body = body.push(self.label(
                tr!(
                    "Обновляем активный аккаунт…",
                    "Refreshing the active account…"
                ),
                13.,
                WHITE,
            ));
        } else {
            if let Some(Event::Done(result)) = self.sync.stage {
                let status = match result {
                    Err(launch::CANCELLED) => tr!("Импорт остановлен", "Import stopped").to_owned(),
                    Err(reason) => launch::message(reason).to_owned(),
                    Ok(()) if completed == total => tr_format!(
                        "Библиотека обновлена · {completed} из {total}",
                        "Library updated · {completed} of {total}"
                    ),
                    Ok(()) => tr_format!(
                        "Обновлено {completed} из {total}. Остальные профили проверьте вручную.",
                        "Updated {completed} of {total}. Check remaining accounts manually."
                    ),
                };
                body = body.push(
                    self.label(status, 14., WHITE)
                        .wrapping(text::Wrapping::Word),
                );
            }
            if self.can_sync_all()
                && (!matches!(self.sync.stage, Some(Event::Done(Ok(()))))
                    || completed != total
                    || self.panel == Panel::Steam)
            {
                let hint = if self.panel == Panel::Steam {
                    tr!(
                        "Steam запустится и по очереди переключит сохранённые аккаунты, затем вернётся к исходному.",
                        "Steam will start, switch through saved accounts, then return to the original."
                    )
                } else {
                    tr!(
                        "Steam запустится, проверит сохранённые аккаунты и вернётся к исходному. В дальнейшем обновляется только активный профиль.",
                        "Steam will start, switch through saved accounts and return to the original. Only the active account will refresh automatically later."
                    )
                };
                body = body.push(self.label(hint, 12., GRAY).wrapping(text::Wrapping::Word));
                action = Some((
                    Msg::SyncAll,
                    tr!("Загрузить все библиотеки", "Import all libraries"),
                ));
            }
        }
        if let Some((message, title)) = action {
            body = body.push(
                self.btn(
                    container(self.label(title, 13., 19).font(self.face(Weight::Semibold)))
                        .center_x(Fill),
                    message,
                    241,
                    0,
                )
                .width(Fill)
                .padding(8),
            );
        }
        container(body)
            .width(Fill)
            .padding(12)
            .style(move |_| surface(p.raised, p.edge, CONTROL_RADIUS + 3.))
            .into()
    }
}
