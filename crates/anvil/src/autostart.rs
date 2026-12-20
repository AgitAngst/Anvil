//! Параметры автозапуска Anvil. Работу с ОС выполняет `anvil-platform`.

const TRAY_ARG: &str = "--tray";

fn entry() -> anvil_platform::Autostart {
    anvil_platform::Autostart::new("Anvil", TRAY_ARG)
}

pub fn enabled() -> bool {
    entry().enabled().unwrap_or(false)
}

pub fn set(on: bool) -> Result<(), String> {
    entry().set(on)
}

pub fn tray_start() -> bool {
    std::env::args().skip(1).any(|a| a == TRAY_ARG)
}
