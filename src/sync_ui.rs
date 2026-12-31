use super::*;
use crate::{autosync::Event, launch, licenses::ImportError, tr, tr_format};
use iced::widget::column;

impl App {
    pub(super) fn sync_detail(&self, id: u64) -> Option<&'static str> {
        match self.sync.results.get(&id) {
            Some(Event::Manual(_)) => {
                Some(tr!("Войдите вручную в Steam", "Sign in manually in Steam"))
            }
            Some(Event::Read(_, Err(ImportError::Incomplete))) => {
                Some(tr!("Неполный ответ Steam", "Incomplete Steam response"))
            }
            Some(Event::Read(_, Err(ImportError::AccountChanged))) => {
                Some(tr!("Сеанс Steam изменился", "Steam session changed"))
            }
            Some(Event::Read(_, Err(ImportError::Save))) => {
                Some(tr!("Ошибка записи на диск", "Could not save to disk"))
            }
            None if !self.sync.active() && self.sync.batch.contains(&id) => {
                Some(tr!("Проверка прервана", "Check interrupted"))
            }
            _ => None,
        }
    }

    pub(super) fn sync_time(&self, r: &crate::licenses::Report) -> String {
        if r.updated_at == 0 && r.unresolved == 0 {
            return tr!("Время обновления неизвестно", "Update time unavailable").into();
        }
        if r.unresolved > 0 {
            return tr!("Неполный список", "Partial list").into();
        }
        let time = crate::history::local_time(r.updated_at);
        tr_format!("Обновлено · {time}", "Updated · {time}")
    }

    fn verified_index(&self) -> Option<usize> {
        let (game, _) = self.sync.verification?;
        self.db
            .games
            .iter()
            .position(|g| g.id == game && !g.external)
            .filter(|&i| self.db.visible(i))
    }

    fn verification_note(&self) -> Option<String> {
        let (game, id) = self.sync.verification?;
        let local = self.local.as_ref()?;
        if self.prefs.hidden.contains(&id) || self.profile(id).is_none() {
            return None;
        }
        let status = if let Some(reason) = self.sync_detail(id) {
            reason
        } else if local.scanning {
            tr!("Читаем список игр…", "Reading the game list…")
        } else if local.stale || !matches!(self.sync.results.get(&id), Some(Event::Read(_, Ok(_))))
        {
            tr!("Проверить доступ не удалось", "Couldn’t verify access")
        } else {
            let report = local.info.reports.get(&id);
            match report.and_then(|r| r.games.get(&game)) {
                _ if report.is_none_or(|r| r.waiting_ids.contains(&game)) => {
                    tr!("Проверить доступ не удалось", "Couldn’t verify access")
                }
                _ if report.is_some_and(|r| r.unresolved != 0) => {
                    tr!("Неполный ответ Steam", "Incomplete Steam response")
                }
                Some(a) if a.family > 0 => tr!(
                    "Семейная лицензия есть. Свободна ли копия, Steam проверит при запуске.",
                    "Shared license found. Steam checks whether a copy is free at launch."
                ),
                Some(a) if a.own => tr!(
                    "Семейная лицензия не найдена. Есть личная копия.",
                    "No shared license found. This account owns a copy."
                ),
                _ => tr!("Лицензия на игру не найдена.", "No game license found."),
            }
        };
        let title = self
            .verified_index()
            .map(|i| self.db.games[i].name.clone())
            .unwrap_or_else(|| format!("AppID {game}"));
        Some(format!("{title} · {}\n{status}", self.user_label(id)))
    }

    pub(super) fn sync_box(&self) -> El {
        let p = self.colors();
        let mut body = column![].spacing(8);
        let mut action = None;
        let completed = self
            .sync
            .results
            .iter()
            .filter(|(id, v)| self.sync.batch.contains(*id) && matches!(v, Event::Read(_, Ok(_))))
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
            let done = self
                .sync
                .batch
                .iter()
                .filter(|id| self.sync.results.contains_key(id))
                .count();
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
                if !self.sync.batch.contains(&id) {
                    continue;
                }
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
                        "Обновлено {completed} из {total}. Проверьте сообщения у аккаунтов.",
                        "Updated {completed} of {total}. Check the messages beside your accounts."
                    ),
                };
                body = body.push(
                    self.label(status, 14., WHITE)
                        .wrapping(text::Wrapping::Word),
                );
                if let Some(note) = self.verification_note() {
                    let mut line = row![
                        self.label(note, 13., 218)
                            .width(Fill)
                            .wrapping(text::Wrapping::WordOrGlyph)
                    ]
                    .spacing(8)
                    .align_y(Center);
                    if self.panel == Panel::Steam
                        && self.local.as_ref().is_some_and(|l| !l.scanning && !l.stale)
                        && let Some(i) = self.verified_index()
                    {
                        line = line.push(
                            self.btn(
                                self.label(tr!("К игре", "Game details"), 13., WHITE),
                                Msg::Show(Panel::Details(i)),
                                p.selected,
                                p.edge,
                            )
                            .padding([7, 9]),
                        );
                    }
                    body = body.push(line);
                }
            }
            let retry = self.retry_profiles().len();
            if retry > 0 && self.can_sync_all() {
                body = body.push(
                    self.btn(
                        container(self.label(
                            tr_format!(
                                "Повторить неудачные попытки · {retry}",
                                "Retry unfinished accounts · {retry}"
                            ),
                            13.,
                            WHITE,
                        ))
                        .center_x(Fill),
                        Msg::SyncRetry,
                        p.selected,
                        p.edge,
                    )
                    .padding(8)
                    .width(Fill),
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        Local,
        licenses::{Access, Report},
        steam::Profile,
    };

    #[test]
    fn verification_never_promises_a_free_copy_or_trusts_a_partial_list() {
        let mut app = App::default();
        let mut local = Local::default();
        local.info.profiles.push(Profile {
            id: 4,
            name: "Family".into(),
        });
        let mut report = Report::default();
        report.games.insert(
            6,
            Access {
                family: 1,
                ..Access::default()
            },
        );
        local.info.reports.insert(4, report);
        app.local = Some(local);
        app.sync.verification = Some((6, 4));
        app.sync.results.insert(4, Event::Read(4, Ok(1)));
        let note = || tr!("Свободна ли копия", "whether a copy is free");
        assert!(app.verification_note().unwrap().contains(note()));
        app.local
            .as_mut()
            .unwrap()
            .info
            .reports
            .get_mut(&4)
            .unwrap()
            .unresolved = 1;
        assert!(!app.verification_note().unwrap().contains(note()));
        app.local.as_mut().unwrap().info.reports.clear();
        let unknown = app.verification_note().unwrap();
        assert!(unknown.contains(tr!("Проверить доступ не удалось", "Couldn’t verify access")));
        app.prefs.hidden.insert(4);
        assert!(app.verification_note().is_none());
    }

    #[test]
    fn partial_report_cannot_display_a_success_timestamp() {
        let app = App::default();
        let mut r = Report {
            updated_at: 1700000000,
            ..Report::default()
        };
        assert!(
            app.sync_time(&r)
                .contains(&crate::history::local_time(r.updated_at))
        );
        r.unresolved = 1;
        assert!(
            !app.sync_time(&r)
                .contains(&crate::history::local_time(r.updated_at))
        );
    }
}
