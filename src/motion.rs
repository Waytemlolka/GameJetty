//! Smooth discrete wheel steps on redraws, without rebuilding the app view per frame.
use crate::Msg;
use iced::{
    Element, Event, Length, Rectangle, Renderer, Size, Theme, Vector,
    advanced::{
        Clipboard, Layout, Shell, Widget, layout, mouse, overlay, renderer,
        widget::{Id, Operation, Tree, operation, tree},
    },
    time::{Duration, Instant},
    window,
};
use std::{cell::RefCell, rc::Rc};

type El = Element<'static, Msg>;

/// Leave one extra viewport around the visible part. The upper buffer covers
/// the optional 420px banner, toolbar, notices and the next wheel interval.
const INTERVAL: f32 = 400.;
pub fn rows(count: usize, step: f32, offset: f32, height: f32) -> std::ops::Range<usize> {
    let clamped = offset.clamp(0., (count as f32 * step - height + 680.).max(0.));
    let first = (((clamped - INTERVAL - 660.).max(0.) / step).floor() as usize).min(count);
    let last = (((clamped + height + INTERVAL + 40.) / step).ceil() as usize).min(count);
    first..last
}

#[derive(Default)]
pub struct Feed {
    pub anchor: f32,
    wheel: Rc<RefCell<Wheel>>,
}
impl Feed {
    pub fn menu_origin(&self) -> iced::Point {
        self.wheel.borrow().menu_origin
    }
    pub fn reset(&mut self) {
        self.anchor = 0.;
        self.wheel.borrow_mut().steps.clear();
    }
    pub fn smooth(&self, content: impl Into<El>, zoom: bool) -> El {
        Element::new(Smooth {
            content: content.into(),
            wheel: self.wheel.clone(),
            anchor: Some(self.anchor),
            zoom,
        })
    }
}
pub fn smooth(content: impl Into<El>) -> El {
    Element::new(Smooth {
        content: content.into(),
        wheel: Default::default(),
        anchor: None,
        zoom: false,
    })
}

struct Smooth {
    content: El,
    wheel: Rc<RefCell<Wheel>>,
    anchor: Option<f32>,
    zoom: bool,
}

struct Offset(f32);
impl Operation for Offset {
    fn traverse(&mut self, _: &mut dyn FnMut(&mut dyn Operation)) {}
    fn scrollable(
        &mut self,
        _: Option<&Id>,
        bounds: Rectangle,
        content: Rectangle,
        translation: Vector,
        state: &mut dyn operation::Scrollable,
    ) {
        self.0 = translation.y.max(0.);
        // A responsive grid can change the number of columns during resize.
        // Keep the same fraction of the collection, including its very end.
        let distance = content.height - bounds.height;
        if distance > 0. && self.0 > 0. {
            state.snap_to(operation::scrollable::RelativeOffset {
                x: None,
                y: Some((self.0 / distance).clamp(0., 1.)),
            });
        }
    }
}
#[derive(Default)]
struct Wheel {
    menu_origin: iced::Point,
    ctrl: bool,
    zoom_remainder: f32,
    // Each detent contributes exactly 60 logical pixels over a short interval.
    steps: Vec<Step>,
}
struct Step {
    start: Instant,
    distance: f32,
    previous: f32,
}

impl Wheel {
    const DURATION: Duration = Duration::from_millis(154);

    fn push(&mut self, lines: f32, now: Instant) {
        let distance = -lines * 60.;
        if self
            .steps
            .last()
            .is_some_and(|s| s.distance.signum() != distance.signum())
        {
            self.steps.clear();
        }
        self.steps.push(Step {
            start: now,
            distance,
            previous: 0.,
        });
    }

    fn advance(&mut self, now: Instant) -> f32 {
        let mut delta = 0.;
        self.steps.retain_mut(|step| {
            let elapsed = now.saturating_duration_since(step.start);
            let t = (elapsed.as_secs_f32() / Self::DURATION.as_secs_f32()).min(1.);
            let position = step.distance * t * (2. - t);
            delta += position - step.previous;
            step.previous = position;
            t < 1.
        });
        delta
    }
}

// Operate on this scrollable only, leaving nested widgets and the cursor alone.
struct MoveBy(f32);
impl Operation for MoveBy {
    fn traverse(&mut self, _: &mut dyn FnMut(&mut dyn Operation)) {}
    fn scrollable(
        &mut self,
        _: Option<&Id>,
        bounds: Rectangle,
        content: Rectangle,
        _: Vector,
        state: &mut dyn operation::Scrollable,
    ) {
        state.scroll_by(
            operation::scrollable::AbsoluteOffset { x: 0., y: self.0 },
            bounds,
            content,
        );
    }
}

impl Widget<Msg, Theme, Renderer> for Smooth {
    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Msg>,
        viewport: &Rectangle,
    ) {
        let mut wheel = self.wheel.borrow_mut();
        // Keep the logical click position before Scrollable translates it.
        if matches!(
            event,
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Right))
        ) && let Some(mut point) = cursor.position_over(layout.bounds())
        {
            point.y -= crate::frame::HEIGHT as f32;
            wheel.menu_origin = point;
        }
        match event {
            Event::Keyboard(iced::keyboard::Event::ModifiersChanged(modifiers)) => {
                wheel.ctrl = *modifiers == iced::keyboard::Modifiers::CTRL;
                wheel.zoom_remainder = 0.;
            }
            Event::Window(window::Event::Unfocused) => {
                wheel.ctrl = false;
                wheel.zoom_remainder = 0.;
                wheel.steps.clear();
            }
            // Only discrete Ctrl+wheel events over the grid adjust covers. Leave
            // touchpad pixel input, nested panels and list scrolling unchanged.
            Event::Mouse(mouse::Event::WheelScrolled {
                delta: mouse::ScrollDelta::Lines { y, .. },
            }) if self.zoom
                && wheel.ctrl
                && *y != 0.
                && cursor.is_over(layout.bounds())
                && cursor.is_over(*viewport) =>
            {
                wheel.steps.clear();
                wheel.zoom_remainder += *y;
                if wheel.zoom_remainder.abs() >= 1. {
                    shell.publish(Msg::ZoomCovers(wheel.zoom_remainder.is_sign_positive()));
                    wheel.zoom_remainder = 0.;
                }
                shell.capture_event();
                return;
            }
            Event::Mouse(mouse::Event::WheelScrolled {
                delta: mouse::ScrollDelta::Lines { y, .. },
            }) if *y != 0.
                && cursor.is_over(layout.bounds())
                && cursor.is_over(*viewport)
                && layout
                    .children()
                    .next()
                    .is_some_and(|child| child.bounds().height > layout.bounds().height) =>
            {
                wheel.push(*y, Instant::now());
                shell.capture_event();
                shell.request_redraw();
                return;
            }
            Event::Window(window::Event::RedrawRequested(now)) if !wheel.steps.is_empty() => {
                let delta = wheel.advance(*now);
                if delta != 0. {
                    self.content.as_widget_mut().operate(
                        tree,
                        layout,
                        renderer,
                        &mut MoveBy(delta),
                    );
                }
                if !wheel.steps.is_empty() {
                    shell.request_redraw()
                }
            }
            // Never add artificial inertia to high-resolution pixel input or thumb drags.
            Event::Mouse(mouse::Event::ButtonPressed(_) | mouse::Event::WheelScrolled { .. })
            | Event::Touch(_) => wheel.steps.clear(),
            _ => (),
        }
        self.content.as_widget_mut().update(
            tree, event, layout, cursor, renderer, clipboard, shell, viewport,
        );
        if let Some(anchor) = self.anchor
            && matches!(
                event,
                Event::Window(window::Event::RedrawRequested(_))
                    | Event::Mouse(
                        mouse::Event::WheelScrolled { .. } | mouse::Event::CursorMoved { .. }
                    )
                    | Event::Touch(_)
            )
        {
            let mut offset = Offset(0.);
            self.content
                .as_widget_mut()
                .operate(tree, layout, renderer, &mut offset);
            if (offset.0 - anchor).abs() >= INTERVAL {
                self.anchor = Some(offset.0);
                shell.publish(Msg::Browse(offset.0));
                shell.request_redraw();
            }
        }
    }

    fn size(&self) -> Size<Length> {
        self.content.as_widget().size()
    }
    fn tag(&self) -> tree::Tag {
        self.content.as_widget().tag()
    }
    fn state(&self) -> tree::State {
        self.content.as_widget().state()
    }
    fn children(&self) -> Vec<Tree> {
        self.content.as_widget().children()
    }
    fn diff(&self, tree: &mut Tree) {
        self.content.as_widget().diff(tree)
    }
    fn layout(
        &mut self,
        tree: &mut Tree,
        renderer: &Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        self.content.as_widget_mut().layout(tree, renderer, limits)
    }
    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout<'_>,
        renderer: &Renderer,
        op: &mut dyn Operation,
    ) {
        self.content
            .as_widget_mut()
            .operate(tree, layout, renderer, op)
    }
    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut Renderer,
        theme: &Theme,
        style: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        crate::diagnostics::renderer(renderer);
        self.content
            .as_widget()
            .draw(tree, renderer, theme, style, layout, cursor, viewport)
    }
    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        renderer: &Renderer,
    ) -> mouse::Interaction {
        self.content
            .as_widget()
            .mouse_interaction(tree, layout, cursor, viewport, renderer)
    }
    fn overlay<'a>(
        &'a mut self,
        tree: &'a mut Tree,
        layout: Layout<'a>,
        renderer: &Renderer,
        viewport: &Rectangle,
        translation: Vector,
    ) -> Option<overlay::Element<'a, Msg, Theme, Renderer>> {
        self.content
            .as_widget_mut()
            .overlay(tree, layout, renderer, viewport, translation)
    }
}

/// Do a single lookup per process. Changes in GameJetty are immediate.
pub(crate) fn system_animations() -> bool {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        SPI_GETCLIENTAREAANIMATION, SystemParametersInfoW,
    };
    static OS: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *OS.get_or_init(|| {
        let mut flag: i32 = 0;
        // SAFETY: this read-only query fills the supplied BOOL synchronously.
        let ok = unsafe {
            SystemParametersInfoW(
                SPI_GETCLIENTAREAANIMATION,
                0,
                std::ptr::addr_of_mut!(flag).cast(),
                0,
            )
        };
        ok != 0 && flag != 0
    })
}
/// The element holds state through redraws. Layout and hit boxes stay fixed.
/// Even with effects disabled a press is invalidated on a change of game or account.
pub fn reveal(
    content: impl Into<El>,
    game: u32,
    installed: bool,
    action: &Msg,
    enabled: bool,
) -> El {
    let user = match action {
        Msg::Play(_, id) | Msg::Install(_, id) => Some(*id),
        _ => None,
    };
    Element::new(Entrance {
        content: content.into(),
        enabled,
        target: Target::Game {
            game,
            user,
            installed,
        },
    })
}
pub fn appear<'a>(content: impl Into<Element<'a, Msg>>, enabled: bool) -> Element<'a, Msg> {
    Element::new(Entrance {
        content: content.into(),
        enabled,
        target: Target::Panel,
    })
}
#[derive(Default, Clone, Copy, PartialEq, Eq)]
enum Target {
    Game {
        game: u32,
        user: Option<u64>,
        installed: bool,
    },
    #[default]
    Panel,
}
struct Entrance<'a> {
    content: Element<'a, Msg>,
    target: Target,
    enabled: bool,
}
#[derive(Default)]
struct Reveal {
    target: Target,
    entered: Option<Instant>,
    offset: f32,
}
impl Reveal {
    fn update_offset(&mut self, enabled: bool, in_view: bool, now: Instant) -> f32 {
        if enabled && in_view {
            self.advance(now)
        } else {
            self.entered = None;
            self.offset = 0.;
            0.
        }
    }
    fn advance(&mut self, now: Instant) -> f32 {
        let start = *self.entered.get_or_insert(now);
        let t = (now.saturating_duration_since(start).as_secs_f32() / 0.1).min(1.);
        self.offset = 6. * (1. - t).powi(3);
        self.offset
    }
}
impl Widget<Msg, Theme, Renderer> for Entrance<'_> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<Reveal>()
    }
    fn state(&self) -> tree::State {
        tree::State::new(Reveal {
            target: self.target,
            ..Reveal::default()
        })
    }
    fn children(&self) -> Vec<Tree> {
        vec![Tree::new(&self.content)]
    }
    fn diff(&self, tree: &mut Tree) {
        // A refresh can replace a grid slot between mouse-down and release.
        // Discard the old press instead of dispatching it to a new target.
        if tree.state.downcast_ref::<Reveal>().target != self.target {
            tree.state = self.state();
            tree.children = self.children();
        } else {
            tree.diff_children(&[&self.content]);
        }
    }
    fn size(&self) -> Size<Length> {
        self.content.as_widget().size()
    }
    fn layout(
        &mut self,
        tree: &mut Tree,
        renderer: &Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        self.content
            .as_widget_mut()
            .layout(&mut tree.children[0], renderer, limits)
    }
    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Msg>,
        viewport: &Rectangle,
    ) {
        let state = tree.state.downcast_mut::<Reveal>();
        let in_view = matches!(self.target, Target::Panel)
            || cursor.is_over(layout.bounds()) && cursor.is_over(*viewport);
        if let Event::Window(window::Event::RedrawRequested(now)) = event {
            if state.update_offset(self.enabled, in_view, *now) > 0. {
                shell.request_redraw()
            }
        } else if !in_view && state.entered.is_some() {
            state.entered = None;
            state.offset = 0.;
        }
        self.content.as_widget_mut().update(
            &mut tree.children[0],
            event,
            layout,
            cursor,
            renderer,
            clipboard,
            shell,
            viewport,
        );
    }
    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut Renderer,
        theme: &Theme,
        style: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        use iced::advanced::Renderer as _;
        let offset = if self.enabled {
            tree.state.downcast_ref::<Reveal>().offset
        } else {
            0.
        };
        if offset == 0. {
            return self.content.as_widget().draw(
                &tree.children[0],
                renderer,
                theme,
                style,
                layout,
                cursor,
                viewport,
            );
        }
        let offset = if matches!(self.target, Target::Panel) {
            offset * 0.66
        } else {
            offset
        };
        renderer.with_translation(Vector::new(0., offset), |r| {
            self.content.as_widget().draw(
                &tree.children[0],
                r,
                theme,
                style,
                layout,
                cursor,
                viewport,
            )
        });
    }
    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        renderer: &Renderer,
    ) -> mouse::Interaction {
        self.content.as_widget().mouse_interaction(
            &tree.children[0],
            layout,
            cursor,
            viewport,
            renderer,
        )
    }
    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout<'_>,
        renderer: &Renderer,
        op: &mut dyn Operation,
    ) {
        self.content
            .as_widget_mut()
            .operate(&mut tree.children[0], layout, renderer, op)
    }
    fn overlay<'b>(
        &'b mut self,
        tree: &'b mut Tree,
        layout: Layout<'b>,
        renderer: &Renderer,
        viewport: &Rectangle,
        translation: Vector,
    ) -> Option<overlay::Element<'b, Msg, Theme, Renderer>> {
        self.content.as_widget_mut().overlay(
            &mut tree.children[0],
            layout,
            renderer,
            viewport,
            translation,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn opened_windows_honor_animation_preferences_without_moving_hitboxes() {
        let start = Instant::now();
        let mut state = Reveal::default();
        assert_eq!(state.update_offset(false, true, start), 0.);
        assert_eq!(state.entered, None);
        assert!(state.update_offset(true, true, start) > 0.);
        assert_eq!(
            state.update_offset(true, true, start + Duration::from_millis(120)),
            0.
        );
        assert_eq!(
            state.update_offset(true, false, start + Duration::from_millis(130)),
            0.
        );
        assert_eq!(state.entered, None);
    }
    #[test]
    fn cover_reveal_settles_without_a_permanent_frame_timer() {
        let start = Instant::now();
        let mut reveal = Reveal::default();
        assert_eq!(reveal.advance(start), 6.);
        let mid = reveal.advance(start + Duration::from_millis(32));
        assert!(mid > 0. && mid < 6.);
        assert_eq!(reveal.advance(start + Duration::from_millis(100)), 0.);
        assert_eq!(reveal.advance(start + Duration::from_secs(10)), 0.);
    }

    #[test]
    fn wheel_distance_is_independent_of_refresh_rate() {
        for step in [6, 8, 16, 33, 75] {
            let mut wheel = Wheel::default();
            let start = Instant::now();
            wheel.push(-1., start);
            let mut sum = 0.;
            for t in (0..=300).step_by(step) {
                let d = wheel.advance(start + Duration::from_millis(t));
                assert!(d >= 0.);
                sum += d;
            }
            assert!((sum - 60.).abs() < 0.001);
            assert!(wheel.steps.is_empty());
        }
    }
    #[test]
    fn fast_steps_accumulate_and_reverse_immediately() {
        let mut wheel = Wheel::default();
        let start = Instant::now();
        wheel.push(-1., start);
        let half = start + Wheel::DURATION / 2;
        let delta = wheel.advance(half);
        assert!(delta > 0. && delta < 60.);
        wheel.push(-1., half);
        assert!((delta + wheel.advance(half + Wheel::DURATION) - 120.).abs() < 0.001);
        wheel.push(-3., start);
        wheel.advance(half);
        wheel.push(1., half);
        assert!(wheel.advance(half + Duration::from_millis(6)) < 0.);
    }
}

#[cfg(test)]
mod range_tests {
    use super::*;
    #[test]
    fn buffered_rows_cover_every_visible_card_including_header_and_rounding() {
        for step in [43., 49., 57., 240., 371.] {
            for height in [560., 800., 1080., 2160.] {
                for before in [0., 59., 420., 574.] {
                    for y in [0., 400., 1800., 34023., 39570.] {
                        let range = rows(1000, step, y, height);
                        for displacement in [-390., 0., 390.] {
                            let top = (y + displacement - before).max(0.);
                            let bottom = (top + height).min(1000. * step);
                            assert!(
                                range.start as f32 * step <= top
                                    && range.end as f32 * step >= bottom
                            );
                            assert!(range.len() as f32 * step <= height + 2400.);
                        }
                    }
                }
            }
        }
        assert_eq!(rows(0, 43., 50000., 800.), 0..0);
        assert_eq!(rows(2, 43., 50000., 800.), 0..2);
        let last = rows(1000, 43., f32::MAX, 800.);
        assert!(last.contains(&999));
    }
}
