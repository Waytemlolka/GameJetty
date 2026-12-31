use super::{App, Msg, Panel};
use crate::motion::smooth;
use crate::{
    icons,
    library::{ACCOUNTS, Filter, Sort},
};
use iced::{
    Alignment::Center,
    Border, Color, ContentFit, Element, Font,
    Length::Fill,
    Theme,
    font::Weight,
    widget::{
        self, button, column, container, hover, image, mouse_area, opaque, row, scrollable, space,
        stack, svg, text, text_input,
    },
};
#[path = "context.rs"]
mod context;
#[path = "external_ui.rs"]
mod external_ui;
use crate::external::Act;
#[path = "download_ui.rs"]
mod download_ui;
#[path = "history_ui.rs"]
mod history_ui;
#[path = "menubar.rs"]
mod menubar;
#[path = "options.rs"]
mod options;
#[path = "play_ui.rs"]
mod play_ui;
#[path = "sync_ui.rs"]
mod sync_ui;
#[path = "welcome.rs"]
mod welcome;
use crate::{
    CoverSize,
    settings::{Appearance, Density, Typeface},
};
fn age(seconds: u64) -> String {
    match seconds {
        0..60 => crate::tr!("только что", "just now").into(),
        n @ 60..3600 => crate::tr_format!("{} мин назад", "{} min ago", n / 60),
        n @ 3600..86400 => crate::tr_format!("{} ч назад", "{} h ago", n / 3600),
        n => crate::tr_format!("{} дн. назад", "{} d ago", n / 86400),
    }
}
type El = Element<'static, Msg>;
fn group_names() -> [&'static str; 3] {
    [
        crate::tr!("Библиотека", "Library"),
        crate::tr!("Коллекции", "Collections"),
        crate::tr!("Аккаунты", "Accounts"),
    ]
}

const GUTTER: f32 = 14.;
const INSET: f32 = 8.;
const PANEL_PAD: f32 = 1.;
const FOOTER_HEIGHT: f32 = 34.;
const CONTROL_RADIUS: f32 = 9.;
const COVER_RADIUS: f32 = 12.;
const PANEL_RADIUS: f32 = 16.;
const HERO_RADIUS: f32 = 18.;

#[derive(Clone, Copy)]
struct Palette {
    shell: u8,
    library: u8,
    edge: u8,
    raised: u8,
    selected: u8,
    hover: u8,
    divider: u8,
    dialog: u8,
}

impl Appearance {
    fn colors(self) -> Palette {
        match self {
            Self::Dark => Palette {
                shell: 25,
                library: 16,
                edge: 46,
                raised: 29,
                selected: 52,
                hover: 39,
                divider: 52,
                dialog: 22,
            },
            Self::Oled => Palette {
                shell: 7,
                library: 0,
                edge: 35,
                raised: 17,
                selected: 35,
                hover: 21,
                divider: 42,
                dialog: 0,
            },
        }
    }
}

impl App {
    fn colors(&self) -> Palette {
        self.prefs.appearance.colors()
    }
    fn compact(&self) -> bool {
        self.prefs.density == Density::Compact
    }
    fn nav_height(&self) -> f32 {
        if self.compact() { 30. } else { 36. }
    }
    fn header_height(&self) -> f32 {
        if self.compact() { 50. } else { 62. }
    }
    fn panel_left(&self) -> f32 {
        self.side().max(INSET)
    }
    fn content_width(&self) -> f32 {
        (self.size.width - self.panel_left() - INSET - 2. * (PANEL_PAD + self.margin())).floor()
    }
    fn grid_spacing(&self) -> (f32, f32) {
        let gap = if self.compact() { GUTTER } else { GUTTER + 4. };
        // Spread the extra horizontal space across the columns when the sidebar is hidden.
        let extra = if self.can_pin() && !self.prefs.sidebar {
            4.
        } else {
            0.
        };
        (gap + extra, gap)
    }
    fn can_pin(&self) -> bool {
        self.size.width >= if self.prefs.list { 1160. } else { 980. }
            && self.prefs.enabled.contains(&true)
    }
    fn sidebar_control(&self) -> El {
        let (symbol, action, hint) = if !self.can_pin() {
            (
                "menu",
                Msg::Show(Panel::Navigation),
                crate::tr!("Открыть разделы", "Open navigation"),
            )
        } else if self.prefs.sidebar {
            (
                "sidebar",
                Msg::Sidebar(false),
                crate::tr!("Скрыть боковую панель", "Hide sidebar"),
            )
        } else {
            (
                "sidebar",
                Msg::Sidebar(true),
                crate::tr!("Показать боковую панель", "Show sidebar"),
            )
        };
        widget::tooltip(
            self.square(symbol, action, false, 30.),
            container(self.label(hint, 12., WHITE))
                .padding(7)
                .style(|_| surface(34, 54, CONTROL_RADIUS)),
            widget::tooltip::Position::Bottom,
        )
        .gap(5)
        .delay(iced::time::Duration::from_millis(450))
        .into()
    }
}

// Use the actual space left after the sidebar and margins.
fn columns(width: f32, size: CoverSize) -> usize {
    let target = match size {
        CoverSize::Tiny => 112.,
        CoverSize::Small => 130.,
        CoverSize::Normal => 160.,
        CoverSize::Large => 200.,
        CoverSize::Huge => 240.,
    };
    ((width + GUTTER) / (target + GUTTER)).round().max(1.) as usize
}
// Use the bundled semibold face so narrow and wide letters get their actual space.
impl App {
    fn caption(&self, name: &str, width: f32, size: f32) -> String {
        static INTER: std::sync::LazyLock<ttf_parser::Face<'static>> =
            std::sync::LazyLock::new(|| {
                ttf_parser::Face::parse(include_bytes!("../assets/inter-600.ttf"), 0)
                    .expect("bundled Inter")
            });
        static GEIST: std::sync::LazyLock<ttf_parser::Face<'static>> =
            std::sync::LazyLock::new(|| {
                ttf_parser::Face::parse(include_bytes!("../assets/geist-600.ttf"), 0)
                    .expect("bundled Geist")
            });
        let font = match self.prefs.typeface {
            Typeface::Geist => &GEIST,
            Typeface::Inter => &INTER,
        };
        let unit = size / f32::from(font.units_per_em());
        let advance = |c| {
            font.glyph_index(c)
                .and_then(|id| font.glyph_hor_advance(id))
                .map_or(size, |n| f32::from(n) * unit)
        };
        let limit = width - 2.;
        let shortened = limit - advance('…');
        let mut used = 0.;
        let mut last = 0;
        for (pos, c) in name.char_indices() {
            used += advance(c);
            if used > limit {
                return format!("{}…", name[..last].trim_end());
            }
            if used <= shortened {
                last = pos + c.len_utf8();
            }
        }
        name.to_owned()
    }
}
const WHITE: u8 = 237;
const GRAY: u8 = 178;
fn c(n: u8) -> Color {
    Color::from_rgb8(n, n, n)
}
impl App {
    fn face(&self, weight: Weight) -> Font {
        Font {
            weight,
            ..Font::with_name(match self.prefs.typeface {
                Typeface::Geist => "Geist",
                Typeface::Inter => "Inter",
            })
        }
    }
    fn label(&self, s: impl Into<String>, size: f32, tint: u8) -> widget::Text<'static> {
        text(s.into())
            .font(self.face(Weight::Normal))
            .size(size)
            .color(c(tint))
            .wrapping(text::Wrapping::None)
    }
    fn hint(&self, target: impl Into<El>, label: &str, position: widget::tooltip::Position) -> El {
        widget::tooltip(
            target,
            container(
                self.label(label, 13., WHITE)
                    .wrapping(text::Wrapping::WordOrGlyph),
            )
            .max_width(360)
            .padding([7, 10])
            .style(|_| surface(36, 59, CONTROL_RADIUS)),
            position,
        )
        .gap(5)
        .delay(iced::time::Duration::from_millis(380))
        .into()
    }
    fn fitted_title(&self, name: &str, width: f32, size: f32) -> El {
        let short = self.caption(name, width * 0.97, size);
        let clipped = short != name;
        let label = self.bold(short, size);
        if clipped {
            self.hint(label, name, widget::tooltip::Position::Bottom)
        } else {
            label.into()
        }
    }
    fn bold(&self, s: impl Into<String>, size: f32) -> widget::Text<'static> {
        self.label(s, size, WHITE).font(self.face(Weight::Bold))
    }
}
fn stroke(n: u8, r: f32) -> Border {
    Border {
        color: c(n),
        width: if n == 0 { 0. } else { 1. },
        radius: r.into(),
    }
}
fn surface(bg: u8, line: u8, r: f32) -> container::Style {
    container::Style {
        background: Some(c(bg).into()),
        border: stroke(line, r),
        ..Default::default()
    }
}
fn icon(name: &str, size: f32, tint: u8) -> El {
    thread_local! {
        static ICONS: std::cell::RefCell<std::collections::HashMap<String, svg::Handle>> = Default::default();
    }
    let handle=ICONS.with_borrow_mut(|icons|{
        if let Some(h)=icons.get(name){return h.clone()}
        let fill = matches!(name, "play" | "filled");
    let path = icons::path(if name == "filled" { "star" } else { name });
    let data = format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24"><path d="{}" fill="{}" stroke="white" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"/></svg>"#,
        path,
        if fill { "white" } else { "none" }
    );
    let handle=svg::Handle::from_memory(data.into_bytes());
        icons.insert(name.to_owned(),handle.clone());
        handle
    });
    svg(handle)
        .width(size)
        .height(size)
        .style(move |_, _| svg::Style {
            color: Some(c(tint)),
        })
        .into()
}
impl App {
    fn rounded_photo(
        &self,
        source: &Option<crate::art::Source>,
        width: impl Into<iced::Length>,
        h: f32,
        radius: f32,
        tint: u8,
    ) -> El {
        let w = width.into();
        stack![
            self.photo(source, w, h, radius),
            corners(w, h, radius, tint)
        ]
        .into()
    }
    fn photo(
        &self,
        source: &Option<crate::art::Source>,
        w: impl Into<iced::Length>,
        h: f32,
        r: f32,
    ) -> El {
        use crate::art::Source;
        let w = w.into();
        match source {
            None => picture(None, w, h, r),
            Some(Source::Ready(handle)) => picture(Some(handle), w, h, r),
            Some(Source::Custom(path, original)) if self.art.failed(path) => {
                self.photo(original, w, h, r)
            }
            Some(Source::Deferred(path) | Source::Custom(path, _)) => {
                if let Some(handle) = self.art.get(path) {
                    return picture(handle.as_ref(), w, h, r);
                }
                let path = path.clone();
                widget::sensor(picture(None, w, h, r))
                    .key(path.clone())
                    .anticipate(380.)
                    .on_show(move |_| Msg::RequestArt(path.clone()))
                    .into()
            }
        }
    }
}

fn picture(handle: Option<&image::Handle>, w: impl Into<iced::Length>, h: f32, r: f32) -> El {
    let w = w.into();
    let Some(handle) = handle else {
        let sz = if h > 120. { 40. } else { 22. };
        return container(icon("steam", sz, 115))
            .center_x(w)
            .center_y(h)
            .style(move |_| surface(36, 49, r))
            .into();
    };
    let picture = image(handle.clone())
        .width(w)
        .height(h)
        .content_fit(ContentFit::Cover)
        .border_radius(r);
    stack![space().width(w).height(h), picture]
        .clip(true)
        .into()
}

fn gap() -> widget::Space {
    space().width(Fill)
}
fn v(h: f32) -> widget::Space {
    space().height(h)
}

fn corner_svg(degrees: u16) -> String {
    format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24"><path transform="rotate({degrees} 12 12)" fill="white" d="M0 0H24A24 24 0 0 0 0 24Z"/></svg>"#
    )
}

// ContentFit::Cover may crop the image's own rounded edges. Mask the final
// composite (image, gradients and badges) at the visible bounds on both backends.
fn corners(w: impl Into<iced::Length>, h: f32, radius: f32, tint: u8) -> El {
    static MASKS: std::sync::LazyLock<[svg::Handle; 4]> = std::sync::LazyLock::new(|| {
        [0, 90, 180, 270].map(|a| svg::Handle::from_memory(corner_svg(a).into_bytes()))
    });
    let corner = |idx: usize| {
        svg(MASKS[idx].clone())
            .width(radius)
            .height(radius)
            .style(move |_, _| svg::Style {
                color: Some(c(tint)),
            })
    };
    column![
        row![corner(0), gap(), corner(1)],
        space().height(Fill),
        row![corner(3), gap(), corner(2)]
    ]
    .width(w)
    .height(h)
    .into()
}

impl App {
    fn btn(&self, body: impl Into<El>, msg: Msg, bg: u8, line: u8) -> button::Button<'static, Msg> {
        let colors = self.colors();
        button(body)
            .padding(0)
            .on_press(msg)
            .style(move |_, status| {
                let hot = matches!(status, button::Status::Hovered | button::Status::Pressed);
                let shade = if hot {
                    if bg > 200 {
                        215
                    } else {
                        bg.saturating_add(12).max(colors.hover)
                    }
                } else {
                    bg
                };
                button::Style {
                    background: (shade > 0).then(|| c(shade).into()),
                    border: stroke(line, CONTROL_RADIUS),
                    text_color: c(WHITE),
                    ..Default::default()
                }
            })
    }
}
fn hit(body: impl Into<El>, msg: Msg) -> El {
    button(body)
        .padding(0)
        .on_press(msg)
        .style(|_, _| button::Style::default())
        .into()
}
impl App {
    fn square(&self, name: &str, msg: Msg, active: bool, sz: f32) -> El {
        self.btn(
            container(icon(name, 16., if active { WHITE } else { GRAY })).center(sz),
            msg,
            if active { 58 } else { 0 },
            0,
        )
        .into()
    }
}
fn rail(body: impl Into<El>) -> scrollable::Scrollable<'static, Msg> {
    scrollable(body)
        .direction(scrollable::Direction::Vertical(
            scrollable::Scrollbar::new().width(5).scroller_width(5),
        ))
        .style(|theme, s| {
            let mut a = scrollable::default(theme, s);
            let tint = match s {
                scrollable::Status::Dragged {
                    is_vertical_scrollbar_dragged: true,
                    ..
                } => 155,
                scrollable::Status::Hovered {
                    is_vertical_scrollbar_hovered: true,
                    ..
                } => 111,
                _ => 64,
            };
            a.vertical_rail.scroller.background = c(tint).into();
            a.vertical_rail.background = None;
            a.vertical_rail.scroller.border.radius = 2.5.into();
            a
        })
}
fn field(_: &Theme, _: text_input::Status) -> text_input::Style {
    text_input::Style {
        background: Color::TRANSPARENT.into(),
        border: Border::default(),
        icon: c(160),
        placeholder: c(169),
        value: c(248),
        selection: c(87),
    }
}
impl App {
    fn brand(&self) -> El {
        let mark = svg(svg::Handle::from_memory(
            include_bytes!("../assets/brand.svg").as_slice(),
        ))
        .width(28)
        .height(28);
        row![mark, self.bold("GameJetty", 18.)]
            .spacing(8)
            .align_y(Center)
            .into()
    }
    fn choice(&self, name: &str, title: &str, msg: Msg, active: bool) -> El {
        let mut r = row![
            icon(name, 16., GRAY),
            self.label(title, 13., WHITE).width(Fill)
        ]
        .align_y(Center)
        .spacing(9);
        if active {
            r = r.push(icon("check", 16., WHITE))
        }
        self.btn(r, msg, if active { self.colors().selected } else { 0 }, 0)
            .padding([7, 9])
            .width(Fill)
            .into()
    }
    fn steam_button(&self) -> El {
        let Some(local) = &self.local else {
            return space().into();
        };
        let caption = if local.scanning {
            crate::tr!("Поиск…", "Searching…")
        } else if local.stale || local.info.problems > 0 {
            crate::tr!("Проверить", "Check")
        } else {
            "Steam"
        };
        let row = row![
            icon("steam", 18., WHITE),
            self.bold(caption, 14.),
            icon("down", 12., GRAY)
        ]
        .align_y(Center)
        .spacing(8);
        self.btn(row, Msg::Show(Panel::Steam), 0, 0)
            .padding(6)
            .into()
    }
    fn avatar(&self, id: u64, sz: f32, fallback: &'static str) -> El {
        if !self.prefs.private
            && self.prefs.avatars
            && !self.prefs.hidden.contains(&id)
            && let Some(bitmap) = self.local.as_ref().and_then(|l| l.info.avatars.get(&id))
        {
            return image(bitmap.clone()).width(sz).height(sz).into();
        }
        icon(fallback, sz.min(18.), GRAY)
    }
    fn steam_profiles(&self, compact: bool) -> El {
        let Some(local) = &self.local else {
            return space().into();
        };
        let profiles = &local.info.profiles;
        let colors = self.colors();
        let mut col = column![].spacing(if compact { 2 } else { 5 });
        let visible = self.prefs.visible(profiles).count();
        let hidden = profiles.len() - visible;
        let dot = || {
            container(space())
                .width(7)
                .height(7)
                .style(|_| surface(242, 0, 4.))
        };
        if compact {
            for (i, p) in profiles
                .iter()
                .enumerate()
                .filter(|(_, p)| !self.prefs.hidden.contains(&p.id))
            {
                let active = local.info.active == Some(p.id);
                let name = self.profile_name(p);
                let available = if self.panel == Panel::Navigation {
                    216.
                } else {
                    self.side() - if active { 124. } else { 109. }
                };
                let short = self.caption(&name, available.max(76.), 14.);
                let mut line = row![
                    self.avatar(p.id, 20., "steam"),
                    container(self.label(short, 14., if active { WHITE } else { 200 }))
                        .width(Fill)
                        .clip(true)
                ]
                .spacing(8)
                .align_y(Center);
                if active {
                    line = line.push(dot())
                }
                let f = Filter::Account(i);
                let count = if local.info.reports.contains_key(&p.id) {
                    self.db.count(f).to_string()
                } else {
                    "—".into()
                };
                line = line.push(self.label(count, 12., GRAY));
                let item = self
                    .btn(
                        container(line).center_y(self.nav_height()).padding([0, 9]),
                        if local.info.reports.contains_key(&p.id) {
                            Msg::Filter(f)
                        } else {
                            Msg::Show(Panel::Steam)
                        },
                        if self.db.filter == f {
                            self.colors().selected
                        } else {
                            0
                        },
                        0,
                    )
                    .width(Fill);
                let hint = if active {
                    crate::tr_format!("{name} · Активен в Steam", "{name} · Active in Steam")
                } else {
                    crate::tr_format!("{name} · Библиотека Steam", "{name} · Steam library")
                };
                col = col.push(widget::tooltip(
                    item,
                    container(self.label(hint, 13., WHITE))
                        .padding(8)
                        .style(|_| surface(36, 59, CONTROL_RADIUS)),
                    widget::tooltip::Position::Right,
                ));
            }
            if visible == 0 {
                let title = if hidden > 0 {
                    crate::tr!("Управление аккаунтами", "Manage accounts")
                } else if local.scanning {
                    crate::tr!("Поиск профилей…", "Finding profiles…")
                } else {
                    crate::tr!("Нет профилей", "No profiles")
                };
                col = col.push(
                    self.btn(self.label(title, 13., GRAY), Msg::Show(Panel::Steam), 0, 0)
                        .padding(10),
                );
            }
            return col.into();
        }
        for is_hidden in [false, true] {
            if is_hidden && hidden == 0 {
                continue;
            }
            let count = if is_hidden { hidden } else { visible };
            let group = if is_hidden {
                crate::tr!("Скрытые", "Hidden")
            } else {
                crate::tr!("В библиотеке", "In library")
            };
            col = col
                .push(v(5.))
                .push(self.bold(format!("{group}   {count}"), 14.));
            if count == 0 {
                let title = if hidden > 0 {
                    crate::tr!("Все аккаунты скрыты", "All accounts are hidden")
                } else if local.scanning {
                    crate::tr!("Идёт поиск…", "Searching…")
                } else {
                    crate::tr!("Профили Steam не найдены", "No Steam profiles found")
                };
                col = col.push(self.label(title, 13., GRAY));
            }
            for p in profiles
                .iter()
                .filter(|p| self.prefs.hidden.contains(&p.id) == is_hidden)
            {
                let active = local.info.active == Some(p.id);
                let name = self
                    .bold(self.profile_name(p), 14.)
                    .wrapping(text::Wrapping::WordOrGlyph);
                let mut meta = row![self.label(
                    if self.prefs.private {
                        "Steam".to_owned()
                    } else {
                        self.profile_hint(p.id)
                    },
                    12.,
                    GRAY
                )]
                .align_y(Center)
                .spacing(8);
                if active {
                    meta =
                        meta.push(dot())
                            .push(self.label(crate::tr!("Активен", "Active"), 12., 230))
                }
                let mut title = column![name, meta].spacing(2).width(Fill);
                if !is_hidden {
                    if let Some(reason) = self.sync_detail(p.id) {
                        title = title.push(
                            self.label(reason, 12., WHITE)
                                .wrapping(text::Wrapping::Word),
                        );
                    }
                    let detail = if let Some(r) = local.info.reports.get(&p.id) {
                        title = title.push(
                            self.label(self.sync_time(r), 12., GRAY)
                                .wrapping(text::Wrapping::Word),
                        );
                        let hidden = r.games.values().filter(|v| v.hidden).count();
                        if hidden > 0 {
                            title = title.push(self.label(
                                crate::tr_format!(
                                    "Видно {}  ·  Скрыто в Steam {hidden}",
                                    "Visible {}  ·  Hidden in Steam {hidden}",
                                    r.games.len() - hidden
                                ),
                                12.,
                                GRAY,
                            ))
                        }
                        if r.unresolved > 0 {
                            title = title.push(self.label(
                                crate::tr_format!(
                                    "Не распознано · {}",
                                    "Unrecognized · {}",
                                    r.unresolved
                                ),
                                12.,
                                GRAY,
                            ));
                        }
                        let mut text = crate::tr_format!(
                            "Свои {} · Семья {}",
                            "Owned {} · Family {}",
                            r.games.values().filter(|v| !v.hidden && v.own).count(),
                            r.games
                                .values()
                                .filter(|v| !v.hidden && v.family > 0)
                                .count()
                        );
                        if !r.local_only.is_empty() {
                            text.push_str(&crate::tr_format!(
                                " · Ещё на ПК {}",
                                " · Other installs {}",
                                r.local_only.len()
                            ));
                        }
                        text
                    } else {
                        if local.info.damaged.contains(&p.id) {
                            crate::tr!(
                                "Файл списка не читается. Проверьте раздел «Данные».",
                                "Unable to read the game list. Check the Data section."
                            )
                            .into()
                        } else {
                            crate::tr!("Список ещё не загружен", "Games not imported yet").into()
                        }
                    };
                    title =
                        title.push(self.label(detail, 12., GRAY).wrapping(text::Wrapping::Word));
                    if let Some(check) = local.info.checks.get(&p.id) {
                        let summary = if check.total == 0 {
                            crate::tr!("GJCheck пуста", "GJCheck is empty").into()
                        } else if check.extra == 0 && check.missing == 0 {
                            crate::tr_format!(
                                "GJCheck · {} из {} совпали",
                                "GJCheck · {} of {} matched",
                                check.total,
                                check.total
                            )
                        } else {
                            crate::tr_format!(
                                "GJCheck · пропущено {} · лишних {}",
                                "GJCheck · {} missing · {} extra",
                                check.missing,
                                check.extra
                            )
                        };
                        title = title
                            .push(self.label(summary, 12., 210).wrapping(text::Wrapping::Word));
                    }
                }
                let edit = self
                    .btn(
                        self.label(crate::tr!("Переименовать", "Rename"), 13., 211),
                        Msg::Show(Panel::Rename(p.id)),
                        0,
                        61,
                    )
                    .padding([6, 8]);
                let visibility = if is_hidden {
                    crate::tr!("Показать", "Show")
                } else {
                    crate::tr!("Скрыть", "Hide")
                };
                let hide = self.btn(
                    container(self.label(visibility, 13., 221))
                        .center_x(68)
                        .center_y(28),
                    Msg::Hide(p.id),
                    0,
                    61,
                );
                let mut r = row![self.avatar(p.id, 28., "steam"), title]
                    .align_y(Center)
                    .spacing(8);
                if !active
                    && !is_hidden
                    && !self.local_only()
                    && !local.scanning
                    && !local.importing
                    && !local.stale
                {
                    let change = self
                        .btn(
                            self.label(crate::tr!("Войти", "Switch"), 13., 215),
                            Msg::SwitchAccount(p.id),
                            0,
                            61,
                        )
                        .padding([6, 8]);
                    r = r.push(self.hint(
                        change,
                        crate::tr!("Переключить аккаунт в Steam", "Switch Steam account"),
                        widget::tooltip::Position::Top,
                    ));
                }
                if !self.prefs.private && !is_hidden && crate::friend_code(p.id).is_some() {
                    r = r.push(self.friend_button(p.id));
                }
                if !self.prefs.private {
                    r = r.push(edit)
                }
                let r = r.push(hide);
                col = col.push(
                    container(r)
                        .width(Fill)
                        .padding(9)
                        .style(move |_| surface(colors.raised, colors.edge, COVER_RADIUS)),
                );
            }
        }
        col.into()
    }
    fn refresh_button(&self) -> El {
        let Some(local) = &self.local else {
            return space().into();
        };
        let text = if local.scanning {
            crate::tr!("Сканирование…", "Scanning…")
        } else {
            crate::tr!("Обновить", "Refresh")
        };
        let mut r = row![icon("refresh", 15., 201)].spacing(8).align_y(Center);
        if self.size.width > 1080. && !self.prefs.list {
            r = r.push(self.label(text, 13., 205))
        }
        let key = self.prefs.keys.get(crate::shortcuts::Action::Refresh);
        let hint = if local.scanning {
            text.to_owned()
        } else if key.is_empty() {
            crate::tr!("Обновить библиотеку", "Refresh library").into()
        } else {
            crate::tr_format!("Обновить библиотеку · {key}", "Refresh library · {key}")
        };
        self.hint(
            self.btn(r, Msg::Refresh, 0, 54).padding([6, 10]),
            &hint,
            widget::tooltip::Position::Bottom,
        )
    }
    fn side(&self) -> f32 {
        if !self.prefs.sidebar || !self.can_pin() {
            0.
        } else {
            (self.size.width * 0.16).clamp(200., 240.).round()
                + if self.compact() { 0. } else { 16. }
        }
    }
    fn margin(&self) -> f32 {
        (self.size.width * 0.022).clamp(16., 28.).round() + if self.compact() { 0. } else { 4. }
    }
    fn nav_item(&self, filter: Filter, name: &str) -> El {
        let active = self.db.filter == filter;
        let tint = if active { WHITE } else { 200 };
        let title = self
            .label(
                if matches!(filter, Filter::Collection(_) | Filter::Account(_)) {
                    let available = if self.panel == Panel::Navigation {
                        216.
                    } else {
                        (self.side() - 98.).max(102.)
                    };
                    self.caption(&self.title(filter), available, 14.)
                } else {
                    self.title(filter)
                },
                14.,
                tint,
            )
            .font(self.face(if active {
                Weight::Semibold
            } else {
                Weight::Normal
            }));
        let body = row![
            icon(name, 15., tint),
            container(title).width(Fill).clip(true),
            self.label(self.db.count(filter).to_string(), 12., tint)
        ]
        .spacing(9)
        .align_y(Center);
        self.btn(
            container(body).center_y(self.nav_height()).padding([0, 9]),
            Msg::Filter(filter),
            if active { self.colors().selected } else { 0 },
            0,
        )
        .width(Fill)
        .into()
    }
    fn title(&self, f: Filter) -> String {
        match f {
            Filter::Hidden => crate::tr!("Скрытые в Steam", "Hidden in Steam"),
            Filter::Family => "Steam Family",
            Filter::Personal => crate::tr!("Личные", "Owned"),
            Filter::Games => crate::tr!("Игры", "Games"),
            Filter::Software => crate::tr!("Программы", "Software"),
            Filter::External => crate::tr!("Сторонние игры", "Non-Steam games"),
            Filter::Demos => crate::tr!("Демоверсии", "Demos"),
            Filter::All => crate::tr!("Все игры", "All games"),
            Filter::Installed => crate::tr!("Установлено", "Installed"),
            Filter::Missing => crate::tr!("Не установлено", "Not installed"),
            Filter::Starred => crate::tr!("Избранное", "Favorites"),
            Filter::Account(a) if self.local.is_some() => {
                return self
                    .local
                    .as_ref()
                    .and_then(|l| l.info.profiles.get(a))
                    .map_or_else(|| "Steam".into(), |p| self.profile_name(p));
            }
            Filter::Account(a) => ACCOUNTS[a],
            Filter::Collection(k) => self
                .db
                .org
                .collections
                .get(k)
                .map_or(crate::tr!("Коллекция", "Collection"), |c| &c.name),
        }
        .into()
    }
    fn navigation(&self, all: bool) -> El {
        let mut col = column![].spacing(2);
        for (k, name) in group_names().iter().enumerate() {
            if !all && !self.prefs.enabled[k] {
                continue;
            }
            let folded = self.prefs.folded[k] && !all;
            let arrow = icon(if folded { "next" } else { "down" }, 13., 157);
            let name = self
                .label(*name, 13., 161)
                .font(self.face(Weight::Semibold));
            let head = container(row![arrow, name].align_y(Center).spacing(10))
                .center_y(28)
                .padding([0, 10])
                .width(Fill);
            let mut r = row![].align_y(Center);
            r = if all {
                r.push(head)
            } else {
                r.push(self.btn(head, Msg::Fold(k), 0, 0).width(Fill))
            };
            if !folded && k == 1 {
                r = r.push(self.square("plus", Msg::Show(Panel::New(None)), false, 28.))
            }
            if !folded && k == 2 {
                r = r.push(self.square(
                    "people",
                    Msg::Show(if self.local.is_some() {
                        Panel::Steam
                    } else {
                        Panel::Navigation
                    }),
                    false,
                    28.,
                ))
            }
            if k != 0 {
                col = col.push(v(8.))
            }
            col = col.push(r);
            if folded {
                continue;
            }
            match k {
                0 => {
                    for (f, n) in [
                        (Filter::All, "lib"),
                        (Filter::Installed, "screen"),
                        (Filter::Missing, "dl"),
                        (Filter::Starred, "star"),
                    ] {
                        if all || self.show_entry(f) {
                            col = col.push(self.nav_item(f, n))
                        }
                    }
                }
                1 => {
                    for i in 0..self.db.org.collections.len() {
                        col = col.push(self.nav_item(Filter::Collection(i), "folder"))
                    }
                }
                _ if self.local.is_some() => {
                    col = col.push(self.steam_profiles(true));
                }
                _ => {
                    for i in 0..ACCOUNTS.len() {
                        col = col.push(self.nav_item(Filter::Account(i), "steam"))
                    }
                }
            }
        }
        col.into()
    }
    fn sidebar(&self) -> El {
        let col = column![
            v(12.),
            smooth(rail(self.navigation(false)).height(Fill)),
            v(8.)
        ]
        .padding([0, 10]);
        container(col).height(Fill).width(self.side()).into()
    }
    fn header(&self) -> Element<'_, Msg> {
        let colors = self.colors();
        let mut r = row![self.sidebar_control()].spacing(10).align_y(Center);
        let search = text_input(
            if self.size.width < 900. {
                crate::tr!("Поиск игр", "Search games")
            } else {
                crate::tr!("Поиск по всем играм", "Search all games")
            },
            &self.query,
        )
        .font(self.face(Weight::Normal))
        .on_input(Msg::Search)
        .id("search")
        .padding([6, 0])
        .size(14)
        .style(field);
        let end: El = if self.query.is_empty() {
            let key = self.prefs.keys.get(crate::shortcuts::Action::Find);
            if key.is_empty() {
                space().into()
            } else {
                container(self.label(key.replace('+', " "), 11., 201))
                    .padding([2, 5])
                    .style(move |_| surface(colors.raised, 64, 4.))
                    .into()
            }
        } else {
            self.square("close", Msg::Search(String::new()), false, 26.)
        };
        let bar = container(
            row![icon("search", 16., GRAY), search, end]
                .align_y(Center)
                .spacing(9),
        )
        .padding([0, 10])
        .center_y(32)
        .width(if self.prefs.list {
            320.
        } else {
            (self.size.width * 0.30).clamp(300., 460.)
        })
        .style(move |_| surface(colors.raised, colors.divider, 11.));
        r = r.push(bar);
        r = r.push(gap());
        let a = if let Filter::Account(a) = self.db.filter
            && self.local.is_none()
        {
            a
        } else {
            0
        };
        let avatar = container(
            self.label(&ACCOUNTS[a][..1], 15., 20)
                .font(self.face(Weight::Bold)),
        )
        .center(26)
        .style(|_| surface(227, 0, 16.));
        let user = row![avatar, self.bold(ACCOUNTS[a], 14.), icon("down", 12., GRAY)]
            .align_y(Center)
            .spacing(10);
        r = r.push(if self.local.is_some() {
            self.steam_button()
        } else {
            El::from(
                self.btn(user, Msg::Show(Panel::Navigation), 0, 0)
                    .padding(5),
            )
        });
        container(r)
            .width(Fill)
            .center_y(self.header_height())
            .padding([0., self.margin()])
            .into()
    }

    fn account(&self, i: usize, tile: Option<f32>) -> El {
        let full = tile.is_none();
        if self.local.is_some() {
            return self.live_account(i, tile);
        }
        let Some(a) = self.db.owner(i) else {
            let g = &self.db.games[i];
            let line = row![
                icon("steam", 15., GRAY),
                self.label(format!("Steam   ·   {}", g.size), 12., GRAY)
            ]
            .spacing(6)
            .align_y(Center);
            return hit(container(line).center_y(18), Msg::Select(i));
        };
        let tint = if full { WHITE } else { GRAY };
        let mut r = row![icon("steam", if full { 17. } else { 15. }, tint)]
            .spacing(6)
            .align_y(Center);
        if full {
            r = r.push(self.label("Steam  /", 13., tint))
        }
        r = r.push(self.label(ACCOUNTS[a], if full { 13. } else { 12. }, tint));
        if !full && self.db.games[i].profiles.len() > 1 {
            r = r.push(
                container(self.label(
                    format!("+{}", self.db.games[i].profiles.len() - 1),
                    11.,
                    203,
                ))
                .padding([1, 4])
                .style(|_| surface(42, 0, 4.)),
            );
        }
        let r = r.push(icon("down", 12., GRAY));
        let body = container(r)
            .center_y(if full { 40 } else { 18 })
            .padding([0, if full { 15 } else { 0 }]);
        self.btn(
            body,
            Msg::Show(Panel::Pick(i)),
            if full { 29 } else { 0 },
            if full { 81 } else { 0 },
        )
        .into()
    }
    fn play(&self, i: usize, w: impl Into<iced::Length>) -> El {
        let (ico, title, action) = self.game_action(i);
        let r = row![
            icon(ico, 14., 15),
            self.label(title, 14., 16).font(self.face(Weight::Semibold))
        ]
        .spacing(10)
        .align_y(Center);
        self.btn(container(r).center_x(w).center_y(40), action, 247, 0)
            .into()
    }
    fn recent(&self, w: f32, index: usize) -> El {
        let colors = self.colors();
        let g = &self.db.games[index];
        let live = self.local.is_some();
        let meta = row![
            icon(
                if g.external {
                    "screen"
                } else if live {
                    "steam"
                } else {
                    "clock"
                },
                14.,
                GRAY
            ),
            self.label(
                if g.external {
                    crate::tr!(
                        "Сторонняя игра  ·  На этом ПК",
                        "Non-Steam game  ·  On this PC"
                    )
                    .to_owned()
                } else if live {
                    crate::tr_format!(
                        "Steam   ·   {}   ·   Установлено",
                        "Steam   ·   {}   ·   Installed",
                        g.size
                    )
                } else {
                    crate::tr_format!(
                        "{} ч   ·   {}   ·   Установлено",
                        "{} h   ·   {}   ·   Installed",
                        g.hours,
                        g.last
                    )
                },
                12.,
                GRAY
            )
        ]
        .align_y(Center)
        .spacing(8);
        let actions: El = if g.external && self.can_manage_external() {
            self.launch_button(index, 116)
        } else if live && !self.local_only() && !self.launch_users(index).is_empty() && w >= 735. {
            row![
                self.live_account(index, None),
                self.launch_button(
                    index,
                    if self.selected_user(index).is_some() {
                        106
                    } else {
                        176
                    }
                )
            ]
            .align_y(Center)
            .spacing(8)
            .into()
        } else if live {
            self.btn(
                row![
                    self.label(crate::tr!("Подробнее", "Details"), 13., 18)
                        .font(self.face(Weight::Semibold)),
                    icon("next", 14., 18)
                ]
                .align_y(Center)
                .spacing(10),
                Msg::Select(index),
                245,
                0,
            )
            .padding([7, 12])
            .into()
        } else {
            row![self.account(index, None), self.play(index, 118)]
                .align_y(Center)
                .spacing(10)
                .into()
        };
        if self.prefs.resume == 2 {
            let h = (w * 0.31).clamp(240., 420.);
            let shade = iced::gradient::Linear::new(iced::Degrees(90.))
                .add_stop(0., c(20))
                .add_stop(0.35, c(20).scale_alpha(0.92))
                .add_stop(0.87, Color::TRANSPARENT);
            let info = column![
                self.label(
                    if live {
                        crate::tr!("НЕДАВНО НА ЭТОМ ПК", "RECENTLY ON THIS PC")
                    } else {
                        crate::tr!("ПРОДОЛЖИТЬ ИГРУ", "CONTINUE PLAYING")
                    },
                    11.,
                    200
                ),
                self.fitted_title(&g.name, w * 0.64, (w * 0.042).min(55.)),
                meta,
                v(12.),
                actions
            ]
            .spacing(12);
            return stack![
                self.game_art(g, &g.art.hero, Fill, h, HERO_RADIUS),
                container(info)
                    .center_y(h)
                    .width(Fill)
                    .padding([0., w * 0.04])
                    .style(move |_| container::Style {
                        background: Some(iced::Gradient::Linear(shade).into()),
                        border: stroke(0, HERO_RADIUS),
                        ..Default::default()
                    }),
                corners(Fill, h, HERO_RADIUS, colors.library)
            ]
            .width(Fill)
            .into();
        }
        let actions_width =
            if live && (w < 735. || self.local_only() || self.launch_users(index).is_empty()) {
                134.
            } else {
                360.
            };
        let room = w - actions_width - if w > 720. { 140. } else { 28. };
        let info = column![self.fitted_title(&g.name, room.max(100.), 16.), meta].spacing(4);
        let mut r = row![].align_y(Center).spacing(12);
        if w > 720. {
            r = r.push(hit(
                self.rounded_game(g, &g.art.head, 100, 46., CONTROL_RADIUS, colors.raised),
                Msg::Select(index),
            ))
        }
        r = r
            .push(
                container(self.btn(info, Msg::Select(index), 0, 0).padding(4))
                    .width(Fill)
                    .clip(true),
            )
            .push(actions);
        container(r)
            .center_y(60)
            .width(Fill)
            .padding([0, 8])
            .style(move |_| surface(colors.raised, colors.edge, 14.))
            .into()
    }
    fn pin_label(&self, i: usize) -> &'static str {
        if self.db.pinned(i) {
            crate::tr!("Открепить", "Unpin")
        } else {
            crate::tr!("Закрепить вверху", "Pin to top")
        }
    }

    fn tile(&self, i: usize, w: f32, h: f32) -> El {
        let g = &self.db.games[i];

        let badge = container(icon(
            if g.external { "screen" } else { "steam" },
            16.,
            WHITE,
        ))
        .center(26)
        .style(|_| container::Style {
            background: Some(c(12).scale_alpha(0.82).into()),
            border: Border {
                radius: iced::border::Radius::default()
                    .top_left(COVER_RADIUS)
                    .bottom_right(COVER_RADIUS),
                ..Default::default()
            },
            ..Default::default()
        });
        let cover = stack![self.game_art(g, &g.art.cover, w, h, COVER_RADIUS), badge];
        let transfer = self.download_status(g.id);
        let mut base = hit(cover, Msg::Select(i));
        let starred = self.db.starred(i);
        let star = self.btn(
            container(icon(if starred { "filled" } else { "star" }, 15., WHITE)).center(24),
            Msg::Star(g.id),
            31,
            0,
        );
        let favorite = container(star).align_right(w).padding(7);
        let art: El = if let Some(status) = transfer {
            base = stack![base, self.cover_progress(g.id, w, h, &status)].into();
            if starred {
                stack![base, favorite].into()
            } else {
                hover(base, favorite)
            }
        } else {
            let quick = self.cover_button(i, w, h);
            if starred {
                stack![hover(base, quick), favorite].into()
            } else {
                hover(base, stack![quick, favorite])
            }
        };
        let art = stack![art, corners(w, h, COVER_RADIUS, self.colors().library)];
        let size = if w < 145. { 12. } else { 13. };
        let pinned = self.db.pinned(i);
        let short = self.caption(&g.name, w - if pinned { 17. } else { 0. }, size);
        let truncated = short != g.name;
        let title = self
            .label(short, size, WHITE)
            .font(self.face(Weight::Semibold));
        let title: El = if pinned {
            row![icon("pin", 13., GRAY), title]
                .spacing(4)
                .align_y(Center)
                .into()
        } else {
            title.into()
        };
        let title = container(hit(title, Msg::Select(i)))
            .width(w)
            .height(17)
            .clip(true);
        let title: El = if truncated {
            widget::tooltip(
                title,
                container(
                    self.label(&g.name, 13., WHITE)
                        .wrapping(text::Wrapping::WordOrGlyph),
                )
                .max_width(360)
                .padding(7)
                .style(|_| surface(36, 59, CONTROL_RADIUS)),
                widget::tooltip::Position::Top,
            )
            .gap(4)
            .into()
        } else {
            title.into()
        };
        self.with_menu(
            i,
            column![art, v(3.), title, self.account(i, Some(w))]
                .spacing(1)
                .width(w)
                .into(),
        )
    }
    fn toolbar(&self, n: usize, w: f32) -> El {
        let s = match self.db.sort {
            Sort::Recent if w >= 850. => crate::tr!("Сначала недавние", "Most recent"),
            Sort::Recent => crate::tr!("Недавние", "Recent"),
            Sort::Name => crate::tr!("По названию", "Name"),
            Sort::Hours => crate::tr!("По времени", "Playtime"),
        };
        let name = if self.query.is_empty() {
            let name = self.title(self.db.filter);
            let max_title = if w < 505. {
                (w - 160.).max(76.)
            } else if w < 760. {
                w - 360.
            } else {
                w - 525.
            };
            self.caption(&name, max_title, 18.)
        } else {
            crate::tr!("Результаты", "Results").into()
        };
        let mut sort = row![icon("sort", 15., 200)].spacing(8).align_y(Center);
        if w >= 560. && (self.local.is_none() || w >= 760.) {
            sort = sort
                .push(self.label(s, 13., 204))
                .push(icon("down", 12., 175))
        }
        let sort = self.hint(
            self.btn(sort, Msg::Show(Panel::Order), 0, 0).padding(7),
            &crate::tr_format!("Сортировка · {s}", "Sort by · {s}"),
            widget::tooltip::Position::Bottom,
        );
        let filter = self
            .btn(
                row![
                    icon("filter", 15., 200),
                    self.label(
                        {
                            let n = self.db.conditions().len();
                            let name = crate::tr!("Фильтры", "Filters");
                            if n > 0 {
                                format!("{name} · {n}")
                            } else {
                                name.to_owned()
                            }
                        },
                        13.,
                        if self.db.conditions().is_empty() {
                            204
                        } else {
                            WHITE
                        }
                    )
                ]
                .align_y(Center)
                .spacing(8),
                Msg::Show(Panel::Filters),
                if self.db.conditions().is_empty() {
                    0
                } else {
                    self.colors().selected
                },
                49,
            )
            .padding([6, 10]);
        let filter = widget::tooltip(
            filter,
            container(self.label(
                if self.local.is_some() {
                    crate::tr!("Доступ и тип приложения", "Access and app type")
                } else {
                    crate::tr!("Разделы и аккаунты", "Sections and accounts")
                },
                13.,
                WHITE,
            ))
            .padding([7, 10])
            .style(|_| surface(36, 64, CONTROL_RADIUS)),
            widget::tooltip::Position::Bottom,
        )
        .gap(5);
        let heading = row![
            self.bold(name, if w < 610. { 16. } else { 18. }),
            self.label(n.to_string(), 13., 156)
        ]
        .align_y(Center)
        .spacing(8);
        let mut left = row![container(heading).width(Fill).clip(true)]
            .align_y(Center)
            .spacing(4);
        if let Filter::Collection(index) = self.db.filter {
            for (symbol, panel, tip) in [
                (
                    "plus",
                    Panel::Members(index),
                    crate::tr!("Выбрать игры", "Select games"),
                ),
                (
                    "edit",
                    Panel::EditCollection(index),
                    crate::tr!("Изменить коллекцию", "Edit collection"),
                ),
            ] {
                left = left.push(
                    widget::tooltip(
                        self.square(symbol, Msg::Show(panel), false, 28.),
                        container(self.label(tip, 12., WHITE))
                            .padding([6, 9])
                            .style(|_| surface(36, 64, CONTROL_RADIUS)),
                        widget::tooltip::Position::Bottom,
                    )
                    .gap(5),
                );
            }
        }
        let actions = row![sort, filter]
            .extend(self.local.as_ref().map(|_| self.refresh_button()))
            .spacing(8)
            .align_y(Center);
        if w < 505. {
            column![
                container(left).center_y(36),
                container(actions).center_y(38)
            ]
            .into()
        } else {
            container(
                row![container(left).width(Fill), actions]
                    .spacing(8)
                    .align_y(Center),
            )
            .center_y(48)
            .into()
        }
    }
    fn row_art(&self, w: f32) -> f32 {
        (if w < 690. { 30. } else { 36. }) + if self.compact() { 0. } else { 8. }
    }
    fn list_item(&self, i: usize, active: bool, w: f32) -> El {
        let g = &self.db.games[i];
        let h = self.row_art(w);
        let title_width = w
            - (h * 2.15).round()
            - 52.
            - if w >= 560. { 116. } else { 0. }
            - if w >= 625. { 105. } else { 0. }
            - if w >= 740. { 88. } else { 0. };
        let mut name = row![].align_y(Center).spacing(5);
        let mut room = title_width;
        if self.db.pinned(i) {
            name = name.push(icon("pin", 14., GRAY));
            room -= 19.;
        }
        name = name.push(self.fitted_title(&g.name, room, if w < 690. { 12. } else { 13. }));
        let mut r = row![
            self.rounded_game(
                g,
                &g.art.head,
                (h * 2.15).round(),
                h,
                CONTROL_RADIUS,
                if active {
                    self.colors().selected
                } else {
                    self.colors().library
                }
            ),
            container(name).width(Fill).clip(true)
        ]
        .spacing(10)
        .align_y(Center);
        if w >= 625. {
            let user = if g.external {
                crate::tr!("На ПК", "Local")
            } else if self.local.is_none()
                && let Some(a) = self.db.owner(i)
            {
                ACCOUNTS[a]
            } else {
                "Steam"
            };
            r = r.push(
                container(
                    row![
                        icon(if g.external { "screen" } else { "steam" }, 15., GRAY),
                        self.label(user, 13., GRAY)
                    ]
                    .align_y(Center)
                    .spacing(6),
                )
                .width(95),
            )
        }
        if w >= 740. {
            r = r.push(
                self.label(
                    if self.local.is_some() && g.installed_bytes.is_none() {
                        "—".into()
                    } else if self.local.is_some() {
                        g.size.clone()
                    } else {
                        crate::tr_format!("{} ч", "{} h", g.hours)
                    },
                    13.,
                    GRAY,
                )
                .width(78),
            )
        }
        let transfer = self.download_status(g.id);
        let (ico, status) = if g.external && !g.installed {
            ("folder", crate::tr!("Указать файл", "Locate file"))
        } else if let Some(status) = transfer.as_deref() {
            ("dl", status)
        } else if g.installed {
            ("check", crate::tr!("Установлено", "Installed"))
        } else {
            ("dl", crate::tr!("Установить", "Install"))
        };
        r = r.push(icon(ico, 14., 192));
        if w >= 560. {
            r = r.push(
                self.label(self.caption(status, 106., 12.), 12., 192)
                    .width(106),
            )
        }
        let r = container(r).center_y(h + 12.).padding([0, 9]);
        self.with_menu(
            i,
            column![
                self.btn(
                    r,
                    Msg::Select(i),
                    if active { self.colors().selected } else { 0 },
                    0
                )
                .width(Fill),
                container(space())
                    .height(1)
                    .width(Fill)
                    .style(|_| surface(39, 0, 0.))
            ]
            .into(),
        )
    }
    pub(crate) fn can_zoom_covers(&self) -> bool {
        !self.prefs.list && self.panel == Panel::Closed && self.menu.is_none()
    }

    fn feed(&self) -> El {
        let ids = self.db.ids(&self.query);
        let selected = ids
            .iter()
            .copied()
            .find(|&i| i == self.selected)
            .or_else(|| ids.first().copied());
        let detail = if self.prefs.list && selected.is_some() {
            (self.size.width * 0.3).clamp(315., 510.).round()
        } else {
            0.
        };
        let m = self.margin();
        let w = self.content_width() - detail;
        let mut body = column![].width(Fill).padding([0., m]);
        if !self.prefs.list
            && self.prefs.resume != 0
            && self.query.is_empty()
            && self.db.filter == Filter::All
            && self.db.conditions().is_empty()
            && let Some(index) = self.db.recent(self.local.is_some())
        {
            body = body.push(self.recent(w, index))
        }
        if let Some(local) = &self.local
            && (local.stale || local.info.problems > 0)
        {
            let text = if local.stale {
                crate::tr!(
                    "Не удалось обновить библиотеку. Показаны предыдущие данные.",
                    "Couldn’t refresh the library. Showing saved data."
                )
            } else {
                crate::tr!(
                    "Часть данных Steam недоступна. Подробнее в меню Steam.",
                    "Some Steam data is unavailable. See the Steam menu for details."
                )
            };
            body = body.push(
                self.btn(self.label(text, 13., 203), Msg::Show(Panel::Steam), 33, 51)
                    .padding(10),
            );
        }
        if self.library_error {
            body = body.push(
                self.label(
                    crate::tr!("Избранное и коллекции доступны только до выхода. Проверьте файл library.json.", "Favorites and collections won’t be saved after you exit. Check library.json."),
                    13.,
                    208,
                )
                .wrapping(text::Wrapping::Word),
            );
        }
        body = body.push(self.toolbar(ids.len(), w));
        if let Some(local) = &self.local
            && self.db.games.is_empty()
        {
            let (title, note) = if local.scanning {
                (
                    crate::tr!("Собираем библиотеку Steam", "Building your Steam library"),
                    crate::tr!("Читаем локальные библиотеки…", "Reading local libraries…"),
                )
            } else if self.save_error && self.file.is_none() {
                (
                    crate::tr!("Настройки недоступны", "Settings unavailable"),
                    crate::tr!(
                        "Библиотека скрыта. Проверьте доступ к settings.json в папке данных GameJetty и перезапустите приложение.",
                        "Your library is hidden. Check access to settings.json in GameJetty’s data folder and restart the app."
                    ),
                )
            } else if !local.info.found && !local.info.archives.is_empty() {
                (
                    crate::tr!("Steam не найден", "Steam not found"),
                    crate::tr!(
                        "Сохранённые AppID доступны в разделе «Настройки → Данные».",
                        "View saved AppIDs in Settings → Data."
                    ),
                )
            } else if !local.info.found {
                (
                    crate::tr!("Steam не найден", "Steam not found"),
                    crate::tr!(
                        "Откройте Steam на этом ПК и обновите библиотеку.",
                        "Open Steam on this PC and refresh your library."
                    ),
                )
            } else {
                (
                    crate::tr!("Нет установленных игр", "No installed games"),
                    crate::tr!(
                        "Проверьте доступность папок в меню Steam.",
                        "Check the Steam menu to see which folders are available."
                    ),
                )
            };
            let mut empty = column![
                icon("steam", 42., 153),
                self.bold(title, 21.),
                self.label(note, 14., GRAY)
                    .wrapping(text::Wrapping::Word)
                    .align_x(Center)
            ]
            .spacing(15)
            .align_x(Center);
            if !self.save_error || self.file.is_some() {
                empty = empty.push(self.steam_button());
            }
            return body
                .push(container(empty).center_x(Fill).center_y(275))
                .height(Fill)
                .into();
        }
        if ids.is_empty() {
            let (symbol, title, action, msg) = match (self.db.filter, self.query.trim().is_empty())
            {
                (_, true) if !self.db.conditions().is_empty() => (
                    "filter",
                    crate::tr!("Нет игр с такими фильтрами", "No games match these filters"),
                    crate::tr!("Сбросить фильтры", "Reset filters"),
                    Msg::Refine(Filter::All),
                ),
                (Filter::Collection(index), true) => (
                    "folder",
                    if self
                        .db
                        .org
                        .collections
                        .get(index)
                        .is_some_and(|group| group.games.is_empty())
                    {
                        crate::tr!("Коллекция пуста", "Empty collection")
                    } else {
                        crate::tr!("Сейчас нет доступных игр", "No games available right now")
                    },
                    crate::tr!("Выбрать игры", "Select games"),
                    Msg::Show(Panel::Members(index)),
                ),
                (Filter::Starred, true) => (
                    "star",
                    crate::tr!("В избранном пока пусто", "No favorites yet"),
                    crate::tr!(
                        "Выбрать игру в библиотеке",
                        "Choose a game from your library"
                    ),
                    Msg::Filter(Filter::All),
                ),
                (_, false) => (
                    "search",
                    crate::tr!("Игры не найдены", "No games found"),
                    crate::tr!("Сбросить поиск", "Clear search"),
                    Msg::Search(String::new()),
                ),
                _ => (
                    "search",
                    crate::tr!("Игры не найдены", "No games found"),
                    crate::tr!("Вернуться ко всем играм", "Back to all games"),
                    Msg::Filter(Filter::All),
                ),
            };
            let reset = self
                .btn(self.label(action, 14., WHITE), msg, 39, 70)
                .padding(12);
            let empty = column![icon(symbol, 32., 150), self.bold(title, 20.), reset]
                .align_x(Center)
                .spacing(18);
            body = body.push(container(empty).center_x(Fill).center_y(260));
        } else if self.prefs.list {
            let mut labels =
                row![self.label(crate::tr!("ИГРА", "GAME"), 10., 155).width(Fill)].spacing(10);
            if w >= 625. {
                labels = labels.push(
                    self.label(
                        if self.local.is_some() {
                            crate::tr!("МАГАЗИН", "STORE")
                        } else {
                            crate::tr!("АККАУНТ", "ACCOUNT")
                        },
                        10.,
                        155,
                    )
                    .width(95),
                )
            }
            if w >= 740. {
                labels = labels.push(
                    self.label(
                        if self.local.is_some() {
                            crate::tr!("РАЗМЕР", "SIZE")
                        } else {
                            crate::tr!("В ИГРЕ", "PLAYTIME")
                        },
                        10.,
                        155,
                    )
                    .width(78),
                )
            }
            if w >= 560. {
                labels = labels.push(
                    self.label(crate::tr!("СТАТУС", "STATUS"), 10., 155)
                        .width(130),
                )
            }
            body = body.push(container(labels).padding([6, 9]));
            let step = self.row_art(w) + 13.;
            let range = crate::motion::rows(ids.len(), step, self.motion.anchor, self.size.height);
            body = body.push(v(range.start as f32 * step));
            for &i in &ids[range.clone()] {
                body = body.push(self.list_item(i, Some(i) == selected, w));
            }
            body = body.push(v((ids.len() - range.end) as f32 * step));
        } else {
            let n = columns(w, self.prefs.cover_size);
            let (gutter, row_gap) = self.grid_spacing();
            let available = w - (n - 1) as f32 * gutter;
            let height = (available / n as f32 * 1.5).round();
            // Art + 3px gap, 17px title, 18px account and 3 x 1px spacing.
            let step = height + 41. + row_gap;
            let count = ids.len().div_ceil(n);
            let range = crate::motion::rows(count, step, self.motion.anchor, self.size.height);
            body = body.push(v(range.start as f32 * step));
            for chunk in ids.chunks(n).skip(range.start).take(range.len()) {
                let mut r = row![].spacing(gutter);
                for (j, &i) in chunk.iter().enumerate() {
                    let boundary = |x: usize| (available * x as f32 / n as f32).round();
                    r = r.push(self.tile(i, boundary(j + 1) - boundary(j), height));
                }
                body = body.push(r.height(height + 41.)).push(v(row_gap))
            }
            body = body.push(v((count - range.end) as f32 * step));
        }
        let feed = self.motion.smooth(
            rail(body.push(v(24.))).id("games").width(Fill).height(Fill),
            self.can_zoom_covers(),
        );
        if self.prefs.list
            && let Some(i) = selected
        {
            let colors = self.colors();
            let pane = container(smooth(rail(self.details(i, detail)).height(Fill)))
                .width(detail)
                .height(Fill)
                .style(move |_| surface(colors.raised, 0, 14.));
            row![feed, pane].height(Fill).into()
        } else {
            feed
        }
    }

    fn profiles(&self, i: usize) -> El {
        let mut col = column![].spacing(7);
        for &a in self.db.games[i].profiles {
            let active = Some(a) == self.db.owner(i);
            let name =
                column![self.bold(ACCOUNTS[a], 14.), self.label("Steam", 11., GRAY)].spacing(2);
            let dot = container(
                container(space())
                    .width(8)
                    .height(8)
                    .style(move |_| surface(if active { 244 } else { 33 }, 0, 5.)),
            )
            .center(16)
            .style(move |_| surface(33, if active { 241 } else { 110 }, 9.));
            let r = row![icon("steam", 21., WHITE), name, gap(), dot]
                .align_y(Center)
                .spacing(13);
            col = col.push(
                self.btn(
                    r,
                    Msg::Owner(i, a),
                    if active { 44 } else { 33 },
                    if active { 155 } else { 54 },
                )
                .padding([10, 14])
                .width(Fill),
            );
        }
        col.into()
    }
    fn details(&self, i: usize, w: f32) -> El {
        let g = &self.db.games[i];
        let h = (w * 0.52).min(255.);
        let background = if self.prefs.list {
            self.colors().raised
        } else {
            self.colors().dialog
        };
        let shade = iced::gradient::Linear::new(iced::Degrees(180.))
            .add_stop(0.58, Color::TRANSPARENT)
            .add_stop(1., c(background));
        let art = stack![
            self.photo(&self.db.games[i].art.hero, Fill, h, COVER_RADIUS),
            container(space())
                .width(Fill)
                .height(h)
                .style(move |_| container::Style {
                    background: Some(iced::Gradient::Linear(shade).into()),
                    ..Default::default()
                }),
            corners(Fill, h, COVER_RADIUS, background)
        ]
        .width(Fill);
        let status = if g.installed {
            crate::tr!("УСТАНОВЛЕНО", "INSTALLED")
        } else {
            crate::tr!("НЕ УСТАНОВЛЕНО", "NOT INSTALLED")
        };
        let size = self
            .label(format!("{status}   /   {}", g.size), 11., GRAY)
            .font(self.face(Weight::Semibold));
        let time = if g.last.is_empty() {
            crate::tr!("Ещё не запускали", "Never played").into()
        } else {
            crate::tr_format!("{} ч   ·   {}", "{} h   ·   {}", g.hours, g.last)
        };
        let title = self
            .bold(&g.name, if w < 390. { 24. } else { 30. })
            .wrapping(text::Wrapping::Word);
        let meta = row![icon("clock", 14., GRAY), self.label(time, 13., GRAY)]
            .align_y(Center)
            .spacing(6);
        let pin = self.hint(
            self.btn(
                container(icon(
                    "pin",
                    16.,
                    if self.db.pinned(i) { WHITE } else { GRAY },
                ))
                .center(30),
                Msg::Pin(i),
                if self.db.pinned(i) {
                    self.colors().selected
                } else {
                    0
                },
                0,
            ),
            self.pin_label(i),
            widget::tooltip::Position::Bottom,
        );
        let fav = self.btn(
            container(icon(
                if self.db.starred(i) { "filled" } else { "star" },
                18.,
                WHITE,
            ))
            .center(34),
            Msg::Star(self.db.games[i].id),
            0,
            68,
        );

        let add = self.btn(
            container(
                row![
                    icon("folder", 16., GRAY),
                    self.label(crate::tr!("В коллекцию", "Add to collection"), 13., GRAY)
                ]
                .spacing(10)
                .align_y(Center),
            )
            .center_x(Fill)
            .center_y(36),
            Msg::Show(Panel::Groups(i)),
            0,
            0,
        );
        if let Some(local) = &self.local {
            let pad = if w < 390. { 14. } else { 18. };
            let cover = if w < 390. { 60. } else { 74. };
            let meta = column![
                self.label(
                    if g.external {
                        crate::tr!("Сторонняя игра", "Non-Steam game").to_owned()
                    } else if let Some(status) = self.download_status(g.id) {
                        status
                    } else if g.installed {
                        crate::tr_format!("Установлено  ·  {}", "Installed  ·  {}", g.size)
                    } else {
                        crate::tr!("Не установлено", "Not installed").into()
                    },
                    12.,
                    GRAY
                ),
                self.bold(&g.name, if w < 390. { 17. } else { 20. })
                    .wrapping(text::Wrapping::WordOrGlyph),
                row![
                    icon(if g.external { "screen" } else { "steam" }, 15., GRAY),
                    self.label(
                        if g.external {
                            if g.installed {
                                crate::tr!("На этом ПК", "On this PC")
                            } else {
                                crate::tr!("Файл не найден", "File unavailable")
                            }
                            .to_owned()
                        } else {
                            format!("Steam  ·  AppID {}", g.id)
                        },
                        12.,
                        GRAY
                    )
                ]
                .align_y(Center)
                .spacing(7)
            ]
            .spacing(6)
            .width(Fill);
            let heading = row![
                self.rounded_game(
                    g,
                    &g.art.cover,
                    cover,
                    cover * 1.5,
                    CONTROL_RADIUS,
                    background
                ),
                meta,
                pin
            ]
            .spacing(12)
            .align_y(Center);
            let mut col = column![
                container(heading).padding(iced::Padding {
                    right: if self.prefs.list { 0. } else { 27. },
                    ..Default::default()
                }),
                v(4.)
            ]
            .spacing(8);
            if g.external {
                if g.art.hero.is_some() {
                    col = col.push(self.rounded_game(
                        g,
                        &g.art.hero,
                        Fill,
                        (w * 0.28).min(118.),
                        CONTROL_RADIUS,
                        background,
                    ))
                }
                if self.can_manage_external() {
                    if g.installed {
                        col = col.push(self.launch_button(i, Fill))
                    } else {
                        col=col.push(self.label(crate::tr!("Укажите текущий .exe, чтобы запустить игру. Коллекции и избранное сохранятся.","Locate the .exe to play. Favorites and collections will be preserved."),13.,184).wrapping(text::Wrapping::Word));
                    }
                    let edit = self
                        .btn(
                            self.label(
                                if g.installed {
                                    crate::tr!("Изменить ярлык…", "Edit shortcut…")
                                } else {
                                    crate::tr!("Указать файл…", "Locate file…")
                                },
                                13.,
                                216,
                            ),
                            Msg::External(Act::Edit(g.id)),
                            0,
                            55,
                        )
                        .padding([7, 10]);
                    let remove = self
                        .btn(
                            self.label(crate::tr!("Убрать…", "Remove…"), 13., 210),
                            Msg::External(Act::ConfirmRemove(g.id)),
                            0,
                            55,
                        )
                        .padding([7, 10]);
                    col = col.push(row![edit, gap(), remove].align_y(Center).spacing(6));
                }
            } else if self.downloads.busy(g.id) {
                col = col.push(self.download_in_card(g.id));
            } else if !self.local_only() && !self.launch_users(i).is_empty() {
                col = col
                    .push(self.bold(
                        if g.installed {
                            crate::tr!("Аккаунт для запуска", "Launch with")
                        } else {
                            crate::tr!("Аккаунт для установки", "Install with")
                        },
                        14.,
                    ))
                    .push(self.launch_choices(i));
                col = col.push(self.launch_button(i, Fill));
            } else if !g.access.is_empty() {
                col = col.push(self.bold(
                    if self.db.showing_hidden() {
                        crate::tr!(
                            "Скрыто на аккаунтах Steam",
                            "Hidden on these Steam accounts"
                        )
                    } else {
                        crate::tr!("Аккаунты", "Accounts")
                    },
                    14.,
                ));
                for (idx, access) in self.db.visible_access(i) {
                    let source = match (access.own, access.family) {
                        (true, 0) => crate::tr!("Личная", "Owned").to_owned(),
                        (true, _) => {
                            crate::tr!("Личная и Steam Family", "Owned and Steam Family").to_owned()
                        }
                        _ => "Steam Family".to_owned(),
                    };
                    let account = self
                        .label(self.profile_name(&local.info.profiles[idx]), 13., 222)
                        .wrapping(text::Wrapping::WordOrGlyph)
                        .width(Fill);
                    let line = row![
                        icon("steam", 15., GRAY),
                        account,
                        self.label(source, 12., GRAY)
                    ]
                    .align_y(Center)
                    .spacing(6);
                    col = col.push(
                        container(line)
                            .padding([7, 9])
                            .style(|_| surface(34, 48, CONTROL_RADIUS)),
                    )
                }
            } else {
                col = col.push(
                    self.label(
                        crate::tr!(
                            "Найдено на ПК. В загруженных списках Steam нет данных о доступе.",
                            "Found on this PC. Imported Steam libraries don’t confirm access."
                        ),
                        13.,
                        GRAY,
                    )
                    .wrapping(text::Wrapping::Word),
                )
            }
            if self.local_only() && !g.external {
                col = col.push(
                    self.btn(
                        row![
                            self.label(
                                crate::tr!("Команды Steam отключены", "Steam controls are off"),
                                13.,
                                197
                            ),
                            icon("next", 13., GRAY)
                        ]
                        .align_y(Center)
                        .spacing(6),
                        Msg::Show(self.steam_controls_page()),
                        0,
                        0,
                    )
                    .padding([5, 4]),
                );
            }
            if !self.prefs.private && !g.paths.is_empty() {
                col = col
                    .push(v(1.))
                    .push(self.bold(crate::tr!("Папка установки", "Installation folder"), 14.));
                for path in &g.paths {
                    col = col.push(
                        self.label(path.display().to_string(), 13., GRAY)
                            .wrapping(text::Wrapping::WordOrGlyph),
                    )
                }
            }
            let add = self
                .btn(
                    container(
                        row![
                            icon("folder", 16., 218),
                            self.label(crate::tr!("В коллекцию", "Add to collection"), 13., 224)
                        ]
                        .spacing(6)
                        .align_y(Center),
                    )
                    .center_x(Fill)
                    .center_y(34),
                    Msg::Show(Panel::Groups(i)),
                    37,
                    65,
                )
                .width(Fill);
            let mut buttons = row![fav, add].align_y(Center).spacing(8);
            if self.can_change_art() {
                buttons = buttons.push(self.hint(
                    self.btn(
                        container(icon("picture", 17., 221)).center(34),
                        Msg::Show(Panel::Artwork(i)),
                        37,
                        65,
                    ),
                    crate::tr!("Оформление игры", "Game artwork"),
                    widget::tooltip::Position::Top,
                ));
            }
            if !self.local_only()
                && !g.external
                && g.installed
                && !self.downloads.busy(g.id)
                && !self.db.showing_hidden()
            {
                col = col.push(
                    self.btn(
                        row![
                            icon("drive", 15., 190),
                            self.label(
                                crate::tr!("Перенести через Steam…", "Move using Steam…"),
                                13.,
                                208
                            )
                        ]
                        .spacing(7)
                        .align_y(Center),
                        Msg::External(Act::Move(g.id)),
                        0,
                        0,
                    )
                    .padding([5, 2]),
                );
                let delete = self.btn(
                    container(
                        row![
                            icon("trash", 15., 193),
                            self.label(crate::tr!("Удалить", "Uninstall"), 13., 207)
                        ]
                        .spacing(6)
                        .align_y(Center),
                    )
                    .padding([0, 10])
                    .center_y(34),
                    Msg::Uninstall(g.id),
                    0,
                    58,
                );
                buttons = buttons.push(delete);
            }
            return col
                .push(v(5.))
                .push(buttons)
                .padding(pad)
                .width(Fill)
                .into();
        }
        let actions = row![self.play(i, Fill), fav, pin]
            .spacing(10)
            .align_y(Center);
        let col = column![
            size,
            title,
            meta,
            v(7.),
            self.bold(crate::tr!("Аккаунт для запуска", "Launch with"), 14.),
            self.profiles(i),
            v(1.),
            actions,
            add,
            v(16.)
        ]
        .spacing(8)
        .padding([0., (w * 0.068).round()]);
        column![container(art).padding([8, 8]), col]
            .width(Fill)
            .into()
    }
    fn modal(&self) -> Element<'_, Msg> {
        let colors = self.colors();
        let mut body = column![].spacing(4);
        let mut width = 332.;
        let heading = match self.panel {
            Panel::Closed | Panel::Context(..) => return space().into(),
            Panel::Info(note) => {
                body = body.push(self.label(note, 14., 210).wrapping(text::Wrapping::Word));
                "GameJetty"
            }
            Panel::LocalEditor(editing) => {
                width = 448.;
                body = body.push(self.local_editor(editing.is_some()));
                if editing.is_some() {
                    crate::tr!("Изменить ярлык", "Edit shortcut")
                } else {
                    crate::tr!("Добавить стороннюю игру", "Add a non-Steam game")
                }
            }
            Panel::RunLocal(id) => {
                width = 435.;
                body = body.push(self.local_prompt(id, false));
                crate::tr!("Запустить игру?", "Launch this game?")
            }
            Panel::RemoveLocal(id) => {
                width = 435.;
                body = body.push(self.local_prompt(id, true));
                crate::tr!("Убрать ярлык?", "Remove this shortcut?")
            }
            Panel::MoveGame(id) => {
                width = 466.;
                body = body.push(self.move_page(id));
                crate::tr!("Перенос через Steam", "Move using Steam")
            }
            Panel::Launch => return self.launch_panel(),
            Panel::Welcome(_) => return self.welcome(),
            Panel::Downloads => {
                width = 594.;
                body = body.push(self.downloads_page());
                crate::tr!("Загрузки", "Downloads")
            }
            Panel::LaunchHistory => {
                width = 556.;
                body = body.push(self.history_page());
                crate::tr!("История запусков", "Launch history")
            }
            Panel::ClearHistory => {
                width = 426.;
                body = body.push(self.clear_history_page());
                crate::tr!("Очистить историю?", "Clear launch history?")
            }
            Panel::Artwork(i) => {
                use crate::decoration::Slot;
                width = 542.;
                let g = &self.db.games[i];
                let buttons = |slot: Slot| {
                    let mut line = row![
                        self.btn(
                            container(self.label(crate::tr!("Выбрать…", "Choose…"), 13., WHITE))
                                .padding([7, 13]),
                            Msg::EditImage(slot, false),
                            colors.raised,
                            colors.edge
                        )
                    ]
                    .spacing(6)
                    .align_y(Center);
                    if slot.active(&g.art) {
                        line = line.push(
                            self.btn(
                                container(self.label(crate::tr!("Сбросить", "Reset"), 13., 203))
                                    .padding([7, 8]),
                                Msg::EditImage(slot, true),
                                0,
                                0,
                            ),
                        )
                    }
                    line
                };
                let cover = column![
                    self.bold(crate::tr!("Обложка", "Cover"), 14.),
                    self.rounded_game(g, &g.art.cover, 108, 162., COVER_RADIUS, colors.shell),
                    buttons(Slot::Cover)
                ]
                .spacing(9)
                .width(186);
                let banner = column![
                    self.bold(crate::tr!("Баннер", "Banner"), 14.),
                    self.rounded_game(g, &g.art.hero, Fill, 100., COVER_RADIUS, colors.shell),
                    buttons(Slot::Banner),
                    self.label(
                        crate::tr!(
                            "Обрезка по центру. Формат обложки 2∶3, баннера 3∶1.",
                            "Center crop. Use 2∶3 covers and 3∶1 banners."
                        ),
                        12.,
                        GRAY
                    )
                    .wrapping(text::Wrapping::Word)
                ]
                .spacing(9)
                .width(Fill);
                let mut status = crate::tr!(
                    "JPG или PNG до 16 МБ и 20 Мп. Изменения видны только в GameJetty.",
                    "JPG or PNG up to 16 MB and 20 MP. Changes only affect GameJetty."
                );
                if self.changing_art.is_some() {
                    status = crate::tr!("Обработка…", "Processing…");
                } else if self.art_failed == Some(g.id) {
                    status = crate::tr!(
                        "Не удалось изменить картинку. Проверьте формат, размер файла и доступ к папке.",
                        "Couldn’t change the image. Check the file format, size and folder access."
                    );
                }
                body = body
                    .push(self.label(self.caption(&g.name, width - 40., 14.), 14., 220))
                    .push(v(9.))
                    .push(row![cover, banner].spacing(16))
                    .push(v(8.))
                    .push(self.label(status, 12., GRAY).wrapping(text::Wrapping::Word));
                crate::tr!("Оформление игры", "Game artwork")
            }
            Panel::Details(i) => {
                let close = self.btn(
                    container(icon("close", 16., WHITE)).center(28),
                    Msg::Show(Panel::Closed),
                    26,
                    60,
                );
                let close = container(close).align_right(Fill).padding(9);
                return container(stack![
                    container(smooth(rail(self.details(i, 440.))))
                        .max_height(self.size.height - crate::frame::HEIGHT as f32 - 33.)
                        .width(Fill),
                    close
                ])
                .width(440)
                .style(move |_| surface(colors.dialog, colors.divider + 6, PANEL_RADIUS))
                .into();
            }
            Panel::Options
            | Panel::Appearance
            | Panel::Steam
            | Panel::SteamOptions
            | Panel::Library
            | Panel::About
            | Panel::Diagnostics
            | Panel::Privacy
            | Panel::Erase(_)
            | Panel::Archive(..)
            | Panel::Changes(_) => {
                return self.settings_window();
            }
            Panel::Rename(id) => {
                width = 406.;
                let Some(profile) = self.profile(id) else {
                    return space().into();
                };
                if self.prefs.private {
                    return space().into();
                }
                let field = text_input(&profile.name, &self.draft)
                    .id("alias")
                    .size(13)
                    .padding(9)
                    .style(|t, s| text_input::Style {
                        background: c(19).into(),
                        border: stroke(69, CONTROL_RADIUS),
                        ..field(t, s)
                    })
                    .font(self.face(Weight::Normal))
                    .on_input(Msg::Draft)
                    .on_submit(Msg::SaveAlias(id));
                let save = self
                    .btn(
                        self.label(crate::tr!("Сохранить", "Save"), 14., 20)
                            .font(self.face(Weight::Semibold)),
                        Msg::SaveAlias(id),
                        241,
                        0,
                    )
                    .padding([10, 16]);
                let cancel = self
                    .btn(
                        self.label(crate::tr!("Отмена", "Cancel"), 14., GRAY),
                        Msg::Show(Panel::Steam),
                        0,
                        0,
                    )
                    .padding([10, 12]);
                body=body.push(self.label(format!("Steam   /   {}",profile.name),14.,202).wrapping(text::Wrapping::WordOrGlyph))
                    .push(v(3.)).push(field)
                    .push(self.label(crate::tr!("Имя изменится только в GameJetty. Очистите поле, чтобы вернуть имя из Steam.", "This name is only used in GameJetty. Clear the field to restore your Steam name."),13.,GRAY).wrapping(text::Wrapping::Word))
                    .push(v(10.)).push(row![gap(),cancel,save].spacing(10).align_y(Center));
                crate::tr!("Имя в GameJetty", "Name in GameJetty")
            }
            Panel::Order => {
                for (s, name) in [
                    (Sort::Recent, crate::tr!("Сначала недавние", "Most recent")),
                    (Sort::Name, crate::tr!("По названию", "Name")),
                    (Sort::Hours, crate::tr!("По времени в игре", "Playtime")),
                ] {
                    if self.local.is_some() && s == Sort::Hours {
                        continue;
                    }
                    body = body.push(self.choice("sort", name, Msg::Order(s), self.db.sort == s))
                }
                crate::tr!("Сортировка", "Sort by")
            }
            Panel::Navigation => {
                body = body.push(self.navigation(true));
                crate::tr!("Разделы", "Sections")
            }
            Panel::Filters => {
                width = 374.;
                let compact = self.size.height < 670.;
                if compact {
                    body = body.spacing(1);
                }
                let section = self.db.filter;
                let choices = self.db.conditions();
                let mut header = row![
                    self.label(self.caption(&self.title(section), 207., 14.), 14., GRAY),
                    gap()
                ]
                .align_y(Center);
                if !choices.is_empty() {
                    header = header.push(
                        self.btn(
                            self.label(crate::tr!("Сбросить", "Reset"), 13., 215),
                            Msg::Refine(Filter::All),
                            0,
                            0,
                        )
                        .padding([4, 7]),
                    );
                }
                body = body.push(container(header).center_y(25));
                let groups: &[(&str, &[(Filter, &str)])] = &[
                    (
                        crate::tr!("Состояние", "Status"),
                        &[
                            (Filter::Installed, "screen"),
                            (Filter::Missing, "dl"),
                            (Filter::Starred, "star"),
                        ],
                    ),
                    (
                        crate::tr!("Доступ", "Access"),
                        &[
                            (Filter::Personal, "steam"),
                            (Filter::Family, "people"),
                            (Filter::Hidden, "lib"),
                        ],
                    ),
                    (
                        crate::tr!("Тип", "Type"),
                        &[
                            (Filter::Games, "lib"),
                            (Filter::Software, "screen"),
                            (Filter::Demos, "lib"),
                            (Filter::External, "screen"),
                        ],
                    ),
                ];
                for (j, &(caption, items)) in groups.iter().enumerate() {
                    if j > 0 && self.local.is_none() {
                        continue;
                    }
                    body = body.push(v(3.)).push(self.bold(caption, 13.));
                    for &(filter, name) in items {
                        if filter == Filter::External
                            && (self.db.org.external.is_empty()
                                || matches!(section, Filter::Account(_)))
                        {
                            continue;
                        }
                        if section == filter
                            || (matches!(section, Filter::Installed | Filter::Missing)
                                && matches!(filter, Filter::Installed | Filter::Missing))
                        {
                            continue;
                        }
                        let on = choices.contains(&filter);
                        let mut r = row![
                            icon(name, 14., 210),
                            self.label(self.title(filter), 13., 225),
                            gap(),
                            self.label(self.db.choice_count(filter).to_string(), 12., GRAY)
                        ]
                        .align_y(Center)
                        .spacing(8);
                        if on {
                            r = r.push(icon("check", 15., WHITE))
                        };
                        body = body.push(
                            self.btn(
                                container(r)
                                    .center_y(if compact && !self.db.org.external.is_empty() {
                                        22
                                    } else if compact {
                                        25
                                    } else {
                                        30
                                    })
                                    .padding([0, 10]),
                                Msg::Refine(filter),
                                if on { colors.selected } else { 0 },
                                0,
                            )
                            .width(Fill),
                        );
                    }
                }
                let n = self.db.result_count(&self.query);
                body = body.push(v(6.)).push(
                    self.btn(
                        container(
                            self.bold(crate::tr_format!("Показать · {n}", "Show · {n}"), 13.),
                        )
                        .center_x(Fill)
                        .center_y(34),
                        Msg::Show(Panel::Closed),
                        colors.selected,
                        colors.divider,
                    )
                    .width(Fill),
                );
                crate::tr!("Фильтры", "Filters")
            }
            Panel::Pick(i) if self.local.is_some() => {
                width = 392.;
                let note = if self.prefs.account_mode == crate::settings::AccountMode::Remember {
                    crate::tr!(
                        "Выбор сохранится для этой игры. Для смены профиля Steam потребуется подтверждение.",
                        "GameJetty remembers your choice for this game. You’ll be asked to confirm before switching Steam accounts."
                    )
                } else {
                    crate::tr!(
                        "Выбор действует для следующего запуска или установки. Смену аккаунта нужно подтвердить.",
                        "This choice is used for the next launch or installation. Account switches require confirmation."
                    )
                };
                body = body
                    .push(
                        self.bold(&self.db.games[i].name, 15.)
                            .wrapping(text::Wrapping::WordOrGlyph),
                    )
                    .push(v(7.))
                    .push(self.launch_choices(i))
                    .push(v(6.))
                    .push(self.label(note, 12., GRAY).wrapping(text::Wrapping::Word));
                if self.db.games[i].installed {
                    crate::tr!("Аккаунт для запуска", "Launch with")
                } else {
                    crate::tr!("Аккаунт для установки", "Install with")
                }
            }
            Panel::Pick(i) => {
                body = body
                    .push(self.bold(&self.db.games[i].name, 16.))
                    .push(self.profiles(i));
                crate::tr!("Выбор аккаунта", "Choose an account")
            }
            Panel::Groups(i) => {
                for (j, group) in self.db.org.collections.iter().enumerate() {
                    body = body.push(self.choice(
                        "folder",
                        &group.name,
                        Msg::Assign(self.db.games[i].id, j),
                        group.games.contains(&self.db.games[i].id),
                    ))
                }
                body = body.push(self.choice(
                    "plus",
                    crate::tr!("Создать коллекцию", "Create collection"),
                    Msg::Show(Panel::New(Some(i))),
                    false,
                ));
                crate::tr!("В коллекцию", "Add to collection")
            }
            Panel::Members(index) => {
                let Some(group) = self.db.org.collections.get(index) else {
                    return space().into();
                };
                width = 472.;
                let field = text_input(
                    crate::tr!(
                        "Найти игру по названию или AppID",
                        "Search by name or AppID"
                    ),
                    &self.draft,
                )
                .id("members")
                .size(14)
                .padding(9)
                .font(self.face(Weight::Normal))
                .style(|t, s| text_input::Style {
                    background: c(17).into(),
                    border: stroke(64, CONTROL_RADIUS),
                    ..field(t, s)
                })
                .on_input(Msg::Draft);
                let mut candidates = column![].spacing(2).padding(iced::Padding {
                    right: 10.,
                    ..Default::default()
                });
                let ids = self.db.ids_for(Filter::All, &self.draft);
                if ids.is_empty() {
                    candidates = candidates.push(
                        container(self.label(
                            crate::tr!("Игры не найдены", "No games found"),
                            14.,
                            GRAY,
                        ))
                        .center_x(Fill)
                        .center_y(70),
                    );
                }
                for i in ids {
                    let g = &self.db.games[i];
                    let selected = group.games.contains(&g.id);
                    let row = row![
                        self.label(
                            self.caption(&g.name, 356., 14.),
                            14.,
                            if selected { WHITE } else { 199 }
                        )
                        .width(Fill),
                        icon(
                            if selected { "check" } else { "plus" },
                            16.,
                            if selected { WHITE } else { 138 }
                        )
                    ]
                    .align_y(Center)
                    .spacing(12);
                    candidates = candidates.push(
                        self.btn(
                            row,
                            Msg::Assign(g.id, index),
                            if selected { colors.selected } else { 0 },
                            0,
                        )
                        .padding([8, 10])
                        .width(Fill),
                    );
                }
                body = body
                    .push(self.label(self.caption(&group.name, 418., 14.), 14., 206))
                    .push(v(4.))
                    .push(field)
                    .push(v(4.))
                    .push(smooth(
                        rail(candidates)
                            .id("candidates")
                            .height((self.size.height - 286.).clamp(170., 416.)),
                    ))
                    .push(v(6.))
                    .push(
                        row![
                            self.label(
                                crate::tr_format!(
                                    "В коллекции  ·  {}",
                                    "In collection  ·  {}",
                                    self.db.count(Filter::Collection(index))
                                ),
                                13.,
                                GRAY
                            )
                            .width(Fill),
                            self.btn(
                                self.bold(crate::tr!("Готово", "Done"), 13.),
                                Msg::Show(Panel::Closed),
                                46,
                                67
                            )
                            .padding([7, 15])
                        ]
                        .align_y(Center),
                    );
                crate::tr!("Выбрать игры", "Select games")
            }
            Panel::New(_) | Panel::EditCollection(_) => {
                let (title, action, msg) = match self.panel {
                    Panel::EditCollection(index) => (
                        crate::tr!("Изменить коллекцию", "Edit collection"),
                        crate::tr!("Сохранить", "Save"),
                        Msg::RenameCollection(index),
                    ),
                    Panel::New(game) => (
                        crate::tr!("Новая коллекция", "New collection"),
                        crate::tr!("Создать", "Create"),
                        Msg::Create(game),
                    ),
                    _ => unreachable!(),
                };
                let name = text_input(
                    crate::tr!("Название коллекции", "Collection name"),
                    &self.draft,
                )
                .id("new")
                .size(14)
                .padding(9)
                .style(|t, s| text_input::Style {
                    background: c(19).into(),
                    border: stroke(69, CONTROL_RADIUS),
                    ..field(t, s)
                })
                .font(self.face(Weight::Normal))
                .on_input(Msg::Draft)
                .on_submit(msg.clone());
                body = body.push(name).push(v(3.));
                if self.valid_name() {
                    body = body.push(self.choice("check", action, msg, false));
                } else if !self.draft.trim().is_empty() {
                    body = body.push(self.label(
                        crate::tr!(
                            "Такая коллекция уже есть",
                            "A collection with this name already exists"
                        ),
                        13.,
                        190,
                    ));
                }
                if let Panel::EditCollection(index) = self.panel {
                    body = body.push(self.choice(
                        "trash",
                        crate::tr!("Удалить коллекцию…", "Delete collection…"),
                        Msg::Show(Panel::DeleteCollection(index)),
                        false,
                    ));
                }
                title
            }
            Panel::DeleteCollection(index) => {
                let Some(group) = self.db.org.collections.get(index) else {
                    return space().into();
                };
                body = body
                    .push(
                        self.bold(crate::tr_format!("«{}»", "“{}”", group.name), 15.)
                            .wrapping(text::Wrapping::WordOrGlyph),
                    )
                    .push(
                        self.label(
                            crate::tr!(
                                "Игры останутся в библиотеке и на диске.",
                                "Your games will stay in the library and on disk."
                            ),
                            14.,
                            200,
                        )
                        .wrapping(text::Wrapping::Word),
                    )
                    .push(v(8.))
                    .push(
                        row![
                            self.btn(
                                self.label(crate::tr!("Отмена", "Cancel"), 13., 218),
                                Msg::Show(Panel::Closed),
                                0,
                                49
                            )
                            .padding([8, 14]),
                            gap(),
                            self.btn(
                                self.bold(
                                    crate::tr!("Удалить коллекцию", "Delete collection"),
                                    13.
                                ),
                                Msg::RemoveCollection(index),
                                43,
                                64
                            )
                            .padding([8, 14]),
                        ]
                        .align_y(Center),
                    );
                crate::tr!("Удалить коллекцию?", "Delete collection?")
            }
            Panel::Demo(i) => {
                let Some(a) = self.db.owner(i) else {
                    return space().into();
                };
                body = body
                    .push(self.rounded_photo(
                        &self.db.games[i].art.head,
                        Fill,
                        150.,
                        COVER_RADIUS,
                        colors.shell,
                    ))
                    .push(self.bold(&self.db.games[i].name, 18.))
                    .push(self.label(format!("Steam  /  {}", ACCOUNTS[a]), 14., GRAY))
                    .push(v(7.))
                    .push(
                        self.label(
                            crate::tr!(
                                "В демоверсии запуск и установка игр отключены.",
                                "You can’t launch or install games in demo mode."
                            ),
                            14.,
                            209,
                        )
                        .wrapping(text::Wrapping::Word),
                    );
                crate::tr!("Демоверсия", "Demo")
            }
            Panel::Keys => return self.settings_window(),
        };
        let header = row![
            self.bold(heading, 17.),
            gap(),
            self.square("close", Msg::Show(Panel::Closed), false, 28.)
        ]
        .align_y(Center);
        let body = container(smooth(rail(column![header, v(10.), body].padding(
            iced::Padding {
                right: 8.,
                ..Default::default()
            },
        ))))
        .max_height(self.size.height - crate::frame::HEIGHT as f32 - 33.)
        .width(width)
        .padding(iced::Padding {
            right: 8.,
            ..iced::Padding::new(16.)
        })
        .style(move |_| surface(colors.shell, colors.divider + 6, PANEL_RADIUS));
        body.into()
    }
    pub(super) fn view(&self) -> Element<'_, Msg> {
        self.art.start_frame();
        let content = self.page();
        let colors = self.colors();
        container(column![self.bar(), content].width(Fill).height(Fill))
            .style(move |_| surface(colors.shell, 0, 0.))
            .into()
    }
    fn steam_status(&self) -> String {
        let Some(local) = &self.local else {
            return crate::tr!("Деморежим", "Demo mode").into();
        };
        if local.scanning {
            return crate::tr!("Обновление библиотеки…", "Refreshing library…").into();
        }
        if local.importing {
            return crate::tr!("Загрузка игр из Steam…", "Importing Steam games…").into();
        }
        if self.local_only() {
            return crate::tr!("Только локальные данные", "Local data only").into();
        }
        if local.stale {
            return crate::tr!(
                "Steam недоступен · сохранённые данные",
                "Steam unavailable · Saved data"
            )
            .into();
        }
        if !local.info.found {
            return crate::tr!("Steam не найден", "Steam not found").into();
        }
        if let Some(id) = local.info.active {
            if self.prefs.hidden.contains(&id) {
                return crate::tr!("Активный профиль скрыт", "Active profile hidden").into();
            }
            if let Some(profile) = self.profile(id) {
                return crate::tr_format!(
                    "Сейчас в Steam  ·  {}",
                    "Active in Steam  ·  {}",
                    self.caption(&self.profile_name(profile), 240., 12.)
                );
            }
        }
        crate::tr!("Нет активного профиля Steam", "No active Steam profile").into()
    }
    fn scale_control(&self) -> El {
        use widget::slider;
        let pos = self.prefs.cover_size.index();
        let slider = widget::slider(0..=4, pos as u8, Msg::Scale)
            .on_release(Msg::ScaleEnd)
            .width(82)
            .height(18)
            .style(|theme, status| {
                let mut style = slider::default(theme, status).with_circular_handle(5.);
                let active = if matches!(status, slider::Status::Active) {
                    185
                } else {
                    238
                };
                style.rail.backgrounds = (c(active).into(), c(69).into());
                style.rail.width = 3.;
                style.handle.background = c(active).into();
                style
            });
        self.hint(
            row![icon("grid", 14., 167), slider]
                .spacing(6)
                .align_y(Center),
            &crate::tr_format!(
                "Размер обложек · {} · Ctrl + колесо",
                "Cover size · {} · Ctrl + wheel",
                CoverSize::choices()[pos].0
            ),
            widget::tooltip::Position::Top,
        )
    }
    fn footer(&self) -> El {
        let (count, bytes) = self.db.installations();
        let usage = match bytes {
            Some(n) if !self.db.org.external.is_empty() => {
                format!("Steam  ·  {count}  ·  {}", crate::steam::disk_size(n))
            }
            None if !self.db.org.external.is_empty() => format!("Steam  ·  {count}"),
            Some(n) => crate::tr_format!(
                "Установлено {count}  ·  {}",
                "{count} installed  ·  {}",
                crate::steam::disk_size(n)
            ),
            None => crate::tr_format!("Установлено {count}", "{count} installed"),
        };
        let grip: El = if self.maximized {
            space().width(8).into()
        } else {
            container(icon("grip", 20., 150))
                .align_bottom(crate::frame::GRIP as f32)
                .align_right(crate::frame::GRIP as f32)
                .padding(2)
                .into()
        };
        let status = row![
            icon(
                if self.local.is_some() {
                    "steam"
                } else {
                    "info"
                },
                16.,
                178
            ),
            self.label(self.steam_status(), 12., 193)
        ]
        .spacing(8)
        .align_y(Center);
        let account = self.btn(
            container(status).padding([0, 8]).center_y(27),
            Msg::Show(if self.local.is_some() {
                Panel::Steam
            } else {
                Panel::About
            }),
            0,
            0,
        );
        let active = !self.downloads.items.is_empty() || !self.downloads.waiting.is_empty();
        let usage: El = if active && self.size.width < 1080. {
            space().into()
        } else {
            row![icon("drive", 16., 178), self.label(usage, 12., 193)]
                .spacing(8)
                .align_y(Center)
                .into()
        };
        let usage: El =
            if self.prefs.show_scale && !self.prefs.list && (!active || self.size.width >= 1100.) {
                if self.size.width < 975. {
                    self.scale_control()
                } else {
                    row![usage, self.scale_control()]
                        .spacing(18)
                        .align_y(Center)
                        .into()
                }
            } else {
                usage
            };
        let line = row![
            container(account)
                .width(iced::Length::FillPortion(1))
                .height(27)
                .clip(true),
            self.download_footer(),
            container(usage)
                .align_right(iced::Length::FillPortion(1))
                .clip(true),
            grip,
        ]
        .spacing(6)
        .align_y(Center);
        container(line)
            .padding(iced::Padding {
                left: 8.,
                ..Default::default()
            })
            .width(Fill)
            .center_y(FOOTER_HEIGHT)
            .into()
    }
    fn page(&self) -> Element<'_, Msg> {
        let colors = self.colors();
        let left: El = if self.side() > 0. {
            self.sidebar()
        } else {
            space().width(INSET).into()
        };
        let content = column![self.header(), self.feed()].width(Fill).height(Fill);
        let library = container(content)
            .padding(iced::Padding {
                bottom: 6.,
                ..iced::Padding::new(PANEL_PAD)
            })
            .width(Fill)
            .height(Fill)
            .style(move |_| surface(colors.library, colors.edge, PANEL_RADIUS));
        let base = column![
            row![left, library, space().width(INSET)].height(Fill),
            self.footer()
        ]
        .width(Fill)
        .height(Fill);
        // Keep the library at the same widget path while overlays appear.
        // Replacing its parent would discard the scroll offset on each menu.
        let mut layers = stack![base];
        let animate = self.prefs.animation.enabled();
        if (self.releases.show_notice || self.changes.unread) && self.panel == Panel::Closed {
            let alert = if self.changes.unread {
                self.change_notice()
            } else {
                self.update_notice()
            };
            let notice = container(opaque(crate::motion::appear(alert, animate)))
                .align_right(Fill)
                .align_bottom(Fill)
                .padding(iced::Padding {
                    right: INSET + 12.,
                    bottom: FOOTER_HEIGHT + 12.,
                    ..Default::default()
                });
            layers = layers.push(notice);
        }
        if let Panel::Context(i, pos) = self.panel {
            layers = layers
                .push(opaque(
                    mouse_area(space().width(Fill).height(Fill))
                        .on_press(Msg::Dismiss)
                        .on_right_press(Msg::Dismiss),
                ))
                .push(crate::motion::appear(self.context_menu(i, pos), animate));
        } else if self.panel != Panel::Closed {
            let mask = container(opaque(crate::motion::appear(self.modal(), animate)))
                .center(Fill)
                .style(|_| container::Style {
                    background: Some(Color::BLACK.scale_alpha(0.67).into()),
                    ..Default::default()
                });
            layers = layers.push(opaque(mouse_area(mask).on_press(Msg::Show(Panel::Closed))));
        }
        if let Some(tab) = self.menu {
            layers = layers
                .push(opaque(
                    mouse_area(space().width(Fill).height(Fill))
                        .on_press(Msg::Dismiss)
                        .on_right_press(Msg::Dismiss),
                ))
                .push(crate::motion::appear(self.popup(tab), animate));
        }
        layers.into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn masks_round_the_four_outer_corners_without_covering_the_center() {
        use resvg::{tiny_skia, usvg};
        for (i, angle) in [0, 90, 180, 270].into_iter().enumerate() {
            let tree = usvg::Tree::from_str(&corner_svg(angle), &usvg::Options::default()).unwrap();
            let mut canvas = tiny_skia::Pixmap::new(24, 24).unwrap();
            resvg::render(&tree, tiny_skia::Transform::default(), &mut canvas.as_mut());
            for (j, (x, y)) in [(0, 0), (23, 0), (23, 23), (0, 23)].into_iter().enumerate() {
                let alpha = canvas.pixel(x, y).unwrap().alpha();
                if i == j {
                    assert_eq!(alpha, 255);
                } else {
                    assert!(alpha < 16);
                }
            }
            assert_eq!(canvas.pixel(12, 12).unwrap().alpha(), 0);
        }
    }

    #[test]
    fn footer_respects_active_profile_visibility_and_local_alias() {
        let mut app = App::default();
        let mut local = crate::Local::default();
        local.info.found = true;
        local.info.active = Some(1);
        local.info.profiles.push(crate::steam::Profile {
            id: 1,
            name: "Guest".into(),
        });
        app.local = Some(local);
        app.prefs.rename(
            &crate::steam::Profile {
                id: 1,
                name: "Guest".into(),
            },
            "Main",
        );
        assert!(app.steam_status().contains("Main"));
        app.prefs.toggle(1);
        assert_eq!(app.steam_status(), "Активный профиль скрыт");
        let _ = app.update(Msg::Active(None));
        assert_eq!(app.steam_status(), "Нет активного профиля Steam");
    }
    #[test]
    fn cover_press_does_not_follow_a_different_game_after_resort() {
        use iced::advanced::widget::{Tree, tree::State};
        let app = App::default();
        let card = |index| app.cover_button(index, 148., 222.);
        let mut tree = Tree::new(card(0));
        // Stand in for a pressed button in the child widget tree.
        struct Pressed;
        let pressed = |tree: &Tree| matches!(&tree.children[0].state, State::Some(value) if value.is::<Pressed>());
        tree.children[0].state = State::new(Pressed);
        tree.diff(card(0));
        assert!(pressed(&tree));
        tree.diff(card(1));
        assert!(!pressed(&tree));

        let launch = |user, installed| {
            let action = if installed {
                Msg::Play(42, user)
            } else {
                Msg::Install(42, user)
            };
            crate::motion::reveal(space(), 42, installed, &action, false)
        };
        let mut tree = Tree::new(launch(101, true));
        tree.children[0].state = State::new(Pressed);
        tree.diff(launch(202, true));
        assert!(!pressed(&tree));
        tree.children[0].state = State::new(Pressed);
        tree.diff(launch(202, false));
        assert!(!pressed(&tree));
    }

    #[test]
    fn cover_actions_use_the_selected_license_and_protect_local_mode() {
        let mut app = App::default();
        let mut local = crate::Local::default();
        for id in [101, 202] {
            local.info.profiles.push(crate::steam::Profile {
                id,
                name: "Player".into(),
            });
        }
        local.info.active = Some(101);
        app.local = Some(local);
        let game = &mut app.db.games[0];
        let id = game.id;
        game.profiles = &[];
        game.installed = true;
        assert!(matches!(app.game_action(0).2, Msg::Select(0)));
        app.db.games[0].access = vec![
            (
                0,
                crate::licenses::Access {
                    own: true,
                    ..Default::default()
                },
            ),
            (
                1,
                crate::licenses::Access {
                    family: 1,
                    ..Default::default()
                },
            ),
        ];
        assert!(matches!(app.game_action(0), (_, "Играть", Msg::Play(g, 101)) if g==id));
        assert!(app.choose_user(0, 202));
        assert!(matches!(app.game_action(0).2, Msg::Play(g, 202) if g==id));
        app.db.games[0].kind = 2;
        assert_eq!(app.game_action(0).1, "Открыть");
        app.db.games[0].installed = false;
        assert!(matches!(app.game_action(0), (_, "Установить", Msg::Install(g, 202)) if g==id));
        app.prefs.hidden.insert(202);
        assert!(matches!(app.game_action(0).2, Msg::Show(Panel::Pick(0))));
        app.prefs.local_only = true;
        assert!(matches!(app.game_action(0).2, Msg::Select(0)));
    }

    #[test]
    fn cover_actions_demo_and_downloads_never_dispatch_to_steam() {
        let mut app = App::default();
        assert!(matches!(app.game_action(0).2, Msg::Show(Panel::Demo(0))));
        assert!(matches!(
            app.game_action(5),
            (_, "Установить", Msg::Show(Panel::Demo(5)))
        ));
        app.downloads.demo();
        assert!(matches!(app.game_action(5).2, Msg::Show(Panel::Downloads)));
        assert_eq!(
            app.download_status(app.db.games[5].id).as_deref(),
            Some("Загрузка 64%")
        );
    }

    #[test]
    fn wheel_zoom_is_grid_only_bounded_and_independent_of_footer_visibility() {
        let mut app = App::default();
        let _ = app.update(Msg::ShowScale(false));
        for _ in 0..5 {
            let _ = app.update(Msg::ZoomCovers(true));
        }
        assert_eq!(app.prefs.cover_size, CoverSize::Huge);
        let _ = app.update(Msg::Layout(true));
        let _ = app.update(Msg::ZoomCovers(false));
        assert!(app.prefs.list);
        assert_eq!(app.prefs.cover_size, CoverSize::Huge);
        let _ = app.update(Msg::Layout(false));
        app.panel = Panel::LaunchHistory;
        let _ = app.update(Msg::ZoomCovers(false));
        assert_eq!(app.prefs.cover_size, CoverSize::Huge);
        app.panel = Panel::Closed;
        for _ in 0..5 {
            let _ = app.update(Msg::ZoomCovers(false));
        }
        assert_eq!(app.prefs.cover_size, CoverSize::Tiny);
        assert!(!app.prefs.show_scale);
    }

    #[test]
    fn slider_changes_density_without_switching_views_or_enabling_itself() {
        let mut app = App::default();
        for (i, (_, size)) in CoverSize::choices().into_iter().enumerate() {
            let _ = app.update(Msg::Scale(i as u8));
            assert_eq!(size.index(), i);
            assert_eq!(app.prefs.cover_size, size);
            if i > 0 {
                assert!(columns(1200., CoverSize::choices()[i - 1].1) > columns(1200., size));
            }
        }
        let _ = app.update(Msg::ScaleEnd);
        let _ = app.update(Msg::ShowScale(false));
        let _ = app.update(Msg::Scale(0));
        assert_eq!(app.prefs.cover_size, CoverSize::Huge);
        let _ = app.update(Msg::ShowScale(true));
        let _ = app.update(Msg::Layout(true));
        let _ = app.update(Msg::Scale(1));
        assert!(app.prefs.list);
        assert_eq!(app.prefs.cover_size, CoverSize::Huge);
    }
    #[test]
    fn compact_grid_follows_available_width() {
        let app = App::default();
        let width = app.content_width();
        assert_eq!(columns(width, CoverSize::Normal), 6);
        assert_eq!(columns(width, CoverSize::Small), 7);
        assert_eq!(columns(width, CoverSize::Large), 5);
        let mut list = App::default();
        list.prefs.list = true;
        assert_eq!(list.side(), app.side());
        list.size.width = 820.;
        assert_eq!(list.side(), 0.);

        for w in 740..=3000 {
            let count = columns(w as f32, CoverSize::Normal) as f32;
            let card = (w as f32 - (count - 1.) * GUTTER) / count;
            assert!((140.0..=182.0).contains(&card))
        }
    }
    #[test]
    fn hiding_sidebar_fits_an_extra_column_without_changing_sections() {
        let mut app = App::default();
        app.prefs.folded[1] = true;
        let _ = app.update(Msg::Sidebar(false));
        assert_eq!(app.side(), 0.);
        let w = app.content_width();
        let n = columns(w, CoverSize::Normal);
        assert_eq!(n, 7);
        let (gap, _) = app.grid_spacing();
        let cover_width = (w - gap * (n - 1) as f32) / n as f32;
        assert!(cover_width <= 157.);
        let _ = app.update(Msg::Sidebar(true));
        assert!(app.side() > 0. && app.prefs.folded[1]);
        app.size.width = 820.;
        assert!(!app.can_pin());
        assert!(app.prefs.sidebar);
        app.size.width = 1280.;
        assert!(app.can_pin());
        app.prefs.enabled = [false; 3];
        assert!(!app.can_pin());
    }
    #[test]
    fn caption_respects_glyph_width_and_utf8() {
        for typeface in [Typeface::Geist, Typeface::Inter] {
            let mut app = App::default();
            app.prefs.typeface = typeface;
            assert_eq!(
                app.caption("Old School RuneScape", 160., 13.),
                "Old School RuneScape"
            );
            assert_eq!(app.caption("iiiiiiiiii", 60., 13.), "iiiiiiiiii");
            assert!(app.caption("WWWWWWWWWW", 60., 13.).ends_with('…'));
            assert!(
                app.caption("Очень длинное название игры", 100., 13.)
                    .ends_with('…')
            );
        }
    }
}

#[cfg(test)]
mod overlay_tests {
    use super::*;
    use iced::advanced::widget::{Tree, tree::Tag};
    fn paths(tree: &Tree, tag: Tag) -> Vec<Vec<usize>> {
        let mut result = vec![];
        if tree.tag == tag {
            result.push(vec![]);
        }
        for (i, c) in tree.children.iter().enumerate() {
            for mut path in paths(c, tag) {
                path.insert(0, i);
                result.push(path);
            }
        }
        result
    }
    #[test]
    fn overlay_does_not_replace_scrolled_library() {
        let marker: El = rail(space()).into();
        let scroll_tag = Tree::new(&marker).tag;
        for list in [true, false] {
            let mut app = App::default();
            app.prefs.list = list;
            let base = paths(&Tree::new(app.view()), scroll_tag);
            assert!(base.len() >= 2);
            for m in [
                Msg::Menu(1),
                Msg::Escape,
                Msg::Show(Panel::Details(4)),
                Msg::Show(Panel::Options),
                Msg::Show(Panel::Closed),
            ] {
                let _ = app.update(m);
                let current = paths(&Tree::new(app.view()), scroll_tag);
                assert!(
                    base.iter().all(|p| current.contains(p)),
                    "lost scrollable with menu {:?}, panel {:?}",
                    app.menu,
                    app.panel
                );
            }
        }
    }
}

#[cfg(test)]
mod context_tests {
    use super::*;
    #[test]
    fn context_menu_is_scoped_revocable_and_uses_existing_actions() {
        let mut app = App::default();
        let open = Msg::Show(Panel::Context(1, iced::Point::new(817., 550.)));
        let old = open.clone().bind_revision(app.library_revision);
        app.library_revision += 1;
        let _ = app.update(old);
        assert_eq!(app.panel, Panel::Closed);
        let _ = app.update(open.clone());
        assert!(matches!(app.panel, Panel::Context(1, _)));
        assert!(
            app.game_menu_items(1)
                .iter()
                .any(|(_, _, m)| matches!(m, Msg::Show(Panel::Demo(1))))
        );
        assert!(
            !app.game_menu_items(1)
                .iter()
                .any(|(_, _, m)| matches!(m, Msg::Uninstall(_) | Msg::Play(..) | Msg::Install(..)))
        );
        let favorite = app.db.starred(1);
        let pin = Msg::Pin(1).bind_revision(app.library_revision);
        let _ = app.update(pin.clone());
        assert_eq!(app.panel, Panel::Closed);
        assert_eq!(app.db.ids("")[0], 1);
        assert!(app.db.pinned(1));
        assert_eq!(app.db.starred(1), favorite);
        app.library_revision += 1;
        let _ = app.update(pin);
        assert!(app.db.pinned(1));
        let _ = app.update(Msg::Pin(1));
        assert!(!app.db.pinned(1));
        let _ = app.update(open.clone());
        let _ = app.update(Msg::Star(app.db.games[1].id));
        assert_ne!(app.db.starred(1), favorite);
        assert_eq!(app.panel, Panel::Closed);
        let _ = app.update(Msg::ContextMenus(false));
        let _ = app.update(open);
        assert_eq!(app.panel, Panel::Closed);
    }
    #[test]
    fn sidebar_visibility_is_separate_from_saved_data_and_filtering() {
        let mut app = App::default();
        let n = app.db.count(Filter::Starred);
        let _ = app.update(Msg::SidebarItem(2));
        assert_eq!(app.prefs.sidebar_items, [true, true, false]);
        assert!(app.show_entry(Filter::All));
        assert!(!app.show_entry(Filter::Starred));
        assert_eq!(app.db.count(Filter::Starred), n);
        let _ = app.update(Msg::SidebarItem(2));
        assert!(app.show_entry(Filter::Starred));
    }
}
