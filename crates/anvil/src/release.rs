//! Выпуск версии: общее живёт в ядре (`anvil_core::release` — версия, правки
//! манифестов, черновик заметок, сценарий шагами и упаковка), здесь только
//! реэкспорт прежнего пути `crate::release` и публикация в GitHub Release
//! (нужны токен и сеть egui-приложения).

use std::path::PathBuf;

pub use anvil_core::release::Version;
pub use anvil_core::release::{
    Bump, FileEdit, GitState, Mode, PlanInput, RunOutcome, Step, base, build_steps, bump, draft_notes, git_state,
    github_repo, has_release_workflow, last_tag, mode_of, package, plan_edits, run_steps, tag_exists,
};

/// Адрес API GitHub. Переменная `ANVIL_GITHUB_API` — только для проверок на подставном сервере.
fn api() -> String {
    std::env::var("ANVIL_GITHUB_API").unwrap_or_else(|_| "https://api.github.com".into())
}

/// Создать GitHub Release и залить файлы. Возвращает адрес страницы выпуска.
pub fn publish(repo: &str, tag: &str, notes: &str, prerelease: bool, files: &[PathBuf]) -> Result<String, String> {
    #[derive(serde::Deserialize)]
    struct Created {
        html_url: String,
        upload_url: String,
    }
    let (token, _) = crate::github::find_token();
    let token = token.ok_or("no GitHub token: a release cannot be created")?;
    let http = reqwest::blocking::Client::builder()
        .user_agent(concat!("anvil/", env!("CARGO_PKG_VERSION")))
        .timeout(std::time::Duration::from_secs(300))
        .build()
        .map_err(|e| e.to_string())?;
    let body = serde_json::json!({
        "tag_name": tag, "name": tag, "body": notes, "prerelease": prerelease, "draft": false,
    });
    let response = http
        .post(format!("{}/repos/{repo}/releases", api()))
        .bearer_auth(&token)
        .header("Accept", "application/vnd.github+json")
        .json(&body)
        .send()
        .map_err(|e| e.without_url().to_string())?;
    if !response.status().is_success() {
        let status = response.status().as_u16();
        let text = response.text().unwrap_or_default();
        return Err(format!("create release: HTTP {status} {}", text.chars().take(200).collect::<String>()));
    }
    let created: Created = response.json().map_err(|e| e.without_url().to_string())?;
    // `upload_url` — шаблон `…/assets{?name,label}`.
    let upload = created.upload_url.split('{').next().unwrap_or(&created.upload_url).to_owned();
    for file in files {
        let name = file.file_name().ok_or("no file name")?.to_string_lossy().into_owned();
        let kind = if name.ends_with(".zip") { "application/zip" } else { "text/plain" };
        let data = std::fs::read(file).map_err(|e| e.to_string())?;
        let response = http
            .post(format!("{upload}?name={name}"))
            .bearer_auth(&token)
            .header("Content-Type", kind)
            .body(data)
            .send()
            .map_err(|e| e.without_url().to_string())?;
        if !response.status().is_success() {
            return Err(format!("upload {name}: HTTP {}", response.status().as_u16()));
        }
    }
    Ok(created.html_url)
}
