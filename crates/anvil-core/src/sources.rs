//! Источники проектов: разбор адреса репозитория, сопоставление репозитория аккаунта
//! с локальной папкой, куда клонировать, и само клонирование. Чистая логика ядра:
//! egui-оболочка поверх неё держит поток и окно `ui/add_project.rs`, GPUI — экран
//! `forge_sources`; сеть здесь одна — `git clone` по явному действию владельца.

use std::path::{Path, PathBuf};
use std::process::Stdio;

use crate::config::{Config, Visibility};
use crate::github::{AccountRepo, Remote, Repo};

/// `https://github.com/o/n(.git)`, `git@github.com:o/n.git`, `github.com/o/n`, `o/n` → репозиторий.
/// Лишние части пути адреса сайта (`/tree/main`) отбрасываются; имена — только из букв, цифр, `-`, `_`, `.`.
pub fn parse_address(text: &str) -> Option<Repo> {
    let text = text.trim();
    let rest = ["https://github.com/", "http://github.com/", "git@github.com:", "ssh://git@github.com/", "github.com/"]
        .iter()
        .find_map(|prefix| text.strip_prefix(prefix))
        .unwrap_or(text);
    let mut parts = rest.split('/').filter(|p| !p.is_empty());
    let owner = parts.next()?;
    let name = parts.next()?.trim_end_matches(".git");
    // Голое `owner/name/x` — не адрес репозитория; хвост допустим только у адреса с сайта.
    let tail_ok = text != rest || parts.next().is_none();
    (tail_ok && safe_name(owner) && safe_name(name)).then(|| Repo { owner: owner.to_owned(), name: name.to_owned() })
}

/// Имя можно ставить в путь: без разделителей, `..` и пробелов.
pub fn safe_name(name: &str) -> bool {
    !name.is_empty()
        && name != "."
        && name != ".."
        && name.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
}

pub fn clone_url(repo: &Repo) -> String {
    format!("https://github.com/{}/{}.git", repo.owner, repo.name)
}

/// Локальная папка проекта и её репозиторий на GitHub (из origin).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LocalRepo {
    pub repo: Repo,
    pub path: PathBuf,
}

/// Проект, у которого origin — этот репозиторий.
pub fn local_for<'a>(repo: &Repo, locals: &'a [LocalRepo]) -> Option<&'a LocalRepo> {
    let wanted = repo.slug().to_lowercase();
    locals.iter().find(|l| l.repo.slug().to_lowercase() == wanted)
}

/// Репозиторий проекта из `.git/config` (origin): локальное чтение, git не зовём.
pub fn origin_repo(dir: &Path) -> Option<Repo> {
    let text = std::fs::read_to_string(dir.join(".git").join("config")).ok()?;
    origin_from_config(&text)
}

/// Ветка проекта из `.git/HEAD` (`ref: refs/heads/…`); от HEAD-отказа — `None`.
pub fn head_branch(dir: &Path) -> Option<String> {
    let head = std::fs::read_to_string(dir.join(".git").join("HEAD")).ok()?;
    head.trim().strip_prefix("ref: refs/heads/").map(str::to_owned).filter(|b| !b.is_empty())
}

fn origin_from_config(text: &str) -> Option<Repo> {
    text.lines().find_map(|line| {
        let url = line.trim().strip_prefix("url")?.trim_start().strip_prefix('=')?.trim();
        parse_address(url)
    })
}

/// Куда клонировать: заданная папка или первая из папок поиска.
pub fn clone_root(config: &Config) -> Option<PathBuf> {
    config.clone_dir.clone().or_else(|| config.roots.first().cloned())
}

/// Закрытый ли репозиторий проекта: слово владельца важнее ответа GitHub.
pub fn is_private(config: &Config, path: &Path, remote: Option<&Remote>) -> Option<bool> {
    match config.project(path).visibility {
        Some(Visibility::Private) => Some(true),
        Some(Visibility::Public) => Some(false),
        None => remote.and_then(|r| r.private),
    }
}

/// Репозитории аккаунта под фильтр окна: подстрока slug без различия регистра, пустой — все.
pub fn filter_repos<'a>(account: &'a [AccountRepo], needle: &str) -> Vec<&'a AccountRepo> {
    let needle = needle.trim().to_lowercase();
    account.iter().filter(|r| needle.is_empty() || r.repo.slug().to_lowercase().contains(&needle)).collect()
}

/// Репозитории аккаунта, которых нет на диске и о которых владельцу ещё не говорили.
pub fn new_repos<'a>(config: &Config, account: &'a [AccountRepo], locals: &[LocalRepo]) -> Vec<&'a AccountRepo> {
    let Some(seen) = &config.seen_repos else { return Vec::new() };
    account
        .iter()
        .filter(|r| !r.archived)
        .filter(|r| !seen.contains(&r.repo.slug().to_lowercase()))
        .filter(|r| local_for(&r.repo, locals).is_none())
        .collect()
}

/// Все репозитории аккаунта как «уже видели» (нижний регистр, по алфавиту).
pub fn slugs(account: &[AccountRepo]) -> Vec<String> {
    let mut all: Vec<String> = account.iter().map(|r| r.repo.slug().to_lowercase()).collect();
    all.sort();
    all.dedup();
    all
}

/// Понятный текст вместо кода ответа GitHub — ключ словаря ядра; `None` — показать ошибку как есть.
pub fn explain_key(error: &str) -> Option<&'static str> {
    if error.starts_with("401") {
        Some("GitHub отклонил токен: проверьте его в Настройки → Кузница.")
    } else if error.contains("rate limit") {
        Some("Достигнут лимит запросов GitHub: попробуйте позже.")
    } else {
        None
    }
}

/// `git clone` в `root/<имя>`. Папка уже есть — ошибка, ничего не трогаем.
pub fn clone_blocking(repo: &Repo, root: &Path) -> Result<PathBuf, String> {
    if !safe_name(&repo.name) || !safe_name(&repo.owner) {
        return Err("bad repository name".to_owned());
    }
    let dest = root.join(&repo.name);
    if dest.exists() {
        return Err(format!("{} exists", dest.display()));
    }
    std::fs::create_dir_all(root).map_err(|e| e.to_string())?;
    let dest_arg = dest.to_string_lossy().into_owned();
    let mut cmd = std::process::Command::new("git");
    cmd.current_dir(root).stdin(Stdio::null()).env("GIT_TERMINAL_PROMPT", "0");
    // Без окна консоли на Windows; флаги создания ставит anvil-platform (как в `meta`).
    anvil_platform::apply_child_options(&mut cmd, anvil_platform::ChildOptions::hidden());
    let out = cmd.args(["clone", "--", &clone_url(repo), &dest_arg]).output().map_err(|e| format!("git: {e}"))?;
    if out.status.success() {
        Ok(dest)
    } else {
        let err = String::from_utf8_lossy(&out.stderr);
        Err(err.lines().find(|l| !l.trim().is_empty()).unwrap_or("error").trim().to_owned())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn repo(owner: &str, name: &str) -> Repo {
        Repo { owner: owner.to_owned(), name: name.to_owned() }
    }

    fn account(slug: &str, archived: bool) -> AccountRepo {
        AccountRepo { repo: Repo::from_slug(slug).unwrap(), private: false, description: None, fork: false, archived }
    }

    #[test]
    fn addresses() {
        let want = Some(repo("Owner", "Demo"));
        for text in [
            "Owner/Demo",
            " https://github.com/Owner/Demo ",
            "https://github.com/Owner/Demo.git",
            "https://github.com/Owner/Demo/tree/main",
            "git@github.com:Owner/Demo.git",
            "github.com/Owner/Demo",
        ] {
            assert_eq!(parse_address(text), want, "{text}");
        }
        for text in ["", "Demo", "a/b/c", "a/../b", "a/b c", "https://example.com/a/b", "https://github.com/a", "../x"]
        {
            assert_eq!(parse_address(text), None, "{text}");
        }
    }

    #[test]
    fn names_are_path_safe() {
        assert!(safe_name("demo-releases") && safe_name("a_b.c"));
        assert!(!safe_name("..") && !safe_name("") && !safe_name("a/b") && !safe_name("a\\b") && !safe_name("a b"));
        assert_eq!(clone_url(&repo("o", "n")), "https://github.com/o/n.git");
    }

    #[test]
    fn clone_refuses_bad_names_and_existing_folders() {
        let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos());
        let dir = std::env::temp_dir().join(format!("anvil-clone-{}-{nanos}", std::process::id()));
        std::fs::create_dir_all(dir.join("taken")).unwrap();
        assert!(clone_blocking(&repo("o", "taken"), &dir).unwrap_err().contains("exists"));
        assert!(clone_blocking(&repo("o", ".."), &dir).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn manual_visibility_wins() {
        let mut config = Config::default();
        let path = Path::new(r"E:\x");
        let remote = Remote { private: Some(true), ..Remote::default() };
        assert_eq!(is_private(&config, path, Some(&remote)), Some(true));
        assert_eq!(is_private(&config, path, None), None);
        config.project_mut(path).visibility = Some(Visibility::Public);
        assert_eq!(is_private(&config, path, Some(&remote)), Some(false));
    }

    #[test]
    fn new_repos_skip_seen_archived_and_local() {
        let list =
            vec![account("o/old", false), account("o/fresh", false), account("o/dead", true), account("o/here", false)];
        let locals = vec![LocalRepo { repo: repo("O", "here"), path: PathBuf::from("here") }];
        let mut config = Config::default();
        // Точки отсчёта ещё нет — ничего не «новое».
        assert!(new_repos(&config, &list, &locals).is_empty());
        config.seen_repos = Some(slugs(&list[..1]));
        let fresh = new_repos(&config, &list, &locals);
        assert_eq!(fresh.len(), 1);
        assert_eq!(fresh[0].repo.slug(), "o/fresh");
        assert_eq!(slugs(&list), ["o/dead", "o/fresh", "o/here", "o/old"]);
        assert_eq!(local_for(&repo("o", "HERE"), &locals).map(|l| l.path.as_path()), Some(Path::new("here")));
    }

    #[test]
    fn filter_matches_slug() {
        let list = vec![account("o/Alpha", false), account("o/beta", false)];
        assert_eq!(filter_repos(&list, "ALP").len(), 1);
        assert_eq!(filter_repos(&list, " ").len(), 2);
        assert!(filter_repos(&list, "gamma").is_empty());
    }

    #[test]
    fn origin_reads_git_config() {
        let text = "[remote \"origin\"]\n\turl = https://github.com/Owner/Demo.git\n\tfetch = +refs/heads/*:refs/remotes/origin/*\n";
        assert_eq!(origin_from_config(text), Some(repo("Owner", "Demo")));
        assert_eq!(
            origin_from_config("[remote \"origin\"]\n\turl = git@github.com:Owner/Demo.git\n"),
            Some(repo("Owner", "Demo"))
        );
        assert_eq!(origin_from_config("[core]\n\trepositoryformatversion = 0\n"), None);
        assert_eq!(origin_from_config(""), None);
    }

    #[test]
    fn head_branch_reads_ref() {
        let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos());
        let dir = std::env::temp_dir().join(format!("anvil-head-{}-{nanos}", std::process::id()));
        std::fs::create_dir_all(dir.join(".git")).unwrap();
        std::fs::write(dir.join(".git").join("HEAD"), "ref: refs/heads/main\n").unwrap();
        assert_eq!(head_branch(&dir).as_deref(), Some("main"));
        std::fs::write(dir.join(".git").join("HEAD"), "0123abc\n").unwrap();
        assert_eq!(head_branch(&dir), None);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn explain_keys() {
        assert_eq!(
            explain_key("401: token rejected"),
            Some("GitHub отклонил токен: проверьте его в Настройки → Кузница.")
        );
        assert_eq!(explain_key("rate limit"), Some("Достигнут лимит запросов GitHub: попробуйте позже."));
        assert_eq!(explain_key("offline"), None);
    }
}
