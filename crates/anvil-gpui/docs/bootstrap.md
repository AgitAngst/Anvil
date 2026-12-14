# Запуск окна одной точкой входа (`anvil-gpui::bootstrap`)

Программа-потребитель зависит только от набора: пины GPUI и платформенного
бэкенда держит workspace набора, потребитель их не выводит и не повторяет.
Типы GPUI берутся реэкспортом `anvil_gpui::gpui`, платформа —
`anvil_gpui::gpui_platform` (точка входа `anvil_gpui::application`).

```toml
[dependencies]
anvil-gpui = { path = "../anvil-gpui/crates/anvil-gpui" }
# Необязательно, как в anvil-ui: сериализация настроек — тот же ключ,
# но с features = ["serde"] вместо строки выше.
```

## Минимум: 20 строк

```rust
use anvil_gpui::gpui::prelude::*;
use anvil_gpui::gpui::{Context, Window, div, px};
use anvil_gpui::{KitSettings, ThemeChoice, run};

struct View {
    clicks: u32,
}

impl Render for View {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = KitSettings::of(cx).palette(window);
        div().size_full().bg(palette.bg).p(px(16.0))
            .child(format!("Нажатий: {}", self.clicks))
    }
}

fn main() {
    let settings = KitSettings { theme: ThemeChoice::System, ..KitSettings::default() };
    run("Моя программа", settings, |_s, _w, cx| cx.new(|_| View { clicks: 0 }));
}
```

Живой потребитель этого API — `crates/window-example` в этом workspace:
у него нет прямых зависимостей от `gpui`/`gpui_platform`, тема и язык
переключаются на ходу так же, как в примере выше.

## Что ставит `run`

- Платформа (`gpui_platform::application`) и одно окно по умолчанию с
  заголовком: центрированное `1440×900`, минимум `1040×640`
  (`WindowConfig` — свои размеры, `window_options(title, cx)` — для ручного
  `open_window`).
- `KitFocus::install` — цикл Tab на приложение (идемпотентно).
- Системное «меньше движения»: `apply_system_motion` при старте и
  `apply_system_motion_now` при возврате окну фокуса.
- Подписка на смену системной темы: вид перерисовывается, только пока
  выбор `ThemeChoice::System`; явные `Light`/`Dark` всегда старше.
- Корень окна (`KitRoot`): фон палитры, шрифт набора и обработчики
  `FocusNext`/`FocusPrev` — виду потребителя их ставить не нужно.

Вид ставится замыканием `make_view`: ему готовыми приходят настройки;
дальше в рендере настройки читаются одной строкой
`KitSettings::of(cx)`, палитра — `settings.palette(window)` (акцент по
`settings.accent`, по умолчанию синий `AccentChoice::Blue`), а компоненты
набора получают готовую палитру аргументом, как раньше. Переключение темы
или языка на ходу: `KitSettings::update(cx, |s| s.theme = ThemeChoice::Dark)`
и `cx.notify()`.

## Настройки (`KitSettings`, образец — `CommonSettings` из `anvil-ui`)

Поля: `theme: ThemeChoice` (`system`/`light`/`dark`), `language: Lang`
(`ru`/`en`), `accent: AccentChoice` (`violet`/`amber`/`teal`/`rose`/`blue`/
`plum`). По умолчанию: тема и язык системы, акцент синий. С фичей `serde`
все поля сериализуются в нижнем регистре, отсутствующие поля при чтении
берут значения по умолчанию — файл настроек программы хранит сама,
набор файл не читает и не пишет.

Запуск без своих настроек — `run_default(title, make_view)`; ручной путь
(своё приложение, несколько окон) — `install(cx, &settings)` +
`open_kit_window(cx, config, settings, make_view)` либо прежний
`application().run(...)` с `install_tab_cycle`/`apply_system_motion`.
