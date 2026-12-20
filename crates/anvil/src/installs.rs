//! Установленные программы: `%LOCALAPPDATA%\Programs\<бинарник>\versions\<версия>` и `current`,
//! ярлык в «Пуске». Расклад общий с `anvil-update` — что бы ни поставило версию, Anvil или сама
//! программа, её видно и её можно откатить.
//!
//! Данные программ (`%APPDATA%\…`) здесь не живут и не трогаются никогда.

use std::path::{Path, PathBuf};

use crate::run;

// Сканирование установок общее с GPUI-оболочкой — живёт в ядре; здесь только ярлык,
// локальная метка версии и раскладка свежесобранного exe перед установкой.
pub use anvil_core::installs::{Installed, inside, programs_dir, root, scan};

/// Имя для людей: `lantern-desktop` → `Lantern Desktop`. Реализация — в ядре.
pub fn display_name(bin: &str) -> String {
    anvil_core::deck::bin_display_name(bin)
}

/// Ярлык в «Пуске»: `%APPDATA%\Microsoft\Windows\Start Menu\Programs\<Имя>.lnk`.
pub fn shortcut_path(bin: &str) -> PathBuf {
    std::env::var_os("APPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."))
        .join("Microsoft")
        .join("Windows")
        .join("Start Menu")
        .join("Programs")
        .join(format!("{}.lnk", display_name(bin)))
}

/// Создать или обновить ярлык на `current\<exe>`: ярлык не устаревает при смене версии.
pub fn create_shortcut(bin: &str) -> Result<PathBuf, String> {
    let lnk = shortcut_path(bin);
    if let Some(dir) = lnk.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let current = root(bin).join("current");
    let target = current.join(format!("{bin}{}", std::env::consts::EXE_SUFFIX));
    #[cfg(windows)]
    {
        // Пути — через переменные окружения: так их не нужно экранировать внутри скрипта.
        let script = "$s = (New-Object -ComObject WScript.Shell).CreateShortcut($env:ANVIL_LNK); \
                      $s.TargetPath = $env:ANVIL_TARGET; $s.WorkingDirectory = $env:ANVIL_DIR; \
                      $s.Description = $env:ANVIL_DESC; $s.Save()";
        let out = run::command("powershell.exe", Path::new("."))
            .args(["-NoProfile", "-NonInteractive", "-Command", script])
            .env("ANVIL_LNK", &lnk)
            .env("ANVIL_TARGET", &target)
            .env("ANVIL_DIR", &current)
            .env("ANVIL_DESC", display_name(bin))
            .output()
            .map_err(|e| e.to_string())?;
        if !out.status.success() {
            return Err(String::from_utf8_lossy(&out.stderr).trim().to_owned());
        }
    }
    #[cfg(not(windows))]
    {
        let _ = (&target, run::command);
    }
    Ok(lnk)
}

pub fn remove_shortcut(bin: &str) {
    let _ = std::fs::remove_file(shortcut_path(bin));
}

/// Метка версии локальной сборки: `0.1.0-3f89301`, с `-dirty`, если есть незакоммиченное.
/// Так две сборки одной версии из разных коммитов не затирают друг друга.
pub fn local_label(version: &str, commit: Option<&str>, dirty: bool) -> String {
    let mut label = version.to_owned();
    if let Some(hash) = commit {
        label.push('-');
        label.push_str(hash);
    }
    if dirty {
        label.push_str("-dirty");
    }
    label
}

/// Разложить свежесобранный exe во временную папку рядом с установкой — оттуда она целиком
/// переедет в `versions`, и пустого родителя не останется.
pub fn stage_local(exe: &Path, root: &Path, label: &str) -> Result<PathBuf, String> {
    let staging = root.join(format!(".stage-{label}"));
    anvil_update::install::remove_dir_patiently(&staging);
    std::fs::create_dir_all(&staging).map_err(|e| e.to_string())?;
    let name = exe.file_name().ok_or("no exe name")?;
    std::fs::copy(exe, staging.join(name)).map_err(|e| format!("{}: {e}", exe.display()))?;
    Ok(staging)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_and_labels() {
        assert_eq!(display_name("lantern-desktop"), "Lantern Desktop");
        assert_eq!(display_name("anvil"), "Anvil");
        assert_eq!(local_label("0.1.0", Some("3f89301"), false), "0.1.0-3f89301");
        assert_eq!(local_label("0.1.0", Some("3f89301"), true), "0.1.0-3f89301-dirty");
        assert!(shortcut_path("lantern-desktop").ends_with("Lantern Desktop.lnk"));
        assert!(inside(Path::new("C:/Users/A/Programs/demo/current/demo.exe"), Path::new("c:/users/a/programs/demo")));
        assert!(!inside(Path::new("C:/Users/A/Programs/demo2/demo.exe"), Path::new("C:/Users/A/Programs/demo")));
    }
}
