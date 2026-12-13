# anvil-d3d — окно egui на Direct3D 11

Крейт набора `crates/anvil-d3d` (с набора 0.7.0): окно egui без eframe — свой цикл (winit + egui-winit)
и свой рисовальщик мешей egui на Direct3D 11. Только Windows; на других системах крейт пустой.
Появился в Kamerton (окно микшера у трея), перенесён в набор 22.10.2026.

## Зачем

На маленьком окне главная статья памяти — графика. Замер в Kamerton (своя память процесса окна
360 × 405, release, видеокарта AMD, Windows 10):

| Чем рисует | Своя память | Открытие окна |
|---|---|---|
| eframe + wgpu (по умолчанию) | 546–558 МБ | — |
| eframe + wgpu dx12 / vulkan | 433 / 434 МБ | — |
| eframe + OpenGL (glow) | ~110 МБ | ~0,4 с |
| **anvil-d3d** | **~26 МБ** | **~0,2 с** |

Голые устройства без egui (сверх пустого процесса): D3D11 +4 МБ, D3D12 +30, OpenGL +43, Vulkan +58.

Брать, когда окно маленькое или живёт недолго (всплывашки, трей, быстрый запуск). Большие окна с
несколькими viewport и прочим из eframe — на eframe.

## Как пользоваться

```rust
struct App;
impl anvil_d3d::Content for App {
    fn ui(&mut self, ui: &mut egui::Ui) {
        egui::CentralPanel::default().show(ui, |ui| ui.label("Привет"));
    }
}
let config = anvil_d3d::Config { title: "App".into(), size: [420.0, 220.0], ..Default::default() };
anvil_d3d::run(config, Box::new(|ctx, hwnd| {
    anvil_ui::install(ctx, anvil_ui::Accent::BLUE, anvil_ui::ThemeChoice::System);
    Ok(Box::new(App) as Box<dyn anvil_d3d::Content>)
}))?;
```

- `Config`: заголовок, логический размер, место (физические пиксели; всплывашка, которая ставит себя
  сама, — `Some([-32000, -32000])`), рамка, изменение размера, поверх всех, без кнопки на панели задач, `active` — давать
  окну фокус при показе (по умолчанию да). `Config::popup(title, size)` — готовая всплывашка: без рамки, поверх всех, без
  кнопки на панели задач, не берёт фокус, создаётся за экранами.
- `Content::window_event(&WindowEvent)` — событие окна до egui: так ловятся нажатия, которых egui не отдаёт (медиа-клавиши
  громкости — `KeyboardInput` с `KeyCode::AudioVolumeUp`); `anvil_d3d::WindowEvent` — тот же `winit`, что у крейта.
- `make` получает контекст egui и HWND окна — для своих вызовов Win32 (место, регион углов, фокус).
- `run_with_options(config, options, make)` — тот же цикл с `WindowOptions` (наименьший/наибольший
  внутренний размер, логическая позиция, центрирование по основному монитору, значок `Icon`)
  и `make(&ctx, WindowHandle)`: безопасная ручка окна на `Weak<Window>` — `set_inner_size`/
  `set_limits` (логические точки × переданный `pixels_per_point` в физические) и `set_topmost`;
  после уничтожения окна методы — no-op, ручного HWND не требуется. `Config`/`Make`/`run` прежние.
- Экранный диктор (AccessKit): крейт включает feature `accesskit` у существующего `egui-winit`
  (прямой зависимости `accesskit` нет), адаптер — `egui_winit::accesskit_winit`. В `resumed` после
  создания состояния и до показа окна (окно ещё скрыто) цикл зовёт
  `state.init_accesskit(el, &window, proxy)` тем же `EventLoopProxy`, что и перерисовки: события
  диктора приходят в цикл как второй вариант пользовательского события `Wake::AccessKit` рядом
  с `Wake::Repaint`, а оконные события адаптер видит сам — `State::on_window_event` зовёт его
  `process_event`. Обработку ведёт `Shell::on_accesskit_event`, зеркаля поведение eframe:
  запрос начального дерева включает AccessKit в egui (`enable_accesskit`) и перерисовывает кадр
  синхронно, действие уходит в egui (`on_accesskit_action_request`) и перерисовывается следующим
  кадром, деактивация выключает AccessKit (`disable_accesskit`) без перерисовки; дальше обычный
  кадр в `redraw` через `handle_platform_output` опускает дерево в адаптер
  (`accesskit.update_if_active`). Если состояния окна ещё нет, событие отбрасывается.
- `Content::clear` — цвет фона кадра (по умолчанию `panel_fill`); для окна набора — `Palette::card` или
  `Palette::bg`.
- Закрыть — `ViewportCommand::Close`; снимок кадра — `ViewportCommand::Screenshot`, ответ — событие
  `egui::Event::Screenshot` на следующем кадре (снимается до `Present`). Пример:
  `cargo run -p anvil-d3d --example hello -- --snap out.ppm [--dark]`.

### Повторное открытие окон

- `run` и `run_with_options` — тонкие адаптеры к одному внутреннему запуску
  `run_inner(config, options, make)`: `Shell` получает `WindowOptions` и внутренний `make`
  (`&Context`, `WindowHandle`, HWND), а `run` передаёт `WindowOptions::default`, игнорируя ручку.
- Цикл winit хранится в `thread_local` (`EVENT_LOOP`): первый вызов с потока создаёт `EventLoop`,
  следующие вызовы с того же потока берут тот же экземпляр и запускают его через
  `run_app_on_demand`. Окна можно открывать подряд в любом сочетании `run` и `run_with_options`,
  если каждый вызов — с того же потока и предыдущее окно уже закрыто.
- Повторный вход, пока окно работает (например, вызов из `Content::ui`), возвращает ошибку, а не
  открывает второе окно: `run_inner` сначала смотрит флаг `RUNNING` и отдаёт
  `Err("anvil_d3d: a window is already running")`; занятый `RefCell` хранилища даёт
  `Err("anvil_d3d: called re-entrantly")`. Флаг ставит `RunningGuard` на время цикла и снимает его
  в `Drop`, в том числе при панике содержимого.
- Хранилище — на поток: с другого потока сохранённый цикл недоступен, и `run_inner` попытается
  создать `EventLoop` для этого потока; ошибку создания winit возвращает как `Err(e.to_string())`.
- После завершения цикла ресурсы снимаются до возврата наружу, в этом порядке: рисовальщик
  (`painter`), состояние egui-winit (`state`) и содержимое (`content`) — до окна (`window`):
  цепочка обмена D3D11 привязана к HWND закрытого окна. Приоритет ошибок: ошибка
  `run_app_on_demand` важнее `Shell::error` от `fail`; без ошибки цикла возвращается `Shell::error`,
  если она была, иначе `Ok(())`.
- События окна с `WindowId`, не совпадающим с текущим окном оболочки, игнорируются: сообщения,
  оставшиеся от прошлой серии, новому содержимому не достаются. Для AccessKit та же проверка стоит
  в начале `on_accesskit_event`: событие с `event.window_id`, не равным id текущего окна, в его
  состояние не уходит. При повторном открытии каждое окно получает новый `Shell` с proxy от
  переиспользованного цикла и новый адаптер в своём `resumed`, поэтому события прошлой серии
  отсекаются проверкой `WindowId` по обоим каналам — оконному и AccessKit.
- Пример `two_windows` (`cargo run -p anvil-d3d --example two_windows`) открывает два окна подряд
  в одном процессе: первое — через `run`, второе — через `run_with_options` с минимальным размером
  320 × 160 и центрированием; его содержимое само закрывает окно в `after_present` после трёх
  показанных кадров (иначе просит следующий кадр), человека для этого не нужно. Подписи в примере
  только служебные («one»/«two», «smoke»).

## Окно наготове (всплывашка у трея)

Как в Kamerton (и EarTrumpet): окно создаётся при старте и не уничтожается — открывается за 5–10 мс.

- В `make` сразу закрыть окно плащом DWM (`DwmSetWindowAttribute(DWMWA_CLOAK, TRUE)`): цикл покажет его
  после первого кадра, но видно его не будет. Первый кадр нарисовать с настоящим содержимым — прогрев
  шрифтов, текстур, значков; в `Content::after_present` первого кадра — `ShowWindow(SW_HIDE)`.
- Открыть из другого потока: `ShowWindow(SW_SHOWNOACTIVATE)` (под плащом) и `InvalidateRect` — спрятанному
  окну Windows не шлёт WM_PAINT, а побудка egui (`request_repaint`) после кадра спрятанного окна может не
  дойти. В кадре — поставить окно на место; в `after_present` — снять плащ и дать фокус.
- Закрыть — плащ и `SW_HIDE`; `Content::close_requested` вернуть `false`, чтобы Alt+F4 только прятал.
- Щелчок по значку, снявший фокус с окна, не должен открыть его снова: не открывать ~300 мс после закрытия.

## Как устроено

- Окно создаётся спрятанным; первый кадр рисуется сразу (невидимому окну Windows не шлёт WM_PAINT) и
  только после него окно показывается — без белой вспышки и уже на своём месте.
- Кадры — только по запросу egui: `set_request_repaint_callback` будит цикл winit из любого потока,
  `request_repaint_after` — через `ControlFlow::WaitUntil`. В покое цикл спит.
- Рисовальщик: устройство D3D11 (уровень 11_0), цепочка кадров flip-discard B8G8R8A8, размер буферов
  подгоняется к окну. Один шейдер (`D3DCompile` при запуске). Цвета egui — sRGB с умноженной альфой,
  смешивание в гамме (ONE / INV_SRC_ALPHA), текстуры R8G8B8A8_UNORM — как у egui_glow. Все сетки кадра —
  в одни динамические буферы, рисуются кусками со своими ножницами и текстурой.

## Чего нет

- Нескольких viewport (`show_viewport_*`), `PaintCallback`, MSAA, sRGB-буфера кадра.
- Сохранения состояния окна (`persistence`) и `ViewportCommand` кроме `Close` и `Screenshot`.
- Отдельных настроек AccessKit в `Config`/`WindowOptions` нет: адаптер включается сам в `resumed`
  (см. «Экранный диктор» выше), программа только рисует виджеты с доступными именами.
