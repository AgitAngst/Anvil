//! Пульт: что можно запустить — программы, службы и боты из проектов на Rust, проекты Godot и
//! Unity. Здесь модель и порядок; сборка предметов из проектов (`items`) живёт в egui-крейте
//! (ей нужны `worker`/`registry`/`engines`/`installs`).

use std::path::{Path, PathBuf};

use crate::config::{DeckSettings, Preset, Source};
use crate::marks::{Icon, Mark};

/// Вид проекта. Пока Anvil показывает только Rust (`kinds = ["rust"]` в `anvil.toml`); остальные
/// узнаются, чтобы их можно было включить, не переписывая поиск.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Rust,
    Godot,
    Unity,
    /// Просто репозиторий git — ни одного из известных видов.
    Git,
}

impl Kind {
    /// Имя в `anvil.toml`.
    pub fn code(self) -> &'static str {
        match self {
            Kind::Rust => "rust",
            Kind::Godot => "godot",
            Kind::Unity => "unity",
            Kind::Git => "git",
        }
    }

    /// Имя для людей.
    pub fn label(self) -> &'static str {
        match self {
            Kind::Rust => "Rust",
            Kind::Godot => "Godot",
            Kind::Unity => "Unity",
            Kind::Git => "Git",
        }
    }

    /// Что это за папка: по `Cargo.toml`, `project.godot`, `ProjectSettings/ProjectVersion.txt`, `.git`.
    pub fn detect(dir: &Path) -> Option<Kind> {
        if dir.join("Cargo.toml").is_file() {
            Some(Kind::Rust)
        } else if dir.join("project.godot").is_file() {
            Some(Kind::Godot)
        } else if dir.join("ProjectSettings").join("ProjectVersion.txt").is_file() {
            Some(Kind::Unity)
        } else if dir.join(".git").exists() {
            Some(Kind::Git)
        } else {
            None
        }
    }
}

/// Кем Anvil считает бинарник.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    /// Программа с окном.
    Program,
    /// Долгоживущий консольный процесс: сервер, бот.
    Service,
    /// Консольный инструмент (`uniffi-bindgen`): на Пульт не попадает, виден только в Кузнице.
    Tool,
}

/// Группа Пульта. Порядок групп постоянный.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Group {
    Programs,
    Services,
    Games,
}

impl Group {
    pub const ALL: [Group; 3] = [Group::Programs, Group::Services, Group::Games];
}

/// Предмет Пульта: проект и что в нём запускать.
#[derive(Debug, Clone, PartialEq)]
pub struct Item {
    /// Постоянный ключ: `<папка проекта в нижнем регистре>|<бинарник>` или `…|engine`.
    pub key: String,
    pub project: PathBuf,
    pub kind: Kind,
    /// Бинарник Rust; у проекта Godot и Unity — `None`.
    pub bin: Option<String>,
    pub group: Group,
    /// Имя на Пульте: «Lantern», «Lantern Admin», «lantern-server», «IQube».
    pub name: String,
    /// Подпись моноширинным рядом с именем: бинарник, «Godot 4.7».
    pub caption: String,
    pub mark: Mark,
    /// Проект не под git.
    pub no_git: bool,
}

impl Item {
    /// Это сам Anvil — «это окно»: запускать его с Пульта незачем.
    pub fn is_self(&self) -> bool {
        self.bin.as_deref() == Some("anvil") // главный бинарник приложения — имя знает ядро
    }
}

/// Профиль предмета так, как его запускает Пульт.
#[derive(Debug, Clone, PartialEq)]
pub struct Profile {
    /// Пусто — встроенный «обычный».
    pub name: String,
    pub source: Source,
    pub args: String,
    pub cwd: Option<PathBuf>,
    pub env: Vec<(String, String)>,
    /// Порт из условия готовности — для чипа «:18731».
    pub port: Option<u16>,
}

impl Profile {
    /// Имя для людей: «обычный», «test».
    pub fn label(&self) -> String {
        if self.name.is_empty() { crate::i18n::t("обычный").to_owned() } else { self.name.clone() }
    }
}

/// Профили предмета: всегда есть «обычный» (установленная копия без аргументов, а если не
/// установлено — сборка из кода), за ним — профили проекта для этого бинарника.
pub fn profiles(item: &Item, presets: &[Preset], installed: bool) -> Vec<Profile> {
    let builtin = Profile {
        name: String::new(),
        source: if installed { Source::Installed } else { Source::Code },
        args: String::new(),
        cwd: None,
        env: Vec::new(),
        port: None,
    };
    // Без имени или с повторённым именем профиль не выбрать (выбор хранится по имени) — такие пропускаются.
    let mut seen = std::collections::HashSet::new();
    let own = presets
        .iter()
        .filter(|p| item.bin.as_deref() == Some(p.bin.as_str()))
        .filter(move |p| !p.name.trim().is_empty() && seen.insert(p.name.clone()))
        .map(|p| Profile {
            name: p.name.clone(),
            source: p.source,
            args: p.args.clone(),
            cwd: p.cwd.clone(),
            env: p.env.iter().map(|(k, v)| (k.clone(), v.clone())).collect(),
            port: p.port(),
        });
    std::iter::once(builtin).chain(own).collect()
}

/// Выбранный профиль: по имени, иначе «обычный».
pub fn chosen<'a>(profiles: &'a [Profile], name: Option<&str>) -> &'a Profile {
    name.and_then(|n| profiles.iter().find(|p| p.name == n)).unwrap_or(&profiles[0])
}

pub fn key(project: &Path, what: &str) -> String {
    format!("{}|{what}", project.to_string_lossy().to_lowercase())
}

/// Значок по имени из `anvil.toml` (`icon = "target"`).
pub fn icon_named(name: &str) -> Option<Icon> {
    Icon::named(name)
}

/// Закреплённые так, как их нумеруют Alt+1…9 (Пульт, палитра, трей, настройки): `items` — уже в
/// порядке Пульта, сам Anvil не считается.
pub fn numbered<'a>(items: &'a [Item], deck: &DeckSettings) -> Vec<&'a Item> {
    items.iter().filter(|i| !i.is_self() && deck.pinned.contains(&i.key)).collect()
}

/// Порядок строк: по группам; внутри — закреплённые в порядке закрепления, потом недавно
/// запущенные, потом по имени. Сам Anvil — последний среди программ. Убранные не показываются.
pub fn order(items: &[Item], deck: &DeckSettings) -> Vec<String> {
    let mut list: Vec<&Item> = items.iter().filter(|i| !deck.removed.contains(&i.key)).collect();
    list.sort_by_key(|i| {
        let pin = deck.pinned.iter().position(|k| *k == i.key).unwrap_or(usize::MAX);
        let launched = deck.launched.get(&i.key).copied().unwrap_or(0);
        (i.group, i.is_self(), pin, std::cmp::Reverse(launched), i.name.to_lowercase())
    });
    list.into_iter().map(|i| i.key.clone()).collect()
}
