//! Записи машин серверов (`[[servers]]` в `anvil.toml`) как данные.
//!
//! Без `tone()` (результат — egui-`Tone` набора) и без `Seen::from_status`
//! (`anvil-servers::status`) — оба остаются в egui-крейте адаптерами.

use std::collections::BTreeMap;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

/// Порт SSH по умолчанию.
pub const SSH_PORT: u16 = 22;

/// Как входим на машину. Сами пароль и ключевая фраза — в хранилище учётных данных, не здесь.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Login {
    /// Пароль из хранилища.
    #[default]
    Password,
    /// Закрытый ключ из файла (фраза, если есть, — в хранилище).
    Key(PathBuf),
    /// Ключи ssh-agent.
    Agent,
}

/// Установленный на машине модуль так, как его показала последняя проверка.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Seen {
    /// `id` модуля из манифеста.
    pub module: String,
    /// Имя экземпляра; нет — основной.
    pub instance: Option<String>,
    /// `Some(false)` — служба остановлена.
    pub running: Option<bool>,
    pub version: Option<String>,
    pub address: Option<String>,
    pub fingerprint: Option<String>,
    /// Прочие поля `status --json` (секреты ядро уже заменило многоточием).
    pub extra: BTreeMap<String, String>,
    /// Порты, под которые ставили: по ним проверяют занятость у следующего экземпляра.
    pub ports: Vec<u16>,
    /// Когда проверяли (секунды UNIX).
    pub checked: i64,
}

impl Seen {
    /// Подпись экземпляра: основной — пусто.
    pub fn instance_name(&self) -> &str {
        self.instance.as_deref().unwrap_or("")
    }
}

/// Запись машины (`[[servers]]` в `anvil.toml`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Machine {
    /// Постоянный номер: по нему живёт запись в хранилище секретов.
    pub id: String,
    pub name: String,
    pub host: String,
    pub port: u16,
    pub user: String,
    pub login: Login,
    /// Отпечаток ключа машины, которому владелец поверил; пусто — ещё нет (первое подключение).
    pub fingerprint: String,
    /// Архитектура по `uname -m` при последней проверке.
    pub arch: String,
    /// Модули, найденные последней проверкой.
    pub modules: Vec<Seen>,
    /// Когда проверяли (секунды UNIX); 0 — ни разу.
    pub checked: i64,
}

impl Default for Machine {
    fn default() -> Self {
        Machine {
            id: String::new(),
            name: String::new(),
            host: String::new(),
            port: SSH_PORT,
            user: "root".to_owned(),
            login: Login::default(),
            fingerprint: String::new(),
            arch: String::new(),
            modules: Vec::new(),
            checked: 0,
        }
    }
}

impl Machine {
    /// Адрес для показа: `root@203.0.113.7` или с портом, если он не 22.
    pub fn address(&self) -> String {
        if self.port == SSH_PORT { self.host.clone() } else { format!("{}:{}", self.host, self.port) }
    }

    /// Адрес с логином: `root@203.0.113.7:2222`.
    pub fn target(&self) -> String {
        format!("{}@{}", self.user, self.address())
    }

    /// Записать или заменить модуль. Порты прежней записи не теряются, если новая их не знает.
    pub fn upsert(&mut self, mut seen: Seen) {
        match self.modules.iter_mut().find(|s| s.module == seen.module && s.instance == seen.instance) {
            Some(slot) => {
                if seen.ports.is_empty() {
                    seen.ports = std::mem::take(&mut slot.ports);
                }
                *slot = seen;
            }
            None => self.modules.push(seen),
        }
    }

    pub fn remove(&mut self, module: &str, instance: Option<&str>) {
        self.modules.retain(|s| !(s.module == module && s.instance.as_deref() == instance));
    }

    /// Порты других экземпляров модуля: имя экземпляра (основной — пусто) → порты.
    pub fn other_ports(&self, module: &str, instance: Option<&str>) -> BTreeMap<String, Vec<u16>> {
        self.modules
            .iter()
            .filter(|s| s.module == module && s.instance.as_deref() != instance)
            .map(|s| (s.instance_name().to_owned(), s.ports.clone()))
            .collect()
    }
}
