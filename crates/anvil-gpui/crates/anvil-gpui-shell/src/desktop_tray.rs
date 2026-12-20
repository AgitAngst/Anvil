//! Значок в трее (задача 9.1): реальный значок `anvil-platform`, его меню,
//! показ/скрытие/выход, двойной щелчок, быстрый запуск по одиночному с
//! ожиданием двойного и обработчик закрытия окна GPUI.
//!
//! Системного показа/скрытия у GPUI 0.3 нет, поэтому окно прячется и
//! возвращается Win32-вызовами `anvil-platform` по HWND: HWND даёт
//! `anvil_gpui::taskbar::window_handle`, зависимости на raw-window-handle
//! в оболочке не нужно. Крестик перехватывает `Window::on_window_should_close`:
//! если значок готов, окно не закрывается, а прячется в трей.
//!
//! Начальную видимость задаёт `main` при открытии окна
//! (`desktop_hide` при `--tray`, `desktop_show` при отказе значка). Повторный
//! запуск и CLI здесь не обрабатываются.

use super::{Context, ShellView, Task, Window};
use anvil_core::deck::Item;
use anvil_core::deck_state::{Look, MainAction};
use std::time::{Duration, Instant};

/// Размер значка трея, как у egui-версии (`tray.rgba` — 32×32).
const ICON_SIZE: u32 = 32;

/// Что попросили в трее: пункт меню разобран обратно в действие над окном
/// и предметами (тот же смысл, что `Request` в egui-трее; id те же).
#[derive(Debug, Clone, PartialEq, Eq)]
enum Request {
    Show,
    Quick,
    Quit,
    /// Главное действие предмета (ключ Пульта).
    Main(String),
    /// Страница предмета.
    Page(String),
    /// Остановить предмет (своё из кода — сразу, остальное — с вопросом в окне).
    Stop(String),
}

impl Request {
    fn id(&self) -> String {
        match self {
            Request::Show => "show".to_owned(),
            Request::Quick => "quick".to_owned(),
            Request::Quit => "quit".to_owned(),
            Request::Main(key) => format!("main:{key}"),
            Request::Page(key) => format!("page:{key}"),
            Request::Stop(key) => format!("stop:{key}"),
        }
    }

    /// Обратно из id пункта меню. Заголовки и подменю (`header:…`, `sub:…`)
    /// не разбираются — не действие.
    fn parse(id: &str) -> Option<Request> {
        match id {
            "show" => return Some(Request::Show),
            "quick" => return Some(Request::Quick),
            "quit" => return Some(Request::Quit),
            _ => {}
        }
        let (kind, key) = id.split_once(':')?;
        let key = key.to_owned();
        match kind {
            "main" => Some(Request::Main(key)),
            "page" => Some(Request::Page(key)),
            "stop" => Some(Request::Stop(key)),
            _ => None,
        }
    }
}

/// Событие трея в канале оболочки: щелчки значка ещё не решены (одиночный
/// ждёт двойного — политику ведёт этот модуль), меню уже разобрано в id.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Event {
    Click,
    DoubleClick,
    Menu(String),
}

/// Состояние трея в виде: значок, цепочка задач и память окна.
#[derive(Default)]
pub(super) struct State {
    tray: Option<anvil_platform::tray::Tray>,
    /// HWND окна при инициализации; запасной путь, если в момент
    /// показа/скрытия живой `window_handle` вдруг не дастся.
    hwnd: Option<isize>,
    /// Инициализация уже была (один раз после `attach_working`).
    pub(super) started: bool,
    /// Окно спрятано в трей (видимости окна GPUI не спрашиваем — у неё нет API).
    hidden: bool,
    /// Выход по-настоящему (меню трея): закрытие больше не прячет.
    quitting: bool,
    /// Поколение ожидаемого одиночного щелчка: двойной щелчок и показ
    /// увеличивают его, и истёкшее ожидание теряет силу.
    click_gen: u64,
    /// Когда окно в последний раз открывали двойным щелчком: его хвостовой
    /// щелчок не должен открывать быстрый запуск (как `tray_shown_at` в egui).
    shown_at: Option<Instant>,
    /// Ожидание второго щелчка (замена задачи отменяет предыдущее ожидание).
    click_task: Option<Task<()>>,
    _events: Option<Task<()>>,
    _menu_timer: Option<Task<()>>,
}

/// Переведённая строка: ключ — русская строка словаря ядра.
fn tr(key: &'static str) -> String {
    anvil_core::i18n::t(key).to_owned()
}

/// Первое слово с маленькой буквы (подпись главного действия в меню «Закреплено»).
fn lower_first(text: &str) -> String {
    let mut chars = text.chars();
    chars.next().map(|c| c.to_lowercase().chain(chars).collect()).unwrap_or_default()
}

/// Надо ли крестик превращать в «спрятать в трей»: значок готов, выход не
/// идёт, настройка включена. Без значка закрытие остаётся настоящим —
/// иначе спрятанного окна нечем было бы вернуть.
fn close_hides(ready: bool, quitting: bool, close_to_tray: bool) -> bool {
    ready && !quitting && close_to_tray
}

/// Хвостовой щелчок двойного: окно только что показали — быстрый запуск не открываем.
fn click_after_show(shown_at: Option<Instant>, now: Instant, double: Duration) -> bool {
    shown_at.is_some_and(|at| now.duration_since(at) < double)
}

/// Меню трея по снимку Пульта (как `tray_menu` в egui): запущенное,
/// закреплённое, быстрый запуск со своим сочетанием, открыть, выход.
/// Подпись быстрого запуска не зависит от снимка — её собирает вызывающий.
fn build_menu(
    items: &[Item],
    looks: &[Look],
    pinned: &[String],
    hotkey_hint: Option<String>,
) -> Vec<anvil_platform::tray::Entry> {
    use anvil_core::deck::Group;
    use anvil_platform::tray::Entry;

    let mut menu = vec![Entry::Header("Anvil".to_owned()), Entry::Separator];
    let visible: Vec<(&Item, &Look)> =
        items.iter().zip(looks).filter(|(item, look)| !item.is_self() && !look.this).collect();

    let running: Vec<(&Item, &Look)> = visible.iter().filter(|(_, look)| look.running.is_some()).copied().collect();
    if !running.is_empty() {
        menu.push(Entry::Header(tr("Запущено")));
        for (item, look) in running {
            if item.group == Group::Services {
                let label = match look.port {
                    Some(port) => format!("{} · :{port}", item.name),
                    None => item.name.clone(),
                };
                let stop = if look.own { tr("Остановить") } else { tr("Остановить…") };
                menu.push(Entry::Sub {
                    label,
                    items: vec![
                        (tr("Журнал"), Request::Page(item.key.clone()).id()),
                        (stop, Request::Stop(item.key.clone()).id()),
                    ],
                });
            } else {
                menu.push(Entry::Item {
                    label: format!("{} — {}", item.name, tr("к окну")),
                    hint: None,
                    id: Request::Main(item.key.clone()).id(),
                });
            }
        }
        menu.push(Entry::Separator);
    }

    let pinned_items: Vec<(&Item, &Look)> =
        visible.iter().filter(|(item, _)| pinned.contains(&item.key)).copied().collect();
    if !pinned_items.is_empty() {
        menu.push(Entry::Header(tr("Закреплено")));
        for (n, (item, look)) in pinned_items.into_iter().enumerate() {
            let keys = (n < 9).then(|| format!("Alt+{}", n + 1));
            // «Unity … не найден» — не действие: только имя (как в egui).
            let label = if look.main == MainAction::Nothing {
                item.name.clone()
            } else {
                format!("{} — {}", item.name, lower_first(&look.hint))
            };
            menu.push(Entry::Item { label, hint: keys, id: Request::Main(item.key.clone()).id() });
        }
        menu.push(Entry::Separator);
    }

    // Сочетание занято другой программой — видно прямо в меню:
    // быстрый запуск остаётся одиночным щелчком по значку.
    menu.push(Entry::Item { label: tr("Быстрый запуск"), hint: hotkey_hint, id: Request::Quick.id() });
    menu.push(Entry::Item { label: tr("Открыть Anvil"), hint: None, id: Request::Show.id() });
    menu.push(Entry::Separator);
    menu.push(Entry::Item {
        label: tr("Выход — запущенное продолжит работать"), hint: None, id: Request::Quit.id()
    });
    menu
}

impl ShellView {
    /// Инициализация трея один раз после `attach_working` (только рабочий
    /// профиль и право записи — решает вызывающий; здесь тот же гейт, чтобы
    /// демо и `--config` системных действий не делали случайно).
    /// Отказ создания значка не прячет окно: оно остаётся видимым, а
    /// При отказе значка `main` вызывает `desktop_show`.
    pub(super) fn desktop_tray_init(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.desktop_tray.started || !self.can_edit() {
            return;
        }
        self.desktop_tray.started = true;
        self.desktop_tray.hwnd = anvil_gpui::taskbar::window_handle(window);

        // Крестик: пока значок готов и настройка включена — прячем, а не
        // закрываем. Обработчик живёт до уничтожения окна и каждый раз
        // перечитывает готовность и настройку.
        let weak = cx.weak_entity();
        window.on_window_should_close(cx, move |window, app_cx| {
            weak.update(app_cx, |view, view_cx| {
                let wants_tray = close_hides(
                    view.desktop_tray_ready(),
                    view.desktop_tray.quitting,
                    view.config.window.close_to_tray,
                );
                if wants_tray && view.desktop_hide(window, view_cx) {
                    if !view.config.window.tray_hint_shown {
                        view.config.window.tray_hint_shown = true;
                        if view.save_settings(view_cx) {
                            view.desktop_notify_hint();
                        }
                    }
                    return false;
                }
                true
            })
            .unwrap_or(true)
        });

        let (tx, rx) = async_channel::bounded::<Event>(16);
        let events = cx.spawn_in(window, async move |this, cx| {
            while let Ok(event) = rx.recv().await {
                if this.update_in(cx, move |view, window, cx| view.desktop_tray_event(event, window, cx)).is_err() {
                    break;
                }
            }
        });
        self.desktop_tray._events = Some(events);

        // Меню пересобирается раз в секунду (сама платформа не пересобирает
        // неизменное и не трогает открытое под курсором).
        let timer = cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(Duration::from_secs(1)).await;
                if this.update(cx, |view, _cx| view.desktop_tray_rebuild_menu()).is_err() {
                    break;
                }
            }
        });
        self.desktop_tray._menu_timer = Some(timer);

        let Ok(icon) = image::load_from_memory(include_bytes!("../../../../anvil/assets/icon/icon-32.png")) else {
            return;
        };
        let rgba = icon.into_rgba8().into_raw();
        let menu = self.desktop_tray_entries();
        let on_event = move |event: anvil_platform::tray::TrayEvent| {
            use anvil_platform::tray::TrayEvent;
            let event = match event {
                TrayEvent::Click => Event::Click,
                TrayEvent::DoubleClick => Event::DoubleClick,
                TrayEvent::Menu(id) => Event::Menu(id),
            };
            let _ = tx.try_send(event);
        };
        #[cfg(debug_assertions)]
        if std::env::var_os("ANVIL_TEST_TRAY_FAILURE").is_some() {
            return;
        }
        match anvil_platform::tray::Tray::new(rgba, ICON_SIZE, "Anvil", menu, on_event) {
            Ok(tray) => self.desktop_tray.tray = Some(tray),
            Err(error) => {
                // Окно не трогаем: оно видимо при старте, недоступного
                // процесса не остаётся. Сообщение — в журнал вызывающему.
                eprintln!("tray icon: {error}");
            }
        }
    }

    /// Значок создан и жив: окно можно прятать.
    pub(super) fn desktop_tray_ready(&self) -> bool {
        self.desktop_tray.tray.is_some()
    }

    /// Окно сейчас спрятано в трей.
    pub(super) fn desktop_hidden(&self) -> bool {
        self.desktop_tray.hidden
    }

    /// Спрятать окно в трей. `false` — значка нет или окно не спряталось:
    /// вызывающий не должен считать окно невидимым. Уже спрятанное — `true`.
    pub(super) fn desktop_hide(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if self.desktop_tray.quitting || !self.desktop_tray_ready() {
            return false;
        }
        if self.desktop_tray.hidden {
            return true;
        }
        self.desktop_settings_cancel_capture(cx);
        self.settings_flush_aliases(cx);
        let Some(hwnd) = self.desktop_tray_hwnd(window) else { return false };
        if anvil_platform::hide_window(hwnd) {
            self.desktop_tray.hidden = true;
            self.desktop_tray_rebuild_menu();
            true
        } else {
            false
        }
    }

    /// Показать главное окно: развернуть свёрнутое, дать фокус окну.
    /// После выхода ничего не показывает.
    pub(super) fn desktop_show(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.desktop_tray.quitting {
            return;
        }
        self.desktop_tray.hidden = false;
        if let Some(hwnd) = self.desktop_tray_hwnd(window) {
            let _ = anvil_platform::show_window(hwnd);
        }
        cx.activate(true);
        window.activate_window();
    }

    /// Выйти по-настоящему: запущенное продолжит работать. Значок снимается
    /// сразу, окно закрывается в обход перехвата крестика (`quitting`).
    pub(super) fn desktop_exit(&mut self, window: &mut Window, _cx: &mut Context<Self>) {
        self.desktop_tray.quitting = true;
        self.desktop_tray.click_gen = self.desktop_tray.click_gen.wrapping_add(1);
        self.desktop_tray.click_task = None;
        self.desktop_tray.tray = None;
        self.desktop_tray.hidden = false;
        window.remove_window();
    }

    /// Настройки перечитаны (сохранение, F5): меню трея — про язык,
    /// закреплённое и сочетание — собирается заново (платформа сама
    /// неизменное не пересобирает).
    pub(super) fn desktop_tray_sync(&mut self, _cx: &mut Context<Self>) {
        self.desktop_tray_rebuild_menu();
    }

    /// HWND главного окна: живой сейчас, иначе запомненный при старте.
    fn desktop_tray_hwnd(&mut self, window: &Window) -> Option<isize> {
        match anvil_gpui::taskbar::window_handle(window) {
            Some(hwnd) if hwnd != 0 => {
                self.desktop_tray.hwnd = Some(hwnd);
                Some(hwnd)
            }
            _ => self.desktop_tray.hwnd.filter(|hwnd| *hwnd != 0),
        }
    }

    /// Строки меню сейчас: снимок Пульта плюс подсказка сочетания.
    fn desktop_tray_entries(&self) -> Vec<anvil_platform::tray::Entry> {
        build_menu(&self.items, &self.looks, &self.config.deck.pinned, self.desktop_tray_hotkey_hint())
    }

    /// Подпись сочетания быстрого запуска для меню: занято другой
    /// программой — прямо в подсказке («Ctrl+Alt+Space — занято»).
    fn desktop_tray_hotkey_hint(&self) -> Option<String> {
        let raw = self.config.quick.hotkey.trim();
        if raw.is_empty() {
            return None;
        }
        let keys = anvil_platform::hotkey::Combo::parse(raw)
            .map(|combo| combo.keys().join("+"))
            .unwrap_or_else(|| raw.to_owned());
        Some(if self.desktop_hotkey_state() == anvil_platform::hotkey::State::Busy {
            format!("{keys} — {}", tr("занято"))
        } else {
            keys
        })
    }

    /// Красная точка: есть падение, которое в окне ещё не видели; меню —
    /// по текущему снимку. Платформа одинаковое не пересобирает.
    fn desktop_tray_rebuild_menu(&mut self) {
        if self.desktop_tray.tray.is_none() {
            return;
        }
        let alert = self.runs.iter().any(|run| run.end == anvil_core::runs::End::Crashed && !run.seen);
        let entries = self.desktop_tray_entries();
        if let Some(tray) = &mut self.desktop_tray.tray {
            tray.set_alert(alert);
            tray.set_menu(entries);
        }
    }

    /// Одно событие трея в окне: щелчки с политикой ожидания, меню — сразу.
    fn desktop_tray_event(&mut self, event: Event, window: &mut Window, cx: &mut Context<Self>) {
        match event {
            Event::Click => {
                if self.desktop_tray.quitting {
                    return;
                }
                let double = anvil_platform::tray::double_click();
                if click_after_show(self.desktop_tray.shown_at, Instant::now(), double) {
                    return;
                }
                self.desktop_tray.click_gen = self.desktop_tray.click_gen.wrapping_add(1);
                let seq = self.desktop_tray.click_gen;
                let task = cx.spawn_in(window, async move |this, cx| {
                    cx.background_executor().timer(double).await;
                    let _ = this.update_in(cx, |view, window, cx| {
                        if view.desktop_tray.click_gen == seq && !view.desktop_tray.quitting {
                            view.desktop_quick_open(window, cx);
                        }
                    });
                });
                self.desktop_tray.click_task = Some(task);
            }
            Event::DoubleClick => {
                self.desktop_tray.click_gen = self.desktop_tray.click_gen.wrapping_add(1);
                self.desktop_tray.click_task = None;
                self.desktop_tray.shown_at = Some(Instant::now());
                self.desktop_show(window, cx);
            }
            Event::Menu(id) => {
                let Some(request) = Request::parse(&id) else { return };
                self.desktop_tray_request(request, window, cx);
            }
        }
    }

    /// Разобранная просьба меню.
    fn desktop_tray_request(&mut self, request: Request, window: &mut Window, cx: &mut Context<Self>) {
        match request {
            Request::Show => {
                self.desktop_tray.click_gen = self.desktop_tray.click_gen.wrapping_add(1);
                self.desktop_tray.click_task = None;
                self.desktop_tray.shown_at = Some(Instant::now());
                self.desktop_show(window, cx);
            }
            Request::Quick => self.desktop_quick_open(window, cx),
            Request::Quit => self.desktop_exit(window, cx),
            Request::Main(key) => {
                if let Some(index) = self.desktop_tray_index(&key) {
                    if self.opens_program_page(index) {
                        self.desktop_show(window, cx);
                    }
                    // Главное действие предмета: окно — к нему, иначе запустить.
                    self.item_primary(index, false, false, cx);
                    self.desktop_tray_rebuild_menu();
                }
            }
            Request::Page(key) => {
                if let Some(index) = self.desktop_tray_index(&key) {
                    self.desktop_show(window, cx);
                    self.open_program(index, cx);
                }
            }
            Request::Stop(key) => {
                let Some(index) = self.desktop_tray_index(&key) else { return };
                let Some(look) = self.looks.get(index).cloned() else { return };
                let Some((pid, _)) = look.running else { return };
                if look.own {
                    // Своя сборка из кода — сразу, как в egui.
                    self.stop_instance(index, pid, cx);
                } else {
                    // Остальное — с вопросом: окно показать и открыть тот же
                    // диалог остановки, что у страницы программы.
                    let service = self.items[index].group == anvil_core::deck::Group::Services;
                    let name = self.items[index].name.clone();
                    self.desktop_show(window, cx);
                    self.open_program(index, cx);
                    self.program_stop = Some((name, pid, service));
                    self.program_stop_state.open(window, cx);
                    cx.notify();
                }
                self.desktop_tray_rebuild_menu();
            }
        }
    }

    /// Предмет по ключу трея: меню собиралось по прежнему снимку, ключ
    /// устойчивее индекса (порядок мог пересчитаться).
    fn desktop_tray_index(&self, key: &str) -> Option<usize> {
        self.items.iter().position(|item| item.key == key)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use anvil_core::deck::{Group, Kind};
    use anvil_core::marks::{Icon as CoreIcon, Mark};
    use std::path::PathBuf;

    fn item(name: &str, group: Group) -> Item {
        Item {
            key: format!("|{name}"),
            project: PathBuf::from("demo"),
            kind: Kind::Rust,
            bin: Some(name.to_owned()),
            group,
            name: name.to_owned(),
            caption: String::new(),
            mark: Mark { accent: Some(anvil_core::marks::AccentKind::Violet), icon: CoreIcon::Play },
            no_git: false,
        }
    }

    fn look(running: bool) -> Look {
        Look { running: running.then_some((42, Some(0))), ..Look::quiet() }
    }

    #[test]
    fn requests_round_trip_through_menu_ids() {
        for request in [
            Request::Show,
            Request::Quick,
            Request::Quit,
            Request::Main(r"d:\dev\lantern|lantern-desktop".into()),
            Request::Page("k|x".into()),
            Request::Stop("k|y".into()),
        ] {
            assert_eq!(Request::parse(&request.id()), Some(request));
        }
        assert_eq!(Request::parse("header:3"), None);
        assert_eq!(Request::parse("sub:1"), None);
        assert_eq!(Request::parse(""), None);
    }

    #[test]
    fn close_hides_only_with_ready_tray_and_setting() {
        assert!(close_hides(true, false, true));
        assert!(!close_hides(false, false, true), "без значка крестик закрывает по-настоящему");
        assert!(!close_hides(true, true, true), "выход из трея не прячем");
        assert!(!close_hides(true, false, false), "настройка выключена");
    }

    #[test]
    fn tail_click_after_show_is_not_quick_launch() {
        let now = Instant::now();
        let double = Duration::from_millis(500);
        assert!(click_after_show(Some(now), now, double));
        assert!(click_after_show(Some(now - Duration::from_millis(100)), now, double));
        assert!(!click_after_show(Some(now - Duration::from_secs(2)), now, double));
        assert!(!click_after_show(None, now, double));
    }

    #[test]
    fn menu_lists_running_pinned_and_fixed_actions() {
        let service = item("lantern-server", Group::Services);
        let program = item("mirage", Group::Programs);
        let mut service_look = look(true);
        service_look.port = Some(18731);
        service_look.own = true;
        let pinned = vec![program.key.clone()];
        let menu = build_menu(
            &[service.clone(), program.clone()],
            &[service_look, look(false)],
            &pinned,
            Some("Ctrl+Alt+Space".to_owned()),
        );
        use anvil_platform::tray::Entry;
        assert!(matches!(menu[0], Entry::Header(ref text) if text == "Anvil"));
        // Служба — подменю журнала и остановки из кода (без вопроса).
        let sub = menu.iter().find(|e| matches!(e, Entry::Sub{label,..} if label == "lantern-server · :18731"));
        let Some(Entry::Sub { items, .. }) = sub else { panic!("service submenu missing: {menu:?}") };
        assert_eq!(items[0].1, Request::Page(service.key.clone()).id());
        assert_eq!(items[1].1, Request::Stop(service.key.clone()).id());
        // Закреплённая программа — пункт главного действия с Alt+1.
        let pin =
            menu.iter().find(|e| matches!(e, Entry::Item { id, .. } if id == &Request::Main(program.key.clone()).id()));
        let Some(Entry::Item { hint, .. }) = pin else { panic!("pinned item missing: {menu:?}") };
        assert_eq!(hint.as_deref(), Some("Alt+1"));
        // Фиксированный хвост: быстрый запуск, открыть, выход.
        let tail: Vec<&str> = menu
            .iter()
            .filter_map(|e| match e {
                Entry::Item { id, .. } => Some(id.as_str()),
                _ => None,
            })
            .collect();
        assert_eq!(&tail[tail.len() - 3..], ["quick", "show", "quit"]);
    }

    #[test]
    fn nothing_action_pinned_item_is_name_only() {
        let program = item("mirage", Group::Programs);
        let mut quiet_look = look(false);
        quiet_look.main = MainAction::Nothing;
        quiet_look.hint = "Unity не найден".to_owned();
        let menu = build_menu(std::slice::from_ref(&program), &[quiet_look], std::slice::from_ref(&program.key), None);
        use anvil_platform::tray::Entry;
        let pin = menu
            .iter()
            .find(|e| matches!(e, Entry::Item { id, .. } if id == &Request::Main(program.key.clone()).id()))
            .expect("pinned item");
        let Entry::Item { label, .. } = pin else { panic!("not an item") };
        assert_eq!(label, "mirage", "действие нечего делать — подписи действия нет");
    }

    #[test]
    fn lower_first_only_touches_first_char() {
        assert_eq!(lower_first("Запустить"), "запустить");
        assert_eq!(lower_first(""), "");
        assert_eq!(lower_first("A"), "a");
    }
}
