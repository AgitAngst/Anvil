//! Выпуск версии: общее живёт в ядре (`anvil_core::release` — версия, правки
//! манифестов, черновик заметок, сценарий шагами, упаковка и публикация по
//! токену), здесь только реэкспорт прежнего пути `crate::release` и обёртка
//! публикации: токен находит egui-приложение, сеть — ядро.

use std::path::PathBuf;

pub use anvil_core::release::Version;
pub use anvil_core::release::{
    Bump, FileEdit, FileSnapshot, GitState, Mode, PlanInput, RunOutcome, Step, base, build_steps, bump, draft_notes,
    git_state, github_repo, has_release_workflow, last_tag, mode_of, package, packaged_files, plan_edits,
    plan_is_stale, publish_with_token, run_steps, snapshot_plan, tag_exists,
};

/// Создать GitHub Release и залить файлы. Возвращает адрес страницы выпуска.
pub fn publish(repo: &str, tag: &str, notes: &str, prerelease: bool, files: &[PathBuf]) -> Result<String, String> {
    let (token, _) = crate::github::find_token();
    let token = token.ok_or("no GitHub token: a release cannot be created")?;
    publish_with_token(&token, repo, tag, notes, prerelease, files)
}
