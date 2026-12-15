//! Живой стенд оконных возможностей набора (`anvil_gpui::window`): маленькое
//! окно поверх всех, без кнопки в панели задач, со стартовой позицией и
//! размером, потолком, масштабом 100/125/150 % и ростом высоты под
//! содержимое при фиксированной ширине.
//!
//! Старт: `WindowConfig` с `bounds` 140,90 420×300, минимумом 320×180,
//! максимумом 560×520 (при 100 %), `always_on_top`, `skip_taskbar`,
//! `resizable=false` и заданным фоном корня. Кнопки в самом окне на ходу
//! показывают: «Добавить/убрать строку» — высота растёт measure через
//! `on_children_prepainted` + `resize_to_fit_height`; «100%/125%/150%» —
//! `apply_zoom` (окно и размеры парно); «Поверх всех окон» и
//! «Без кнопки в панели задач» — рантайм-переключатели Win32-помощника;
//! «Сдвинуть окно» — `set_window_bounds` в рантайме (туда-обратно).
//! Значок окна: `--icon <path-to-ico>`.

use std::cell::Cell;
use std::rc::Rc;

use anvil_gpui::a11y::tab_stop_handle;
use anvil_gpui::bootstrap::{KitSettings, WindowConfig, run_with};
use anvil_gpui::gpui::prelude::*;
use anvil_gpui::gpui::{Context, FocusHandle, Window, div, point, px, size};
use anvil_gpui::palette::Palette;
use anvil_gpui::window::{
    Zoom, apply_zoom, resize_to_fit_height, set_always_on_top, set_skip_taskbar, set_window_bounds,
};
use anvil_gpui::{Button, Lang};

/// Базовый размер окна при 100 % (ширина фиксирована, высоту ведёт содержимое).
const BASE_W: f32 = 420.0;
const BASE_H: f32 = 300.0;
/// Границы окна при 100 %: минимум и максимум из конфига стенда.
const MIN_W: f32 = 320.0;
const MIN_H: f32 = 180.0;
const MAX_W: f32 = 560.0;
const MAX_H: f32 = 520.0;

fn col(color: anvil_gpui::gpui::Rgba) -> anvil_gpui::gpui::Hsla {
    color.into()
}

struct WindowStandView {
    rows: u32,
    on_top: bool,
    skip_taskbar: bool,
    /// Измеренная высота содержимого (GPUI prepaint), px при текущем zoom.
    measured_h: Rc<Cell<f32>>,
    focus_add: FocusHandle,
    focus_sub: FocusHandle,
    focus_z100: FocusHandle,
    focus_z125: FocusHandle,
    focus_z150: FocusHandle,
    focus_top: FocusHandle,
    focus_taskbar: FocusHandle,
    focus_move: FocusHandle,
    /// Исходная логическая позиция окна (первый замер для кнопки сдвига).
    start_origin: Option<anvil_gpui::gpui::Point<anvil_gpui::gpui::Pixels>>,
    moved: bool,
}

impl WindowStandView {
    fn with(cx: &mut Context<Self>) -> Self {
        WindowStandView {
            rows: 2,
            on_top: true,
            skip_taskbar: true,
            measured_h: Rc::new(Cell::new(0.0)),
            focus_add: tab_stop_handle(cx),
            focus_sub: tab_stop_handle(cx),
            focus_z100: tab_stop_handle(cx),
            focus_z125: tab_stop_handle(cx),
            focus_z150: tab_stop_handle(cx),
            focus_top: tab_stop_handle(cx),
            focus_taskbar: tab_stop_handle(cx),
            focus_move: tab_stop_handle(cx),
            start_origin: None,
            moved: false,
        }
    }

    fn add_row(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        self.rows = (self.rows + 1).min(7);
        cx.notify();
    }

    fn sub_row(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        self.rows = self.rows.saturating_sub(1).max(1);
        cx.notify();
    }

    fn set_zoom(&mut self, zoom: Zoom, window: &mut Window, cx: &mut Context<Self>) {
        let old = KitSettings::of(cx).zoom;
        if old == zoom {
            return;
        }
        // Базовую высоту берём из нынешней фактической, делённой на старый zoom:
        // подогнанная содержимым высота не сбрасывается кнопкой масштаба.
        let base_h = f32::from(window.viewport_size().height) / old.factor();
        KitSettings::update(cx, |settings| settings.zoom = zoom);
        apply_zoom(window, zoom, size(BASE_W, base_h), size(MIN_W, MIN_H), Some(size(MAX_W, MAX_H)));
        cx.notify();
    }

    fn toggle_top(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match set_always_on_top(window, !self.on_top) {
            Ok(()) => self.on_top = !self.on_top,
            Err(error) => eprintln!("window stand: always on top not applied: {error}"),
        }
        cx.notify();
    }

    fn toggle_taskbar(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match set_skip_taskbar(window, !self.skip_taskbar) {
            Ok(()) => self.skip_taskbar = !self.skip_taskbar,
            Err(error) => eprintln!("window stand: taskbar not applied: {error}"),
        }
        cx.notify();
    }

    /// Рантайм-перемещение: туда (+80,+50 логических px от старта) и обратно
    /// через `set_window_bounds` (размер — текущий клиентский).
    fn toggle_move(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let current = window.bounds().origin;
        let start = *self.start_origin.get_or_insert(current);
        let target = if self.moved { start } else { point(start.x + px(80.0), start.y + px(50.0)) };
        let bounds = anvil_gpui::gpui::Bounds::new(target, window.viewport_size());
        match set_window_bounds(window, bounds) {
            Ok(()) => self.moved = !self.moved,
            Err(error) => eprintln!("window stand: move not applied: {error}"),
        }
        cx.notify();
    }
}

impl Render for WindowStandView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let settings = KitSettings::of(cx);
        let zoom = settings.zoom;
        let palette: Palette = settings.palette(window);

        // Рост высоты по содержимому: высота из прошлого prepaint известна,
        // ширина фиксирована. До первого замера окно не трогаем.
        let measured = self.measured_h.get();
        if measured > 0.0 {
            resize_to_fit_height(window, px(measured), zoom.scaled(MIN_H), Some(zoom.scaled(MAX_H)));
        }

        let measured_cell = self.measured_h.clone();
        let content = div()
            .flex()
            .flex_col()
            .gap(zoom.scaled(10.0))
            .p(zoom.scaled(16.0))
            .bg(col(palette.surface))
            .text_size(zoom.scaled(14.0))
            .text_color(col(palette.text))
            .child(div().text_size(zoom.scaled(17.0)).child("Стенд окна"))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .flex_wrap()
                    .gap(zoom.scaled(8.0))
                    .child(
                        Button::secondary(palette, "row-add", "Добавить строку")
                            .focus(self.focus_add.clone())
                            .on_click(cx, |this, window, cx| this.add_row(window, cx)),
                    )
                    .child(
                        Button::secondary(palette, "row-sub", "Убрать строку")
                            .focus(self.focus_sub.clone())
                            .on_click(cx, |this, window, cx| this.sub_row(window, cx)),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .flex_wrap()
                    .gap(zoom.scaled(8.0))
                    .child(
                        zoom_button(palette, "zoom-100", "100%", zoom == Zoom::P100, self.focus_z100.clone())
                            .on_click(cx, move |this, window, cx| this.set_zoom(Zoom::P100, window, cx)),
                    )
                    .child(
                        zoom_button(palette, "zoom-125", "125%", zoom == Zoom::P125, self.focus_z125.clone())
                            .on_click(cx, move |this, window, cx| this.set_zoom(Zoom::P125, window, cx)),
                    )
                    .child(
                        zoom_button(palette, "zoom-150", "150%", zoom == Zoom::P150, self.focus_z150.clone())
                            .on_click(cx, move |this, window, cx| this.set_zoom(Zoom::P150, window, cx)),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .flex_wrap()
                    .gap(zoom.scaled(8.0))
                    .child(
                        toggle_button(palette, "top-toggle", "Поверх всех окон", self.on_top, self.focus_top.clone())
                            .on_click(cx, |this, window, cx| this.toggle_top(window, cx)),
                    )
                    .child(
                        toggle_button(
                            palette,
                            "taskbar-toggle",
                            "Без кнопки в панели задач",
                            self.skip_taskbar,
                            self.focus_taskbar.clone(),
                        )
                        .on_click(cx, |this, window, cx| this.toggle_taskbar(window, cx)),
                    )
                    .child(
                        Button::secondary(palette, "move-toggle", "Сдвинуть окно")
                            .focus(self.focus_move.clone())
                            .on_click(cx, |this, window, cx| this.toggle_move(window, cx)),
                    ),
            )
            .child(div().flex().flex_col().gap(zoom.scaled(6.0)).children((1..=self.rows).map(|index| {
                div()
                    .h(zoom.scaled(36.0))
                    .w_full()
                    .px(zoom.scaled(10.0))
                    .flex()
                    .items_center()
                    .rounded_md()
                    .bg(col(palette.raised))
                    .child(format!("Строка {index}"))
            })))
            .child(div().text_size(zoom.scaled(12.0)).child(format!(
                "Строк: {} · Масштаб: {}% · Содержимое: {} px",
                self.rows,
                zoom.percent(),
                measured.round() as i32
            )));

        // Обёртка только ради замера: on_children_prepainted отдаёт bounds
        // ребёнка (содержимого) после layout, до paint.
        div()
            .flex()
            .flex_col()
            .m(zoom.scaled(6.0))
            .on_children_prepainted(move |bounds, _window, _cx| {
                if let Some(first) = bounds.first() {
                    measured_cell.set(f32::from(first.size.height));
                }
            })
            .child(content)
    }
}

fn zoom_button(palette: Palette, id: &'static str, name: &'static str, selected: bool, focus: FocusHandle) -> Button {
    let button = if selected { Button::primary(palette, id, name) } else { Button::secondary(palette, id, name) };
    button.focus(focus)
}

fn toggle_button(palette: Palette, id: &'static str, name: &'static str, on: bool, focus: FocusHandle) -> Button {
    let button = if on { Button::primary(palette, id, name) } else { Button::secondary(palette, id, name) };
    button.focus(focus)
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let icon_path = args.windows(2).find(|pair| pair[0] == "--icon").map(|pair| std::path::PathBuf::from(&pair[1]));

    let config = WindowConfig {
        title: "Стенд окна".into(),
        width: BASE_W,
        height: BASE_H,
        min_width: MIN_W,
        min_height: MIN_H,
        max_width: Some(MAX_W),
        max_height: Some(MAX_H),
        bounds: Some(anvil_gpui::gpui::Bounds::new(point(px(140.0), px(90.0)), size(px(BASE_W), px(BASE_H)))),
        always_on_top: true,
        skip_taskbar: true,
        icon_path,
        resizable: false,
        client_chrome: false,
        // Фиолетовый ClearColor корня: виден рамкой в 6 px вокруг содержимого.
        background: Some(anvil_gpui::gpui::Rgba { r: 0.35, g: 0.2, b: 0.65, a: 1.0 }),
        zoom: Zoom::P100,
    };
    let settings = KitSettings { language: Lang::Ru, ..KitSettings::default() };
    run_with(config, settings, |_settings, _window, cx| cx.new(WindowStandView::with));
}
