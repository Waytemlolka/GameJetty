use super::*;
use crate::{external::Act, library::Game, tr};
use iced::widget::column;
impl App {
    pub(super) fn rounded_game(
        &self,
        g: &Game,
        source: &Option<crate::art::Source>,
        width: impl Into<iced::Length>,
        h: f32,
        r: f32,
        tint: u8,
    ) -> El {
        let w = width.into();
        stack![self.game_art(g, source, w, h, r), corners(w, h, r, tint)].into()
    }
    pub(super) fn game_art(
        &self,
        game: &Game,
        source: &Option<crate::art::Source>,
        width: impl Into<iced::Length>,
        height: f32,
        radius: f32,
    ) -> El {
        if !game.external || source.is_some() {
            return self.photo(source, width, height, radius);
        }
        let initials = game
            .name
            .split_whitespace()
            .filter_map(|s| s.chars().next())
            .take(2)
            .collect::<String>()
            .to_uppercase();
        let shade = iced::gradient::Linear::new(iced::Degrees(145.))
            .add_stop(0., c(62))
            .add_stop(1., c(23));
        container(
            self.label(initials, (height * 0.26).clamp(14., 55.), 198)
                .font(self.face(Weight::Semibold)),
        )
        .center_x(width)
        .center_y(height)
        .clip(true)
        .style(move |_| container::Style {
            background: Some(iced::Gradient::Linear(shade).into()),
            border: stroke(62, radius),
            ..Default::default()
        })
        .into()
    }
    fn file_label(&self, path: Option<&std::path::Path>) -> El {
        let name = match path {
            None => tr!("Выберите файл .exe", "Select an .exe file").into(),
            Some(p) if self.prefs.private => p
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .to_string(),
            Some(p) => p.display().to_string(),
        };
        self.label(name, 13., 195)
            .wrapping(text::Wrapping::WordOrGlyph)
            .width(Fill)
            .into()
    }
    pub(super) fn local_editor(&self, editing: bool) -> El {
        let valid = self.can_save_link();
        let field = text_input(tr!("Название игры", "Game title"), &self.draft)
            .id("local-title")
            .size(14)
            .padding(10)
            .style(|theme, s| text_input::Style {
                background: c(19).into(),
                border: stroke(65, CONTROL_RADIUS),
                ..field(theme, s)
            })
            .font(self.face(Weight::Normal))
            .on_input(Msg::Draft)
            .on_submit(Msg::External(Act::Save));
        let choose = self
            .btn(
                self.label(tr!("Выбрать…", "Choose…"), 13., 225),
                Msg::External(Act::Browse),
                32,
                56,
            )
            .padding([7, 12]);
        let mut body = column![
            self.bold(tr!("Название", "Title"), 13.),
            field,
            v(2.),
            self.bold(tr!("Файл игры", "Game file"), 13.),
            row![self.file_label(self.editor.file.as_deref()), choose]
                .spacing(10)
                .align_y(Center)
        ]
        .spacing(8);
        let hint = if let Some(error) = self.editor.error {
            error
        } else if !valid && !self.draft.trim().is_empty() && self.editor.file.is_some() {
            tr!(
                "Проверьте название и файл. Они не должны повторяться.",
                "Check the title and file. They must be unique."
            )
        } else {
            tr!(
                "Ярлык останется в GameJetty на этом ПК. Добавляйте только те файлы, которым доверяете.",
                "The shortcut stays in GameJetty on this PC. Choose only files you trust."
            )
        };
        let cancel = self
            .btn(
                self.label(tr!("Отмена", "Cancel"), 13., 212),
                Msg::Show(Panel::Closed),
                0,
                49,
            )
            .padding([8, 15]);
        let title = if editing {
            tr!("Сохранить", "Save")
        } else {
            tr!("Добавить", "Add game")
        };
        let submit: El = if valid {
            self.btn(self.label(title, 13., 18), Msg::External(Act::Save), 238, 0)
                .padding([8, 15])
                .into()
        } else {
            container(self.label(title, 13., 135))
                .padding([8, 15])
                .style(|_| surface(38, 0, CONTROL_RADIUS))
                .into()
        };
        body = body
            .push(self.label(hint, 12., 162).wrapping(text::Wrapping::Word))
            .push(v(7.))
            .push(row![gap(), cancel, submit].spacing(8).align_y(Center));
        body.into()
    }
    pub(super) fn local_prompt(&self, id: u32, removing: bool) -> El {
        let Some(entry) = self.db.org.external.get(&id) else {
            return space().into();
        };
        let mut body = column![
            self.bold(entry.name.clone(), 15.)
                .wrapping(text::Wrapping::WordOrGlyph)
        ]
        .spacing(10);
        let (hint, title, event) = if removing {
            (
                tr!(
                    "Ярлык исчезнет из библиотеки, избранного и коллекций. Файлы игры останутся на диске.",
                    "The shortcut will be removed from your library, favorites and collections. Game files will stay on disk."
                ),
                tr!("Убрать", "Remove"),
                Act::Remove(id),
            )
        } else {
            body = body.push(self.file_label(entry.path.as_deref()));
            (
                tr!(
                    "GameJetty откроет этот файл напрямую. Запускайте только знакомые программы.",
                    "GameJetty will open this file directly. Launch only software you trust."
                ),
                tr!("Запустить", "Launch"),
                Act::Run(id),
            )
        };
        let buttons = row![
            gap(),
            self.btn(
                self.label(tr!("Отмена", "Cancel"), 13., 212),
                Msg::Show(Panel::Closed),
                0,
                49
            )
            .padding([8, 15]),
            self.btn(self.label(title, 13., 18), Msg::External(event), 238, 0)
                .padding([8, 15])
        ]
        .spacing(8);
        body.push(self.label(hint, 13., 181).wrapping(text::Wrapping::Word))
            .push(v(3.))
            .push(buttons)
            .into()
    }
    pub(super) fn move_page(&self, id: u32) -> El {
        let Some(game) = self.db.games.iter().find(|g| g.id == id && !g.external) else {
            return space().into();
        };
        let mut body = column![
            self.bold(game.name.clone(), 16.)
                .wrapping(text::Wrapping::WordOrGlyph)
        ]
        .spacing(10);
        if !self.prefs.private {
            for folder in &game.paths {
                body = body.push(
                    self.label(folder.display().to_string(), 12., GRAY)
                        .wrapping(text::Wrapping::WordOrGlyph),
                )
            }
        }
        let steps = [
            tr!(
                "В Steam откройте «Настройки» → «Хранилище».",
                "In Steam, go to Settings → Storage."
            ),
            tr!(
                "Если диска назначения ещё нет в списке, добавьте его. Затем выберите исходный диск.",
                "Add the destination drive if needed. Then select the current drive."
            ),
            tr!(
                "Отметьте игру, нажмите «Переместить» и выберите новый диск. Дождитесь окончания переноса в Steam.",
                "Select your game, choose Move and pick a destination. Wait for Steam to finish moving it."
            ),
        ];
        for (i, s) in steps.iter().enumerate() {
            body = body.push(
                row![
                    container(self.label((i + 1).to_string(), 12., 212))
                        .center(23)
                        .style(|_| surface(46, 0, 12.)),
                    self.label(*s, 13., 208)
                        .width(Fill)
                        .wrapping(text::Wrapping::Word)
                ]
                .spacing(10)
                .align_y(Center),
            )
        }
        body.push(v(5.))
            .push(
                row![
                    self.btn(
                        self.label(
                            tr!("Обновить после переноса", "Refresh after moving"),
                            13.,
                            212
                        ),
                        Msg::External(Act::CheckLocation),
                        0,
                        53
                    )
                    .padding([8, 13]),
                    gap(),
                    self.btn(
                        self.label(tr!("Открыть Steam", "Open Steam"), 13., 18),
                        Msg::External(Act::OpenSteam),
                        236,
                        0
                    )
                    .padding([8, 13])
                ]
                .spacing(8),
            )
            .into()
    }
}
