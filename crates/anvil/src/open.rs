//! Быстрые переходы: папка в проводнике, терминал в папке, VS Code.
//! Всё запускается отдельно от Anvil и не ждётся. Выбор программы по ОС выполняет
//! `anvil-platform` (на не-Windows — рабочие переносимые альтернативы); здесь только подписи.

use std::path::Path;

/// Открыть папку в проводнике.
pub fn folder(path: &Path) -> Result<(), String> {
    anvil_platform::open_folder(path)
}

/// Открыть файл программой по умолчанию (журнал `.log` — Блокнотом или тем, что назначено).
pub fn file(path: &Path) -> Result<(), String> {
    anvil_platform::open_file(path)
}

/// Терминал в папке: Windows Terminal, если он есть, иначе обычная консоль.
pub fn terminal(path: &Path) -> Result<(), String> {
    anvil_platform::open_terminal(path)
}

/// Открыть файл в VS Code на нужной строке: `code -g файл:строка:столбец`.
pub fn code_at(file: &Path, line: u32, col: u32, dir: &Path) -> Result<(), String> {
    anvil_platform::open_code_at(file, line, col, dir)
}

/// Открыть папку или файл в VS Code (`code` из PATH).
pub fn code(target: &Path, dir: &Path) -> Result<(), String> {
    anvil_platform::open_code(target, dir)
}
