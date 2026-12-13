// Цикл окна вместо eframe: winit + egui-winit для окна и ввода, рисовальщик D3D11 (`painter.rs`).
// Окно создаётся спрятанным и показывается после первого нарисованного кадра — без белой вспышки.

use std::cell::{Cell, RefCell};
use std::sync::{Arc, Weak};
use std::time::{Duration, Instant};

use egui::{Color32, ViewportCommand, ViewportId, ViewportInfo};
use winit::application::ApplicationHandler;
use winit::dpi::{LogicalPosition, LogicalSize, PhysicalPosition, PhysicalSize};
use winit::event::WindowEvent;
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop, EventLoopProxy};
use winit::platform::run_on_demand::EventLoopExtRunOnDemand;
use winit::platform::windows::WindowAttributesExtWindows;
use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
use winit::window::{Icon, Window, WindowId, WindowLevel};

use crate::painter::Painter;

/// Что рисует окно: создаётся, когда окно уже есть (нужен HWND), и рисует кадр в корневой `Ui`.
/// Закрыть окно — `ViewportCommand::Close`; снимок — `ViewportCommand::Screenshot`, ответ придёт
/// событием `egui::Event::Screenshot`.
pub trait Content {
    fn ui(&mut self, ui: &mut egui::Ui);
    /// Цвет, которым чистится окно перед кадром.
    fn clear(&self, ctx: &egui::Context) -> Color32 {
        ctx.global_style().visuals.panel_fill
    }
    /// Кадр показан (`Present`): можно проявить окно — оно уже нарисовано и на месте.
    fn after_present(&mut self) {}
    /// Окно просят закрыть (крестик, Alt+F4, `WM_CLOSE`); `false` — не закрывать.
    fn close_requested(&mut self) -> bool {
        true
    }
    /// Событие окна — до egui и для каждого, кроме перерисовки, закрытия и уничтожения: так ловятся нажатия, которых egui
    /// не отдаёт (медиа-клавиши громкости: `KeyboardInput` с `KeyCode::AudioVolumeUp`).
    fn window_event(&mut self, _event: &WindowEvent) {}
}

/// Окно: заголовок, размер и вид.
pub struct Config {
    pub title: String,
    /// Логический размер при создании.
    pub size: [f32; 2],
    /// Где создать окно, физические пиксели; `None` — где решит система. Всплывашка, которая ставит
    /// себя сама на первом кадре, создаётся за экранами: `Some([-32000, -32000])`.
    pub position: Option<[i32; 2]>,
    pub decorations: bool,
    pub resizable: bool,
    pub always_on_top: bool,
    /// Без кнопки на панели задач.
    pub skip_taskbar: bool,
    /// Давать окну фокус при показе; `false` — всплывашка, которая не должна красть фокус.
    pub active: bool,
}

impl Config {
    /// Всплывающее окно: без рамки и изменения размера, поверх всех, без кнопки на панели задач, не берёт фокус и
    /// создаётся за экранами — место ставит содержимое на первом кадре (окно наготове, `docs/D3D.md`).
    pub fn popup(title: impl Into<String>, size: [f32; 2]) -> Config {
        Config {
            title: title.into(),
            size,
            position: Some([-32000, -32000]),
            decorations: false,
            resizable: false,
            always_on_top: true,
            skip_taskbar: true,
            active: false,
        }
    }
}

impl Default for Config {
    fn default() -> Self {
        Config {
            title: String::new(),
            size: [800.0, 600.0],
            position: None,
            decorations: true,
            resizable: true,
            always_on_top: false,
            skip_taskbar: false,
            active: true,
        }
    }
}

/// Создать содержимое: контекст egui и HWND окна (для своих вызовов Win32 — место, регион, фокус).
pub type Make = Box<dyn FnOnce(&egui::Context, isize) -> Result<Box<dyn Content>, String>>;

/// Дополнительные параметры окна для [`run_with_options`] поверх [`Config`]: границы,
/// логическая позиция, центрирование и значок — то, чего в `Config` нет.
/// Размеры и позиция здесь — логические точки создания окна, как `Config::size`
/// (и прежний `ViewportBuilder` eframe): в физические их переводит winit.
#[derive(Default)]
pub struct WindowOptions {
    /// Наименьший внутренний размер при создании и перетаскивании за край.
    pub min_size: Option<[f32; 2]>,
    /// Наибольший внутренний размер.
    pub max_size: Option<[f32; 2]>,
    /// Логическая внешняя позиция (левый верхний угол). Старше физической
    /// `Config::position` и `centered`.
    pub position: Option<[f32; 2]>,
    /// Поставить окно по центру основного монитора. Действует, только когда нет
    /// ни логической, ни физической позиции; центр считается по всему экрану
    /// монитора (не по рабочей области) и по настоящему внешнему размеру окна.
    pub centered: bool,
    /// Значок окна (`Icon::from_rgba(rgba, width, height)`); `None` — системный.
    pub icon: Option<Icon>,
}

/// Создать содержимое для [`run_with_options`]: контекст egui и безопасная ручка окна.
pub type MakeWithWindow = Box<dyn FnOnce(&egui::Context, WindowHandle) -> Result<Box<dyn Content>, String>>;

/// Внутренний `Make` цикла: ручка окна и HWND одним вызовом (адаптеры `run`/`run_with_options`).
type MakeInner = Box<dyn FnOnce(&egui::Context, WindowHandle, isize) -> Result<Box<dyn Content>, String>>;

fn physical_px(value: f32, scale: f64) -> u32 {
    if !value.is_finite() || value <= 0.0 || !scale.is_finite() || scale <= 0.0 {
        return 0;
    }
    (f64::from(value) * scale).round().clamp(0.0, f64::from(u32::MAX)) as u32
}

fn sanitize_scale(scale: f32, fallback: f64) -> f64 {
    if scale.is_finite() && scale > 0.0 {
        f64::from(scale)
    } else if fallback.is_finite() && fallback > 0.0 {
        fallback
    } else {
        1.0
    }
}

/// Безопасная ручка окна для содержимого: внутри `Weak<Window>`, поэтому срок
/// жизни HWND и нативного окна не принадлежит приложению. Окно уничтожается
/// циклом раньше или позже содержимого (зависит от версии цикла) — ручка в
/// любом случае только отказывает в повышении `Weak` после уничтожения,
/// а методы становятся no-op, без dangling HWND и ручных ресурсов.
#[derive(Clone)]
pub struct WindowHandle {
    window: Weak<Window>,
}

impl WindowHandle {
    fn new(window: Weak<Window>) -> Self {
        WindowHandle { window }
    }

    fn upgrade(&self) -> Option<Arc<Window>> {
        self.window.upgrade()
    }

    /// Внутренний размер: `size` — логические точки приложения (без зума),
    /// `pixels_per_point` — текущий масштаб egui (зум × native); в окно уходит
    /// физический размер `size × pixels_per_point`, как рантайм-команда eframe.
    pub fn set_inner_size(&self, size: [f32; 2], pixels_per_point: f32) {
        let Some(window) = self.upgrade() else {
            return;
        };
        let scale = sanitize_scale(pixels_per_point, window.scale_factor());
        let _ = window.request_inner_size(PhysicalSize::new(physical_px(size[0], scale), physical_px(size[1], scale)));
    }

    /// Границы внутреннего размера в тех же единицах, что [`WindowHandle::set_inner_size`]:
    /// физические пиксели `значение × pixels_per_point`. Действуют сразу и на
    /// перетаскивание за край (winit сам ведёт `WM_GETMINMAXINFO` у окна).
    pub fn set_limits(&self, min: [f32; 2], max: [f32; 2], pixels_per_point: f32) {
        let Some(window) = self.upgrade() else {
            return;
        };
        let scale = sanitize_scale(pixels_per_point, window.scale_factor());
        window.set_min_inner_size(Some(PhysicalSize::new(physical_px(min[0], scale), physical_px(min[1], scale))));
        window.set_max_inner_size(Some(PhysicalSize::new(physical_px(max[0], scale), physical_px(max[1], scale))));
    }

    /// Поверх всех окон (`true`) и обратно (`false`).
    pub fn set_topmost(&self, value: bool) {
        let Some(window) = self.upgrade() else {
            return;
        };
        window.set_window_level(if value { WindowLevel::AlwaysOnTop } else { WindowLevel::Normal });
    }
}

/// Центр внешнего окна в прямоугольнике монитора: окно шире монитора по оси —
/// начало прямоугольника по этой оси. Чистая арифметика (тесты без окна).
fn centered_position(monitor_pos: [i32; 2], monitor_size: [u32; 2], outer_size: [u32; 2]) -> [i32; 2] {
    let axis = |pos: i32, total: u32, win: u32| pos + ((total as i32 - win as i32).max(0) / 2);
    [axis(monitor_pos[0], monitor_size[0], outer_size[0]), axis(monitor_pos[1], monitor_size[1], outer_size[1])]
}

/// По центру основного монитора на созданном, ещё скрытом окне: рамка уже
/// настоящая (`outer_size` после создания), вспышки нет — показ после кадра.
fn center_on_primary(window: &Window, el: &ActiveEventLoop) {
    let Some(monitor) = el.primary_monitor() else {
        return;
    };
    let mpos = monitor.position();
    let msize = monitor.size();
    let outer = window.outer_size();
    let [x, y] = centered_position([mpos.x, mpos.y], [msize.width, msize.height], [outer.width, outer.height]);
    window.set_outer_position(PhysicalPosition::new(x, y));
}

/// Пробуждение из других потоков через `EventLoopProxy`: egui просит кадр (`request_repaint`),
/// экранный диктор шлёт события AccessKit — как `UserEvent` в eframe 0.36.2, только два варианта.
enum Wake {
    /// Перерисовать в указанный момент (`request_repaint`).
    Repaint(Instant),
    /// Событие AccessKit от адаптера: запрос начального дерева, действие, деактивация.
    AccessKit(egui_winit::accesskit_winit::Event),
}

impl From<egui_winit::accesskit_winit::Event> for Wake {
    fn from(event: egui_winit::accesskit_winit::Event) -> Self {
        Wake::AccessKit(event)
    }
}

thread_local! {
    /// Цикл окна на весь поток: winit запрещает второй `EventLoop` в процессе (`RecreationAttempt`),
    /// поэтому цикл создаётся один раз и дальше только перезапускается через `run_app_on_demand`.
    static EVENT_LOOP: RefCell<Option<EventLoop<Wake>>> = const { RefCell::new(None) };
    /// Идёт ли сейчас `run()`/`run_with_options()`: повторный вход (например, из `Content::ui`) — ошибка, а не второй цикл.
    static RUNNING: Cell<bool> = const { Cell::new(false) };
}

/// Взводит `RUNNING` на время работы цикла; сбрасывает и при панике содержимого.
struct RunningGuard;

impl RunningGuard {
    fn new() -> Self {
        RUNNING.with(|r| r.set(true));
        RunningGuard
    }
}

impl Drop for RunningGuard {
    fn drop(&mut self) {
        let _ = RUNNING.try_with(|r| r.set(false));
    }
}

struct Shell {
    config: Config,
    options: WindowOptions,
    make: Option<MakeInner>,
    ctx: egui::Context,
    /// Proxy цикла: им же инициализируется адаптер AccessKit, его события вернутся как `Wake::AccessKit`.
    proxy: EventLoopProxy<Wake>,
    window: Option<Arc<Window>>,
    state: Option<egui_winit::State>,
    painter: Option<Painter>,
    content: Option<Box<dyn Content>>,
    next: Option<Instant>,
    pending: Vec<egui::Event>,
    /// Сведения об окне для egui (фокус, размер, масштаб) — их заполняет eframe, у нас — мы сами.
    info: ViewportInfo,
    shown: bool,
    error: Option<String>,
}

/// Открыть окно и крутить цикл, пока оно не закроется.
/// Цикл winit переиспользуется между вызовами: второй `EventLoop` в процессе запрещён, поэтому
/// функцию можно вызывать подряд несколько раз с одного потока. Вызов из другого потока после
/// первого окна вернёт ошибку создания цикла.
pub fn run(config: Config, make: Make) -> Result<(), String> {
    run_inner(config, WindowOptions::default(), Box::new(move |ctx, _handle, hwnd| make(ctx, hwnd)))
}

/// Открыть окно с [`WindowOptions`] (границы, логическая позиция, центрирование,
/// значок) и безопасной [`WindowHandle`] из `make` вместо голого HWND.
/// Цикл winit переиспользуется между вызовами так же, как в [`run`]: оба API
/// идут через один внутренний запуск, поэтому окна можно открывать подряд.
pub fn run_with_options(config: Config, options: WindowOptions, make: MakeWithWindow) -> Result<(), String> {
    run_inner(config, options, Box::new(move |ctx, handle, _hwnd| make(ctx, handle)))
}

fn run_inner(config: Config, options: WindowOptions, make: MakeInner) -> Result<(), String> {
    if RUNNING.with(|r| r.get()) {
        return Err("anvil_d3d: a window is already running".into());
    }
    EVENT_LOOP.with(|cell| -> Result<(), String> {
        let mut slot = cell.try_borrow_mut().map_err(|_| "anvil_d3d: called re-entrantly".to_string())?;
        let event_loop = match &mut *slot {
            Some(el) => el,
            None => slot.insert(EventLoop::<Wake>::with_user_event().build().map_err(|e| e.to_string())?),
        };
        event_loop.set_control_flow(ControlFlow::Wait);
        let ctx = egui::Context::default();
        let wake = event_loop.create_proxy();
        let repaint_wake = wake.clone();
        ctx.set_request_repaint_callback(move |info| {
            let _ = repaint_wake.send_event(Wake::Repaint(Instant::now() + info.delay));
        });
        let mut shell = Shell {
            config,
            options,
            make: Some(make),
            ctx,
            proxy: wake,
            window: None,
            state: None,
            painter: None,
            content: None,
            next: None,
            pending: Vec::new(),
            info: ViewportInfo::default(),
            shown: false,
            error: None,
        };
        let running = RunningGuard::new();
        let result = event_loop.run_app_on_demand(&mut shell).map_err(|e| e.to_string());
        drop(running);
        // Ресурсы D3D освобождаем до окна: цепочка обмена привязана к HWND закрытого окна.
        drop(shell.painter.take());
        drop(shell.state.take());
        drop(shell.content.take());
        drop(shell.window.take());
        match (result, shell.error.take()) {
            (Err(e), _) => Err(e),
            (Ok(()), Some(e)) => Err(e),
            (Ok(()), None) => Ok(()),
        }
    })
}

impl Shell {
    fn fail(&mut self, el: &ActiveEventLoop, e: String) {
        self.error = Some(e);
        el.exit();
    }

    /// Событие экранного диктора — зеркало `on_accesskit_window_event` в eframe 0.36.2:
    /// запрос начального дерева включает AccessKit в egui и рисует кадр синхронно (первое дерево
    /// без placeholder), действие уходит в egui вводом и рисует следующим кадром,
    /// деактивация выключает AccessKit без перерисовки. Дальше кадр сам опустит дерево
    /// в адаптер: `handle_platform_output` в `redraw` вызывает `accesskit.update_if_active`.
    fn on_accesskit_event(&mut self, el: &ActiveEventLoop, event: egui_winit::accesskit_winit::Event) {
        // У шелла одно окно; события чужого окна сюда прийти не должны.
        if self.window.as_ref().is_some_and(|w| w.id() != event.window_id) {
            return;
        }
        enum After {
            RepaintNow,
            RepaintNext,
            Nothing,
        }
        let after = {
            let Some(state) = self.state.as_mut() else {
                return;
            };
            match event.window_event {
                egui_winit::accesskit_winit::WindowEvent::InitialTreeRequested => {
                    state.egui_ctx().enable_accesskit();
                    After::RepaintNow
                }
                egui_winit::accesskit_winit::WindowEvent::ActionRequested(request) => {
                    state.on_accesskit_action_request(request);
                    After::RepaintNext
                }
                egui_winit::accesskit_winit::WindowEvent::AccessibilityDeactivated => {
                    state.egui_ctx().disable_accesskit();
                    After::Nothing
                }
            }
        };
        match after {
            After::RepaintNow => self.redraw(el),
            After::RepaintNext => {
                if let Some(w) = &self.window {
                    w.request_redraw();
                }
            }
            After::Nothing => {}
        }
    }

    fn redraw(&mut self, el: &ActiveEventLoop) {
        let (Some(window), Some(state), Some(painter), Some(content)) =
            (&self.window, &mut self.state, &mut self.painter, &mut self.content)
        else {
            return;
        };
        let mut input = state.take_egui_input(window);
        input.events.append(&mut self.pending);
        // Без этого `viewport().focused` всегда пуст и потерю фокуса не увидеть.
        egui_winit::update_viewport_info(&mut self.info, &self.ctx, window, !self.shown);
        input.viewports.insert(ViewportId::ROOT, self.info.clone());
        let out = self.ctx.run_ui(input, |ui| content.ui(ui));
        state.handle_platform_output(window, out.platform_output);
        let mut capture = None;
        if let Some(v) = out.viewport_output.get(&ViewportId::ROOT) {
            for cmd in &v.commands {
                match cmd {
                    ViewportCommand::Close => el.exit(),
                    ViewportCommand::Screenshot(data) => capture = Some(data.clone()),
                    _ => {}
                }
            }
        }
        let prims = self.ctx.tessellate(out.shapes, out.pixels_per_point);
        let size = window.inner_size();
        let clear = content.clear(&self.ctx);
        let mut textures = out.textures_delta;
        let painted =
            painter.paint([size.width, size.height], out.pixels_per_point, clear, &prims, &textures, capture.is_some());
        // egui требует отметить изменения текстур применёнными.
        textures.clear();
        let shot = match painted {
            Ok(s) => s,
            Err(e) => return self.fail(el, e),
        };
        if let (Some(user_data), Some(image)) = (capture, shot) {
            self.pending.push(egui::Event::Screenshot {
                viewport_id: ViewportId::ROOT,
                user_data,
                image: Arc::new(image),
            });
            window.request_redraw();
        }
        // Окно создано спрятанным: показать после первого нарисованного кадра — уже на своём месте.
        if !self.shown {
            self.shown = true;
            window.set_visible(true);
        }
        content.after_present();
    }
}

impl ApplicationHandler<Wake> for Shell {
    fn resumed(&mut self, el: &ActiveEventLoop) {
        if self.window.is_some() {
            return;
        }
        let c = &self.config;
        let options = std::mem::take(&mut self.options);
        let mut attrs = Window::default_attributes()
            .with_title(c.title.clone())
            .with_decorations(c.decorations)
            .with_resizable(c.resizable)
            .with_visible(false)
            .with_inner_size(LogicalSize::new(c.size[0], c.size[1]))
            .with_skip_taskbar(c.skip_taskbar)
            .with_active(c.active)
            .with_window_icon(options.icon);
        if let Some(min) = options.min_size {
            attrs = attrs.with_min_inner_size(LogicalSize::new(min[0], min[1]));
        }
        if let Some(max) = options.max_size {
            attrs = attrs.with_max_inner_size(LogicalSize::new(max[0], max[1]));
        }
        if c.always_on_top {
            attrs = attrs.with_window_level(WindowLevel::AlwaysOnTop);
        }
        // Логическая позиция старше физической из Config (см. WindowOptions::position).
        if let Some([x, y]) = options.position {
            attrs = attrs.with_position(LogicalPosition::new(x, y));
        } else if let Some([x, y]) = c.position {
            attrs = attrs.with_position(PhysicalPosition::new(x, y));
        }
        let window = match el.create_window(attrs) {
            Ok(w) => Arc::new(w),
            Err(e) => return self.fail(el, e.to_string()),
        };
        if options.centered && options.position.is_none() && c.position.is_none() {
            center_on_primary(&window, el);
        }
        let hwnd = match window.window_handle().map(|h| h.as_raw()) {
            Ok(RawWindowHandle::Win32(h)) => h.hwnd.get(),
            _ => return self.fail(el, "no window handle".into()),
        };
        let painter = match Painter::new(hwnd) {
            Ok(p) => p,
            Err(e) => return self.fail(el, e),
        };
        let mut state = egui_winit::State::new(
            self.ctx.clone(),
            ViewportId::ROOT,
            &window,
            Some(window.scale_factor() as f32),
            window.theme(),
            Some(8192),
        );
        // Адаптер AccessKit — до показа окна (окно ещё спрятано, `with_event_loop_proxy`
        // паникует на видимом): события диктора вернутся в цикл как `Wake::AccessKit`.
        // Оконные события адаптер увидит сам: `State::on_window_event` зовёт `process_event`.
        state.init_accesskit(el, &window, self.proxy.clone());
        let content = match self.make.take().map(|m| m(&self.ctx, WindowHandle::new(Arc::downgrade(&window)), hwnd)) {
            Some(Ok(c)) => c,
            Some(Err(e)) => return self.fail(el, e),
            None => return,
        };
        self.window = Some(window);
        self.state = Some(state);
        self.painter = Some(painter);
        self.content = Some(content);
        // Невидимому окну Windows не шлёт WM_PAINT — первый кадр рисуем сами, он и покажет окно.
        self.redraw(el);
    }

    fn window_event(&mut self, el: &ActiveEventLoop, id: WindowId, event: WindowEvent) {
        // Сообщения закрытого окна прошлой серии цикл может доставить уже новому окну — не наше.
        if self.window.as_ref().is_none_or(|w| w.id() != id) {
            return;
        }
        match event {
            WindowEvent::RedrawRequested => self.redraw(el),
            WindowEvent::CloseRequested => {
                if self.content.as_mut().is_none_or(|c| c.close_requested()) {
                    el.exit();
                }
            }
            WindowEvent::Destroyed => el.exit(),
            other => {
                if let Some(content) = self.content.as_mut() {
                    content.window_event(&other);
                }
                if let (Some(window), Some(state)) = (&self.window, &mut self.state)
                    && state.on_window_event(window, &other).repaint
                {
                    window.request_redraw();
                }
            }
        }
    }

    fn user_event(&mut self, el: &ActiveEventLoop, wake: Wake) {
        match wake {
            Wake::Repaint(when) => {
                if when <= Instant::now() + Duration::from_millis(1) {
                    if let Some(w) = &self.window {
                        w.request_redraw();
                    }
                } else {
                    self.next = Some(self.next.map_or(when, |n| n.min(when)));
                }
            }
            Wake::AccessKit(event) => self.on_accesskit_event(el, event),
        }
    }

    fn about_to_wait(&mut self, el: &ActiveEventLoop) {
        match self.next {
            Some(t) if t <= Instant::now() => {
                self.next = None;
                if let Some(w) = &self.window {
                    w.request_redraw();
                }
                el.set_control_flow(ControlFlow::Wait);
            }
            Some(t) => el.set_control_flow(ControlFlow::WaitUntil(t)),
            None => el.set_control_flow(ControlFlow::Wait),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_window_takes_focus_and_popup_does_not() {
        let d = Config::default();
        assert!(
            d.active && d.decorations && d.resizable && !d.always_on_top && !d.skip_taskbar && d.position.is_none()
        );
        let p = Config::popup("Tray", [360.0, 200.0]);
        assert_eq!((p.title.as_str(), p.size), ("Tray", [360.0, 200.0]));
        assert!(!p.active && !p.decorations && !p.resizable && p.always_on_top && p.skip_taskbar);
        // Создаётся за экранами: место ставит содержимое на первом кадре.
        assert_eq!(p.position, Some([-32000, -32000]));
    }

    #[test]
    fn run_reentered_returns_error_instead_of_panicking() {
        // Пока окно крутится, второй `run()`/`run_with_options()` — ошибка, а не паника `RefCell` и не второй цикл.
        let _running = RunningGuard::new();
        let err = run(Config::default(), Box::new(|_, _| Err("unused".into())));
        assert!(err.is_err());
        let err = run_with_options(Config::default(), WindowOptions::default(), Box::new(|_, _| Err("unused".into())));
        assert!(err.is_err());
    }

    #[test]
    fn physical_px_scales_rounds_and_rejects_garbage() {
        // Рантайм-размер × pixels_per_point (зум 1.25 × native 1.0): 440×1.25=550.
        assert_eq!(physical_px(440.0, 1.25), 550);
        assert_eq!(physical_px(100.0, 1.5), 150);
        assert_eq!(physical_px(-10.0, 1.5), 0);
        assert_eq!(physical_px(f32::NAN, 1.5), 0);
        assert_eq!(physical_px(100.0, 0.0), 0);
        assert_eq!(physical_px(100.0, f64::NAN), 0);
        assert_eq!(sanitize_scale(1.25, 2.0), 1.25);
        assert_eq!(sanitize_scale(f32::NAN, 2.0), 2.0);
        assert_eq!(sanitize_scale(0.0, f64::NAN), 1.0);
    }

    #[test]
    fn centered_position_centres_outer_and_pins_oversized() {
        // Монитор 1920×1040 в (0,0), внешнее окно 454×413: центр внешнего.
        assert_eq!(centered_position([0, 0], [1920, 1040], [454, 413]), [733, 313]);
        // Отрицательный монитор: центр от его начала.
        // X: −1920 + (1920 − 440)/2 = −1180; Y: −1080 + (1080 − 376)/2 = −728.
        assert_eq!(centered_position([-1920, -1080], [1920, 1080], [440, 376]), [-1180, -728]);
        // Окно шире монитора по оси — её начало по этой оси, Y по центру.
        assert_eq!(centered_position([0, 0], [300, 1040], [454, 413]), [0, 313]);
    }

    #[test]
    fn default_window_options_have_no_limits_position_icon_or_centering() {
        let o = WindowOptions::default();
        assert!(o.min_size.is_none() && o.max_size.is_none() && o.position.is_none());
        assert!(!o.centered);
        assert!(o.icon.is_none());
    }
}
