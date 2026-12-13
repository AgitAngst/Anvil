//! Стенд eframe 0.36.2: тот же сценарий, что у GPUI-версии (см. `pilot-shared` и `docs/GPUI.md`).
//!
//! В простое кадры не запрашиваются: поток фона спит 4 с и один раз зовёт `request_repaint`.

use std::sync::mpsc::{Receiver, channel};
use std::time::{Duration, Instant};

use eframe::egui::{self, Color32, RichText};
use pilot_shared::{Item, Lang, Palette, Theme, demo_items, filter_indices, report_first_frame, t};

struct Pilot {
    items: Vec<Item>,
    query: String,
    theme: Theme,
    lang: Lang,
    frames: u64,
    first_frame_reported: bool,
    background_at: Option<Instant>,
    background_rx: Receiver<()>,
    started: Instant,
}

fn rgb(hex: u32) -> Color32 {
    Color32::from_rgb((hex >> 16) as u8, (hex >> 8) as u8, hex as u8)
}

fn visuals(theme: Theme, p: &Palette) -> egui::Visuals {
    let mut v = if theme.is_dark() { egui::Visuals::dark() } else { egui::Visuals::light() };
    v.panel_fill = rgb(p.bg);
    v.window_fill = rgb(p.card);
    v.override_text_color = Some(rgb(p.text));
    v.hyperlink_color = rgb(p.accent_text);
    v.selection.bg_fill = rgb(p.accent);
    v.selection.stroke.color = rgb(p.accent);
    v.widgets.noninteractive.bg_fill = rgb(p.surface);
    v.widgets.noninteractive.fg_stroke.color = rgb(p.text);
    v.widgets.inactive.bg_fill = rgb(p.raised);
    v.widgets.inactive.weak_bg_fill = rgb(p.raised);
    v.widgets.inactive.fg_stroke.color = rgb(p.text);
    v.widgets.hovered.bg_fill = rgb(p.hover);
    v.widgets.hovered.fg_stroke.color = rgb(p.text);
    v.widgets.active.bg_fill = rgb(p.raised);
    v.widgets.active.fg_stroke.color = rgb(p.text);
    v.widgets.open.bg_fill = rgb(p.hover);
    v.widgets.open.fg_stroke.color = rgb(p.text);
    v
}

impl Pilot {
    fn new(cc: &eframe::CreationContext<'_>, started: Instant) -> Self {
        let ctx = cc.egui_ctx.clone();
        let (tx, background_rx) = channel::<()>();
        // Фоновое событие: отдельный поток спит и один раз будит UI.
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_secs(4));
            let _ = tx.send(());
            ctx.request_repaint();
        });
        Pilot {
            items: demo_items(),
            query: String::new(),
            theme: Theme::Dark,
            lang: Lang::Ru,
            frames: 0,
            first_frame_reported: false,
            background_at: None,
            background_rx,
            started,
        }
    }
}

impl eframe::App for Pilot {
    /// Логика зовётся каждый кадр; в простое кадров нет, поэтому канал здесь только разбираем.
    /// Никаких `request_repaint_after` по таймеру: просыпаемся лишь от `request_repaint` фона или ввода.
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        while self.background_rx.try_recv().is_ok() {
            if self.background_at.is_none() {
                self.background_at = Some(Instant::now());
            }
        }
        let p = Palette::of(self.theme);
        ctx.set_visuals(visuals(self.theme, &p));
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.frames += 1;
        report_first_frame("eframe", self.started, &mut self.first_frame_reported);
        let p = Palette::of(self.theme);
        let lang = self.lang;
        let found = filter_indices(&self.items, &self.query);

        egui::Panel::top("pilot-top")
            .exact_size(56.0)
            .frame(egui::Frame::new().fill(rgb(p.surface)).inner_margin(egui::Margin::symmetric(16, 8)))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(t(lang, "title")).size(17.0).color(rgb(p.text)).strong());
                    ui.label(RichText::new("eframe 0.36.2").size(13.0).color(rgb(p.weak)));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        // Язык RU/EN.
                        for (value, key) in [(Lang::Ru, "language"), (Lang::En, "language")] {
                            if ui.selectable_label(self.lang == value, value.label()).clicked() {
                                self.lang = value;
                            }
                            let _ = key;
                        }
                        ui.label(RichText::new(t(lang, "language")).size(13.0).color(rgb(p.weak)));
                        ui.separator();
                        for value in [Theme::Light, Theme::Dark] {
                            let label = t(lang, if value.is_dark() { "dark" } else { "light" });
                            if ui.selectable_label(self.theme == value, label).clicked() {
                                self.theme = value;
                            }
                        }
                        ui.label(RichText::new(t(lang, "theme")).size(13.0).color(rgb(p.weak)));
                    });
                });
            });

        egui::Panel::bottom("pilot-status")
            .exact_size(38.0)
            .frame(egui::Frame::new().fill(rgb(p.surface)).inner_margin(egui::Margin::symmetric(16, 6)))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(format!("{}: {}", t(lang, "frames"), self.frames)).size(13.0).color(rgb(p.weak)),
                    );
                    ui.separator();
                    let bg_text = match self.background_at {
                        Some(at) => format!(
                            "{} (+{:.1} с)",
                            t(lang, "background_event"),
                            at.duration_since(self.started).as_secs_f64()
                        ),
                        None => t(lang, "background_waiting").to_string(),
                    };
                    ui.label(RichText::new(bg_text).size(13.0).color(rgb(p.accent_text)));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(RichText::new(t(lang, "idle_hint")).size(13.0).color(rgb(p.faint)));
                    });
                });
            });

        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(rgb(p.bg)).inner_margin(egui::Margin::symmetric(28, 22)))
            .show(ui, |ui| {
                ui.add(
                    egui::TextEdit::singleline(&mut self.query)
                        .hint_text(t(lang, "search_placeholder"))
                        .desired_width(f32::INFINITY)
                        .font(egui::TextStyle::Body),
                );
                ui.add_space(8.0);
                ui.label(
                    RichText::new(format!("{}: {}", t(lang, "found"), found.len()))
                        .size(14.0)
                        .color(rgb(p.text))
                        .strong(),
                );
                ui.add_space(6.0);

                // Виртуализированный список: строки вне экрана не рисуются.
                egui::ScrollArea::vertical().auto_shrink([false, false]).show_rows(
                    ui,
                    44.0,
                    found.len(),
                    |ui, row_range| {
                        for row in row_range {
                            let item = &self.items[found[row]];
                            ui.horizontal(|ui| {
                                ui.label(RichText::new(&item.name).size(14.0).color(rgb(p.text)));
                                ui.label(RichText::new(item.category.label(lang)).size(13.0).color(rgb(p.weak)));
                                ui.label(RichText::new(&item.version).size(12.5).monospace().color(rgb(p.weak)));
                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                    ui.label(
                                        RichText::new(item.state.label(lang))
                                            .size(13.0)
                                            .color(rgb(item.state.color(&p))),
                                    );
                                });
                            });
                            ui.separator();
                        }
                    },
                );
            });
    }
}

fn main() -> eframe::Result<()> {
    let started = Instant::now();
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("eframe Pilot — eframe 0.36.2")
            .with_inner_size([1100.0, 700.0])
            .with_min_inner_size([900.0, 560.0]),
        centered: true,
        ..Default::default()
    };
    eframe::run_native("eframe Pilot", options, Box::new(move |cc| Ok(Box::new(Pilot::new(cc, started)))))
}
