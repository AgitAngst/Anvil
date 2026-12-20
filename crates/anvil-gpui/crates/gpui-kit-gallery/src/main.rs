//! Исполняемый пример витрины: разбирает флаги командной строки и
//! открывает витрину библиотечной [`open_gallery`] — вся сцена живёт в
//! `lib.rs` этого крейта, здесь только точка входа процесса.
//!
//! Флаги: `--light|--dark|--system`, `--ru|--en`, `--motion` (страница
//! движения), `--reduced`. Без флагов — тема и язык системы.
//!
//! `cargo run -p gpui-kit-gallery -- --dark --ru [--motion] [--reduced]`

use anvil_gpui::motion::apply_system_motion;
use anvil_gpui::{KitFocus, Lang, ThemeChoice, system_language};
use gpui::App;
use gpui_kit_gallery::{GallerySettings, open_gallery};
use gpui_platform::application;

fn main() {
    let mut theme = ThemeChoice::System;
    let mut lang = system_language();
    let mut page = 0usize;
    let mut reduced = false;
    for arg in std::env::args().skip(1) {
        match arg.as_str() {
            "--light" => theme = ThemeChoice::Light,
            "--dark" => theme = ThemeChoice::Dark,
            "--system" => theme = ThemeChoice::System,
            "--ru" => lang = Lang::Ru,
            "--en" => lang = Lang::En,
            "--motion" => page = 1,
            "--reduced" => reduced = true,
            other => eprintln!("unknown argument: {other}"),
        }
    }
    let settings = GallerySettings {
        theme,
        lang,
        page,
        reduced_motion: reduced.then_some(true),
    };
    application().run(move |cx: &mut App| {
        // Установка уровня приложения, а не окна: цикл Tab и системное
        // движение ставит только пример; библиотека витрины их не трогает
        // (в shell это делает сам shell ещё до открытия витрины).
        KitFocus::install(cx);
        apply_system_motion(cx);
        open_gallery(cx, settings).detach_and_log_err(cx);
        cx.activate(true);
    });
}
