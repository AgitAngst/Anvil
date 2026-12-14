//! Поиск проектов и сведения о них из `cargo metadata`.
//! Реализация — в общем ядре (`anvil_core::source`/`anvil_core::meta`): этот модуль
//! только реэкспортирует её под прежними именами для egui-приложения.

use std::path::{Path, PathBuf};

pub use anvil_core::deck::Kind;
pub use anvil_core::meta::{Bin, Meta};

/// Папки проектов включённых видов: сам корень, если он проект, и его прямые подпапки-проекты.
pub fn scan(roots: &[PathBuf], kinds: &[String]) -> Vec<(PathBuf, Kind)> {
    anvil_core::source::scan(roots, kinds)
}

/// Сведения о проекте из `cargo metadata` (без сети).
pub fn meta(dir: &Path) -> Result<Meta, String> {
    anvil_core::meta::meta(dir)
}

/// Одна ли это папка: cargo и проводник могут по-разному писать регистр и разделители.
pub fn same_dir(a: &Path, b: &Path) -> bool {
    anvil_core::source::same_dir(a, b)
}

/// Файлы-заметки проекта, которые стоит держать под рукой.
pub const NOTES: [&str; 6] = ["HANDOFF.md", "TODO.md", "SPEC.md", "DESIGN.md", "GUIDE.md", "README.md"];

pub fn notes(dir: &Path) -> Vec<(String, i64)> {
    NOTES
        .iter()
        .filter_map(|name| {
            let modified = std::fs::metadata(dir.join(name)).ok()?.modified().ok()?;
            let secs = modified.duration_since(std::time::UNIX_EPOCH).ok()?.as_secs() as i64;
            Some((name.to_string(), secs))
        })
        .collect()
}
