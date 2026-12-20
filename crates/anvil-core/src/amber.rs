//! Коротко о серверах Amber: сводка, которую amber-admin пишет после каждой проверки
//! (`%APPDATA%\amber\Amber\config\admin-servers.json`). Anvil её только читает — ни адресов,
//! ни ключей, ни своих запросов к серверам; подробности — в самом amber-admin.
//!
//! Общий файл обеих оболочек (egui реэкспортирует его из `crate::amber`): здесь только
//! данные, разбор и наблюдение за файлом; цвет точки и слова для людей дают оболочки.

use std::path::PathBuf;
use std::time::{Duration, Instant, SystemTime};

use serde::Deserialize;

/// Бинарник, у проекта которого показывается строка.
pub const ADMIN: &str = "amber-admin";

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Summary {
    /// Когда amber-admin проверял, секунды Unix.
    pub checked_at: i64,
    #[serde(default)]
    pub servers: Vec<Server>,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Server {
    pub name: String,
    /// `up`, `down`, `bare`, `unreachable`, `unknown`.
    pub health: String,
    pub version: Option<String>,
    pub members: Option<usize>,
    pub online: Option<usize>,
}

/// Состояние сервера из сводки: те же коды, что пишет amber-admin, одним типом
/// для обеих оболочек (тон и перевод строки у каждой оболочки свои).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Health {
    /// Код `up`: служба работает.
    Up,
    /// Код `down`: служба остановлена.
    Down,
    /// Код `unreachable`: до сервера не достучаться.
    Unreachable,
    /// Код `bare`: Amber на сервере не установлен.
    Bare,
    /// Любой другой код (включая пустой): сервер не проверен.
    Unknown,
}

impl Health {
    pub fn classify(code: &str) -> Health {
        match code {
            "up" => Health::Up,
            "down" => Health::Down,
            "unreachable" => Health::Unreachable,
            "bare" => Health::Bare,
            _ => Health::Unknown,
        }
    }

    /// Код amber-admin у этого состояния.
    pub fn code(self) -> &'static str {
        match self {
            Health::Up => "up",
            Health::Down => "down",
            Health::Unreachable => "unreachable",
            Health::Bare => "bare",
            Health::Unknown => "unknown",
        }
    }
}

/// Имя сервера для людей. amber-admin пишет «адрес (метка)»: адрес на экран не выводится,
/// показывается только метка. Меток нет — имя как есть.
pub fn label(name: &str) -> &str {
    match (name.find('('), name.rfind(')')) {
        (Some(open), Some(close)) if close > open + 1 => name[open + 1..close].trim(),
        _ => name,
    }
}

pub fn path() -> Option<PathBuf> {
    std::env::var_os("APPDATA")
        .map(|dir| PathBuf::from(dir).join("amber").join("Amber").join("config").join("admin-servers.json"))
}

/// Серверы из сводки — только если сводка прочитана и у проекта есть amber-admin
/// (`has_admin` решает оболочка по своему виду проекта); иначе пусто.
pub fn visible_servers(summary: Option<&Result<Summary, String>>, has_admin: bool) -> Vec<Server> {
    match (summary, has_admin) {
        (Some(Ok(summary)), true) => summary.servers.clone(),
        _ => Vec::new(),
    }
}

/// Следит за файлом сводки: перечитывает, только когда он поменялся, и смотрит не чаще раза в 3 с.
#[derive(Default)]
pub struct Watch {
    looked: Option<Instant>,
    modified: Option<SystemTime>,
    /// `None` — сводки нет (amber-admin ещё не проверял серверы на этой машине).
    pub summary: Option<Result<Summary, String>>,
}

impl Watch {
    pub fn get(&mut self) -> Option<&Result<Summary, String>> {
        if self.looked.is_none_or(|t| t.elapsed() >= Duration::from_secs(3)) {
            self.looked = Some(Instant::now());
            let file = path();
            let modified = file.as_ref().and_then(|p| std::fs::metadata(p).ok()).and_then(|m| m.modified().ok());
            if modified != self.modified {
                self.modified = modified;
                self.summary = file.filter(|_| modified.is_some()).map(|p| read(&p));
            }
        }
        self.summary.as_ref()
    }
}

fn read(path: &std::path::Path) -> Result<Summary, String> {
    let text = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
    parse(&text)
}

pub fn parse(text: &str) -> Result<Summary, String> {
    serde_json::from_str(text.trim_start_matches('\u{feff}')).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_what_admin_writes() {
        let text = r#"{
  "checked_at": 1790000000,
  "servers": [
    { "name": "home", "health": "up", "version": "0.3.0", "members": 5, "online": 2 },
    { "name": "spare", "health": "unreachable", "version": null, "members": null, "online": null }
  ]
}"#;
        let summary = parse(text).unwrap();
        assert_eq!(summary.checked_at, 1_790_000_000);
        assert_eq!(summary.servers.len(), 2);
        assert_eq!(summary.servers[0].online, Some(2));
        assert_eq!(summary.servers[1].health, "unreachable");
        assert!(parse("{").is_err());
    }

    #[test]
    fn address_is_never_shown() {
        assert_eq!(label("203.0.113.7 (Moscow)"), "Moscow");
        assert_eq!(label("home"), "home");
        assert_eq!(label("odd ()"), "odd ()");
    }

    #[test]
    fn health_classifies_admin_codes() {
        for (code, health) in [
            ("up", Health::Up),
            ("down", Health::Down),
            ("unreachable", Health::Unreachable),
            ("bare", Health::Bare),
            ("unknown", Health::Unknown),
            ("", Health::Unknown),
            ("UP", Health::Unknown),
        ] {
            assert_eq!(Health::classify(code), health, "{code}");
        }
        for health in [Health::Up, Health::Down, Health::Unreachable, Health::Bare, Health::Unknown] {
            assert_eq!(Health::classify(health.code()), health, "код {} читается обратно", health.code());
        }
    }

    #[test]
    fn parse_tolerates_bom_and_missing_optional_fields() {
        let summary =
            parse("\u{feff}{\"checked_at\": 7, \"servers\": [{\"name\": \"x\", \"health\": \"bare\"}]}").unwrap();
        assert_eq!(summary.checked_at, 7);
        assert_eq!(summary.servers[0].version, None);
        assert_eq!(summary.servers[0].members, None);
        assert_eq!(summary.servers[0].online, None);
        // Нет списка серверов вообще — пустой список, а не ошибка.
        assert!(parse("{\"checked_at\": 7}").unwrap().servers.is_empty());
    }

    #[test]
    fn visible_servers_only_for_admin_project_with_readable_summary() {
        let ok = parse("{\"checked_at\": 7, \"servers\": [{\"name\": \"home\", \"health\": \"up\"}]}").unwrap();
        assert_eq!(visible_servers(Some(&Ok(ok.clone())), true).len(), 1);
        assert!(visible_servers(Some(&Ok(ok)), false).is_empty(), "без amber-admin сводка не его");
        assert!(visible_servers(Some(&Err("бито".to_owned())), true).is_empty(), "нечитаемая сводка — пусто");
        assert!(visible_servers(None, true).is_empty(), "нет сводки — пусто");
    }
}
