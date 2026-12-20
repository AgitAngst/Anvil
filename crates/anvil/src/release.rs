//! Выпуск версии: общее живёт в ядре (`anvil_core::release` — версия, правки
//! манифестов, черновик заметок, сценарий шагами, упаковка и публикация по
//! токену), здесь только реэкспорт прежнего пути `crate::release` и обёртка
//! публикации: токен находит egui-приложение, сеть — ядро.

use std::path::PathBuf;

pub use anvil_core::release::{
    Bump, FileEdit, base, bump, draft_notes, has_release_workflow, package, plan_edits, publish_with_token, tag_exists,
};

/// Создать GitHub Release и залить файлы. Возвращает адрес страницы выпуска.
pub fn publish(repo: &str, tag: &str, notes: &str, prerelease: bool, files: &[PathBuf]) -> Result<String, String> {
    let (token, _) = crate::github::find_token();
    let token = token.ok_or("no GitHub token: a release cannot be created")?;
    publish_with_token(&token, repo, tag, notes, prerelease, files)
}
