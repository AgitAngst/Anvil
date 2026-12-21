#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

use anvil_gpui::gpui::prelude::*;
use anvil_gpui::gpui::{Context, Window, div, px};
use anvil_gpui::{KitSettings, Lang, ThemeChoice, run, sizes, system_language, typography};

struct Home;

impl Render for Home {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let settings = KitSettings::of(cx);
        let palette = settings.palette(window);
        let message = match settings.language {
            Lang::Ru => "Добро пожаловать!",
            Lang::En => "Welcome!",
        };
        div()
            .size_full()
            .bg(palette.bg)
            .text_color(palette.text)
            .font(typography::SCREEN_TITLE.font())
            .text_size(typography::SCREEN_TITLE.size_px())
            .p(px(sizes::BAR_PAD_X))
            .child(message)
    }
}

fn main() {
    let mut settings = KitSettings { language: system_language(), ..KitSettings::default() };
    for arg in std::env::args().skip(1) {
        match arg.as_str() {
            "--ru" => settings.language = Lang::Ru,
            "--en" => settings.language = Lang::En,
            "--light" => settings.theme = ThemeChoice::Light,
            "--dark" => settings.theme = ThemeChoice::Dark,
            _ => eprintln!("Unknown argument: {arg}"),
        }
    }
    run(env!("CARGO_PKG_NAME"), settings, |_, _, cx| cx.new(|_| Home));
}
