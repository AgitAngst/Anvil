# Запуск окна одной точкой входа (`anvil-gpui::bootstrap`)

Программа-потребитель зависит только от набора: пины GPUI и платформенного
бэкенда держит манифест самого крейта `anvil-gpui` (наследования workspace
в нём нет — крейт самодостаточен для path- и git-потребителя вне workspace
набора), потребитель их не выводит и не повторяет. Типы GPUI берутся
реэкспортом `anvil_gpui::gpui`, платформа — `anvil_gpui::gpui_platform`
(точка входа `anvil_gpui::application`).

Потребитель берёт **дерево репозитория Anvil целиком** (path или git на
дерево), а не копию одного каталога крейта: у набора есть optional
path-зависимость на соседний крейт `anvil-wallpaper` (фича `wallpaper`,
модуль обоев), и cargo читает её манифест на этапе резолва даже при
выключенной фиче — отдельная копия одного крейта вне дерева не
резолвится вовсе (проверено standalone-копией, EXIT=101; см.
`docs/WALLPAPERS.md`). Внутри дерева репозитория ядро без фичи `wallpaper`
собирается и тестируется без обоев; значок панели задач (`taskbar`)
фичей не гейтится и доступен по умолчанию.

Известные требования: Rust **1.100.1** (пин — `rust-toolchain.toml` в
workspace набора; у внешнего потребителя свой toolchain должен быть не
старше и собирать GPUI 0.3.0) и **gpui / gpui_platform 0.3.0** (пины
`=0.3.0` в манифесте крейта, платформенные фичи `font-kit`/`wayland`/`x11`
включены там же). Свой `[workspace]` потребитель заводить не обязан.

```toml
[dependencies]
anvil-gpui = { path = "../anvil-gpui/crates/anvil-gpui" }
# необязательно, как в anvil-ui: сериализация KitSettings/ThemeChoice/Lang/AccentChoice
anvil-gpui = { path = "../anvil-gpui/crates/anvil-gpui", features = ["serde"] }
# обои (модуль anvil_gpui::wallpaper): только с фичей; по умолчанию выключена
anvil-gpui = { path = "../anvil-gpui/crates/anvil-gpui", features = ["wallpaper"] }
```

Путь ведёт в дерево репозитория целиком (см. выше): копировать один
каталог крейта нельзя — резолв упадёт на манифесте `anvil-wallpaper`.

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
`plum`), `contrast: ContrastChoice` (`system`/`normal`/`highcontrast`/
`highcontrastlight`/`highcontrastdark` — без разделителей, по умолчанию
`system`; ручные контрастные варианты старше и темы, и флага ОС),
`custom_accent: Option<CustomAccent>` (произвольный акцент
`{dark_fill, light_fill}` числами `0xRRGGBB`; задан — старше пресетного
`accent`, `None` в файл не пишется), `reduced_motion: Option<bool>`
(ручное «меньше движения»; задан — старше системного флага, `None` решает
система и в файл не пишется), `zoom: Zoom` (`100`/`125`/`150` — масштаб
интерфейса, по умолчанию 100 %). По умолчанию: тема и язык системы, акцент
синий, контраст за системой, без произвольного акцента и ручного движения,
масштаб 100 %.
С фичей `serde` строковые поля сериализуются и читаются **только в нижнем
регистре** (`rename_all = lowercase`: `dark`, `highcontrastdark` — именно
так; `Dark`/`SYSTEM` при чтении отвергаются), а `zoom` — исключение:
числом-процентом (`100`/`125`/`150`), не строкой, иной процент при чтении
отвергается. Отсутствующие поля при чтении берут значения по умолчанию
(`#[serde(default)]` на структуре; `zoom` без поля — 100 %) — файл настроек
программы хранит сама, набор файл не читает и не пишет.

Запуск без своих настроек — `run_default(title, make_view)`; ручной путь
(своё приложение, несколько окон) — `install(cx, &settings)` +
`open_kit_window(cx, config, settings, make_view)` либо прежний
`application().run(...)` с `install_tab_cycle`/`apply_system_motion`.

## Окно маленькой быстрой программы

`WindowConfig` ставит стартовое окно; модуль `anvil_gpui::window` — то же
в рантайме. Все размеры конфига — при масштабе 100 %; `bounds` (позиция +
размер) применяется как есть.

```rust
use std::path::PathBuf;
use anvil_gpui::bootstrap::WindowConfig;
use anvil_gpui::gpui::{Bounds, point, px, size};
use anvil_gpui::{Zoom, run_with};

let config = WindowConfig {
    title: "Быстрое окно".into(),
    width: 420.0, height: 300.0,          // при 100 %
    min_width: 320.0, min_height: 180.0,
    max_width: Some(560.0), max_height: Some(520.0),
    bounds: Some(Bounds::new(point(px(140.0), px(90.0)), size(px(420.0), px(300.0)))),
    always_on_top: true,                  // GPUI 0.3.0 не умеет — ставит набор
    skip_taskbar: true,                   // без кнопки в панели задач
    icon_path: Some(PathBuf::from("app.ico")),
    resizable: false,
    client_chrome: false,                   // своя шапка окна вместо нативной (§ ниже)
    background: Some(/* gpui::Rgba фона корня */),
    zoom: Zoom::P100,                     // стартовый масштаб размера окна
    ..WindowConfig::default()
};
run_with(config, settings, make_view);    // settings.zoom храните тем же
```

Своя (клиентская) шапка окна — `client_chrome: true`: нативная подпись
Windows убирается (`appears_transparent`, клиентская область — всё окно;
название окна при этом сохраняется — это имя окна для ОС), а корень набора
рисует полосу высотой `CLIENT_TITLEBAR_H` × zoom: слева название окна и
зона перетаскивания (двойной щелчок разворачивает), справа кнопки
«свернуть»/«развернуть»/«закрыть» (у `resizable: false` — только крестик,
с отступом от правого края); клик и наведение ведут зоны управления
платформы. Высоту шапки программа прибавляет к запрашиваемым размерам
окна сама — поля `width`/`height` конфига её не учитывают.

Оговорка про максимум: `max_width`/`max_height` ограничивают стартовый и
программный размер (`effective_size`, `resize_to_fit_height`, `apply_zoom`),
но НЕ пользовательское перетаскивание рамки при `resizable=true` — у GPUI
0.3.0 есть `window_min_size`, а поля максимума нет, и потолок рамке не
ставится. Жёсткий потолок получается только при `resizable=false`.

Что из этого даёт GPUI 0.3.0, а что — набор (проверено по коду gpui):
`is_resizable`, минимум, полупрозрачный фон и стартовая граница — опции
GPUI; максимума, движения окна, always-on-top, панели задач и значка на
Windows в API нет — их применяет Win32-помощник `anvil_gpui::window`
(поверх всех, стиль без панели задач, позиция, `WM_SETICON` из `.ico`)
сразу после создания окна; вне Windows эти строки возвращают ошибку
`Unsupported` (в `open_kit_window` ошибка пишется в журнал, окно
открывается как обычно).

В рантайме, из обработчиков вида:

- `resize_to_fit_height(window, measured_h, min_h, max_h)` — высота по
  содержимому при фиксированной ширине. Замер — GPUI: обёртке содержимого
  ставят `.on_children_prepainted(|bounds, ..| сохранить bounds[0].height)`,
  в следующем рендере зовут эту функцию; та же высота повторно окно не трогает.
- `apply_zoom(window, zoom, base_size_100, min_100, max_100)` + тот же zoom
  в `KitSettings` (`KitSettings::update(cx, |s| s.zoom = Zoom::P125)`):
  окно парно ресайзится, корень набора ставит `set_rem_size`, вид свои px
  пересчитывает через `zoom.scaled(..)`. Масштабы — только 100/125/150 %.
- `set_always_on_top(window, on)`, `set_skip_taskbar(window, skip)`,
  `set_window_icon(window, path)`, `set_window_bounds(window, bounds)` —
  обратимо, функцией на каждое свойство.

Живой стенд всего этого — пример `examples/window.rs` в крейте набора
(окно 140,90 поверх всех, без панели задач; строки, масштаб и переключатели
щёлкаются в самом окне).

Известная кверка GPUI 0.3.0 на Windows (проверено стендом при 125 % дисплея):
стартовые границы при создании трактуются в физических px, а
`Window::resize` — в логических, поэтому до первого программного resize
окно уже заданного на бумаге; дальше всё сходится. Позиция‑«якорь» при этом
остаётся заданной. Замерено стендом: старт 140,90 420×300 → внешнее окно
133,72 434×330 (с рамкой); после zoom 125 % — 674 px шириной, zoom 150 % —
806 px.
