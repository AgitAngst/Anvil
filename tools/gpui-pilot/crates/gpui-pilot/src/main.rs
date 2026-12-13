//! Стенд GPUI 0.3.0: тот же сценарий, что у eframe-версии (см. `pilot-shared` и `docs/GPUI.md`).
//!
//! Поле поиска — настоящий `TextInput` на `EntityInputHandler` (IME, составной ввод):
//! кириллица здесь главный проверяемый риск. В простое кадры не запрашиваются:
//! фоновая задача спит ~4 с на фоновом исполнителе и один раз зовёт `cx.notify()`.

use std::ops::Range;
use std::time::{Duration, Instant};

use gpui::{
    App, Bounds, ClipboardItem, Context, CursorStyle, Element, ElementId, Entity, EntityInputHandler, FocusHandle,
    Focusable, GlobalElementId, Hsla, KeyBinding, LayoutId, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent,
    PaintQuad, Pixels, Point, ShapedLine, SharedString, Style, Task, TextRun, TitlebarOptions, UTF16Selection,
    UnderlineStyle, UniformListScrollHandle, Window, WindowBounds, WindowOptions, actions, div, fill, point,
    prelude::*, px, rgb, size, uniform_list,
};
use gpui_platform::application;
use pilot_shared::{Item, Lang, Palette, Theme, demo_items, filter_indices, report_first_frame, t};
use unicode_segmentation::UnicodeSegmentation;

actions!(
    pilot_text_input,
    [Backspace, Delete, Left, Right, SelectLeft, SelectRight, SelectAll, Home, End, Paste, Cut, Copy]
);

fn col(hex: u32) -> Hsla {
    rgb(hex).into()
}

// ---------------------------------------------------------------------------
// Поле ввода (адаптировано из официального примера GPUI `examples/input.rs`)
// ---------------------------------------------------------------------------

struct TextInput {
    focus_handle: FocusHandle,
    content: SharedString,
    placeholder: SharedString,
    selected_range: Range<usize>,
    selection_reversed: bool,
    marked_range: Option<Range<usize>>,
    last_layout: Option<ShapedLine>,
    last_bounds: Option<Bounds<Pixels>>,
    is_selecting: bool,
    // Цвета стенда (тема может меняться на ходу).
    bg_color: Hsla,
    text_color: Hsla,
    placeholder_color: Hsla,
    cursor_color: Hsla,
    border_color: Hsla,
    accent_color: Hsla,
}

impl TextInput {
    fn new(cx: &mut Context<Self>) -> Self {
        let p = Palette::of(Theme::Dark);
        TextInput {
            focus_handle: cx.focus_handle(),
            content: "".into(),
            placeholder: t(Lang::Ru, "search_placeholder").into(),
            selected_range: 0..0,
            selection_reversed: false,
            marked_range: None,
            last_layout: None,
            last_bounds: None,
            is_selecting: false,
            bg_color: col(p.field),
            text_color: col(p.text),
            placeholder_color: col(p.faint),
            cursor_color: col(p.accent_text),
            border_color: col(p.border_strong),
            accent_color: col(p.accent),
        }
    }

    /// Тема и язык изменились извне (переключатели пилота): перекрасить и сменить подсказку.
    fn apply_style(&mut self, p: &Palette, placeholder: &str) {
        self.bg_color = col(p.field);
        self.text_color = col(p.text);
        self.placeholder_color = col(p.faint);
        self.cursor_color = col(p.accent_text);
        self.border_color = col(p.border_strong);
        self.accent_color = col(p.accent);
        self.placeholder = placeholder.into();
        self.last_layout = None;
    }

    fn left(&mut self, _: &Left, window: &mut Window, cx: &mut Context<Self>) {
        if self.selected_range.is_empty() {
            self.move_to(self.previous_boundary(self.cursor_offset()), window, cx);
        } else {
            self.move_to(self.selected_range.start, window, cx)
        }
    }

    fn right(&mut self, _: &Right, window: &mut Window, cx: &mut Context<Self>) {
        if self.selected_range.is_empty() {
            self.move_to(self.next_boundary(self.selected_range.end), window, cx);
        } else {
            self.move_to(self.selected_range.end, window, cx)
        }
    }

    fn select_left(&mut self, _: &SelectLeft, window: &mut Window, cx: &mut Context<Self>) {
        self.select_to(self.previous_boundary(self.cursor_offset()), window, cx);
    }

    fn select_right(&mut self, _: &SelectRight, window: &mut Window, cx: &mut Context<Self>) {
        self.select_to(self.next_boundary(self.cursor_offset()), window, cx);
    }

    fn select_all(&mut self, _: &SelectAll, window: &mut Window, cx: &mut Context<Self>) {
        self.move_to(0, window, cx);
        self.select_to(self.content.len(), window, cx)
    }

    fn home(&mut self, _: &Home, window: &mut Window, cx: &mut Context<Self>) {
        self.move_to(0, window, cx);
    }

    fn end(&mut self, _: &End, window: &mut Window, cx: &mut Context<Self>) {
        self.move_to(self.content.len(), window, cx);
    }

    fn backspace(&mut self, _: &Backspace, window: &mut Window, cx: &mut Context<Self>) {
        if self.selected_range.is_empty() {
            let prev = self.previous_boundary(self.cursor_offset());
            if self.cursor_offset() == prev {
                window.play_system_bell();
                return;
            }
            self.select_to(prev, window, cx)
        }
        self.replace_text_in_range(None, "", window, cx)
    }

    fn delete(&mut self, _: &Delete, window: &mut Window, cx: &mut Context<Self>) {
        if self.selected_range.is_empty() {
            let next = self.next_boundary(self.cursor_offset());
            if self.cursor_offset() == next {
                window.play_system_bell();
                return;
            }
            self.select_to(next, window, cx)
        }
        self.replace_text_in_range(None, "", window, cx)
    }

    fn paste(&mut self, _: &Paste, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(text) = cx.read_from_clipboard().and_then(|item| item.text()) {
            self.replace_text_in_range(None, &text.replace("\n", " "), window, cx);
        }
    }

    fn copy(&mut self, _: &Copy, _: &mut Window, cx: &mut Context<Self>) {
        if !self.selected_range.is_empty() {
            cx.write_to_clipboard(ClipboardItem::new_string(self.content[self.selected_range.clone()].to_string()));
        }
    }

    fn cut(&mut self, _: &Cut, window: &mut Window, cx: &mut Context<Self>) {
        if !self.selected_range.is_empty() {
            cx.write_to_clipboard(ClipboardItem::new_string(self.content[self.selected_range.clone()].to_string()));
            self.replace_text_in_range(None, "", window, cx)
        }
    }

    fn on_mouse_down(&mut self, event: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        self.is_selecting = true;
        window.request_virtual_keyboard();
        if event.modifiers.shift {
            self.select_to(self.index_for_mouse_position(event.position), window, cx);
        } else {
            self.move_to(self.index_for_mouse_position(event.position), window, cx)
        }
    }

    fn on_mouse_up(&mut self, _: &MouseUpEvent, _: &mut Window, _: &mut Context<Self>) {
        self.is_selecting = false;
    }

    fn on_mouse_move(&mut self, event: &MouseMoveEvent, window: &mut Window, cx: &mut Context<Self>) {
        if self.is_selecting {
            self.select_to(self.index_for_mouse_position(event.position), window, cx);
        }
    }

    fn move_to(&mut self, offset: usize, window: &Window, cx: &mut Context<Self>) {
        self.selected_range = offset..offset;
        self.selection_reversed = false;
        window.notify_text_selection_changed(&self.focus_handle);
        cx.notify()
    }

    fn cursor_offset(&self) -> usize {
        if self.selection_reversed { self.selected_range.start } else { self.selected_range.end }
    }

    fn index_for_mouse_position(&self, position: Point<Pixels>) -> usize {
        if self.content.is_empty() {
            return 0;
        }
        let (Some(bounds), Some(line)) = (self.last_bounds.as_ref(), self.last_layout.as_ref()) else {
            return 0;
        };
        if position.y < bounds.top() {
            return 0;
        }
        if position.y > bounds.bottom() {
            return self.content.len();
        }
        line.closest_index_for_x(position.x - bounds.left())
    }

    fn select_to(&mut self, offset: usize, window: &Window, cx: &mut Context<Self>) {
        if self.selection_reversed {
            self.selected_range.start = offset
        } else {
            self.selected_range.end = offset
        };
        if self.selected_range.end < self.selected_range.start {
            self.selection_reversed = !self.selection_reversed;
            self.selected_range = self.selected_range.end..self.selected_range.start;
        }
        window.notify_text_selection_changed(&self.focus_handle);
        cx.notify()
    }

    fn offset_from_utf16(&self, offset: usize) -> usize {
        let mut utf8_offset = 0;
        let mut utf16_count = 0;
        for ch in self.content.chars() {
            if utf16_count >= offset {
                break;
            }
            utf16_count += ch.len_utf16();
            utf8_offset += ch.len_utf8();
        }
        utf8_offset
    }

    fn offset_to_utf16(&self, offset: usize) -> usize {
        let mut utf16_offset = 0;
        let mut utf8_count = 0;
        for ch in self.content.chars() {
            if utf8_count >= offset {
                break;
            }
            utf8_count += ch.len_utf8();
            utf16_offset += ch.len_utf16();
        }
        utf16_offset
    }

    fn range_to_utf16(&self, range: &Range<usize>) -> Range<usize> {
        self.offset_to_utf16(range.start)..self.offset_to_utf16(range.end)
    }

    fn range_from_utf16(&self, range_utf16: &Range<usize>) -> Range<usize> {
        self.offset_from_utf16(range_utf16.start)..self.offset_from_utf16(range_utf16.end)
    }

    fn previous_boundary(&self, offset: usize) -> usize {
        self.content.grapheme_indices(true).rev().find_map(|(idx, _)| (idx < offset).then_some(idx)).unwrap_or(0)
    }

    fn next_boundary(&self, offset: usize) -> usize {
        self.content
            .grapheme_indices(true)
            .find_map(|(idx, _)| (idx > offset).then_some(idx))
            .unwrap_or(self.content.len())
    }
}

impl EntityInputHandler for TextInput {
    fn text_for_range(
        &mut self,
        range_utf16: Range<usize>,
        actual_range: &mut Option<Range<usize>>,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<String> {
        let range = self.range_from_utf16(&range_utf16);
        actual_range.replace(self.range_to_utf16(&range));
        Some(self.content[range].to_string())
    }

    fn selected_text_range(
        &mut self,
        _ignore_disabled_input: bool,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<UTF16Selection> {
        Some(UTF16Selection { range: self.range_to_utf16(&self.selected_range), reversed: self.selection_reversed })
    }

    fn set_selected_text_range(&mut self, range_utf16: Range<usize>, window: &mut Window, cx: &mut Context<Self>) {
        self.selected_range = self.range_from_utf16(&range_utf16);
        self.selection_reversed = false;
        window.notify_text_selection_changed(&self.focus_handle);
        cx.notify();
    }

    fn text_length_utf16(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> Option<usize> {
        Some(self.content.encode_utf16().count())
    }

    fn marked_text_range(&self, _window: &mut Window, _cx: &mut Context<Self>) -> Option<Range<usize>> {
        self.marked_range.as_ref().map(|range| self.range_to_utf16(range))
    }

    fn unmark_text(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.marked_range = None;
        window.notify_text_input_changed(&self.focus_handle);
        cx.notify();
    }

    fn replace_text_in_range(
        &mut self,
        range_utf16: Option<Range<usize>>,
        new_text: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let range = range_utf16
            .as_ref()
            .map(|range_utf16| self.range_from_utf16(range_utf16))
            .or(self.marked_range.clone())
            .unwrap_or(self.selected_range.clone());

        self.content = (self.content[0..range.start].to_owned() + new_text + &self.content[range.end..]).into();
        self.selected_range = range.start + new_text.len()..range.start + new_text.len();
        self.selection_reversed = false;
        self.marked_range.take();
        window.notify_text_input_changed(&self.focus_handle);
        cx.notify();
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        range_utf16: Option<Range<usize>>,
        new_text: &str,
        new_selected_range_utf16: Option<Range<usize>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let range = range_utf16
            .as_ref()
            .map(|range_utf16| self.range_from_utf16(range_utf16))
            .or(self.marked_range.clone())
            .unwrap_or(self.selected_range.clone());

        self.content = (self.content[0..range.start].to_owned() + new_text + &self.content[range.end..]).into();
        if !new_text.is_empty() {
            self.marked_range = Some(range.start..range.start + new_text.len());
        } else {
            self.marked_range = None;
        }
        let insertion_start_utf16 = self.offset_to_utf16(range.start);
        let inserted_length_utf16 = new_text.encode_utf16().count();
        self.selected_range = new_selected_range_utf16
            .map(|selected| {
                self.range_from_utf16(
                    &(insertion_start_utf16 + selected.start.min(inserted_length_utf16)
                        ..insertion_start_utf16 + selected.end.min(inserted_length_utf16)),
                )
            })
            .unwrap_or_else(|| range.start + new_text.len()..range.start + new_text.len());
        self.selection_reversed = false;

        window.notify_text_input_changed(&self.focus_handle);
        cx.notify();
    }

    fn bounds_for_range(
        &mut self,
        range_utf16: Range<usize>,
        bounds: Bounds<Pixels>,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        let last_layout = self.last_layout.as_ref()?;
        if last_layout.text != self.content {
            return None;
        }
        let range = self.range_from_utf16(&range_utf16);
        Some(Bounds::from_corners(
            point(bounds.left() + last_layout.x_for_index(range.start), bounds.top()),
            point(bounds.left() + last_layout.x_for_index(range.end), bounds.bottom()),
        ))
    }

    fn selection_bounds_for_range(
        &mut self,
        range_utf16: Range<usize>,
        bounds: Bounds<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<Bounds<Pixels>> {
        self.bounds_for_range(range_utf16, bounds, window, cx).into_iter().collect()
    }

    fn character_index_for_point(
        &mut self,
        point: Point<Pixels>,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<usize> {
        let line_point = self.last_bounds?.localize(&point)?;
        let last_layout = self.last_layout.as_ref()?;
        if last_layout.text != self.content {
            return None;
        }
        let utf8_index = last_layout.closest_index_for_x(line_point.x);
        Some(self.offset_to_utf16(utf8_index))
    }
}

struct TextElement {
    input: Entity<TextInput>,
}

struct PrepaintState {
    line: Option<ShapedLine>,
    cursor: Option<PaintQuad>,
    selection: Option<PaintQuad>,
}

impl Element for TextElement {
    type RequestLayoutState = ();
    type PrepaintState = PrepaintState;

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static core::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&gpui::InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, Self::RequestLayoutState) {
        let mut style = Style::default();
        style.size.width = gpui::relative(1.).into();
        style.size.height = window.line_height().into();
        (window.request_layout(style, [], cx), ())
    }

    fn prepaint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&gpui::InspectorElementId>,
        bounds: Bounds<Pixels>,
        _request_layout: &mut Self::RequestLayoutState,
        window: &mut Window,
        cx: &mut App,
    ) -> Self::PrepaintState {
        let input = self.input.read(cx);
        let content = input.content.clone();
        let selected_range = input.selected_range.clone();
        let cursor = input.cursor_offset();
        let style = window.text_style();

        let (display_text, text_color) = if content.is_empty() {
            (input.placeholder.clone(), input.placeholder_color)
        } else {
            (content, input.text_color)
        };

        let run = TextRun {
            len: display_text.len(),
            font: style.font(),
            color: text_color,
            background_color: None,
            underline: None,
            strikethrough: None,
        };
        let runs = if let Some(marked_range) = input.marked_range.as_ref() {
            vec![
                TextRun { len: marked_range.start, ..run.clone() },
                TextRun {
                    len: marked_range.end - marked_range.start,
                    underline: Some(UnderlineStyle { color: Some(run.color), thickness: px(1.0), wavy: false }),
                    ..run.clone()
                },
                TextRun { len: display_text.len() - marked_range.end, ..run },
            ]
            .into_iter()
            .filter(|run| run.len > 0)
            .collect()
        } else {
            vec![run]
        };

        let font_size = style.font_size.to_pixels(window.rem_size());
        let line = window.text_system().shape_line(display_text, font_size, &runs, None);

        let cursor_pos = line.x_for_index(cursor);
        let input = self.input.read(cx);
        let (selection, cursor_quad) = if selected_range.is_empty() {
            (
                None,
                Some(fill(
                    Bounds::new(
                        point(bounds.left() + cursor_pos, bounds.top()),
                        size(px(2.), bounds.bottom() - bounds.top()),
                    ),
                    input.cursor_color,
                )),
            )
        } else {
            (
                Some(fill(
                    Bounds::from_corners(
                        point(bounds.left() + line.x_for_index(selected_range.start), bounds.top()),
                        point(bounds.left() + line.x_for_index(selected_range.end), bounds.bottom()),
                    ),
                    input.accent_color.opacity(0.35),
                )),
                None,
            )
        };
        PrepaintState { line: Some(line), cursor: cursor_quad, selection }
    }

    fn paint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&gpui::InspectorElementId>,
        bounds: Bounds<Pixels>,
        _request_layout: &mut Self::RequestLayoutState,
        prepaint: &mut Self::PrepaintState,
        window: &mut Window,
        cx: &mut App,
    ) {
        let focus_handle = self.input.read(cx).focus_handle.clone();
        window.handle_input(&focus_handle, gpui::ElementInputHandler::new(bounds, self.input.clone()), cx);
        if let Some(selection) = prepaint.selection.take() {
            window.paint_quad(selection)
        }
        let line = prepaint.line.take().unwrap();
        line.paint(bounds.origin, window.line_height(), gpui::TextAlign::Left, None, window, cx).unwrap();

        if focus_handle.is_focused(window)
            && let Some(cursor) = prepaint.cursor.take()
        {
            window.paint_quad(cursor);
        }

        self.input.update(cx, |input, _cx| {
            input.last_layout = Some(line);
            input.last_bounds = Some(bounds);
        });
    }
}

impl Render for TextInput {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let focused = self.focus_handle.is_focused(window);
        div()
            .flex()
            .key_context("TextInput")
            .track_focus(&self.focus_handle(cx))
            .cursor(CursorStyle::IBeam)
            .on_action(cx.listener(Self::backspace))
            .on_action(cx.listener(Self::delete))
            .on_action(cx.listener(Self::left))
            .on_action(cx.listener(Self::right))
            .on_action(cx.listener(Self::select_left))
            .on_action(cx.listener(Self::select_right))
            .on_action(cx.listener(Self::select_all))
            .on_action(cx.listener(Self::home))
            .on_action(cx.listener(Self::end))
            .on_action(cx.listener(Self::paste))
            .on_action(cx.listener(Self::cut))
            .on_action(cx.listener(Self::copy))
            .on_mouse_down(MouseButton::Left, cx.listener(Self::on_mouse_down))
            .on_mouse_up(MouseButton::Left, cx.listener(Self::on_mouse_up))
            .on_mouse_up_out(MouseButton::Left, cx.listener(Self::on_mouse_up))
            .on_mouse_move(cx.listener(Self::on_mouse_move))
            .h(px(30.))
            .w_full()
            .px_2()
            .items_center()
            .rounded_md()
            .border_1()
            .border_color(if focused { self.accent_color } else { self.border_color })
            .bg(self.bg_color)
            .line_height(px(20.))
            .text_size(px(14.))
            .child(div().w_full().child(TextElement { input: cx.entity() }))
    }
}

impl Focusable for TextInput {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

// ---------------------------------------------------------------------------
// Экран пилота: шапка 56, контент 28/22, строка 44, статус 38 (STYLE.md)
// ---------------------------------------------------------------------------

struct Pilot {
    items: Vec<Item>,
    search: Entity<TextInput>,
    theme: Theme,
    lang: Lang,
    frames: u64,
    first_frame_reported: bool,
    background_at: Option<Instant>,
    background_task: Option<Task<()>>,
    started: Instant,
    scroll_handle: UniformListScrollHandle,
}

impl Pilot {
    fn new(cx: &mut Context<Self>, search: Entity<TextInput>, started: Instant) -> Self {
        let mut pilot = Pilot {
            items: demo_items(),
            search,
            theme: Theme::Dark,
            lang: Lang::Ru,
            frames: 0,
            first_frame_reported: false,
            background_at: None,
            background_task: None,
            started,
            scroll_handle: UniformListScrollHandle::new(),
        };
        // Фон: фоновый исполнитель, один `notify` через ~4 с. Периодических пробуждений нет.
        pilot.background_task = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(Duration::from_secs(4)).await;
            let _ = this.update(cx, |view, cx| {
                view.background_at = Some(Instant::now());
                cx.notify();
            });
        }));
        pilot
    }

    fn apply(&mut self, cx: &mut Context<Self>) {
        let p = Palette::of(self.theme);
        let placeholder = t(self.lang, "search_placeholder").to_string();
        self.search.update(cx, |input, _cx| input.apply_style(&p, &placeholder));
        cx.notify();
    }

    fn set_theme(&mut self, theme: Theme, cx: &mut Context<Self>) {
        self.theme = theme;
        self.apply(cx);
    }

    fn set_lang(&mut self, lang: Lang, cx: &mut Context<Self>) {
        self.lang = lang;
        self.apply(cx);
    }
}

/// Сегмент переключателя: выбранный залит акцентом (STYLE.md §2.2), высота 30.
fn segment(id: &'static str, label: &str, selected: bool, p: &Palette) -> gpui::Stateful<gpui::Div> {
    div()
        .id(id)
        .h(px(30.))
        .px_3()
        .flex()
        .items_center()
        .rounded_md()
        .cursor_pointer()
        .bg(if selected { col(p.accent) } else { col(p.raised) })
        .text_color(if selected { col(p.on_accent) } else { col(p.text) })
        .text_size(px(14.))
        .child(label.to_string())
}

impl Render for Pilot {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.frames += 1;
        report_first_frame("gpui", self.started, &mut self.first_frame_reported);

        let p = Palette::of(self.theme);
        let lang = self.lang;
        let query = self.search.read(cx).content.to_string();
        let found_count = filter_indices(&self.items, &query).len();

        let header = div()
            .h(px(56.))
            .w_full()
            .px_4()
            .flex()
            .flex_row()
            .items_center()
            .justify_between()
            .bg(col(p.surface))
            .border_b_1()
            .border_color(col(p.border))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap_3()
                    .child(div().text_size(px(17.)).text_color(col(p.text)).child(t(lang, "title").to_string()))
                    .child(div().text_size(px(13.)).text_color(col(p.weak)).child("GPUI 0.3.0")),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap_2()
                    .child(div().text_size(px(13.)).text_color(col(p.weak)).child(t(lang, "theme").to_string()))
                    .child(
                        segment("theme-light", t(lang, "light"), self.theme == Theme::Light, &p)
                            .on_click(cx.listener(|this, _ev, _w, cx| this.set_theme(Theme::Light, cx))),
                    )
                    .child(
                        segment("theme-dark", t(lang, "dark"), self.theme == Theme::Dark, &p)
                            .on_click(cx.listener(|this, _ev, _w, cx| this.set_theme(Theme::Dark, cx))),
                    )
                    .child(div().text_size(px(13.)).text_color(col(p.weak)).child(t(lang, "language").to_string()))
                    .child(
                        segment("lang-ru", "RU", lang == Lang::Ru, &p)
                            .on_click(cx.listener(|this, _ev, _w, cx| this.set_lang(Lang::Ru, cx))),
                    )
                    .child(
                        segment("lang-en", "EN", lang == Lang::En, &p)
                            .on_click(cx.listener(|this, _ev, _w, cx| this.set_lang(Lang::En, cx))),
                    ),
            );

        let list = uniform_list(
            "items",
            found_count,
            cx.processor(|this, range: std::ops::Range<usize>, _window, app| {
                let p = Palette::of(this.theme);
                let lang = this.lang;
                let query = this.search.read(app).content.to_string();
                let found = filter_indices(&this.items, &query);
                range
                    .map(|row| {
                        let item = &this.items[found[row]];
                        div()
                            .id(row)
                            .h(px(44.))
                            .w_full()
                            .px_2()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap_3()
                            .border_b_1()
                            .border_color(col(p.border))
                            .child(div().text_size(px(14.)).text_color(col(p.text)).child(item.name.clone()))
                            .child(
                                div()
                                    .text_size(px(13.))
                                    .text_color(col(p.weak))
                                    .child(item.category.label(lang).to_string()),
                            )
                            .child(
                                div()
                                    .font_family("Cascadia Mono")
                                    .text_size(px(12.5))
                                    .text_color(col(p.weak))
                                    .child(item.version.clone()),
                            )
                            .child(
                                div()
                                    .ml_auto()
                                    .text_size(px(13.))
                                    .text_color(col(item.state.color(&p)))
                                    .child(item.state.label(lang).to_string()),
                            )
                    })
                    .collect::<Vec<_>>()
            }),
        )
        .track_scroll(&self.scroll_handle.clone())
        .size_full();

        let content = div()
            .flex_1()
            .min_h(px(0.))
            .w_full()
            .px(px(28.))
            .py(px(22.))
            .flex()
            .flex_col()
            .gap_2()
            .bg(col(p.bg))
            .child(self.search.clone())
            .child(div().text_size(px(14.)).text_color(col(p.text)).child(format!(
                "{}: {}",
                t(lang, "found"),
                found_count
            )))
            .child(div().flex_1().min_h(px(0.)).child(list));

        let bg_text = match self.background_at {
            Some(at) => {
                format!("{} (+{:.1} с)", t(lang, "background_event"), at.duration_since(self.started).as_secs_f64())
            }
            None => t(lang, "background_waiting").to_string(),
        };
        let status = div()
            .h(px(38.))
            .w_full()
            .px_4()
            .flex()
            .flex_row()
            .items_center()
            .justify_between()
            .bg(col(p.surface))
            .border_t_1()
            .border_color(col(p.border))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap_3()
                    .child(div().text_size(px(13.)).text_color(col(p.weak)).child(format!(
                        "{}: {}",
                        t(lang, "frames"),
                        self.frames
                    )))
                    .child(div().text_size(px(13.)).text_color(col(p.accent_text)).child(bg_text)),
            )
            .child(div().text_size(px(13.)).text_color(col(p.faint)).child(t(lang, "idle_hint").to_string()));

        div().flex().flex_col().size_full().bg(col(p.bg)).text_size(px(14.)).child(header).child(content).child(status)
    }
}

fn main() {
    let started = Instant::now();
    application().run(move |cx: &mut App| {
        cx.bind_keys([
            KeyBinding::new("backspace", Backspace, None),
            KeyBinding::new("delete", Delete, None),
            KeyBinding::new("left", Left, None),
            KeyBinding::new("right", Right, None),
            KeyBinding::new("shift-left", SelectLeft, None),
            KeyBinding::new("shift-right", SelectRight, None),
            KeyBinding::new("ctrl-a", SelectAll, None),
            KeyBinding::new("ctrl-v", Paste, None),
            KeyBinding::new("ctrl-c", Copy, None),
            KeyBinding::new("ctrl-x", Cut, None),
            KeyBinding::new("home", Home, None),
            KeyBinding::new("end", End, None),
        ]);

        let bounds = Bounds::centered(None, size(px(1100.), px(700.)), cx);
        cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                titlebar: Some(TitlebarOptions {
                    title: Some("GPUI Pilot — GPUI 0.3.0".into()),
                    appears_transparent: false,
                    traffic_light_position: None,
                }),
                window_min_size: Some(size(px(900.), px(560.))),
                ..Default::default()
            },
            move |window, cx| {
                let search = cx.new(TextInput::new);
                window.focus(&search.focus_handle(cx), cx);
                cx.new(|cx| Pilot::new(cx, search, started))
            },
        )
        .detach_and_log_err(cx);
        cx.activate(true);
    });
}
