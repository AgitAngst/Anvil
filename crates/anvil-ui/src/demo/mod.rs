//! Витрина набора: макет командного центра, все элементы, Пульт и вкладка «Движение».
//!
//! Включается feature `demo`. Отдельное окно — пример `cargo run -p anvil-ui --example gallery --features demo`;
//! внутри программы — `Demo::ui` в своём окне (так делает Anvil: «Демо оформления»). Тема, язык и акцент витрины
//! живут в контексте egui, поэтому программа, закрывая демо, возвращает свои.

use std::time::Instant;

mod motion_page;

use crate::chrome::{self, AboutAction, AppInfo};
use crate::widgets::{self as w, ChainNode, Slider, Toasts};
use crate::{Accent, CommonSettings, Icon, Kind, Lang, Palette, ThemeChoice, Tone, semibold};
use crate::{controls_ext, dialogs_ext, fields_ext, hints_ext, rows_ext, surfaces_ext};
use eframe::egui::{self, FontId, Popup, RichText, Sense, Stroke, Ui, Vec2};

const INFO: AppInfo = AppInfo {
    name: "Anvil",
    icon: Icon::Hammer,
    version: env!("CARGO_PKG_VERSION"),
    tagline: "Командный центр Rust-программ",
    repository: env!("CARGO_PKG_REPOSITORY"),
};

#[derive(Clone, Copy, PartialEq)]
pub enum Open {
    Release,
    Settings,
    About,
}

#[derive(Clone, Copy, PartialEq)]
pub enum Page {
    Center,
    Elements,
    Deck,
    Motion,
}

struct Project {
    name: &'static str,
    about: &'static str,
    path: &'static str,
    tone: Tone,
    trailing: Option<(&'static str, Tone)>,
    version: &'static str,
    ahead: &'static str,
    ci: (&'static str, Tone),
    dirty: Option<&'static str>,
    binaries: &'static [(&'static str, bool)],
}

/// Знаки вымышленной программы Lantern: в таблице семьи её нет, поэтому собраны прямо в витрине.
const LANTERN_DESKTOP: crate::Mark = crate::Mark { accent: Some(Accent::AMBER), icon: Icon::File };
const LANTERN_SERVER: crate::Mark = crate::Mark { accent: Some(Accent::AMBER), icon: Icon::Broadcast };

const PROJECTS: [Project; 4] = [
    Project {
        name: "Lantern",
        about: "Заметки с поиском и синхронизацией",
        path: r"P:\lantern",
        tone: Tone::Success,
        trailing: Some(("0.3.1", Tone::Accent)),
        version: "v0.3.0",
        ahead: "+4 коммита",
        ci: ("CI пройден", Tone::Success),
        dirty: None,
        binaries: &[("lantern-desktop", true), ("lantern-server", false), ("lantern-admin", false)],
    },
    Project {
        name: "Tetrachrome",
        about: "Упаковщик каналов текстур",
        path: r"D:\dev_personal\Tetrachrome",
        tone: Tone::Warning,
        trailing: Some(("3 файла", Tone::Warning)),
        version: "v0.1.0",
        ahead: "+1 коммит",
        ci: ("без CI", Tone::Neutral),
        dirty: Some("3 изменённых файла"),
        binaries: &[("tetrachrome", false)],
    },
    Project {
        name: "FFMincer",
        about: "Конвертер аудио и видео поверх ffmpeg",
        path: r"D:\dev_personal\FFMincer",
        tone: Tone::Neutral,
        trailing: Some(("↓2", Tone::Neutral)),
        version: "v0.1.0",
        ahead: "отстаёт на 2",
        ci: ("без CI", Tone::Neutral),
        dirty: None,
        binaries: &[("ffmincer", false)],
    },
    Project {
        name: "Anvil",
        about: "Командный центр и общий набор",
        path: r"D:\dev_personal\Anvil",
        tone: Tone::Danger,
        trailing: Some(("сборка", Tone::Danger)),
        version: "—",
        ahead: "нет тегов",
        ci: ("CI упал", Tone::Danger),
        dirty: Some("новый репозиторий"),
        binaries: &[("anvil", false)],
    },
];

pub struct Demo {
    settings: CommonSettings,
    accent: usize,
    page: Page,
    project: usize,
    detail_tab: usize,
    search: String,
    field: String,
    toasts: Toasts,
    confirm_open: bool,
    settings_open: bool,
    about_open: bool,
    banner_open: bool,
    notify: bool,
    invert: bool,
    srgb: bool,
    started: Instant,
    deck_row: usize,
    motion: motion_page::MotionDemo,
    /// Какое всплывающее открыть на «Элементах» (`--popup`): открывается один раз.
    pub popup: Option<String>,
    pick_theme: ThemeChoice,
    pick_lang: Lang,
    pick_check: u8,
    generator: usize,
    volume: f32,
    balance: f32,
    mic: f32,
    menu_theme: ThemeChoice,
    ext_tab: usize,
    ext_pill: usize,
    ext_text: String,
    ext_text_error: String,
    ext_dialog_text: String,
    ext_search: String,
    ext_switch: bool,
    ext_row: usize,
    ext_expanded: [bool; 3],
    ext_dialog_open: bool,
    ext_confirm_open: bool,
    ext_about_open: bool,
    ext_help_open: bool,
    ext_help_focus: usize,
    ext_help_scroll: bool,
}

impl Demo {
    pub fn new(
        settings: CommonSettings,
        accent: usize,
        page: Page,
        open: Option<Open>,
        reduced: bool,
        scroll: f32,
    ) -> Self {
        Self {
            settings,
            accent,
            page,
            project: 0,
            detail_tab: 0,
            search: String::new(),
            field: "lantern-desktop --profile test".into(),
            toasts: Toasts::default(),
            confirm_open: open == Some(Open::Release),
            settings_open: open == Some(Open::Settings),
            about_open: open == Some(Open::About),
            banner_open: true,
            notify: true,
            invert: false,
            srgb: true,
            started: Instant::now(),
            deck_row: 0,
            motion: motion_page::MotionDemo::new(reduced, scroll),
            popup: None,
            pick_theme: ThemeChoice::System,
            pick_lang: Lang::Ru,
            pick_check: 0,
            generator: 1,
            volume: 0.45,
            balance: -0.2,
            mic: 0.3,
            menu_theme: ThemeChoice::System,
            ext_tab: 0,
            ext_pill: 1,
            ext_text: "example".into(),
            ext_text_error: "bad name".into(),
            ext_dialog_text: String::new(),
            ext_search: String::new(),
            ext_switch: true,
            ext_row: 0,
            ext_expanded: [false, false, false],
            ext_dialog_open: false,
            ext_confirm_open: false,
            ext_about_open: false,
            ext_help_open: false,
            ext_help_focus: 0,
            ext_help_scroll: false,
        }
    }
}

impl Demo {
    /// Нарисовать витрину во всём окне. Часы движения (`motion::tick`) ведёт программа.
    pub fn ui(&mut self, ui: &mut Ui) {
        let p = Palette::of(ui);
        self.top_bar(ui);
        self.task_bar(ui);
        match self.page {
            Page::Center => {
                chrome::side_panel(ui, "projects", 248.0, |ui| self.sidebar(ui));
                chrome::content(ui, |ui| self.project_view(ui));
            }
            Page::Elements => chrome::content(ui, |ui| self.elements(ui)),
            Page::Deck => chrome::content(ui, |ui| self.deck(ui)),
            Page::Motion => chrome::content(ui, |ui| self.motion.show(ui)),
        }

        let ctx = ui.ctx().clone();
        let mut settings_open = self.settings_open;
        chrome::dialog(&ctx, "settings", crate::tr(&ctx, "Настройки"), 480.0, &mut settings_open, |ui| {
            if chrome::common_settings(ui, &mut self.settings) {
                // Здесь программа сохранила бы настройки на диск.
            }
            ui.add_space(10.0);
            w::section_label(ui, "Anvil");
            ui.add_space(2.0);
            w::switch(ui, &mut self.notify, "Уведомлять о конце долгих задач");
        });
        self.settings_open = settings_open;
        let status = Some("Установлена последняя версия");
        if chrome::about(&ctx, &mut self.about_open, &INFO, status) == Some(AboutAction::CheckUpdates) {
            self.toasts.push("Обновлений нет", Tone::Success);
        }
        if self.confirm_open {
            let body = |ui: &mut Ui| {
                w::note(ui, "Будет сделано по порядку:");
                ui.add_space(6.0);
                for step in [
                    "Cargo.toml: 0.3.0 → 0.3.1 (7 крейтов)",
                    "git commit -m \"Release v0.3.1\"",
                    "git tag v0.3.1",
                    "git push origin main v0.3.1",
                    "CI соберёт выпуск в lantern-releases",
                ] {
                    ui.horizontal(|ui| {
                        let (rect, _) = ui.allocate_exact_size(Vec2::splat(14.0), Sense::hover());
                        crate::icons::paint(ui.painter(), rect, Icon::ArrowRight, p.faint);
                        w::mono(ui, step, Some(p.text));
                    });
                }
                ui.add_space(8.0);
                w::banner(ui, Tone::Warning, "Push не отменить.", "Тег увидят все.", |_| {});
            };
            match w::confirm(&ctx, "release", "Выпустить Lantern v0.3.1?", body, "Выпустить", false) {
                Some(true) => {
                    self.confirm_open = false;
                    self.toasts.push("Выпуск v0.3.1 запущен — ждём CI", Tone::Accent);
                }
                Some(false) => self.confirm_open = false,
                None => {}
            }
        }
        self.extension_dialogs(&ctx);
        self.toasts.show(&ctx);
    }

    /// Цвет очистки окна под тему и акцент витрины.
    pub fn clear_color(&self, visuals: &egui::Visuals) -> [f32; 4] {
        chrome::clear_color(visuals, Accent::ALL[self.accent])
    }
}

impl Demo {
    fn top_bar(&mut self, ui: &mut Ui) {
        let p = Palette::of(ui);
        chrome::top_bar(ui, |ui| {
            chrome::brand(ui, INFO.icon, INFO.name);
            ui.add_space(14.0);
            let mut page = self.page;
            w::segmented(
                ui,
                &mut page,
                &[
                    (Page::Center, None, "Командный центр"),
                    (Page::Elements, None, "Элементы"),
                    (Page::Deck, None, "Пульт"),
                    (Page::Motion, None, "Движение"),
                ],
            );
            self.page = page;
            ui.add_space(14.0);
            w::search_field(ui, &mut self.search, "Найти проект или действие…", Some("Ctrl+K"), 340.0);

            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let ctx = ui.ctx().clone();
                let gear = w::icon_button(ui, Icon::Gear, crate::tr(&ctx, "Настройки"));
                w::menu(&gear, 230.0, |ui| {
                    if w::menu_item(ui, Some(Icon::Gear), crate::tr(&ctx, "Настройки"), Some("Ctrl+,")).clicked()
                    {
                        self.settings_open = true;
                    }
                    if w::menu_item(ui, Some(Icon::Info), crate::tr(&ctx, "О программе"), None).clicked() {
                        self.about_open = true;
                    }
                    w::menu_separator(ui);
                    if w::menu_item(ui, Some(Icon::Refresh), crate::tr(&ctx, "Проверить обновления"), None).clicked()
                    {
                        self.toasts.push("Обновлений нет", Tone::Success);
                    }
                });
                if w::icon_button(ui, Icon::Refresh, "Обновить состояние").clicked() {
                    self.toasts.push("Состояние обновлено", Tone::Success);
                }
                ui.add_space(6.0);
                let before = self.settings.theme;
                w::segmented(
                    ui,
                    &mut self.settings.theme,
                    &[
                        (ThemeChoice::Dark, Some(Icon::Moon), ""),
                        (ThemeChoice::Light, Some(Icon::Sun), ""),
                        (ThemeChoice::System, Some(Icon::Monitor), ""),
                    ],
                );
                if self.settings.theme != before {
                    crate::choose(ui.ctx(), self.settings.theme);
                }
                ui.add_space(10.0);
                // Акценты справа налево, чтобы шли в порядке ALL слева направо.
                for (i, accent) in Accent::ALL.iter().enumerate().rev() {
                    let (rect, r) = ui.allocate_exact_size(Vec2::splat(22.0), Sense::click());
                    let fill = accent.swatch(p.dark).fill;
                    ui.painter().circle_filled(rect.center(), 8.0, fill);
                    if i == self.accent {
                        ui.painter().circle_stroke(rect.center(), 10.5, Stroke::new(1.5, p.text));
                    }
                    if r.on_hover_text(accent.name).on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                        self.accent = i;
                        crate::set_accent(ui.ctx(), *accent);
                    }
                }
                ui.add_space(2.0);
                w::note(ui, "Акцент");
            });
        });
    }

    /// Элементы Пульта: строки во всех состояниях, знаки, чипы, цепочка, клавиши.
    fn deck(&mut self, ui: &mut Ui) {
        let p = Palette::of(ui);
        ui.label(RichText::new("Пульт").font(semibold(24.0)).color(p.text));
        w::note(ui, "Строки, знаки и чипы лаунчера. Цвет — чья программа, значок — что она делает.");
        ui.add_space(18.0);

        w::section_label(ui, "Строки · 44");
        ui.add_space(8.0);
        // (знак, имя, подпись, бейдж, источник, моно источника, состояние, работает ли)
        type Row = (
            crate::Mark,
            &'static str,
            &'static str,
            Option<&'static str>,
            &'static str,
            Option<&'static str>,
            &'static str,
            Option<Tone>,
        );
        let rows: [Row; 5] = [
            (
                LANTERN_DESKTOP,
                "Lantern",
                "lantern-desktop",
                Some("test упал"),
                "установлена",
                Some("0.4.0"),
                "работает · 2 ч 14 мин",
                Some(Tone::Success),
            ),
            (
                LANTERN_SERVER,
                "lantern-server",
                "test-18731",
                None,
                "сборка",
                Some("2353af9"),
                "работает · :18731",
                Some(Tone::Success),
            ),
            (
                crate::family::mark_of("tetrachrome").unwrap(),
                "Tetrachrome",
                "tetrachrome",
                None,
                "не установлена",
                None,
                "на GitHub v0.1.0",
                None,
            ),
            (
                crate::family::neutral(Icon::Cube),
                "IQube",
                "Godot 4.7",
                None,
                "экспорт",
                Some("26.09"),
                "не запущена",
                None,
            ),
            (
                crate::family::mark_of("anvil").unwrap(),
                "Anvil",
                "anvil",
                None,
                "портативный",
                Some("0.2.0"),
                "это окно",
                Some(Tone::Accent),
            ),
        ];
        w::card_frame(ui).inner_margin(egui::Margin::same(4)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 0.0;
            for (i, (mark, name, sub, badge, word, mono, state, tone)) in rows.iter().enumerate() {
                let id = ui.id().with(("deck-row", i));
                let r = w::list_row(ui, id, self.deck_row == i, 44.0, name);
                if r.clicked() {
                    self.deck_row = i;
                }
                let rect = r.rect;
                let mut row = ui.new_child(
                    egui::UiBuilder::new()
                        .max_rect(rect.shrink2(Vec2::new(12.0, 0.0)))
                        .layout(egui::Layout::left_to_right(egui::Align::Center)),
                );
                row.spacing_mut().item_spacing.x = 8.0;
                w::item_mark(&mut row, mark.accent, mark.icon, 28.0);
                row.add_space(4.0);
                let font = if self.deck_row == i { semibold(14.0) } else { egui::FontId::proportional(14.0) };
                row.label(RichText::new(*name).font(font).color(p.text));
                w::mono(&mut row, sub, None);
                if let Some(b) = badge {
                    w::badge(&mut row, b, Tone::Danger);
                }
                row.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    w::icon_button(ui, Icon::More, "Ещё");
                    w::icon_button(ui, if tone.is_some() { Icon::Window } else { Icon::Play }, "Запустить");
                    ui.add_space(16.0);
                    ui.allocate_ui_with_layout(
                        Vec2::new(230.0, 30.0),
                        egui::Layout::left_to_right(egui::Align::Center),
                        |ui| {
                            ui.spacing_mut().item_spacing.x = 6.0;
                            match tone {
                                Some(t) => {
                                    w::dot(ui, *t);
                                    ui.label(RichText::new(*state).size(13.0).color(p.text));
                                }
                                None => {
                                    w::ring(ui);
                                    ui.label(RichText::new(*state).size(13.0).color(p.weak));
                                }
                            }
                        },
                    );
                    ui.add_space(16.0);
                    ui.allocate_ui_with_layout(
                        Vec2::new(190.0, 30.0),
                        egui::Layout::left_to_right(egui::Align::Center),
                        |ui| {
                            w::source_chip(ui, word, *mono);
                        },
                    );
                });
                if i + 1 < rows.len() {
                    let y = rect.bottom();
                    ui.painter().hline((rect.left() + 12.0)..=(rect.right() - 12.0), y, Stroke::new(1.0, p.border));
                }
            }
        });

        ui.add_space(18.0);
        w::section_label(ui, "Знаки · 16 · 28 · 40 · 56");
        ui.add_space(8.0);
        let mut marks: Vec<crate::Mark> = crate::family::MARKS.iter().map(|(_, m)| *m).collect();
        marks.extend([Icon::Cube, Icon::Gamepad, Icon::Target, Icon::Layers].map(crate::family::neutral));
        for size in [16.0, 28.0, 40.0, 56.0] {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 10.0;
                for m in &marks {
                    w::item_mark(ui, m.accent, m.icon, size);
                }
            });
            ui.add_space(4.0);
        }

        ui.add_space(18.0);
        w::section_label(ui, "Чипы, цепочка, стопка");
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            w::source_chip(ui, "установлена", Some("0.4.0"));
            w::source_chip(ui, "сборка", Some("2353af9"));
            w::source_chip(ui, "не установлена", None);
            ui.add_space(14.0);
            let lantern = LANTERN_DESKTOP;
            let server = LANTERN_SERVER;
            w::running_chip(ui, lantern.accent, lantern.icon, "Lantern", "2:14");
            w::running_chip(ui, server.accent, server.icon, "lantern-server", ":18731");
        });
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            w::chain(ui, &[ChainNode::Running, ChainNode::Running, ChainNode::Crashed], "2 из 3 работают");
            ui.add_space(20.0);
            w::chain(ui, &[ChainNode::Starting, ChainNode::Stopped], "запускается");
            ui.add_space(20.0);
            let lantern = LANTERN_DESKTOP;
            let server = LANTERN_SERVER;
            w::mark_stack(
                ui,
                &[(server.accent, server.icon), (lantern.accent, lantern.icon), (lantern.accent, lantern.icon)],
                p.bg,
            );
            ui.add_space(20.0);
            w::badge(ui, "упал", Tone::Danger);
            w::badge(ui, "перезапуск", Tone::Accent);
            w::badge(ui, "свежая", Tone::Success);
            w::badge(ui, "код новее", Tone::Warning);
            w::badge(ui, "0.4.0", Tone::Neutral);
        });

        ui.add_space(18.0);
        w::section_label(ui, "Кнопки и клавиши");
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            let split = w::split_button(ui, Kind::Primary, Some(Icon::Play), "Запустить · test", "Другой профиль");
            w::menu(&split.menu, 220.0, |ui| {
                w::menu_item(ui, Some(Icon::Play), "обычный", None);
                w::menu_item(ui, Some(Icon::Play), "test", None);
            });
            w::split_button(ui, Kind::Secondary, Some(Icon::Play), "Играть", "Другой профиль");
            w::button(ui, Kind::Danger, Some(Icon::Stop), "Остановить");
        });
        ui.add_space(6.0);
        w::key_hints(
            ui,
            &[
                (&["Enter"], "запустить"),
                (&["Ctrl", "Enter"], "из кода"),
                (&["Alt", "Enter"], "страница"),
                (&["Shift", "Enter"], "в Кузнице"),
            ],
        );
        ui.add_space(6.0);
        w::hotkey_field(
            ui,
            &["Ctrl", "Alt", "Space"],
            "Изменить…",
            Some((true, "Свободно — работает из любой программы")),
        );
        w::hotkey_field(
            ui,
            &["Ctrl", "Alt", "Space"],
            "Изменить…",
            Some((false, "Занято другой программой — выберите другое")),
        );
    }

    fn task_bar(&mut self, ui: &mut Ui) {
        let p = Palette::of(ui);
        chrome::status_bar(ui, |ui| {
            w::section_label(ui, "Задачи");
            ui.add_space(6.0);
            w::spinner(ui, 14.0);
            w::mono(ui, "cargo build --release -p lantern-desktop", Some(p.text));
            ui.add_space(8.0);
            let t = (self.started.elapsed().as_secs_f32() / 40.0).fract();
            w::progress(ui, Some(t), 220.0);
            w::mono(ui, &format!("{}/301", (t * 301.0) as u32), None);
            ui.ctx().request_repaint();
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                w::button(ui, Kind::Ghost, Some(Icon::Terminal), "Лог");
                w::badge(ui, "ещё 2 в очереди", Tone::Neutral);
                w::mono(ui, &format!("0:{:02}", self.started.elapsed().as_secs() % 60), None);
            });
        });
    }

    fn sidebar(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            ui.add_space(6.0);
            w::section_label(ui, "Проекты");
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                w::icon_button(ui, Icon::Plus, "Добавить путь");
            });
        });
        ui.add_space(4.0);
        for (i, project) in PROJECTS.iter().enumerate() {
            if w::nav_item(ui, self.project == i, project.tone, project.name, project.trailing).clicked() {
                self.project = i;
            }
        }
        ui.add_space(16.0);
        ui.horizontal(|ui| {
            ui.add_space(6.0);
            w::section_label(ui, "Состояние");
        });
        ui.add_space(4.0);
        let p = Palette::of(ui);
        for (tone, text) in [
            (Tone::Success, "1 обновление доступно"),
            (Tone::Warning, "1 проект с правками"),
            (Tone::Danger, "1 упавший CI"),
        ] {
            ui.horizontal(|ui| {
                ui.add_space(10.0);
                w::dot(ui, tone);
                ui.label(RichText::new(text).size(13.0).color(p.weak));
            });
        }
    }

    fn project_view(&mut self, ui: &mut Ui) {
        let p = Palette::of(ui);
        let project = &PROJECTS[self.project];

        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(project.name).font(semibold(24.0)).color(p.text));
                    ui.add_space(6.0);
                    w::badge(ui, project.version, Tone::Neutral);
                    w::badge(ui, project.ahead, Tone::Accent);
                    w::badge(ui, project.ci.0, project.ci.1);
                });
                ui.horizontal(|ui| {
                    w::note(ui, project.about);
                    w::note(ui, "·");
                    w::mono(ui, project.path, None);
                });
            });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let more = w::icon_button(ui, Icon::More, "Ещё");
                w::menu(&more, 240.0, |ui| {
                    w::menu_item(ui, Some(Icon::Folder), "Открыть папку", None);
                    w::menu_item(ui, Some(Icon::Terminal), "Терминал в папке", None);
                    w::menu_item(ui, Some(Icon::Code), "Открыть в VS Code", Some("Ctrl+E"));
                    w::menu_separator(ui);
                    w::menu_item(ui, Some(Icon::Package), "Зависимости", None);
                    ui.add_enabled_ui(false, |ui| w::menu_item(ui, Some(Icon::Rocket), "Выпуск (нужен CI)", None));
                    w::menu_separator(ui);
                    if w::menu_item_danger(ui, Some(Icon::Trash), "cargo clean · 4,2 ГБ").clicked() {
                        self.toasts.push("target/ очищен — 4,2 ГБ", Tone::Success);
                    }
                });
                w::icon_button(ui, Icon::Code, "Открыть в VS Code");
                w::icon_button(ui, Icon::Terminal, "Терминал в папке");
                ui.add_space(8.0);
                if w::button(ui, Kind::Secondary, Some(Icon::Rocket), "Выпуск…").clicked() {
                    self.confirm_open = true;
                }
                if w::button(ui, Kind::Secondary, Some(Icon::Check), "Тесты").clicked() {
                    self.toasts.push("Тесты: 148 прошли, 0 упали", Tone::Success);
                }
                if w::button(ui, Kind::Secondary, Some(Icon::Hammer), "Собрать").clicked() {
                    self.toasts.push("Сборка поставлена в очередь", Tone::Neutral);
                }
                if w::button(ui, Kind::Primary, Some(Icon::Play), "Запустить").clicked() {
                    self.toasts.push(format!("{} запущен", project.binaries[0].0), Tone::Success);
                }
            });
        });
        ui.add_space(18.0);

        if self.banner_open && self.project == 0 {
            let mut update = false;
            let mut later = false;
            w::banner(
                ui,
                Tone::Accent,
                "Вышла v0.3.1",
                "Установлена 0.3.0 · 12 изменений · 18 МБ",
                |ui| {
                    later = w::button(ui, Kind::Ghost, None, "Позже").clicked();
                    w::button(ui, Kind::Ghost, None, "Что нового");
                    update = w::button(ui, Kind::Primary, Some(Icon::Download), "Обновить").clicked();
                },
            );
            if update {
                self.toasts.push("Скачивание v0.3.1…", Tone::Accent);
            }
            if later {
                self.banner_open = false;
            }
            ui.add_space(14.0);
        }

        ui.columns(3, |cols| {
            w::card(&mut cols[0], |ui| {
                w::card_title(ui, Icon::Branch, "Git");
                w::field_row(ui, "Ветка", |ui| {
                    w::mono(ui, "main", Some(p.text));
                });
                w::field_row(ui, "Дерево", |ui| match project.dirty {
                    Some(text) => {
                        w::dot(ui, Tone::Warning);
                        ui.label(text);
                    }
                    None => {
                        w::dot(ui, Tone::Success);
                        ui.label("чисто");
                    }
                });
                w::field_row(ui, "С origin", |ui| {
                    ui.label("↑0 ↓0");
                });
                w::field_row(ui, "Коммит", |ui| {
                    w::mono(ui, "3f9a1c2", Some(p.accent_text));
                    w::note(ui, "2 ч назад");
                });
            });
            w::card(&mut cols[1], |ui| {
                w::card_title(ui, Icon::Package, "Установлено");
                w::field_row(ui, "Версия", |ui| {
                    w::mono(ui, "0.3.0", Some(p.text));
                    w::badge(ui, "есть 0.3.1", Tone::Accent);
                });
                w::field_row(ui, "Где", |ui| {
                    w::mono(ui, r"…\Programs\lantern", None);
                });
                w::field_row(ui, "Прошлые", |ui| {
                    ui.label("0.2.0, 0.1.0");
                });
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    w::button(ui, Kind::Secondary, Some(Icon::ArrowUp), "Обновить");
                    w::button(ui, Kind::Ghost, None, "Откатить");
                });
            });
            w::card(&mut cols[2], |ui| {
                w::card_title(ui, Icon::Terminal, "Бинарники");
                for (name, running) in project.binaries {
                    ui.horizontal(|ui| {
                        w::dot(ui, if *running { Tone::Success } else { Tone::Neutral });
                        w::mono(ui, name, Some(p.text));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if *running {
                                w::icon_button(ui, Icon::Stop, "Остановить");
                                w::note(ui, "PID 18244");
                            } else {
                                w::icon_button(ui, Icon::Play, "Запустить");
                            }
                        });
                    });
                }
            });
        });

        ui.add_space(18.0);
        w::tabs(ui, &mut self.detail_tab, &["Коммиты", "Зависимости", "Выпуски", "Заметки"]);
        ui.add_space(8.0);
        match self.detail_tab {
            0 => commits(ui),
            1 => dependencies(ui),
            2 => releases(ui),
            _ => w::empty_state(ui, Icon::Pencil, "Заметок пока нет", "Здесь будут HANDOFF.md и TODO.md проекта."),
        }
    }

    /// Открыть всплывающее у `button`, если его просили флагом `--popup` (один раз, для снимков).
    fn open_once(&mut self, which: &str, button: &egui::Response) {
        if self.popup.as_deref() == Some(which) {
            Popup::open_id(&button.ctx, Popup::default_response_id(button));
            self.popup = None;
        }
    }

    /// Элементы, которые программы семьи рисовали каждая сама: сегменты поровну, выпадающий выбор, ползунки,
    /// строки-переходы, меню поднятым слоем и значки звука, «наружу», клавиатуры и кубика. Подписи — на языке
    /// программы: меню подгоняется под самую длинную.
    fn shared(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        let ru = crate::lang::language(&ctx) == Lang::Ru;
        let t = |ru_text: &'static str, en_text: &'static str| if ru { ru_text } else { en_text };
        let p = Palette::of(ui);
        ui.columns(2, |cols| {
            let (left, right) = cols.split_at_mut(1);
            let (left, right) = (&mut left[0], &mut right[0]);

            w::card(left, |ui| {
                w::card_title(ui, Icon::Tiles, t("Выбор", "Choice"));
                w::section_label(ui, t("Сегменты поровну", "Equal segments"));
                ui.add_space(4.0);
                w::segmented_full(
                    ui,
                    &mut self.pick_theme,
                    &[
                        (ThemeChoice::System, Some(Icon::Monitor), t("Система", "System")),
                        (ThemeChoice::Light, Some(Icon::Sun), t("Светлая", "Light")),
                        (ThemeChoice::Dark, Some(Icon::Moon), t("Тёмная", "Dark")),
                    ],
                );
                ui.add_space(4.0);
                w::segmented_full(ui, &mut self.pick_lang, &[(Lang::Ru, None, "Русский"), (Lang::En, None, "English")]);
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    ui.allocate_ui(Vec2::new(230.0, 0.0), |ui| {
                        w::segmented_full(
                            ui,
                            &mut self.pick_check,
                            &[
                                (0, None, t("При каждом запуске", "On every start")),
                                (1, None, t("Раз в неделю", "Once a week")),
                                (2, None, t("Никогда", "Never")),
                            ],
                        );
                    });
                    w::note(ui, t("Не помещаются в долю — столбиком", "No room for a share — a column"));
                });

                ui.add_space(12.0);
                w::section_label(ui, t("Выпадающий выбор · 5 и больше", "Dropdown · 5 or more"));
                ui.add_space(4.0);
                let generators = [
                    (0, t("Шум", "Noise")),
                    (1, t("Вороной", "Voronoi")),
                    (2, t("Кирпичи", "Bricks")),
                    (3, t("Соты", "Hexagons")),
                    (4, t("Плитка", "Tiles")),
                    (5, t("Градиент по кругу с длинным названием", "Radial gradient with a long name")),
                ];
                let select = w::select(ui, &mut self.generator, &generators, 260.0);
                self.open_once("select", &select);

                ui.add_space(12.0);
                w::section_label(ui, t("Ползунки", "Sliders"));
                ui.add_space(2.0);
                let pulse = (ui.input(|i| i.time) as f32 * 2.3).sin().abs();
                let volume = format!("{:.0}%", self.volume * 100.0);
                let level = self.volume * (0.55 + 0.4 * pulse);
                w::field_row(ui, t("Громкость", "Volume"), |ui| {
                    Slider::new(&mut self.volume, 0.0..=1.0)
                        .step(0.02)
                        .text(volume)
                        .level(level)
                        .label(t("Громкость", "Volume"))
                        .show(ui);
                });
                let balance = match self.balance {
                    b if b.abs() < 0.005 => t("Центр", "Center").to_owned(),
                    b if b < 0.0 => format!("{} {:.0}", t("Л", "L"), -b * 100.0),
                    b => format!("{} {:.0}", t("П", "R"), b * 100.0),
                };
                w::field_row(ui, t("Баланс", "Balance"), |ui| {
                    Slider::new(&mut self.balance, -1.0..=1.0)
                        .step(0.02)
                        .center()
                        .text(balance)
                        .label(t("Баланс", "Balance"))
                        .show(ui);
                });
                let mic = format!("{:.0}%", self.mic * 100.0);
                w::field_row(ui, t("Без звука", "Muted"), |ui| {
                    Slider::new(&mut self.mic, 0.0..=1.0).step(0.02).text(mic).dimmed(true).label("Mic").show(ui);
                });
            });

            w::card(right, |ui| {
                w::card_title(ui, Icon::Layers, t("Переходы и меню", "Pages and menus"));
                w::section_label(ui, t("Переходы на страницы", "Go to a page"));
                ui.add_space(4.0);
                let rows = [
                    (Some(Icon::Keyboard), t("Горячие клавиши", "Hotkeys"), ""),
                    (Some(Icon::Layers), t("Профили", "Profiles"), "3"),
                    (Some(Icon::Speaker), t("Звук", "Sound"), t("Динамики", "Speakers")),
                ];
                if let Some(i) = w::nav_rows(ui, &rows) {
                    self.toasts.push(format!("→ {}", rows[i].1), Tone::Neutral);
                }

                ui.add_space(12.0);
                w::section_label(ui, t("Меню у своей кнопки", "Menu at its button"));
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    let theme = w::button(ui, Kind::Secondary, Some(Icon::Sun), t("Тема", "Theme"));
                    let choices = [
                        (ThemeChoice::System, t("Как в системе", "Same as the system")),
                        (ThemeChoice::Light, t("Светлая", "Light")),
                        (ThemeChoice::Dark, t("Тёмная", "Dark")),
                    ];
                    let settings = t("Параметры цвета Windows", "Windows color settings");
                    let entries = [(choices[0].1, None), (choices[1].1, None), (choices[2].1, None), (settings, None)];
                    w::menu_fit(&theme, 160.0, &entries, |ui| {
                        for (choice, text) in choices {
                            if w::menu_check(ui, self.menu_theme == choice, text).clicked() {
                                self.menu_theme = choice;
                            }
                        }
                        w::menu_separator(ui);
                        w::menu_item(ui, Some(Icon::External), settings, None);
                    });
                    self.open_once("menu", &theme);
                    w::note(ui, t("ширина — по самой длинной подписи", "width — by the longest label"));

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let more = w::icon_button(ui, Icon::More, t("Ещё", "More"));
                        let items = [
                            (Icon::Pencil, t("Изменить…", "Edit…"), Some("F2")),
                            (Icon::Copy, t("Скопировать адрес", "Copy address"), Some("Ctrl+C")),
                            (Icon::External, t("Открыть сайт", "Open the website"), None),
                        ];
                        let delete = t("Удалить…", "Delete…");
                        let entries = [
                            (items[0].1, items[0].2),
                            (items[1].1, items[1].2),
                            (items[2].1, items[2].2),
                            (delete, None),
                        ];
                        w::menu_fit(&more, 180.0, &entries, |ui| {
                            for (icon, text, keys) in items {
                                w::menu_item(ui, Some(icon), text, keys);
                            }
                            w::menu_separator(ui);
                            w::menu_item_danger(ui, Some(Icon::Trash), delete);
                        });
                        self.open_once("more", &more);
                    });
                });

                ui.add_space(12.0);
                w::section_label(
                    ui,
                    t("Значки: звук, наружу, клавиатура, кубик", "Icons: sound, external, keyboard, dice"),
                );
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 10.0;
                    for size in [16.0, 24.0] {
                        for icon in [Icon::Speaker, Icon::SpeakerMuted, Icon::External, Icon::Keyboard, Icon::Dice] {
                            let (rect, r) = ui.allocate_exact_size(Vec2::splat(size), Sense::hover());
                            crate::icons::paint(ui.painter(), rect, icon, p.text);
                            r.on_hover_text(format!("{icon:?}"));
                        }
                        ui.add_space(8.0);
                    }
                    // Волны динамика — по уровню громкости: 0, до трети, до двух третей, громче.
                    for level in [0.0, 0.3, 0.6, 1.0] {
                        let (rect, _) = ui.allocate_exact_size(Vec2::splat(16.0), Sense::hover());
                        crate::icons::speaker(ui.painter(), rect, p.weak, level, false);
                    }
                });
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    w::icon_button(ui, Icon::Dice, t("Случайный seed (Ctrl+R)", "Random seed (Ctrl+R)"));
                    w::button(ui, Kind::Ghost, Some(Icon::External), t("Исходный код", "Source code"));
                });
            });
        });
    }

    fn elements(&mut self, ui: &mut Ui) {
        let p = Palette::of(ui);
        ui.label(RichText::new("Элементы набора").font(semibold(24.0)).color(p.text));
        w::note(ui, "Всё, из чего собираются окна программ. Цвета берутся из палитры — тема и акцент меняются вверху.");
        ui.add_space(16.0);
        self.shared(ui);
        ui.add_space(12.0);

        ui.columns(2, |cols| {
            let (left, right) = cols.split_at_mut(1);
            let left = &mut left[0];
            let right = &mut right[0];

            w::card(left, |ui| {
                w::card_title(ui, Icon::Hammer, "Кнопки");
                ui.horizontal_wrapped(|ui| {
                    w::button(ui, Kind::Primary, Some(Icon::Play), "Главная");
                    w::button(ui, Kind::Secondary, Some(Icon::Hammer), "Обычная");
                    w::button(ui, Kind::Ghost, None, "Тихая");
                    w::button(ui, Kind::Danger, Some(Icon::Trash), "Удалить");
                });
                ui.add_space(4.0);
                ui.horizontal_wrapped(|ui| {
                    ui.add_enabled_ui(false, |ui| {
                        w::button(ui, Kind::Primary, None, "Недоступна");
                        w::button(ui, Kind::Secondary, None, "Недоступна");
                    });
                    w::icon_button(ui, Icon::Folder, "Папка");
                    w::icon_button(ui, Icon::Terminal, "Терминал");
                    w::icon_button(ui, Icon::Gear, "Настройки");
                    let menu = w::button(ui, Kind::Secondary, Some(Icon::More), "Меню");
                    w::menu(&menu, 220.0, |ui| {
                        w::menu_item(ui, Some(Icon::Play), "Запустить", Some("F5"));
                        w::menu_item(ui, Some(Icon::Hammer), "Собрать", Some("Ctrl+B"));
                        w::menu_separator(ui);
                        w::menu_item_danger(ui, Some(Icon::Trash), "Удалить");
                    });
                });
                ui.add_space(8.0);
                // Большая главная кнопка внизу панели — во всю ширину.
                let width = ui.available_width();
                w::button_sized(ui, Kind::Primary, Some(Icon::Download), "Экспорт", egui::vec2(width, 40.0));
            });
            left.add_space(12.0);

            w::card(left, |ui| {
                w::card_title(ui, Icon::Info, "Метки");
                ui.horizontal_wrapped(|ui| {
                    w::badge(ui, "v0.3.0", Tone::Neutral);
                    w::badge(ui, "+4 коммита", Tone::Accent);
                    w::badge(ui, "CI пройден", Tone::Success);
                    w::badge(ui, "3 файла", Tone::Warning);
                    w::badge(ui, "CI упал", Tone::Danger);
                });
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    for tone in [Tone::Neutral, Tone::Accent, Tone::Success, Tone::Warning, Tone::Danger] {
                        w::dot(ui, tone);
                    }
                    ui.add_space(12.0);
                    w::kbd(ui, "Ctrl");
                    w::kbd(ui, "Shift");
                    w::kbd(ui, "B");
                });
            });
            left.add_space(12.0);

            w::card(left, |ui| {
                w::card_title(ui, Icon::Pencil, "Ввод");
                w::search_field(ui, &mut self.search, "Поиск…", Some("Ctrl+K"), ui.available_width());
                ui.add_space(4.0);
                ui.add(egui::TextEdit::singleline(&mut self.field).desired_width(f32::INFINITY));
                ui.add_space(4.0);
                w::switch(ui, &mut self.settings.check_updates, "Проверять обновления при запуске");
                w::switch(ui, &mut self.settings.prerelease, "Предлагать пред-выпуски");
                w::switch(ui, &mut self.notify, "Уведомлять о конце долгих задач");
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing.x = 14.0;
                    w::toggle(ui, &mut self.invert, "Инвертировать");
                    w::toggle(ui, &mut self.srgb, "Вход в sRGB");
                });
                ui.add_space(4.0);
                let mut theme = self.settings.theme;
                w::segmented(
                    ui,
                    &mut theme,
                    &[
                        (ThemeChoice::System, Some(Icon::Monitor), "Система"),
                        (ThemeChoice::Light, Some(Icon::Sun), "Светлая"),
                        (ThemeChoice::Dark, Some(Icon::Moon), "Тёмная"),
                    ],
                );
                if theme != self.settings.theme {
                    self.settings.theme = theme;
                    crate::choose(ui.ctx(), theme);
                }
            });
            left.add_space(12.0);

            w::card(left, |ui| {
                w::card_title(ui, Icon::Clock, "Ход работы");
                let t = (self.started.elapsed().as_secs_f32() / 6.0).fract();
                ui.horizontal(|ui| {
                    w::progress(ui, Some(t), 260.0);
                    w::mono(ui, &format!("{:>3.0}%", t * 100.0), None);
                });
                ui.add_space(4.0);
                w::progress(ui, None, 260.0);
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if w::button(ui, Kind::Secondary, None, "Уведомление").clicked() {
                        self.toasts.push("Сборка завершена за 41 с", Tone::Success);
                    }
                    if w::button(ui, Kind::Secondary, None, "Ошибка").clicked() {
                        self.toasts.push("cargo test: 2 теста упали", Tone::Danger);
                    }
                    if w::button(ui, Kind::Secondary, None, "Диалог").clicked() {
                        self.confirm_open = true;
                    }
                    if w::button(ui, Kind::Secondary, None, "Настройки").clicked() {
                        self.settings_open = true;
                    }
                    if w::button(ui, Kind::Secondary, None, "О программе").clicked() {
                        self.about_open = true;
                    }
                });
            });

            w::card(right, |ui| {
                w::card_title(ui, Icon::Warning, "Баннеры");
                w::banner(ui, Tone::Accent, "Вышла v0.3.1", "12 изменений", |ui| {
                    w::button(ui, Kind::Primary, None, "Обновить");
                });
                ui.add_space(6.0);
                w::banner(ui, Tone::Success, "Готово", "Установлена 0.3.1", |_| {});
                ui.add_space(6.0);
                w::banner(ui, Tone::Warning, "Есть правки", "3 файла не закоммичены", |_| {});
                ui.add_space(6.0);
                w::banner(ui, Tone::Danger, "CI упал", "clippy: 2 ошибки", |ui| {
                    w::button(ui, Kind::Ghost, None, "Лог");
                });
            });
            right.add_space(12.0);

            w::card(right, |ui| {
                w::card_title(ui, Icon::File, "Текст");
                ui.label(RichText::new("Заголовок окна").font(semibold(24.0)).color(p.text));
                ui.label(RichText::new("Заголовок карточки").font(semibold(15.0)).color(p.text));
                ui.label("Основной текст — 14 pt, Segoe UI.");
                w::note(ui, "Пояснение — 13 pt, приглушённый.");
                w::section_label(ui, "Подпись раздела");
                w::mono(ui, "cargo build --release   3f9a1c2", Some(p.text));
                ui.label(RichText::new("Акцентная ссылка").color(p.accent_text));
            });
            right.add_space(12.0);

            w::card(right, |ui| {
                w::card_title(ui, Icon::Sun, "Палитра");
                let tokens = [
                    ("bg", p.bg),
                    ("surface", p.surface),
                    ("card", p.card),
                    ("raised", p.raised),
                    ("border", p.border),
                    ("text", p.text),
                    ("weak", p.weak),
                    ("faint", p.faint),
                    ("accent", p.accent),
                    ("success", p.success),
                    ("warning", p.warning),
                    ("danger", p.danger),
                ];
                egui::Grid::new("tokens").num_columns(4).spacing(Vec2::new(10.0, 8.0)).show(ui, |ui| {
                    for (i, (name, color)) in tokens.iter().enumerate() {
                        ui.horizontal(|ui| {
                            let (rect, _) = ui.allocate_exact_size(Vec2::new(22.0, 22.0), Sense::hover());
                            ui.painter().rect(
                                rect,
                                5,
                                *color,
                                Stroke::new(1.0, p.border_strong),
                                egui::StrokeKind::Inside,
                            );
                            w::mono(ui, name, None);
                        });
                        if i % 4 == 3 {
                            ui.end_row();
                        }
                    }
                });
            });
            right.add_space(12.0);

            w::card(right, |ui| {
                w::card_title(ui, Icon::Package, "Значки");
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = Vec2::new(6.0, 6.0);
                    for icon in Icon::ALL {
                        let (rect, r) = ui.allocate_exact_size(Vec2::splat(34.0), Sense::hover());
                        ui.painter().rect_filled(rect, 6, if r.hovered() { p.hover } else { p.raised });
                        crate::icons::paint(ui.painter(), rect.shrink(8.0), icon, p.text);
                        r.on_hover_text(format!("{icon:?}"));
                    }
                });
                ui.add_space(8.0);
                w::section_label(ui, "Знаки программ");
                ui.horizontal(|ui| {
                    for (icon, name) in [
                        (Icon::Hive, "Anvil"),
                        (Icon::File, "Lantern"),
                        (Icon::Tiles, "Tetrachrome"),
                        (Icon::Film, "FFMincer"),
                    ] {
                        chrome::app_mark(ui, icon, 28.0).on_hover_text(name);
                        ui.add_space(6.0);
                    }
                });
            });
        });

        ui.add_space(12.0);
        w::card(ui, |ui| {
            w::empty_state(
                ui,
                Icon::Search,
                "Ничего не нашлось",
                "Пустое состояние: значок, заголовок и что делать дальше.",
            );
        });

        ui.add_space(12.0);
        self.extensions(ui);
    }

    /// Расширения `*_ext`: по карточке на модуль; нажатия — тосты и состояние
    /// витрины, как на остальных страницах. Подписи — локально RU/EN, как в
    /// [`Self::shared`]: это строки витрины, а не набора.
    fn extensions(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        let ru = crate::lang::language(&ctx) == Lang::Ru;
        let t = |ru_text: &'static str, en_text: &'static str| if ru { ru_text } else { en_text };
        let p = Palette::of(ui);
        let help_items = [
            hints_ext::KeyHint { keys: &["Ctrl", "F"], label: t("найти", "find") },
            hints_ext::KeyHint { keys: &["Ctrl", "S"], label: t("сохранить", "save") },
            hints_ext::KeyHint { keys: &["F5"], label: t("запустить", "run") },
            hints_ext::KeyHint { keys: &["Ctrl", "K"], label: t("команды", "commands") },
            hints_ext::KeyHint { keys: &["?"], label: t("справка", "help") },
        ];

        w::section_label(ui, t("Расширения *_ext", "Extensions *_ext"));
        ui.add_space(4.0);
        w::note(
            ui,
            t(
                "Шесть модулей поверх примитивов набора. Тексты и состояние здесь — у витрины, размеры и цвета — в модулях.",
                "Six modules on top of the kit primitives. Texts and state belong to the showcase; sizes and colors to the modules.",
            ),
        );
        ui.add_space(8.0);

        ui.columns(2, |cols| {
            let (left, right) = cols.split_at_mut(1);
            let (left, right) = (&mut left[0], &mut right[0]);

            w::card(left, |ui| {
                w::card_title(ui, Icon::Layers, t("Поверхности · surfaces_ext", "Surfaces · surfaces_ext"));
                ui.horizontal(|ui| {
                    surfaces_ext::group_label(ui, t("Группа", "Group"), 14.0, p.text);
                    ui.add_space(14.0);
                    surfaces_ext::group_label(ui, t("Мелкая подпись", "Small label"), 12.0, p.weak);
                });
                ui.add_space(6.0);
                let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 44.0), Sense::hover());
                surfaces_ext::group_surface(ui, &p, rect);
                let mut inner = ui.new_child(
                    egui::UiBuilder::new()
                        .max_rect(rect.shrink(12.0))
                        .layout(egui::Layout::left_to_right(egui::Align::Center)),
                );
                inner.label(t(
                    "Групповая поверхность: card с кромкой surface_border",
                    "Group surface: card with a surface_border edge",
                ));
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    let (rect, _) = ui.allocate_exact_size(Vec2::new(150.0, 34.0), Sense::hover());
                    surfaces_ext::surface(
                        ui,
                        rect,
                        p.raised,
                        surfaces_ext::surface_border(&p),
                        crate::theme::radius::CARD,
                    );
                    ui.painter().text(
                        rect.center(),
                        egui::Align2::CENTER_CENTER,
                        t("raised + кромка группы", "raised + group edge"),
                        FontId::proportional(12.0),
                        p.text,
                    );
                    ui.add_space(8.0);
                    let (rect, _) = ui.allocate_exact_size(Vec2::new(150.0, 34.0), Sense::hover());
                    surfaces_ext::surface(ui, rect, p.card, p.border_strong, crate::theme::radius::CARD);
                    ui.painter().text(
                        rect.center(),
                        egui::Align2::CENTER_CENTER,
                        t("card + border_strong", "card + border_strong"),
                        FontId::proportional(12.0),
                        p.text,
                    );
                });
                ui.add_space(6.0);
                surfaces_ext::surface_frame(
                    p.card,
                    surfaces_ext::surface_border(&p),
                    crate::theme::radius::CARD,
                    12,
                    8,
                )
                .show(ui, |ui| {
                    ui.label(t("Кадр поверхности с полями 12 × 8", "Surface frame with 12 × 8 margins"));
                });
                ui.add_space(6.0);
                w::note(
                    ui,
                    t("Разделители: строка, внутри группы, акцентная линия", "Dividers: row, inset, accent line"),
                );
                surfaces_ext::row_divider(ui, surfaces_ext::surface_border(&p), 12.0, 10.0);
                let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 10.0), Sense::hover());
                surfaces_ext::inset_divider(ui, &p, rect.left() + 24.0, rect.right() - 12.0, rect.center().y);
                let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 10.0), Sense::hover());
                surfaces_ext::hline(ui, p.accent, rect.left(), rect.right(), rect.center().y);
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    surfaces_ext::status_second_line(ui, &p, Tone::Success, t("Готово", "Done"), true, 6.0, 1.0);
                    surfaces_ext::status_second_line(
                        ui,
                        &p,
                        Tone::Warning,
                        t("Требует внимания", "Needs attention"),
                        false,
                        6.0,
                        1.0,
                    );
                });
            });
            left.add_space(12.0);

            w::card(left, |ui| {
                w::card_title(ui, Icon::Tiles, t("Контролы · controls_ext", "Controls · controls_ext"));
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing.x = 14.0;
                    if controls_ext::text_action(ui, &p, t("Сохранить", "Save"), true, p.accent_text, true).clicked()
                    {
                        self.toasts.push(t("Текстовое действие: сохранить", "Text action: save"), Tone::Success);
                    }
                    if controls_ext::text_action(ui, &p, t("Позже", "Later"), false, p.text, true).clicked() {
                        self.toasts.push(t("Текстовое действие: позже", "Text action: later"), Tone::Neutral);
                    }
                    let _ =
                        controls_ext::text_action(ui, &p, t("Недоступно", "Unavailable"), false, p.accent_text, false);
                });
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    w::note(ui, t("Период", "Period"));
                    ui.add_space(6.0);
                    if controls_ext::pill_select(
                        ui,
                        &mut self.ext_pill,
                        &[(0, t("День", "Day")), (1, t("Неделя", "Week")), (2, t("Месяц", "Month"))],
                    ) {
                        self.toasts.push(t("Период изменился", "Period changed"), Tone::Accent);
                    }
                });
                ui.add_space(8.0);
                controls_ext::even_tabs(
                    ui,
                    &p,
                    &mut self.ext_tab,
                    &[t("Обзор", "Overview"), t("Детали", "Details"), t("Журнал", "Log")],
                    "demo-ext-tabs",
                );
                ui.add_space(6.0);
                w::note(
                    ui,
                    match self.ext_tab {
                        1 => t("Содержимое второй вкладки", "Second tab content"),
                        2 => t("Содержимое третьей вкладки", "Third tab content"),
                        _ => t("Содержимое первой вкладки", "First tab content"),
                    },
                );
                ui.add_space(8.0);
                controls_ext::text_field(ui, "demo-ext-text", &mut self.ext_text, false, false, t("Значение", "Value"));
                ui.add_space(2.0);
                controls_ext::warning_line(ui, &p, t("Можно оставить пустым", "Can be left empty"));
                ui.add_space(6.0);
                controls_ext::text_field(
                    ui,
                    "demo-ext-text-error",
                    &mut self.ext_text_error,
                    true,
                    true,
                    t("Имя профиля", "Profile name"),
                );
                ui.add_space(2.0);
                controls_ext::error_line(ui, &p, t("Пробел не допускается", "Spaces are not allowed"));
            });

            w::card(right, |ui| {
                w::card_title(ui, Icon::Search, t("Поля · fields_ext", "Fields · fields_ext"));
                let (_, cleared) = fields_ext::search_field_with_clear(
                    ui,
                    egui::Id::new("demo-ext-search"),
                    &mut self.ext_search,
                    t("Найти пример…", "Find an example…"),
                    t("Очистить поиск", "Clear search"),
                    Some("Ctrl+F"),
                );
                if cleared {
                    self.toasts.push(t("Поиск очищен", "Search cleared"), Tone::Neutral);
                }
                w::note(
                    ui,
                    t(
                        "Пустое поле — клавиши вызова, с текстом — кнопка очистки",
                        "Empty field — shortcut chips; with text — a clear button",
                    ),
                );
                ui.add_space(8.0);
                if fields_ext::switch_card(
                    ui,
                    egui::Id::new("demo-ext-switch"),
                    &mut self.ext_switch,
                    t("Показывать примеры", "Show examples"),
                    |ui| {
                        fields_ext::bookmark_tile(ui, 40.0);
                        ui.add_space(10.0);
                        ui.vertical(|ui| {
                            ui.label(
                                RichText::new(t("Пример с закладкой", "Example with a bookmark"))
                                    .font(semibold(14.0))
                                    .color(p.text),
                            );
                            w::note(ui, t("Клик по всей карточке переключает", "Click anywhere on the card to toggle"));
                        });
                    },
                ) {
                    self.toasts.push(t("Карточка переключена", "Card toggled"), Tone::Accent);
                }
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    fields_ext::bookmark_tile(ui, 28.0);
                    ui.add_space(8.0);
                    fields_ext::bookmark_tile(ui, 40.0);
                    ui.add_space(8.0);
                    let (rect, _) = ui.allocate_exact_size(Vec2::splat(40.0), Sense::hover());
                    fields_ext::paint_bookmark(ui.painter(), rect.center(), 32.0, p.accent_text);
                    ui.add_space(8.0);
                    w::note(ui, t("Плитка и контур ленты", "Tile and ribbon outline"));
                });
            });
            right.add_space(12.0);

            w::card(right, |ui| {
                w::card_title(ui, Icon::Keyboard, t("Подсказки · hints_ext", "Hints · hints_ext"));
                let (_, help_clicked) = hints_ext::key_hints_row(ui, &help_items[..2], |ui| {
                    w::button(ui, Kind::Secondary, Some(Icon::Keyboard), t("Справка", "Help")).clicked()
                });
                if help_clicked {
                    self.ext_help_open = !self.ext_help_open;
                    if !self.ext_help_open {
                        self.ext_help_focus = 0;
                    }
                }
                ui.add_space(8.0);
                let (panel_h, list_h) = hints_ext::help_layout(600.0, help_items.len(), 48.0);
                w::mono(ui, &format!("help_layout(600, {}, 48) = {panel_h:.0} × {list_h:.0}", help_items.len()), None);
                ui.add_space(6.0);
                hints_ext::message_block(
                    ui,
                    Tone::Warning,
                    t("Есть несохранённая правка", "Unsaved edit"),
                    t("Файл example.txt изменён, но не сохранён.", "example.txt was edited but not saved."),
                    |ui| {
                        if w::button(ui, Kind::Primary, None, t("Сохранить", "Save")).clicked() {
                            self.toasts.push(t("Правка примера сохранена", "Example edit saved"), Tone::Success);
                        }
                        let _ = w::button(ui, Kind::Ghost, None, t("Отмена", "Cancel"));
                    },
                );
                ui.add_space(6.0);
                let danger_body = t(
                    "cargo example: файл example.txt не найден по пути P:\\example\\example.txt",
                    "cargo example: example.txt was not found at P:\\example\\example.txt",
                );
                hints_ext::message_block(
                    ui,
                    Tone::Danger,
                    t("Не удалось открыть файл", "Could not open the file"),
                    danger_body,
                    |ui| {
                        if w::button(ui, Kind::Danger, None, t("Удалить пример…", "Delete the example…")).clicked()
                        {
                            self.ext_confirm_open = true;
                        }
                    },
                );
                ui.add_space(4.0);
                w::mono(
                    ui,
                    &format!(
                        "message_block_height = {:.0}",
                        hints_ext::message_block_height(danger_body.chars().count(), 40.0)
                    ),
                    None,
                );
            });
        });

        ui.add_space(12.0);
        w::card(ui, |ui| {
            w::card_title(ui, Icon::Layers, t("Строки · rows_ext", "Rows · rows_ext"));
            let names = ["example-one", "example-two", "example-three-long-name-for-fitting"];
            let statuses = [
                (t("готово", "done"), p.success),
                (t("в работе", "working"), p.accent_text),
                (t("требует внимания", "needs attention"), p.warning),
            ];
            let tails: [Option<&str>; 3] = [Some("v1.2.0"), Some(":8080"), None];
            for i in 0..3 {
                let outcome =
                    rows_ext::list_row(ui, &p, &rows_ext::ListRowSpec::allocated(44.0, names[i], self.ext_row == i));
                if outcome.response.clicked() {
                    self.ext_row = i;
                }
                let rect = outcome.response.rect;
                let geometry = rows_ext::RailGeometry::default();
                let digit = if i == 1 {
                    None
                } else {
                    Some(rows_ext::DigitMark { value: i + 1, label: format!("{} {}", t("Строка", "Row"), i + 1) })
                };
                let action = match i {
                    0 => Some(rows_ext::RailAction {
                        enabled: true,
                        dimmed: false,
                        label: t("Запустить пример", "Run the example").to_string(),
                        tip: t("Запустить пример", "Run the example").to_string(),
                        glyph_size: 16.0,
                        glyph: rows_ext::Glyph::Icon(Icon::Play),
                    }),
                    1 => Some(rows_ext::RailAction {
                        enabled: true,
                        dimmed: true,
                        label: t("Остановить пример", "Stop the example").to_string(),
                        tip: t("Остановить пример", "Stop the example").to_string(),
                        glyph_size: 16.0,
                        glyph: rows_ext::Glyph::Icon(Icon::Stop),
                    }),
                    _ => None,
                };
                let expand = if i == 1 {
                    None
                } else {
                    Some(rows_ext::ExpandMark {
                        expanded: self.ext_expanded[i],
                        label: t("Подробности строки", "Row details").to_string(),
                    })
                };
                let ids = rows_ext::RailIds {
                    digit: ui.id().with(("ext-digit", i)),
                    action: ui.id().with(("ext-action", i)),
                    expand: ui.id().with(("ext-expand", i)),
                };
                let rail =
                    rows_ext::rail(ui, &p, &geometry, rect, &ids, digit.as_ref(), action.as_ref(), expand.as_ref());
                let area = egui::Rect::from_min_max(
                    rect.min + Vec2::new(12.0, 0.0),
                    egui::pos2(rail.text_right, rect.bottom()),
                );
                let name_font = if self.ext_row == i { semibold(14.0) } else { FontId::proportional(14.0) };
                let items = [(statuses[i].0.to_string(), statuses[i].1)];
                rows_ext::two_line_text(ui, &p, area, names[i], name_font, p.text, &items, tails[i]);
                if rail.action_clicked {
                    self.toasts.push(format!("{}: {}", names[i], t("действие рельса", "rail action")), Tone::Accent);
                }
                if rail.expand_clicked {
                    self.ext_expanded[i] = !self.ext_expanded[i];
                }
                if self.ext_expanded[i] {
                    w::note(
                        ui,
                        t(
                            "Раскрытая строка примера: подробности только у витрины.",
                            "Expanded example row: details belong to the showcase.",
                        ),
                    );
                }
                if i + 1 < 3 {
                    surfaces_ext::row_divider(ui, surfaces_ext::surface_border(&p), 12.0, 8.0);
                }
            }
            ui.add_space(8.0);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                let (rect, _) = ui.allocate_exact_size(Vec2::splat(32.0), Sense::hover());
                if rows_ext::icon_button_rect(
                    ui,
                    &p,
                    &rows_ext::IconButtonSpec {
                        rect,
                        id: ui.id().with("ext-ib-play"),
                        label: t("Запустить", "Play"),
                        tip: t("Запустить", "Play"),
                        enabled: true,
                        dimmed: false,
                        selected: None,
                        glyph_size: 16.0,
                        glyph: rows_ext::Glyph::Icon(Icon::Play),
                    },
                ) {
                    self.toasts.push(t("Кнопка по прямоугольнику: играть", "Rect button: play"), Tone::Success);
                }
                let (rect, _) = ui.allocate_exact_size(Vec2::splat(32.0), Sense::hover());
                if rows_ext::icon_button_rect(
                    ui,
                    &p,
                    &rows_ext::IconButtonSpec {
                        rect,
                        id: ui.id().with("ext-ib-pause"),
                        label: t("Пауза приглушённо", "Dimmed pause"),
                        tip: t("Пауза приглушённо", "Dimmed pause"),
                        enabled: true,
                        dimmed: true,
                        selected: None,
                        glyph_size: 16.0,
                        glyph: rows_ext::Glyph::Icon(Icon::Pause),
                    },
                ) {
                    self.toasts.push(t("Кнопка по прямоугольнику: пауза", "Rect button: pause"), Tone::Neutral);
                }
                let (rect, _) = ui.allocate_exact_size(Vec2::splat(32.0), Sense::hover());
                if rows_ext::icon_button_rect(
                    ui,
                    &p,
                    &rows_ext::IconButtonSpec {
                        rect,
                        id: ui.id().with("ext-ib-stop"),
                        label: t("Стоп недоступен", "Stop unavailable"),
                        tip: t("Стоп недоступен", "Stop unavailable"),
                        enabled: false,
                        dimmed: false,
                        selected: None,
                        glyph_size: 16.0,
                        glyph: rows_ext::Glyph::Icon(Icon::Stop),
                    },
                ) {
                    self.toasts.push(t("Кнопка по прямоугольнику: стоп", "Rect button: stop"), Tone::Danger);
                }
                let (rect, _) = ui.allocate_exact_size(Vec2::splat(32.0), Sense::hover());
                if rows_ext::icon_button_rect(
                    ui,
                    &p,
                    &rows_ext::IconButtonSpec {
                        rect,
                        id: ui.id().with("ext-ib-mask"),
                        label: t("Маска праздника", "Festive mask"),
                        tip: t("Маска праздника", "Festive mask"),
                        enabled: true,
                        dimmed: false,
                        selected: Some(self.ext_expanded[2]),
                        glyph_size: 24.0,
                        glyph: rows_ext::Glyph::Paint(&|painter, glyph_rect, color, _active| {
                            rows_ext::paint_mask(painter, glyph_rect.center(), glyph_rect.width(), color, p.card);
                        }),
                    },
                ) {
                    self.ext_expanded[2] = !self.ext_expanded[2];
                    self.toasts.push(t("Своя пиктограмма: маска", "Custom glyph: mask"), Tone::Accent);
                }
                w::note(ui, t("кнопки по готовому прямоугольнику", "buttons by a ready-made rect"));
            });
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                let fitted = rows_ext::fit_to_width(
                    ui,
                    t(
                        "Очень длинное имя примера для проверки обрезки многоточием",
                        "A very long example name to check ellipsis fitting",
                    ),
                    FontId::proportional(13.0),
                    200.0,
                );
                ui.label(fitted);
                w::mono(ui, "fit_to_width ≤ 200", None);
            });
        });

        ui.add_space(12.0);
        w::card(ui, |ui| {
            w::card_title(ui, Icon::Window, t("Диалоги · dialogs_ext", "Dialogs · dialogs_ext"));
            ui.horizontal_wrapped(|ui| {
                if w::button(ui, Kind::Secondary, None, t("Диалог с футером…", "Dialog with a footer…")).clicked()
                {
                    self.ext_dialog_open = true;
                }
                if w::button(ui, Kind::Secondary, None, t("Подтверждение…", "Confirmation…")).clicked()
                {
                    self.ext_confirm_open = true;
                }
                if w::button(ui, Kind::Secondary, None, t("О программе…", "About…")).clicked() {
                    self.ext_about_open = true;
                }
            });
            ui.add_space(4.0);
            w::mono(
                ui,
                &format!("dialog_scroll_h(600, 240, 120) = {:.0}", dialogs_ext::dialog_scroll_h(600.0, 240.0, 120.0)),
                None,
            );
            w::note(
                ui,
                t(
                    "Узкий кадр, прокручиваемая середина и закреплённый футер: высота окна меньше желаемой — поля прокручиваются, кнопки остаются.",
                    "Narrow frame, scrolling middle and a pinned footer: on a short window the fields scroll and the buttons stay.",
                ),
            );
        });

        if self.ext_help_open {
            let total = help_items.len() + 1;
            if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                self.ext_help_open = false;
                self.ext_help_focus = 0;
            } else {
                let mut focus = self.ext_help_focus;
                if ui.input(|i| i.key_pressed(egui::Key::Tab) || i.key_pressed(egui::Key::ArrowDown)) {
                    focus = (focus + 1) % total;
                }
                if ui.input(|i| i.key_pressed(egui::Key::ArrowUp)) {
                    focus = (focus + total - 1) % total;
                }
                if focus != self.ext_help_focus {
                    self.ext_help_focus = focus;
                    self.ext_help_scroll = true;
                }
            }
        }
        if self.ext_help_open {
            let closed = hints_ext::help_panel(
                ui,
                &hints_ext::HelpPanel {
                    title: t("Клавиши", "Keys"),
                    close_label: t("Закрыть помощь", "Close help"),
                    note: t("Esc — закрыть помощь", "Esc — close help"),
                    items: &help_items,
                    content: ui.ctx().content_rect(),
                    focus: self.ext_help_focus,
                    scroll_focus: self.ext_help_scroll,
                    reserved_bottom_h: 48.0,
                    id_salt: "demo-ext-help",
                },
            );
            self.ext_help_scroll = false;
            if closed {
                self.ext_help_open = false;
                self.ext_help_focus = 0;
            }
        }
    }

    /// Диалоги `dialogs_ext` витрины: вызываются из [`Self::ui`], пока открыты.
    fn extension_dialogs(&mut self, ctx: &egui::Context) {
        let ru = crate::lang::language(ctx) == Lang::Ru;
        let t = |ru_text: &'static str, en_text: &'static str| if ru { ru_text } else { en_text };
        if self.ext_dialog_open {
            let mut primary = false;
            let mut cancel = false;
            let outcome = dialogs_ext::dialog(
                ctx,
                dialogs_ext::DialogSpec {
                    id: "demo-ext-dialog",
                    title: Some(t("Пример диалога", "Dialog example")),
                    content_width: 340.0,
                    desired_scroll_h: 180.0,
                    scroll_offset: 0.0,
                },
                |ui| {
                    w::note(ui, t("Закреплённая строка над прокруткой", "Pinned line above the scroll"));
                    18.0
                },
                |ui| {
                    controls_ext::text_field(
                        ui,
                        "demo-ext-dialog-text",
                        &mut self.ext_dialog_text,
                        false,
                        false,
                        t("Значение", "Value"),
                    );
                    ui.add_space(8.0);
                    for i in 1..=6 {
                        w::note(ui, format!("{} {i}", t("Строка примера", "Example line")));
                        ui.add_space(4.0);
                    }
                },
                |ui| {
                    ui.add_space(12.0);
                    let (done, dismissed) =
                        dialogs_ext::dialog_buttons(ui, ctx, t("Готово", "Done"), true, Kind::Primary);
                    primary = done;
                    cancel = dismissed;
                },
            );
            if outcome.closed || cancel {
                self.ext_dialog_open = false;
            }
            if primary {
                self.ext_dialog_open = false;
                self.toasts.push(t("Диалог завершён", "Dialog done"), Tone::Success);
            }
        }
        if self.ext_confirm_open {
            match dialogs_ext::confirm(
                ctx,
                "demo-ext-confirm",
                t("Удалить пример?", "Delete the example?"),
                320.0,
                |ui| {
                    w::note(
                        ui,
                        t(
                            "Будет удалён файл example.txt. Действие нельзя отменить.",
                            "example.txt will be deleted. This cannot be undone.",
                        ),
                    );
                },
                t("Удалить", "Delete"),
                true,
            ) {
                Some(true) => {
                    self.ext_confirm_open = false;
                    self.toasts.push(t("Пример удалён", "Example deleted"), Tone::Danger);
                }
                Some(false) => self.ext_confirm_open = false,
                None => {}
            }
        }
        if self.ext_about_open {
            let outcome = dialogs_ext::about(
                ctx,
                dialogs_ext::AboutSpec {
                    id: "demo-ext-about",
                    content_width: 320.0,
                    name: "Example",
                    version: "0.1.0",
                    tagline: t("Вымышленная программа для витрины", "A fictional showcase program"),
                    texture: None,
                    fallback_icon: Icon::File,
                    repository: "",
                    status: Some(t("Установлена последняя версия", "The latest version is installed")),
                    check_enabled: true,
                },
            );
            if outcome.check_clicked {
                self.toasts.push(t("Обновлений нет", "No updates"), Tone::Success);
            }
            if outcome.closed {
                self.ext_about_open = false;
            }
        }
    }
}

fn commits(ui: &mut Ui) {
    let p = Palette::of(ui);
    let rows = [
        ("3f9a1c2", "Заметки к выпуску 0.3.1", "2 ч назад"),
        ("b71e04d", "Поиск по списку с подсказками", "5 ч назад"),
        ("8c2d5a7", "Настройки: тема и язык применяются сразу", "вчера"),
        ("e4a90f3", "Тесты разбора конфигурации", "вчера"),
        ("17d6b8e", "Обновление зависимостей", "2 дня назад"),
    ];
    w::card(ui, |ui| {
        for (i, (hash, message, when)) in rows.iter().enumerate() {
            if i > 0 {
                w::divider(ui);
            }
            ui.horizontal(|ui| {
                ui.set_min_height(30.0);
                w::mono(ui, hash, Some(p.accent_text));
                ui.add_space(6.0);
                ui.label(*message);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| w::note(ui, *when));
            });
        }
    });
}

fn dependencies(ui: &mut Ui) {
    let p = Palette::of(ui);
    let rows = [
        ("eframe", "0.36.2", "0.36.2", None),
        ("tokio", "1.47.1", "1.48.0", Some(("совместимо", Tone::Success))),
        ("russh", "0.63.0", "0.64.1", Some(("ломающее", Tone::Warning))),
        ("rustls", "0.23.31", "0.23.32", Some(("RUSTSEC-2026-0117", Tone::Danger))),
    ];
    w::card(ui, |ui| {
        egui::Grid::new("deps").num_columns(4).spacing(Vec2::new(28.0, 10.0)).min_col_width(80.0).show(ui, |ui| {
            for head in ["Крейт", "Сейчас", "Последняя", ""] {
                w::section_label(ui, head);
            }
            ui.end_row();
            for (name, now, last, status) in rows {
                w::mono(ui, name, Some(p.text));
                w::mono(ui, now, None);
                w::mono(ui, last, None);
                match status {
                    Some((text, tone)) => w::badge(ui, text, tone),
                    None => w::badge(ui, "актуально", Tone::Neutral),
                };
                ui.end_row();
            }
        });
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            w::button(ui, Kind::Secondary, Some(Icon::ArrowUp), "Обновить совместимые");
            w::note(ui, "Потом прогоню тесты; красные — верну Cargo.lock.");
        });
    });
}

fn releases(ui: &mut Ui) {
    w::card(ui, |ui| {
        for (i, (tag, when, assets)) in
            [("v0.3.0", "23.09.2026", "3 файла"), ("v0.2.0", "18.09.2026", "2 файла")].iter().enumerate()
        {
            if i > 0 {
                w::divider(ui);
            }
            ui.horizontal(|ui| {
                ui.set_min_height(30.0);
                w::badge(ui, tag, if i == 0 { Tone::Accent } else { Tone::Neutral });
                ui.label(*when);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    w::button(ui, Kind::Ghost, Some(Icon::Download), assets);
                });
            });
        }
    });
}
