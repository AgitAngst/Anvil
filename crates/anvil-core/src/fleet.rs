//! Парк серверов и ботов: записи в `anvil.toml` (`[[fleet]]`) и их проверка как данные.
//!
//! Проверка TCP/HTTP (`check`) живёт в egui-крейте: она только кормит окно.

use serde::{Deserialize, Serialize};

/// Чем является запись.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Group {
    #[default]
    Server,
    Bot,
    Service,
}

/// Запись парка.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Entry {
    pub name: String,
    pub group: Group,
    /// Как проверять: `tcp:хост:порт` или `http(s)://адрес` (ответ 2xx — жив; версия — из JSON `version` или первого `X.Y.Z`).
    pub probe: String,
    /// Команда обновления (`cmd /C …`); пусто — кнопки нет.
    pub update_cmd: String,
    /// Команда отката; пусто — кнопки нет.
    pub rollback_cmd: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Probe {
    Tcp(String, u16),
    Http(String),
    None,
}

pub fn parse_probe(text: &str) -> Probe {
    let text = text.trim();
    if let Some(rest) = text.strip_prefix("tcp:") {
        if let Some((host, port)) = rest.rsplit_once(':')
            && !host.is_empty()
            && let Ok(port) = port.parse::<u16>()
        {
            return Probe::Tcp(host.to_owned(), port);
        }
        return Probe::None;
    }
    if text.starts_with("http://") || text.starts_with("https://") {
        return Probe::Http(text.to_owned());
    }
    Probe::None
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    Up,
    Down,
    /// Проверка не задана.
    Unknown,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Status {
    pub state: State,
    pub latency_ms: Option<u32>,
    pub version: Option<String>,
    /// Когда проверяли (секунды UNIX).
    pub checked: i64,
    pub error: Option<String>,
}
