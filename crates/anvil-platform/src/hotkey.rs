//! Глобальное сочетание быстрого запуска (`Ctrl+Alt+Space`): `RegisterHotKey` в своём потоке с
//! очередью сообщений. Сочетание занято другой программой — это видимое состояние, а не тишина.
//! На Linux и macOS — заглушка: состояние `Invalid`, нажатий нет.

use std::sync::mpsc::Receiver;
use std::sync::{Arc, Mutex};

/// Что с сочетанием сейчас.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum State {
    /// Ещё регистрируется.
    Pending,
    /// Работает.
    #[cfg_attr(not(windows), allow(dead_code))]
    Ready,
    /// Занято другой программой — надо выбрать другое.
    Busy,
    /// Не разобрать (`Ctrl+Alt+?`) или не Windows.
    Invalid,
}

/// Сочетание: модификаторы и клавиша, как их понимает `RegisterHotKey`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Combo {
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    pub win: bool,
    /// Код виртуальной клавиши (`VK_SPACE` = 0x20, буквы и цифры — их ASCII в верхнем регистре).
    pub vk: u32,
}

impl Combo {
    /// «Ctrl+Alt+Space», «Win+Shift+K», «Alt+F2». Нужен хотя бы один модификатор.
    pub fn parse(text: &str) -> Option<Combo> {
        let mut combo = Combo { ctrl: false, alt: false, shift: false, win: false, vk: 0 };
        for part in text.split('+').map(str::trim) {
            match part.to_ascii_lowercase().as_str() {
                "ctrl" | "control" => combo.ctrl = true,
                "alt" => combo.alt = true,
                "shift" => combo.shift = true,
                "win" => combo.win = true,
                key if combo.vk == 0 => combo.vk = vk(key)?,
                _ => return None,
            }
        }
        (combo.vk != 0 && (combo.ctrl || combo.alt || combo.win)).then_some(combo)
    }

    /// Клавиши для подсказок: `["Ctrl", "Alt", "Space"]`.
    pub fn keys(&self) -> Vec<String> {
        let mut keys = Vec::new();
        for (on, name) in [(self.ctrl, "Ctrl"), (self.alt, "Alt"), (self.shift, "Shift"), (self.win, "Win")] {
            if on {
                keys.push(name.to_owned());
            }
        }
        keys.push(key_name(self.vk));
        keys
    }
}

/// Код клавиши по имени: буква, цифра, `Space`, `F1`…`F24`.
fn vk(key: &str) -> Option<u32> {
    let key = key.to_ascii_uppercase();
    match key.as_str() {
        "SPACE" => Some(0x20),
        k if k.len() == 1 && k.chars().all(|c| c.is_ascii_alphanumeric()) => Some(u32::from(k.as_bytes()[0])),
        k if k.starts_with('F') => k[1..].parse::<u32>().ok().filter(|n| (1..=24).contains(n)).map(|n| 0x6F + n),
        _ => None,
    }
}

fn key_name(vk: u32) -> String {
    match vk {
        0x20 => "Space".to_owned(),
        0x70..=0x87 => format!("F{}", vk - 0x6F),
        v => char::from_u32(v).map(String::from).unwrap_or_default(),
    }
}

/// Поток сочетания: нажатия приходят в `pressed`, состояние — в `state()`.
pub struct Hotkey {
    pub pressed: Receiver<()>,
    state: Arc<Mutex<State>>,
    combo: Arc<Mutex<Option<Combo>>>,
    /// Поток с очередью сообщений: ему шлётся «перерегистрировать». Идентификатор известен
    /// до возврата из `spawn` — поток уже создал очередь, и сообщения не теряются.
    thread: Option<u32>,
}

impl Hotkey {
    /// Запустить поток. `wake` зовётся после каждого нажатия и смены состояния — разбудить окно
    /// (оно может быть спрятано в трей).
    #[cfg(windows)]
    pub fn spawn(combo: Option<Combo>, wake: Arc<dyn Fn() + Send + Sync + 'static>) -> Hotkey {
        let (tx, pressed) = std::sync::mpsc::channel();
        let state = Arc::new(Mutex::new(if combo.is_some() { State::Pending } else { State::Invalid }));
        let combo = Arc::new(Mutex::new(combo));
        // Рукопожатие: поток создаёт очередь сообщений (`PeekMessageW`), шлёт свой
        // идентификатор — и только потом регистрирует сочетание и зовёт `wake`.
        // Поэтому `spawn` ждёт лишь создания очереди, не дожидаясь `wake`, а
        // `set`/`Drop` после возврата всегда постят в существующую очередь.
        let (ready_tx, ready_rx) = std::sync::mpsc::channel();
        let (s, c) = (state.clone(), combo.clone());
        let spawned =
            std::thread::Builder::new().name("anvil-hotkey".into()).spawn(move || imp::run(tx, ready_tx, s, c, wake));
        let thread = match spawned {
            Ok(_) => ready_rx.recv().ok(),
            Err(_) => None,
        };
        if thread.is_none() {
            *state.lock().unwrap_or_else(|e| e.into_inner()) = State::Invalid;
        }
        Hotkey { pressed, state, combo, thread }
    }

    #[cfg(not(windows))]
    pub fn spawn(combo: Option<Combo>, _: Arc<dyn Fn() + Send + Sync + 'static>) -> Hotkey {
        Self::unsupported(combo)
    }

    #[cfg(any(not(windows), test))]
    fn unsupported(combo: Option<Combo>) -> Hotkey {
        Hotkey {
            pressed: std::sync::mpsc::channel().1,
            state: Arc::new(Mutex::new(State::Invalid)),
            combo: Arc::new(Mutex::new(combo)),
            thread: None,
        }
    }

    pub fn state(&self) -> State {
        self.state.lock().map(|s| s.clone()).unwrap_or(State::Invalid)
    }

    pub fn combo(&self) -> Option<Combo> {
        self.combo.lock().ok().and_then(|c| *c)
    }

    /// Сменить сочетание (настройки); `None` — снять (пока в настройках ждут новое).
    pub fn set(&self, combo: Option<Combo>) {
        if let Ok(mut c) = self.combo.lock() {
            *c = combo;
        }
        // Не на Windows регистрировать некому — как в `spawn`, сразу «не задано».
        let next = if self.thread.is_some() && combo.is_some() { State::Pending } else { State::Invalid };
        if let Ok(mut s) = self.state.lock() {
            *s = next;
        }
        #[cfg(windows)]
        if let Some(thread) = self.thread {
            imp::reregister(thread);
        }
    }
}

/// При выходе поток останавливается и сочетание снимается: после `drop` его можно занять снова.
#[cfg(windows)]
impl Drop for Hotkey {
    fn drop(&mut self) {
        if let Some(thread) = self.thread {
            imp::stop(thread);
        }
    }
}

/// Отправка нажатия: канал живёт столько же, сколько окно.
#[cfg(windows)]
type Pressed = std::sync::mpsc::Sender<()>;

#[cfg(windows)]
mod imp {
    use super::{Combo, Pressed, State};
    use std::sync::{Arc, Mutex};
    use windows_sys::Win32::System::Threading::GetCurrentThreadId;
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
        MOD_ALT, MOD_CONTROL, MOD_NOREPEAT, MOD_SHIFT, MOD_WIN, RegisterHotKey, UnregisterHotKey,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GetMessageW, MSG, PeekMessageW, PostThreadMessageW, WM_APP, WM_HOTKEY,
    };

    const ID: i32 = 1;
    /// «Перерегистрировать»: сочетание сменили в настройках.
    const REREGISTER: u32 = WM_APP + 1;
    /// «Остановиться»: владелец уничтожен — выйти из цикла и снять сочетание.
    const STOP: u32 = WM_APP + 2;

    pub fn run(
        tx: Pressed,
        ready: std::sync::mpsc::Sender<u32>,
        state: Arc<Mutex<State>>,
        combo: Arc<Mutex<Option<Combo>>>,
        wake: Arc<dyn Fn() + Send + Sync + 'static>,
    ) {
        // SAFETY: у потока своя очередь сообщений; регистрация и снятие — в этом же потоке.
        unsafe {
            // Создать очередь до рукопожатия: `PostThreadMessageW` в поток без очереди
            // отклоняется, и «перерегистрировать»/«остановиться» терялись навсегда.
            // Сразу после этого `spawn` получает идентификатор, а все сообщения
            // вызовов `set`/`Drop` уже встают в очередь.
            let mut peek: MSG = std::mem::zeroed();
            let _ = PeekMessageW(&mut peek, std::ptr::null_mut(), 0, 0, 0);
            let _ = ready.send(GetCurrentThreadId());
            let register = || {
                UnregisterHotKey(std::ptr::null_mut(), ID);
                // Замок сочетания держится через регистрацию и запись состояния: `set`
                // либо успевает до снимка (регистрируется новое), либо ждёт и пишет
                // `Pending` уже после `Ready` — ложного «готово» со старым сочетанием нет.
                let guard = combo.lock().unwrap_or_else(|e| e.into_inner());
                let result = match *guard {
                    Some(c) => {
                        let mut mods = MOD_NOREPEAT;
                        for (on, flag) in
                            [(c.ctrl, MOD_CONTROL), (c.alt, MOD_ALT), (c.shift, MOD_SHIFT), (c.win, MOD_WIN)]
                        {
                            if on {
                                mods |= flag;
                            }
                        }
                        if RegisterHotKey(std::ptr::null_mut(), ID, mods, c.vk) != 0 {
                            State::Ready
                        } else {
                            State::Busy
                        }
                    }
                    None => State::Invalid,
                };
                if let Ok(mut s) = state.lock() {
                    *s = result;
                }
            };
            register();
            wake();
            let mut msg: MSG = std::mem::zeroed();
            while GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) > 0 {
                match msg.message {
                    WM_HOTKEY if msg.wParam == ID as usize => {
                        if tx.send(()).is_err() {
                            break;
                        }
                        wake();
                    }
                    REREGISTER => {
                        register();
                        wake();
                    }
                    STOP => break,
                    _ => {}
                }
            }
            UnregisterHotKey(std::ptr::null_mut(), ID);
        }
    }

    pub fn reregister(thread: u32) {
        // SAFETY: сообщение без указателей; поток разберёт его в своей очереди.
        unsafe {
            PostThreadMessageW(thread, REREGISTER, 0, 0);
        }
    }

    pub fn stop(thread: u32) {
        // SAFETY: сообщение без указателей; поток разберёт его в своей очереди.
        unsafe {
            PostThreadMessageW(thread, STOP, 0, 0);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[cfg(windows)]
    use std::time::{Duration, Instant};

    #[cfg(windows)]
    fn noop_wake() -> Arc<dyn Fn() + Send + Sync + 'static> {
        Arc::new(|| {})
    }

    #[test]
    fn combos_parse_and_print() {
        let c = Combo::parse("Ctrl+Alt+Space").unwrap();
        assert!(c.ctrl && c.alt && !c.shift && !c.win);
        assert_eq!(c.vk, 0x20);
        assert_eq!(c.keys(), ["Ctrl", "Alt", "Space"]);
        assert_eq!(Combo::parse("win + shift + k").unwrap().keys(), ["Shift", "Win", "K"]);
        assert_eq!(Combo::parse("Alt+F2").unwrap().vk, 0x71);
        // Без модификатора сочетание съело бы клавишу во всех программах.
        assert_eq!(Combo::parse("Space"), None);
        assert_eq!(Combo::parse("Ctrl+Alt+Space+K"), None);
        assert_eq!(Combo::parse("Ctrl+Enter"), None);
    }

    #[test]
    fn unsupported_platform_is_invalid_and_never_presses() {
        let combo = Combo::parse("Ctrl+Alt+Space").unwrap();
        let hotkey = Hotkey::unsupported(Some(combo));
        assert_eq!(hotkey.state(), State::Invalid);
        hotkey.set(Some(Combo::parse("Ctrl+Alt+F24").unwrap()));
        assert_eq!(hotkey.state(), State::Invalid);
        hotkey.set(None);
        assert_eq!(hotkey.state(), State::Invalid);
        assert_eq!(hotkey.combo(), None);
        assert!(hotkey.pressed.try_recv().is_err());
    }

    #[cfg(windows)]
    fn wait_state(hotkey: &Hotkey, want: State, timeout: Duration) -> bool {
        let deadline = Instant::now() + timeout;
        loop {
            if hotkey.state() == want {
                return true;
            }
            if Instant::now() >= deadline {
                return false;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    #[cfg(windows)]
    #[test]
    fn busy_combo_is_reported_not_ready() {
        // Редкие F-клавиши: тесты идут параллельно и не должны мешать друг другу.
        let combo = Combo::parse("Ctrl+Alt+Shift+F24").unwrap();
        let first = Hotkey::spawn(Some(combo), noop_wake());
        assert!(wait_state(&first, State::Ready, Duration::from_secs(5)), "first: {:?}", first.state());
        let second = Hotkey::spawn(Some(combo), noop_wake());
        assert!(wait_state(&second, State::Busy, Duration::from_secs(5)), "second: {:?}", second.state());
        assert_eq!(first.state(), State::Ready);
    }

    #[cfg(windows)]
    #[test]
    fn set_replaces_combo_and_frees_the_old_one() {
        let old = Combo::parse("Ctrl+Alt+Shift+F23").unwrap();
        let new = Combo::parse("Ctrl+Alt+Shift+F22").unwrap();
        let hotkey = Hotkey::spawn(Some(old), noop_wake());
        assert!(wait_state(&hotkey, State::Ready, Duration::from_secs(5)), "spawn: {:?}", hotkey.state());
        hotkey.set(Some(new));
        assert!(wait_state(&hotkey, State::Ready, Duration::from_secs(5)), "set: {:?}", hotkey.state());
        assert_eq!(hotkey.combo(), Some(new));
        // Старое сочетание после смены свободно.
        let again = Hotkey::spawn(Some(old), noop_wake());
        assert!(wait_state(&again, State::Ready, Duration::from_secs(5)), "old again: {:?}", again.state());
    }

    #[cfg(windows)]
    #[test]
    fn set_none_removes_and_drop_frees_the_combo() {
        let combo = Combo::parse("Ctrl+Alt+Shift+F21").unwrap();
        let hotkey = Hotkey::spawn(Some(combo), noop_wake());
        assert!(wait_state(&hotkey, State::Ready, Duration::from_secs(5)), "spawn: {:?}", hotkey.state());
        hotkey.set(None);
        assert!(wait_state(&hotkey, State::Invalid, Duration::from_secs(5)), "set None: {:?}", hotkey.state());
        assert_eq!(hotkey.combo(), None);
        hotkey.set(Some(combo));
        assert!(wait_state(&hotkey, State::Ready, Duration::from_secs(5)), "set back: {:?}", hotkey.state());
        drop(hotkey);
        // После выхода владельца поток снимает сочетание — его можно занять снова.
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            let again = Hotkey::spawn(Some(combo), noop_wake());
            if wait_state(&again, State::Ready, Duration::from_millis(200)) {
                break;
            }
            assert!(Instant::now() < deadline, "combo still busy after drop: {:?}", again.state());
            drop(again);
            std::thread::sleep(Duration::from_millis(50));
        }
    }

    #[cfg(windows)]
    #[test]
    fn immediate_drop_frees_the_combo() {
        // Владелец уничтожен сразу после `spawn`, до первой регистрации.
        let combo = Combo::parse("Ctrl+Alt+Shift+F20").unwrap();
        drop(Hotkey::spawn(Some(combo), noop_wake()));
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            let again = Hotkey::spawn(Some(combo), noop_wake());
            if wait_state(&again, State::Ready, Duration::from_millis(200)) {
                break;
            }
            assert!(Instant::now() < deadline, "combo still busy after immediate drop: {:?}", again.state());
            drop(again);
            std::thread::sleep(Duration::from_millis(50));
        }
    }

    #[cfg(windows)]
    #[test]
    fn immediate_set_registers_the_latest_combo() {
        // Смена до первой регистрации: в итоге активно новое, старое свободно.
        let old = Combo::parse("Ctrl+Alt+Shift+F19").unwrap();
        let new = Combo::parse("Ctrl+Alt+Shift+F18").unwrap();
        let hotkey = Hotkey::spawn(Some(old), noop_wake());
        hotkey.set(Some(new));
        assert!(wait_state(&hotkey, State::Ready, Duration::from_secs(5)), "set: {:?}", hotkey.state());
        assert_eq!(hotkey.combo(), Some(new));
        let again = Hotkey::spawn(Some(old), noop_wake());
        assert!(wait_state(&again, State::Ready, Duration::from_secs(5)), "old again: {:?}", again.state());
    }
}
