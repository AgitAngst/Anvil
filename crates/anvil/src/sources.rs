//! Источники проектов в egui-оболочке: разбор адреса, сопоставление репозитория
//! аккаунта с папкой и состояние окна «Добавить проект». Чистая логика — в
//! `anvil_core::sources` (общий с GPUI); здесь адаптер на `worker::Project`
//! (origin из git-снимка потока) и поток клонирования с пробуждением окна.

use std::path::PathBuf;
use std::sync::mpsc::Sender;

use anvil_core::sources::LocalRepo;
use crate::config::Config;
use crate::github::{AccountRepo, Repo};
use crate::worker::Project;

// Общая логика ядра — одним путём `crate::sources::…`, как раньше.
pub use anvil_core::sources::{clone_blocking, clone_root, clone_url, explain_key, is_private, parse_address, safe_name, slugs};

/// Локальные репозитории из проектов потока: origin читает worker, не эта оболочка.
fn locals(projects: &[Project]) -> Vec<LocalRepo> {
    projects
        .iter()
        .filter_map(|p| {
            let url = p.git()?.github()?;
            Some(LocalRepo { repo: Repo::from_url(&url)?, path: p.path.clone() })
        })
        .collect()
}

/// Проект, у которого origin — этот репозиторий.
pub fn local_for<'a>(repo: &Repo, projects: &'a [Project]) -> Option<&'a Project> {
    let locals = locals(projects);
    let found = anvil_core::sources::local_for(repo, &locals)?;
    projects.iter().find(|p| p.path == found.path)
}

/// Репозитории аккаунта, которых нет на диске и о которых владельцу ещё не говорили.
pub fn new_repos<'a>(config: &Config, account: &'a [AccountRepo], projects: &[Project]) -> Vec<&'a AccountRepo> {
    anvil_core::sources::new_repos(config, account, &locals(projects))
}

/// Чем кончилось клонирование.
pub struct Cloned {
    pub repo: Repo,
    pub result: Result<PathBuf, String>,
}

/// `git clone` в `root/<имя>` в своём потоке. Папка уже есть — ошибка, ничего не трогаем.
pub fn clone(wake: crate::wake::Wake, tx: Sender<Cloned>, repo: Repo, root: PathBuf) {
    let spawned = std::thread::Builder::new().name("anvil-clone".into()).spawn({
        let (wake, tx, repo) = (wake.clone(), tx.clone(), repo.clone());
        move || {
            let result = clone_blocking(&repo, &root);
            let _ = tx.send(Cloned { repo, result });
            (wake)();
        }
    });
    if spawned.is_err() {
        let _ = tx.send(Cloned { repo, result: Err("cannot start a thread".to_owned()) });
        (wake)();
    }
}

/// Состояние окна «Добавить проект».
#[derive(Default)]
pub struct State {
    pub open: bool,
    /// 0 — «С GitHub», 1 — «Папка», 2 — «Адрес».
    pub tab: usize,
    pub address: String,
    pub filter: String,
    /// Репозитории аккаунта или причина, почему списка нет; `None` — ещё не спрашивали.
    pub account: Option<Result<Vec<AccountRepo>, String>>,
    pub loading: bool,
    /// Что клонируется сейчас.
    pub cloning: Option<Repo>,
    /// Ошибка последнего клонирования.
    pub error: Option<String>,
}
