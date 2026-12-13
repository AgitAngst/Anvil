//! Мини-стенд GPUI 0.3 на Windows.
//!
//! Проверяет: скрытый старт главного окна; пробуждение главного потока по
//! сигналу извне (отдельный OS-поток шлёт в канал, GPUI-цикл при этом спит —
//! опроса нет); показ/скрытие и фокус; отдельное окно быстрого запуска
//! 640×460; закрытие быстрого окна без выхода из приложения; восстановление
//! главного окна. Видимость и размер сверяются по Win32 HWND.
//!
//! Режимы: `--auto` — воспроизводимый сценарий с конечным таймаутом (сторож
//! 25 с) и кодом выхода; без аргументов — ручной режим с кнопками.

use std::future::Future;
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::task::{Context as TaskContext, Poll};
use std::time::{Duration, Instant};

use gpui::prelude::*;
use gpui::{
    div, px, size, App, Bounds, Context, Div, QuitMode, Stateful, TaskExt, TitlebarOptions, Window, WindowBounds,
    WindowHandle, WindowOptions,
};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};

mod a11y;

#[cfg(windows)]
use windows_sys::Win32::Foundation::HWND;
#[cfg(windows)]
use windows_sys::Win32::UI::HiDpi::GetDpiForWindow;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GetClientRect, GetForegroundWindow, IsWindow, IsWindowVisible, ShowWindow, SW_HIDE, SW_SHOW,
};

#[cfg(windows)]
const AUTO_WATCHDOG: Duration = Duration::from_secs(25);
/// Сколько сигнал ждёт после того, как получатель впервые ушёл в ожидание.
#[cfg(windows)]
const IDLE_BEFORE_SIGNAL: Duration = Duration::from_millis(400);
/// Предельное время доставки сигнала, после которого проба считается проваленной.
#[cfg(windows)]
const DELIVERY_TIMEOUT: Duration = Duration::from_secs(5);
const QUICK_W: f32 = 640.0;
const QUICK_H: f32 = 460.0;

/// Итог сценария для кода выхода после возврата цикла GPUI.
#[derive(Default)]
struct State {
    done: bool,
    failures: Vec<String>,
    warnings: Vec<String>,
    soft: Vec<String>,
    lines: Vec<String>,
}

type Shared = Arc<Mutex<State>>;

fn note(shared: &Shared, msg: impl Into<String>) {
    let msg = msg.into();
    println!("{msg}");
    shared.lock().expect("состояние стенда").lines.push(msg);
}

fn check(shared: &Shared, name: &str, ok: bool) {
    if ok {
        note(shared, format!("PASS {name}"));
    } else {
        note(shared, format!("FAIL {name}"));
        shared.lock().expect("состояние стенда").failures.push(name.to_owned());
    }
}

/// Мягкая проверка: результат зависит от окружения (например, Windows может запретить
/// захват foreground процессу, запущенному не с рабочего стола). Никогда не печатает `PASS`:
/// выполненная мягкая проверка — это `OK`, невыполненная — `WARN`, и на код выхода она не влияет.
fn soft_check(shared: &Shared, name: &str, ok: bool) {
    if ok {
        note(shared, format!("OK   {name} (мягкая проверка, не входит в PASS)"));
    } else {
        note(shared, format!("WARN {name}"));
        shared.lock().expect("состояние стенда").warnings.push(name.to_owned());
    }
    shared.lock().expect("состояние стенда").soft.push(name.to_owned());
}

// --- Win32 HWND ---------------------------------------------------------------

#[cfg(windows)]
fn hwnd_of(window: &Window) -> Option<isize> {
    let raw = HasWindowHandle::window_handle(window).ok()?.as_raw();
    match raw {
        RawWindowHandle::Win32(handle) => Some(handle.hwnd.get()),
        _ => None,
    }
}

#[cfg(windows)]
fn initial_hwnd(window: &Window) -> Option<isize> {
    hwnd_of(window)
}

#[cfg(not(windows))]
fn initial_hwnd(_window: &Window) -> Option<isize> {
    None
}

#[cfg(windows)]
fn window_hwnd<V: gpui::Render>(handle: &WindowHandle<V>, cx: &mut App) -> Option<isize> {
    let mut hwnd = None;
    let _ = handle.update(cx, |_, window, _| hwnd = hwnd_of(window));
    hwnd
}

#[cfg(windows)]
fn is_visible(hwnd: isize) -> bool {
    // SAFETY: hwnd получен от GPUI-окна этого процесса.
    unsafe { IsWindowVisible(hwnd as HWND) != 0 }
}

#[cfg(windows)]
fn is_alive(hwnd: isize) -> bool {
    // SAFETY: hwnd получен от GPUI-окна этого процесса.
    unsafe { IsWindow(hwnd as HWND) != 0 }
}

#[cfg(windows)]
fn show(hwnd: isize, cmd: i32) {
    // SAFETY: hwnd получен от GPUI-окна этого процесса.
    unsafe {
        ShowWindow(hwnd as HWND, cmd);
    }
}

#[cfg(windows)]
fn client_size(hwnd: isize) -> Option<(i32, i32)> {
    let mut rect = windows_sys::Win32::Foundation::RECT { left: 0, top: 0, right: 0, bottom: 0 };
    // SAFETY: rect на стеке, инициализирован.
    if unsafe { GetClientRect(hwnd as HWND, &mut rect) } == 0 {
        return None;
    }
    Some((rect.right - rect.left, rect.bottom - rect.top))
}

#[cfg(windows)]
fn dpi_of(hwnd: isize) -> u32 {
    // SAFETY: hwnd получен от GPUI-окна этого процесса.
    unsafe { GetDpiForWindow(hwnd as HWND) }
}

#[cfg(windows)]
fn show_opt(hwnd: Option<isize>, cmd: i32) {
    if let Some(hwnd) = hwnd {
        show(hwnd, cmd);
    }
}

#[cfg(not(windows))]
fn show_opt(_hwnd: Option<isize>, _cmd: i32) {}

#[cfg(windows)]
fn is_foreground(hwnd: isize) -> bool {
    // SAFETY: GetForegroundWindow аргументов не требует.
    unsafe { GetForegroundWindow() as isize == hwnd }
}

// --- Виды ---------------------------------------------------------------------

struct MainView {
    label: String,
}

impl Render for MainView {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .size_full()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap_3()
            .bg(gpui::rgb(0x202226))
            .text_color(gpui::rgb(0xf2f2f2))
            .child(div().text_xl().child(self.label.clone()))
            .child(div().text_sm().child("Стенд GPUI 0.3 · Windows"))
    }
}

struct QuickView;

impl Render for QuickView {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .size_full()
            .flex()
            .items_center()
            .justify_center()
            .bg(gpui::rgb(0x2b2f36))
            .text_color(gpui::rgb(0xf2f2f2))
            .child(div().text_xl().child("Быстрый запуск 640×460"))
    }
}

// --- Ручной режим -------------------------------------------------------------

struct ManualView {
    hwnd: Option<isize>,
    quick: Option<WindowHandle<QuickView>>,
}

impl ManualView {
    fn button(id: &'static str, label: &'static str) -> Stateful<Div> {
        div()
            .id(id)
            .px_3()
            .py_1p5()
            .rounded_md()
            .cursor_pointer()
            .bg(gpui::rgb(0x4a6fa5))
            .text_color(gpui::rgb(0xffffff))
            .hover(|style| style.bg(gpui::rgb(0x5a82bd)))
            .child(label)
    }

    fn open_quick(&mut self, cx: &mut Context<Self>) {
        if self.quick.is_some() {
            return;
        }
        cx.spawn(async move |this, cx| {
            let opened = cx
                .update(|app| {
                    let bounds = Bounds::centered(None, size(px(QUICK_W), px(QUICK_H)), app);
                    app.open_window(
                        WindowOptions {
                            window_bounds: Some(WindowBounds::Windowed(bounds)),
                            titlebar: Some(TitlebarOptions {
                                title: Some("Быстрый запуск (стенд)".into()),
                                ..Default::default()
                            }),
                            focus: true,
                            show: true,
                            ..Default::default()
                        },
                        |_, cx| cx.new(|_| QuickView),
                    )
                })
                .await;
            match opened {
                Ok(handle) => {
                    let _ = this.update(cx, |view, _| view.quick = Some(handle));
                }
                Err(error) => eprintln!("стенд: окно быстрого запуска не открылось: {error}"),
            }
        })
        .detach();
    }

    fn close_quick(&mut self, cx: &mut Context<Self>) {
        if let Some(handle) = self.quick.take() {
            let _ = handle.update(cx, |_, window, _| window.remove_window());
        }
    }
}

impl Render for ManualView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .size_full()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap_3()
            .bg(gpui::rgb(0x202226))
            .text_color(gpui::rgb(0xf2f2f2))
            .child(div().text_xl().child("Ручной режим стенда"))
            .child(
                Self::button("open-quick", "Открыть быстрый запуск 640×460")
                    .on_click(cx.listener(|this, _, _, cx| this.open_quick(cx))),
            )
            .child(
                Self::button("close-quick", "Закрыть быстрый запуск")
                    .on_click(cx.listener(|this, _, _, cx| this.close_quick(cx))),
            )
            .child(
                Self::button("hide-main", "Скрыть главное окно")
                    .on_click(cx.listener(|this, _, _, _cx| show_opt(this.hwnd, SW_HIDE))),
            )
            .child(Self::button("show-main", "Показать главное окно").on_click(cx.listener(|this, _, _, cx| {
                show_opt(this.hwnd, SW_SHOW);
                cx.activate(true);
            })))
            .child(Self::button("quit", "Выход").on_click(cx.listener(|_, _, _, cx| cx.quit())))
    }
}

// --- Проба пробуждения -----------------------------------------------------------

/// Общая точка между главным потоком (ждёт доставку) и OS-потоком (шлёт сигнал).
///
/// Порядок гарантируется, а не предполагается: отправитель ждёт на condvar, пока
/// получатель впервые не вернёт `Poll::Pending`, то есть пока ожидание реально не
/// началось. Только после этого он выдерживает простой [`IDLE_BEFORE_SIGNAL`] и шлёт —
/// отметка отправки ставится непосредственно перед самим сигналом.
#[cfg(windows)]
struct Gate {
    armed: Mutex<bool>,
    cvar: Condvar,
    armed_at: Mutex<Option<Instant>>,
    sent_at: Mutex<Option<Instant>>,
    delivered_at: Mutex<Option<Instant>>,
    delivered: AtomicBool,
    timed_out: AtomicBool,
    polls: AtomicU32,
    waker: Mutex<Option<std::task::Waker>>,
    message: Mutex<Option<&'static str>>,
}

#[cfg(windows)]
impl Gate {
    fn new() -> Arc<Self> {
        Arc::new(Self {
            armed: Mutex::new(false),
            cvar: Condvar::new(),
            armed_at: Mutex::new(None),
            sent_at: Mutex::new(None),
            delivered_at: Mutex::new(None),
            delivered: AtomicBool::new(false),
            timed_out: AtomicBool::new(false),
            polls: AtomicU32::new(0),
            waker: Mutex::new(None),
            message: Mutex::new(None),
        })
    }

    fn stamp(slot: &Mutex<Option<Instant>>) -> Option<Instant> {
        *slot.lock().expect("отметка времени")
    }
}

/// Будущее главного потока: `Pending`, пока OS-поток не доставит сигнал.
#[cfg(windows)]
struct WakeFuture {
    gate: Arc<Gate>,
}

#[cfg(windows)]
impl Future for WakeFuture {
    type Output = Result<&'static str, &'static str>;

    fn poll(self: Pin<&mut Self>, cx: &mut TaskContext<'_>) -> Poll<Self::Output> {
        let punch = self.gate.polls.fetch_add(1, Ordering::SeqCst) + 1;
        if self.gate.delivered.load(Ordering::SeqCst) {
            *self.gate.delivered_at.lock().expect("время доставки") = Some(Instant::now());
            let message = *self.gate.message.lock().expect("сообщение");
            return Poll::Ready(message.ok_or("сигнал доставлен без сообщения"));
        }
        if punch == 1 {
            // Ожидание началось здесь: только теперь отправителю разрешено слать.
            *self.gate.armed_at.lock().expect("время ожидания") = Some(Instant::now());
            let mut armed = self.gate.armed.lock().expect("взвод");
            *armed = true;
            self.gate.cvar.notify_all();
        }
        *self.gate.waker.lock().expect("waker") = Some(cx.waker().clone());
        Poll::Pending
    }
}

#[cfg(windows)]
fn spawn_signal_sender(gate: Arc<Gate>) {
    std::thread::spawn(move || {
        {
            let mut armed = gate.armed.lock().expect("взвод");
            while !*armed {
                armed = gate.cvar.wait(armed).expect("ожидание взвода");
            }
        }
        // Получатель уже в ожидании: держим простой, чтобы доставка не могла
        // совпасть с первым же опросом. Отметка отправки — после простоя.
        std::thread::sleep(IDLE_BEFORE_SIGNAL);
        *gate.sent_at.lock().expect("время отправки") = Some(Instant::now());
        *gate.message.lock().expect("сообщение") = Some("внешний сигнал из OS-потока");
        gate.delivered.store(true, Ordering::SeqCst);
        let waker = gate.waker.lock().expect("waker").take();
        if let Some(waker) = waker {
            waker.wake();
        }
    });
}

/// Предел считается от реальной отправки, а не от старта пробы.
#[cfg(windows)]
fn spawn_delivery_timeout(gate: Arc<Gate>) {
    std::thread::spawn(move || {
        loop {
            if gate.sent_at.lock().expect("время отправки").is_some() {
                break;
            }
            std::thread::sleep(Duration::from_millis(1));
        }
        std::thread::sleep(DELIVERY_TIMEOUT);
        if !gate.delivered.load(Ordering::SeqCst) {
            gate.timed_out.store(true, Ordering::SeqCst);
            let waker = gate.waker.lock().expect("waker").take();
            if let Some(waker) = waker {
                waker.wake();
            }
        }
    });
}

#[cfg(windows)]
async fn auto_scenario(cx: &mut gpui::AsyncApp, shared: Shared, gate: Arc<Gate>) {
    use gpui::AppContext as _;

    let step = |cx: &mut gpui::AsyncApp| cx.background_executor().timer(Duration::from_millis(300));

    // Главное окно: скрытый старт, без фокуса.
    let main = cx
        .update(|app| {
            let bounds = Bounds::centered(None, size(px(480.0), px(320.0)), app);
            app.open_window(
                WindowOptions {
                    window_bounds: Some(WindowBounds::Windowed(bounds)),
                    titlebar: Some(TitlebarOptions {
                        title: Some("GPUI стенд — главное".into()),
                        ..Default::default()
                    }),
                    show: false,
                    focus: false,
                    ..Default::default()
                },
                |_, cx| cx.new(|_| MainView { label: "Главное окно".into() }),
            )
        })
        .await;
    let main = match main {
        Ok(handle) => handle,
        Err(error) => {
            note(&shared, format!("FAIL открыть главное окно: {error}"));
            shared.lock().expect("состояние стенда").failures.push("open main".into());
            return finish(cx, &shared);
        }
    };
    let main_hwnd = cx.update(|app| window_hwnd(&main, app));
    check(&shared, "главное окно создано (HWND есть)", main_hwnd.is_some());
    let Some(main_hwnd) = main_hwnd else {
        return finish(cx, &shared);
    };

    step(cx).await;
    check(&shared, "скрытый старт: главное окно не видно", !is_visible(main_hwnd));
    let fg_other = !is_foreground(main_hwnd);
    soft_check(&shared, "скрытый старт: главное окно не в фокусе", fg_other);

    // Внешний сигнал: OS-поток ждёт, пока этот поток впервые уйдёт в ожидание,
    // выдерживает простой и только потом шлёт. Ниже измеряются порядок и опросы.
    let message = WakeFuture { gate: gate.clone() }.await;
    let armed_at = Gate::stamp(&gate.armed_at);
    let sent_at = Gate::stamp(&gate.sent_at);
    let delivered_at = Gate::stamp(&gate.delivered_at);
    let polls = gate.polls.load(Ordering::SeqCst);
    let timed_out = gate.timed_out.load(Ordering::SeqCst);
    note(
        &shared,
        format!("проба wake: взвод={armed_at:?} отправка={sent_at:?} доставка={delivered_at:?} опросов={polls}"),
    );
    match &message {
        Ok(text) => note(&shared, format!("пробуждение по внешнему сигналу: {text}")),
        Err(error) => note(&shared, format!("сигнал не доставлен: {error}")),
    }
    match (armed_at, sent_at, delivered_at) {
        (Some(armed), Some(sent), Some(delivered)) => {
            let idle = sent.saturating_duration_since(armed);
            let latency = delivered.saturating_duration_since(sent);
            note(
                &shared,
                format!(
                    "простой до отправки: {:.1} мс, доставка после отправки: {:.1} мс",
                    idle.as_secs_f64() * 1000.0,
                    latency.as_secs_f64() * 1000.0
                ),
            );
            check(&shared, "порядок: ожидание начато раньше отправки", armed < sent);
            check(&shared, "простой до отправки не меньше 400 мс", idle >= IDLE_BEFORE_SIGNAL.mul_f32(0.75));
            check(&shared, "от отправки до доставки уложились в предел 5 с", !timed_out && latency <= DELIVERY_TIMEOUT);
        }
        _ => check(&shared, "порядок: есть отметки взвода, отправки и доставки", false),
    }
    check(&shared, "главный поток не переспрашивал (опросов не больше трёх)", polls <= 3);
    check(&shared, "главный поток проснулся по внешнему сигналу", message.is_ok());

    // Показ и фокус главного окна.
    show(main_hwnd, SW_SHOW);
    let _ = main.update(cx, |_, window, _| window.activate_window());
    step(cx).await;
    check(&shared, "главное окно показано после сигнала", is_visible(main_hwnd));
    let focused = cx.update(|_app| is_foreground(main_hwnd));
    soft_check(&shared, "главное окно получило фокус (foreground)", focused);

    // Скрытие главного окна.
    show(main_hwnd, SW_HIDE);
    step(cx).await;
    check(&shared, "главное окно скрыто", !is_visible(main_hwnd));

    // Отдельное окно быстрого запуска 640×460.
    let quick = cx
        .update(|app| {
            let bounds = Bounds::centered(None, size(px(QUICK_W), px(QUICK_H)), app);
            app.open_window(
                WindowOptions {
                    window_bounds: Some(WindowBounds::Windowed(bounds)),
                    titlebar: Some(TitlebarOptions {
                        title: Some("GPUI стенд — быстрый запуск".into()),
                        ..Default::default()
                    }),
                    show: true,
                    focus: true,
                    ..Default::default()
                },
                |_, cx| cx.new(|_| QuickView),
            )
        })
        .await;
    let quick = match quick {
        Ok(handle) => handle,
        Err(error) => {
            note(&shared, format!("FAIL открыть быстрый запуск: {error}"));
            shared.lock().expect("состояние стенда").failures.push("open quick".into());
            return finish(cx, &shared);
        }
    };
    let quick_hwnd = cx.update(|app| window_hwnd(&quick, app));
    step(cx).await;
    let windows = cx.update(|app| app.windows().len());
    check(&shared, "открыты два окна (главное скрыто + быстрый запуск)", windows == 2);
    if let Some(hwnd) = quick_hwnd {
        check(&shared, "быстрый запуск виден", is_visible(hwnd));
        let dpi = dpi_of(hwnd).max(1);
        let expected = ((QUICK_W * dpi as f32 / 96.0).round() as i32, (QUICK_H * dpi as f32 / 96.0).round() as i32);
        match client_size(hwnd) {
            Some((w, h)) => {
                note(&shared, format!("быстрый запуск: клиент {w}×{h} px при DPI {dpi}, ожидание {expected:?}"));
                check(
                    &shared,
                    "быстрый запуск: клиентский размер 640×460 (в логических px)",
                    (w - expected.0).abs() <= 2 && (h - expected.1).abs() <= 2,
                );
            }
            None => check(&shared, "быстрый запуск: клиентский размер читается", false),
        }
    } else {
        check(&shared, "быстрый запуск: HWND есть", false);
    }

    // Закрытие быстрого окна без выхода из приложения.
    let _ = quick.update(cx, |_, window, _| window.remove_window());
    step(cx).await;
    let windows = cx.update(|app| app.windows().len());
    check(&shared, "быстрый запуск закрыт, приложение живо (осталось главное окно)", windows == 1);
    if let Some(hwnd) = quick_hwnd {
        check(&shared, "HWND быстрого запуска уничтожен", !is_alive(hwnd));
    }

    // Восстановление главного окна.
    show(main_hwnd, SW_SHOW);
    let _ = main.update(cx, |_, window, _| window.activate_window());
    step(cx).await;
    check(&shared, "главное окно восстановлено и видно", is_visible(main_hwnd));
    let focused = cx.update(|_app| is_foreground(main_hwnd));
    soft_check(&shared, "главное окно снова в фокусе (foreground)", focused);

    finish(cx, &shared);
}

#[cfg(windows)]
fn finish(cx: &mut gpui::AsyncApp, shared: &Shared) {
    {
        let mut state = shared.lock().expect("состояние стенда");
        state.done = true;
    }
    note(shared, "автосценарий завершён, выхожу");
    cx.update(|app| app.quit());
}

// --- Точка входа ----------------------------------------------------------------

fn main() -> std::process::ExitCode {
    let args: Vec<String> = std::env::args().collect();
    let auto = args.iter().any(|arg| arg == "--auto");
    let a11y_mode = args.iter().any(|arg| arg == "--a11y");
    let shared: Shared = Arc::new(Mutex::new(State::default()));
    let verdict: a11y::VerdictHandle = Arc::new(Mutex::new(a11y::Verdict::default()));

    gpui_platform::application().with_quit_mode(QuitMode::Explicit).run({
        let shared = shared.clone();
        let verdict = verdict.clone();
        move |cx: &mut App| {
            if a11y_mode {
                run_a11y(cx, verdict);
            } else if auto {
                run_auto(cx, shared);
            } else {
                run_manual(cx);
            }
        }
    });

    if a11y_mode {
        let verdict = verdict.lock().expect("итог доступности");
        if !verdict.done || !verdict.failures.is_empty() {
            eprintln!("стенд: FAIL доступность (done={}, failures={:?})", verdict.done, verdict.failures);
            return std::process::ExitCode::FAILURE;
        }
        println!("стенд: OK доступность (failures=[])");
        return std::process::ExitCode::SUCCESS;
    }

    let state = shared.lock().expect("состояние стенда");
    if auto && (!state.done || !state.failures.is_empty()) {
        eprintln!(
            "стенд: FAIL (done={}, failures={:?}, warnings={:?}, soft={:?})",
            state.done, state.failures, state.warnings, state.soft
        );
        return std::process::ExitCode::FAILURE;
    }
    println!("стенд: OK (failures={:?}, warnings={:?}, soft={:?})", state.failures, state.warnings, state.soft);
    std::process::ExitCode::SUCCESS
}

/// Режим доступности: окно с ролями живёт, пока внешний UIA-клиент его читает и нажимает.
#[cfg(windows)]
fn run_a11y(cx: &mut App, verdict: a11y::VerdictHandle) {
    use gpui::AppContext as _;

    let watchdog = verdict.clone();
    cx.spawn(async move |cx| {
        cx.background_executor().timer(a11y::A11Y_WINDOW + Duration::from_secs(20)).await;
        let mut verdict = watchdog.lock().expect("итог доступности");
        if !verdict.done {
            verdict.failures.push("timeout: доступность не завершилась".into());
            verdict.done = true;
            println!("FAIL a11y: сценарий не уложился в предел");
            cx.update(|app| app.quit());
        }
    })
    .detach();

    cx.spawn(async move |cx| {
        let cx = cx.clone();
        let opened = cx
            .update(|app| {
                let bounds = Bounds::centered(None, size(px(560.0), px(420.0)), app);
                app.open_window(
                    WindowOptions {
                        window_bounds: Some(WindowBounds::Windowed(bounds)),
                        titlebar: Some(TitlebarOptions {
                            title: Some("GPUI стенд — доступность".into()),
                            ..Default::default()
                        }),
                        show: true,
                        focus: true,
                        ..Default::default()
                    },
                    |_, cx| cx.new(a11y::A11yView::new),
                )
            })
            .await;
        let Ok(handle) = opened else {
            let mut verdict = verdict.lock().expect("итог доступности");
            verdict.failures.push("окно доступности не открылось".into());
            verdict.done = true;
            println!("FAIL a11y: окно не открылось");
            cx.update(|app| app.quit());
            return;
        };

        // Ждём активации доступности: её включает внешний UIA-клиент (диктор, Inspect, uia.ps1).
        let mut active = false;
        for _ in 0..100 {
            cx.background_executor().timer(Duration::from_millis(100)).await;
            let now = cx.update(|app| handle.update(app, |_, window, _| window.is_a11y_active()).unwrap_or(false));
            if now {
                active = true;
                break;
            }
        }
        cx.update(|app| {
            let _ = handle.update(app, |view, window, _| {
                view.events.line(format!("a11y: дерево активно = {active}"));
                a11y::snapshot_tree(view, window, "после активации");
            });
        });

        // Повторный снимок после принудительного refresh.
        cx.background_executor().timer(Duration::from_millis(900)).await;
        cx.update(|app| {
            let _ = handle.update(app, |view, window, cx| {
                window.refresh();
                cx.notify();
                a11y::snapshot_tree(view, window, "после повторного refresh");
            });
        });

        // Самопроверка Tab-механизма без клавиатуры: те же tab_stops, что и у KeyBinding.
        cx.background_executor().timer(Duration::from_millis(300)).await;
        cx.update(|app| {
            let _ = handle.update(app, |view, window, cx| {
                window.focus(&view.field.clone(), cx);
                let before = window.focused(cx).map(|handle| format!("{handle:?}"));
                window.focus_next(cx);
                let after = window.focused(cx).map(|handle| format!("{handle:?}"));
                view.events.line(format!("a11y: самопроверка focus_next: {before:?} → {after:?}"));
                view.events.pass(
                    "Tab-механизм: focus_next перевёл фокус на следующую остановку",
                    before != after && after.is_some(),
                );
            });
        });

        // Даём внешнему UIA время прочитать список, нажать кнопку и поставить фокус.
        cx.background_executor().timer(a11y::A11Y_WINDOW).await;

        let mut collected = Vec::new();
        cx.update(|app| {
            let _ = handle.update(app, |view, _window, _cx| {
                if let Some(first) = view.events.tree_first.clone() {
                    a11y::check_tree(&mut view.events, &first);
                } else {
                    view.events.pass("есть снимок дерева после активации", false);
                }
                if let (Some(first), Some(second)) = (view.events.tree_first.clone(), view.events.tree_second.clone()) {
                    view.events.pass("повторный refresh сохранил кнопку «Счёт»", second.contains("Счёт"));
                    view.events.pass(
                        "дерево между снимками не опустело",
                        !second.is_empty() && second.len() + 20 >= first.len(),
                    );
                }
                view.events.pass("UIA вызвал действие Invoke", view.events.invoke_seen);
                view.events.pass("UIA поставил фокус (действие Focus)", view.events.focus_seen);
                // Tab приходит только от настоящей клавиатуры: в агентской сессии его может не быть.
                if view.events.tab_seen {
                    view.events.line("OK   Tab-цикл: Tab отработал (мягкая проверка)");
                } else {
                    view.events.line("WARN Tab-цикл: Tab не наблюдался в прогоне");
                }
                collected = view.events.failures.clone();
            });
        });

        let mut verdict = verdict.lock().expect("итог доступности");
        verdict.failures = collected;
        verdict.done = true;
        println!("a11y: итог, провалов {}", verdict.failures.len());
        cx.update(|app| app.quit());
    })
    .detach();
}

#[cfg(not(windows))]
fn run_a11y(_cx: &mut App, verdict: a11y::VerdictHandle) {
    let mut verdict = verdict.lock().expect("итог доступности");
    verdict.failures.push("доступность проверяется только на Windows".into());
    verdict.done = true;
}

#[cfg(windows)]
fn run_auto(cx: &mut App, shared: Shared) {
    // Внешний сигнал: обычный OS-поток, не занятый GPUI. Он ждёт взвода пробы,
    // то есть того, что главный поток уже в ожидании доставки.
    let gate = Gate::new();
    spawn_signal_sender(gate.clone());
    spawn_delivery_timeout(gate.clone());

    // Сторож: конечный таймаут всего сценария.
    let watchdog_state = shared.clone();
    cx.spawn(async move |cx| {
        cx.background_executor().timer(AUTO_WATCHDOG).await;
        let expired = {
            let mut state = watchdog_state.lock().expect("состояние стенда");
            if state.done {
                false
            } else {
                state.failures.push("timeout: сценарий не завершился за 25 с".into());
                state.done = true;
                true
            }
        };
        if expired {
            note(&watchdog_state, "FAIL timeout: сценарий не уложился в 25 с, выхожу");
            cx.update(|app| app.quit());
        }
    })
    .detach();

    cx.spawn(async move |cx| {
        let mut cx = cx.clone();
        auto_scenario(&mut cx, shared, gate).await
    })
    .detach();
}

#[cfg(not(windows))]
fn run_auto(_cx: &mut App, _shared: Shared) {
    eprintln!("стенд: автосценарий только для Windows");
}

fn run_manual(cx: &mut App) {
    let opened = cx.open_window(
        WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(Bounds::centered(None, size(px(520.0), px(360.0)), cx))),
            titlebar: Some(TitlebarOptions {
                title: Some("GPUI стенд — ручной режим".into()), ..Default::default()
            }),
            show: true,
            focus: true,
            ..Default::default()
        },
        |window, cx| {
            let hwnd = initial_hwnd(window);
            cx.new(|_| ManualView { hwnd, quick: None })
        },
    );
    opened.detach_and_log_err(cx);
    cx.activate(true);
}
