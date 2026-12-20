//! Магазин программ: программы, найденные в выпусках репозиториев, и их установка.
//! Общий с egui-образцом (`crates/anvil/src/store.rs`, `ui/install.rs`): разбор архивов
//! выпуска по соглашению `<программа>-X.Y.Z-<платформа>.zip` + `SHA256SUMS`, состояние
//! программы против установленной версии и установка локального архива через
//! `anvil-update` (сумма проверяется до распаковки, прежняя версия остаётся для отката).
//! Сами выпуски читает поток GitHub оболочки (`ui/github.rs` в egui; в GPUI — задача 7.2):
//! здесь только чистый разбор готовых данных и файловые операции.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use anvil_update::Version;
use serde::{Deserialize, Serialize};

/// Репозиторий на GitHub: `owner/name`. Зеркало типа egui-приложения
/// (`crates/anvil/src/github.rs`) — поток GitHub GPUI принесёт свои данные,
/// на этот вид их отобразит вызывающая оболочка.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Repo {
    pub owner: String,
    pub name: String,
}

impl Repo {
    /// Из `owner/name`.
    pub fn from_slug(slug: &str) -> Option<Repo> {
        let (owner, name) = slug.trim().split_once('/')?;
        let ok = |s: &str| !s.is_empty() && !s.contains(['/', ' ']);
        (ok(owner) && ok(name)).then(|| Repo { owner: owner.to_owned(), name: name.to_owned() })
    }

    pub fn slug(&self) -> String {
        format!("{}/{}", self.owner, self.name)
    }
}

/// Файл выпуска. Зеркало `github::Asset` egui-приложения.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Asset {
    pub name: String,
    pub size: u64,
    pub downloads: u64,
    pub url: String,
    /// Адрес файла в API — через него файл отдаётся и из приватного репозитория (с токеном).
    pub api_url: String,
}

/// Выпуск репозитория. Зеркало `github::Release` egui-приложения.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Release {
    pub tag: String,
    pub name: String,
    pub url: String,
    /// Когда опубликован (секунды UNIX); 0 — неизвестно.
    pub published: i64,
    pub prerelease: bool,
    pub draft: bool,
    pub assets: Vec<Asset>,
}

/// Имя можно ставить в путь: без разделителей, `..` и пробелов
/// (то же правило, что `sources::safe_name` в egui-приложении).
pub fn safe_name(name: &str) -> bool {
    !name.is_empty()
        && name != "."
        && name != ".."
        && name.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
}

/// Программа из выпуска.
#[derive(Debug, Clone)]
pub struct Program {
    pub repo: Repo,
    pub bin: String,
    pub version: Version,
    /// Выпуск, из которого ставится.
    pub release: Release,
    /// Размер архива, байт.
    pub size: u64,
}

impl Program {
    /// Ключ программы в окне.
    pub fn key(&self) -> String {
        format!("{}|{}", self.repo.slug().to_lowercase(), self.bin)
    }
}

/// Имя программы из имени архива выпуска `version`: `lantern-desktop-0.3.1-windows-x64.zip` → `lantern-desktop`.
/// Имя идёт в путь установки, поэтому только безопасные.
pub fn bin_of(asset: &str, version: &Version) -> Option<String> {
    let suffix = anvil_update::asset_name("", version);
    let bin = asset.strip_suffix(suffix.as_str())?;
    safe_name(bin).then(|| bin.to_owned())
}

/// Программы репозитория: по каждому имени — самый новый выпуск с архивом и `SHA256SUMS`. Пред-выпуски — только если разрешены.
pub fn programs(repo: &Repo, releases: &[Release], prerelease: bool) -> Vec<Program> {
    let mut candidates: Vec<(&Release, Version)> = releases
        .iter()
        .filter(|r| !r.draft && (prerelease || !r.prerelease))
        .filter(|r| r.assets.iter().any(|a| a.name == "SHA256SUMS"))
        .filter_map(|r| Version::parse(&r.tag).map(|v| (r, v)))
        .collect();
    candidates.sort_by(|a, b| b.1.cmp(&a.1));
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for (release, version) in candidates {
        for asset in &release.assets {
            let Some(bin) = bin_of(&asset.name, &version) else { continue };
            if seen.insert(bin.clone()) {
                out.push(Program {
                    repo: repo.clone(),
                    bin,
                    version: version.clone(),
                    release: release.clone(),
                    size: asset.size,
                });
            }
        }
    }
    out.sort_by(|a, b| a.bin.cmp(&b.bin));
    out
}

/// Выпуск на GitHub, который можно поставить для бинарника: самый новый с архивом по соглашению
/// (перенос `release_for` из egui-вкладки «Установка», `ui/install.rs`).
pub fn release_for<'a>(releases: &'a [Release], bin: &str, prerelease: bool) -> Option<(&'a Release, Version)> {
    releases
        .iter()
        .filter(|r| !r.draft && (prerelease || !r.prerelease))
        .filter_map(|r| Version::parse(&r.tag).map(|v| (r, v)))
        .filter(|(r, v)| r.assets.iter().any(|a| a.name == anvil_update::asset_name(bin, v)))
        .filter(|(r, _)| r.assets.iter().any(|a| a.name == "SHA256SUMS"))
        .max_by(|(_, a), (_, b)| a.cmp(b))
}

/// Установленная версия без хвоста локальной сборки: `0.1.0-3f89301` → `0.1.0`.
pub fn core_version(label: &str) -> Option<Version> {
    let v = Version::parse(label)?;
    Some(Version { pre: None, ..v })
}

/// Есть ли у выпуска версия новее установленной (ядро против ядра: локальная
/// сборка того же выпуска не отстала от него).
pub fn is_newer(installed_current: Option<&str>, release: &Version) -> bool {
    let Some(current) = installed_current.and_then(core_version) else { return false };
    Version { pre: None, ..release.clone() } > current
}

/// Состояние программы на этом ПК.
#[derive(Debug, Clone, PartialEq)]
pub enum State {
    /// Не установлена.
    Fresh,
    /// Установлена, в выпуске новее: установленная метка.
    Update(String),
    /// Установлена, новее нет.
    Current(String),
}

/// Установленная метка (`0.4.1` или `0.1.0-3f89301` у локальной сборки) против версии выпуска; хвост сборки не в счёт.
pub fn state(installed: Option<&str>, latest: &Version) -> State {
    let Some(label) = installed else { return State::Fresh };
    if is_newer(Some(label), latest) { State::Update(label.to_owned()) } else { State::Current(label.to_owned()) }
}

/// Какие карточки показывать.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Filter {
    #[default]
    All,
    Installed,
    Updates,
}

impl Filter {
    pub fn allows(&self, state: &State) -> bool {
        match self {
            Filter::All => true,
            Filter::Installed => !matches!(state, State::Fresh),
            Filter::Updates => matches!(state, State::Update(_)),
        }
    }
}

/// Репозиторий для магазина: из аккаунта или подключённого проекта.
#[derive(Debug, Clone)]
pub struct RepoInfo {
    pub repo: Repo,
    pub description: Option<String>,
    pub private: bool,
    /// Проект на диске с таким origin.
    pub project: Option<PathBuf>,
}

/// Что скачать и поставить для бинарника из выпуска: архив и `SHA256SUMS`
/// (перенос `Download` из egui-задач установки, `jobs.rs` + `app::install_release`).
#[derive(Debug, Clone, PartialEq)]
pub struct Download {
    pub bin: String,
    pub version: String,
    /// Имя архива по соглашению.
    pub asset: String,
    /// Прямой адрес архива (`browser_download_url`).
    pub asset_url: String,
    /// Адрес архива в API — с токеном, для приватного репозитория.
    pub asset_api: String,
    /// Прямой адрес `SHA256SUMS`.
    pub sums_url: String,
    /// Адрес `SHA256SUMS` в API.
    pub sums_api: String,
    /// Размер архива, байт (для хода и подписи).
    pub size: u64,
}

/// Скачивание для бинарника из выпуска; `None` — в выпуске нет архива по соглашению или `SHA256SUMS`.
pub fn download_for(bin: &str, release: &Release) -> Option<Download> {
    let version = Version::parse(&release.tag)?;
    let name = anvil_update::asset_name(bin, &version);
    let asset = release.assets.iter().find(|a| a.name == name)?;
    let sums = release.assets.iter().find(|a| a.name == "SHA256SUMS")?;
    Some(Download {
        bin: bin.to_owned(),
        version: version.to_string(),
        asset: name,
        asset_url: asset.url.clone(),
        asset_api: asset.api_url.clone(),
        sums_url: sums.url.clone(),
        sums_api: sums.api_url.clone(),
        size: asset.size,
    })
}

/// Путь запуска установленной копии: `root\current\<бинарник>.exe`.
pub fn current_exe(root: &Path, bin: &str) -> PathBuf {
    root.join("current").join(format!("{bin}{}", std::env::consts::EXE_SUFFIX))
}

/// Метка версии локальной сборки: `0.1.0-3f89301`, с `-dirty`, если есть незакоммиченное.
/// Так две сборки одной версии из разных коммитов не затирают друг друга
/// (перенос из egui-установок, `installs::local_label`).
pub fn local_label(version: &str, commit: Option<&str>, dirty: bool) -> String {
    let mut label = version.to_owned();
    if let Some(hash) = commit {
        label.push('-');
        label.push_str(hash);
    }
    if dirty {
        label.push_str("-dirty");
    }
    label
}

/// Адрес на GitHub из remote-URL → `owner/name`: `git@github.com:owner/repo.git`,
/// `https://github.com/owner/repo(.git)` (перенос `git::github_url` egui-приложения,
/// обе части — только безопасные имена, они идут в путь установки и в запросы API).
pub fn github_slug(remote: &str) -> Option<String> {
    let rest = remote
        .strip_prefix("git@github.com:")
        .or_else(|| remote.strip_prefix("ssh://git@github.com/"))
        .or_else(|| remote.strip_prefix("https://github.com/"))
        .or_else(|| remote.split_once("@github.com/").map(|(_, r)| r))?;
    let rest = rest.trim_end_matches('/').trim_end_matches(".git");
    let (owner, name) = rest.split_once('/')?;
    (safe_name(owner) && safe_name(name) && !name.contains('/')).then(|| format!("{owner}/{name}"))
}

/// URL remote `origin` из текста `.git/config` (только чтение файла; git-процесс
/// для чтения origin не нужен). Секция `[remote "origin"]`, ключ `url`.
pub fn origin_url(config_text: &str) -> Option<String> {
    let mut in_origin = false;
    for line in config_text.lines() {
        let line = line.trim();
        if line.starts_with('[') {
            in_origin = line == "[remote \"origin\"]";
            continue;
        }
        if in_origin && let Some(value) = line.strip_prefix("url").and_then(|r| r.trim_start().strip_prefix('=')) {
            let url = value.trim();
            if !url.is_empty() {
                return Some(url.to_owned());
            }
        }
    }
    None
}

/// `2026-09-23T15:04:05Z` → секунды UNIX (перенос `github::parse_time` egui-приложения;
/// дни от 1970-01-01 по алгоритму Хиннанта).
pub fn parse_time(text: &str) -> Option<i64> {
    let (date, time) = text.trim_end_matches('Z').split_once('T')?;
    let mut d = date.split('-').map(|p| p.parse::<i64>().ok());
    let (y, m, day) = (d.next()??, d.next()??, d.next()??);
    let mut t = time.split(':').map(|p| p.split('.').next().and_then(|p| p.parse::<i64>().ok()));
    let (hh, mm, ss) = (t.next()??, t.next()??, t.next()??);
    // Дни от 1970-01-01 по григорианскому календарю (алгоритм Хиннанта).
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146_097 + doe - 719_468;
    Some(days * 86_400 + hh * 3600 + mm * 60 + ss)
}

/// Сверить локальный архив с ожидаемой суммой SHA-256. Не сошлась — ошибка до
/// какой-либо распаковки: рабочая установка не тронута.
pub fn verify_archive(zip_path: &Path, expected_sha256: &str) -> Result<(), String> {
    let actual = anvil_update::install::sha256(zip_path)?;
    if actual != expected_sha256.trim().to_ascii_lowercase() {
        return Err("the downloaded archive does not match SHA256SUMS — nothing was installed".into());
    }
    Ok(())
}

/// Поставить локальный архив выпуска в установленный расклад `root`
/// (`versions\<метка>` + `current`), как `anvil-update` при скачивании:
/// сначала сумма, затем распаковка во временную папку `.stage-<метка>` рядом
/// с установкой, затем переезд в `versions`. Прежние версии остаются для
/// отката; при ошибке временная папка убирается, `current` не переключается.
/// Возвращает путь запуска установленной копии.
pub fn install_local_archive(
    zip_path: &Path,
    root: &Path,
    bin: &str,
    version: &str,
    expected_sha256: &str,
) -> Result<PathBuf, String> {
    verify_archive(zip_path, expected_sha256)?;
    std::fs::create_dir_all(root).map_err(|e| e.to_string())?;
    let staging = root.join(format!(".stage-{version}"));
    anvil_update::install::remove_dir_patiently(&staging);
    let staged = (|| {
        std::fs::create_dir_all(&staging).map_err(|e| e.to_string())?;
        anvil_update::install::extract(zip_path, &staging)?;
        let exe_name = format!("{bin}{}", std::env::consts::EXE_SUFFIX);
        if !staging.join(&exe_name).is_file() {
            return Err(format!("{exe_name} is missing in the archive"));
        }
        Ok(())
    })();
    if let Err(e) = staged {
        anvil_update::install::remove_dir_later(staging);
        return Err(e);
    }
    if let Err(e) = anvil_update::install::install_version(&staging, root, version) {
        anvil_update::install::remove_dir_later(staging);
        return Err(e);
    }
    Ok(current_exe(root, bin))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn v(text: &str) -> Version {
        Version::parse(text).unwrap()
    }

    fn asset(name: String) -> Asset {
        Asset { name, size: 1000, downloads: 0, url: "u".into(), api_url: "a".into() }
    }

    fn release(tag: &str, bins: &[&str], sums: bool, draft: bool, pre: bool) -> Release {
        let version = v(tag);
        let mut assets: Vec<Asset> = bins.iter().map(|b| asset(anvil_update::asset_name(b, &version))).collect();
        if sums {
            assets.push(asset("SHA256SUMS".into()));
        }
        Release { tag: tag.into(), name: tag.into(), url: "r".into(), published: 0, prerelease: pre, draft, assets }
    }

    fn repo() -> Repo {
        Repo { owner: "o".into(), name: "n".into() }
    }

    #[test]
    fn names_from_archives() {
        let version = v("0.3.1");
        let ok = anvil_update::asset_name("lantern-desktop", &version);
        assert_eq!(bin_of(&ok, &version).as_deref(), Some("lantern-desktop"));
        assert_eq!(bin_of("SHA256SUMS", &version), None);
        assert_eq!(bin_of(&anvil_update::asset_name("a b", &version), &version), None);
        assert_eq!(bin_of(&anvil_update::asset_name("..", &version), &version), None);
        // Версия в имени должна быть версией выпуска.
        assert_eq!(bin_of(&anvil_update::asset_name("x", &v("0.3.0")), &version), None);
    }

    #[test]
    fn latest_release_per_program() {
        let releases = vec![
            release("v1.0.0", &["tool"], true, false, false),
            release("v1.1.0", &["tool", "other"], true, false, false),
            release("v1.2.0-beta.1", &["tool"], true, false, true),
            release("v2.0.0", &["draft-only"], true, true, false),
            release("v1.3.0", &["nosums"], false, false, false),
        ];
        let list = programs(&repo(), &releases, false);
        let names: Vec<(&str, String)> = list.iter().map(|p| (p.bin.as_str(), p.version.to_string())).collect();
        assert_eq!(names, [("other", "1.1.0".to_owned()), ("tool", "1.1.0".to_owned())]);
        // С пред-выпусками — свежий beta у `tool`.
        let with_pre = programs(&repo(), &releases, true);
        assert_eq!(with_pre.iter().find(|p| p.bin == "tool").unwrap().version.to_string(), "1.2.0-beta.1");
        assert!(programs(&repo(), &[], false).is_empty());
        assert_eq!(list[0].key(), "o/n|other");
    }

    #[test]
    fn states_and_newer() {
        assert_eq!(state(None, &v("1.0.0")), State::Fresh);
        assert_eq!(state(Some("0.9.0"), &v("1.0.0")), State::Update("0.9.0".into()));
        assert_eq!(state(Some("1.0.0"), &v("1.0.0")), State::Current("1.0.0".into()));
        // Локальная сборка того же выпуска — не отстала.
        assert_eq!(state(Some("1.0.0-3f89301"), &v("1.0.0")), State::Current("1.0.0-3f89301".into()));
        assert_eq!(state(Some("1.1.0"), &v("1.0.0")), State::Current("1.1.0".into()));
        assert!(is_newer(Some("0.0.9"), &v("0.1.0")));
        assert!(!is_newer(Some("0.1.0-3f89301-dirty"), &v("0.1.0")));
        assert!(!is_newer(None, &v("0.1.0")));

        let releases = vec![
            release("v0.1.0", &["tool"], true, false, false),
            release("v0.2.0", &["tool"], true, false, false),
            release("v0.3.0", &["other"], false, false, false),
        ];
        let (found, version) = release_for(&releases, "tool", false).unwrap();
        assert_eq!(found.tag, "v0.2.0");
        assert_eq!(version, v("0.2.0"));
        assert!(release_for(&releases, "other", false).is_none(), "без SHA256SUMS ставить нельзя");
        assert!(release_for(&releases, "missing", false).is_none());

        let download = download_for("tool", &releases[0]).expect("архив и суммы на месте");
        assert_eq!(download.version, "0.1.0");
        assert_eq!(download.asset, anvil_update::asset_name("tool", &v("0.1.0")));
        assert!(download_for("tool", &releases[2]).is_none(), "архива tool в этом выпуске нет");
    }

    #[test]
    fn filters_match_states() {
        assert!(Filter::All.allows(&State::Fresh));
        assert!(!Filter::Installed.allows(&State::Fresh));
        assert!(Filter::Installed.allows(&State::Current("1.0.0".into())));
        assert!(Filter::Updates.allows(&State::Update("0.9.0".into())));
        assert!(!Filter::Updates.allows(&State::Current("1.0.0".into())));
    }

    /// CRC-32 (отражённый, полином 0xEDB88320) — для рукописного stored-zip ниже.
    fn crc32(data: &[u8]) -> u32 {
        let mut crc = 0xFFFF_FFFFu32;
        for &byte in data {
            crc ^= u32::from(byte);
            for _ in 0..8 {
                let mask = (crc & 1).wrapping_neg();
                crc = (crc >> 1) ^ (0xEDB8_8320 & mask);
            }
        }
        !crc
    }

    /// Крошечный zip без сжатия: local-заголовки, центральный каталог, конец.
    /// Читаемость проверяет сам `anvil-update` при распаковке в тесте ниже.
    fn make_zip(path: &Path, files: &[(&str, &[u8])]) {
        let mut out: Vec<u8> = Vec::new();
        let mut central: Vec<u8> = Vec::new();
        for (name, data) in files {
            let crc = crc32(data);
            let offset = out.len() as u32;
            out.extend_from_slice(&0x0403_4B50u32.to_le_bytes());
            out.extend_from_slice(&20u16.to_le_bytes()); // версия
            out.extend_from_slice(&0u16.to_le_bytes()); // флаги
            out.extend_from_slice(&0u16.to_le_bytes()); // метод: без сжатия
            out.extend_from_slice(&0u16.to_le_bytes()); // время
            out.extend_from_slice(&0u16.to_le_bytes()); // дата
            out.extend_from_slice(&crc.to_le_bytes());
            out.extend_from_slice(&(data.len() as u32).to_le_bytes());
            out.extend_from_slice(&(data.len() as u32).to_le_bytes());
            out.extend_from_slice(&(name.len() as u16).to_le_bytes());
            out.extend_from_slice(&0u16.to_le_bytes()); // без extra
            out.extend_from_slice(name.as_bytes());
            out.extend_from_slice(data);

            central.extend_from_slice(&0x0201_4B50u32.to_le_bytes());
            central.extend_from_slice(&20u16.to_le_bytes()); // версия изготовителя
            central.extend_from_slice(&20u16.to_le_bytes()); // версия нужна
            central.extend_from_slice(&0u16.to_le_bytes());
            central.extend_from_slice(&0u16.to_le_bytes());
            central.extend_from_slice(&0u16.to_le_bytes());
            central.extend_from_slice(&0u16.to_le_bytes());
            central.extend_from_slice(&crc.to_le_bytes());
            central.extend_from_slice(&(data.len() as u32).to_le_bytes());
            central.extend_from_slice(&(data.len() as u32).to_le_bytes());
            central.extend_from_slice(&(name.len() as u16).to_le_bytes());
            central.extend_from_slice(&0u16.to_le_bytes()); // extra
            central.extend_from_slice(&0u16.to_le_bytes()); // комментарий
            central.extend_from_slice(&0u16.to_le_bytes()); // диск
            central.extend_from_slice(&0u16.to_le_bytes()); // внутренние атрибуты
            central.extend_from_slice(&0u32.to_le_bytes()); // внешние атрибуты
            central.extend_from_slice(&offset.to_le_bytes());
            central.extend_from_slice(name.as_bytes());
        }
        let cd_offset = out.len() as u32;
        out.extend_from_slice(&central);
        out.extend_from_slice(&0x0605_4B50u32.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&(files.len() as u16).to_le_bytes());
        out.extend_from_slice(&(files.len() as u16).to_le_bytes());
        out.extend_from_slice(&(central.len() as u32).to_le_bytes());
        out.extend_from_slice(&cd_offset.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        std::fs::File::create(path).unwrap().write_all(&out).unwrap();
    }

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("anvil-core-store-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// Локальные архивы: неверная сумма не ставит ничего, последовательное
    /// обновление 1.0.0 → 2.0.0 переключает `current`, прежняя версия остаётся.
    #[test]
    fn local_archives_wrong_sum_and_sequential_update() {
        let dir = temp_dir("install");
        let root = dir.join("Programs").join("demo");
        let exe_name = format!("demo{}", std::env::consts::EXE_SUFFIX);
        let zip = |version: &str, body: &[u8]| {
            let path = dir.join(format!("demo-{version}.zip"));
            make_zip(&path, &[(&exe_name, body), ("data.txt", body)]);
            let sum = anvil_update::install::sha256(&path).unwrap();
            (path, sum)
        };
        let current_body = |root: &Path| std::fs::read(current_exe(root, "demo")).unwrap_or_default();

        let (zip1, sum1) = zip("1.0.0", b"one");
        let installed = install_local_archive(&zip1, &root, "demo", "1.0.0", &sum1).unwrap();
        assert_eq!(installed, current_exe(&root, "demo"));
        assert_eq!(current_body(&root), b"one");
        assert_eq!(anvil_update::install::current_version(&root).as_deref(), Some("1.0.0"));

        // Неверная сумма: ошибка, `current` и содержимое не тронуты, версии 2.0.0 нет.
        let (zip2, _) = zip("2.0.0", b"two");
        let wrong = "0".repeat(64);
        let error = install_local_archive(&zip2, &root, "demo", "2.0.0", &wrong).unwrap_err();
        assert!(error.contains("SHA256SUMS"), "{error}");
        assert_eq!(current_body(&root), b"one", "рабочая версия не тронута");
        assert_eq!(anvil_update::install::current_version(&root).as_deref(), Some("1.0.0"));
        assert!(!root.join("versions").join("2.0.0").exists());

        // Архив без exe отклоняется тоже до переключения.
        let bare = dir.join("bare.zip");
        make_zip(&bare, &[("data.txt", b"x")]);
        let bare_sum = anvil_update::install::sha256(&bare).unwrap();
        assert!(install_local_archive(&bare, &root, "demo", "3.0.0", &bare_sum).is_err());
        assert_eq!(current_body(&root), b"one");

        // Последовательное обновление с верной суммой.
        let sum2 = anvil_update::install::sha256(&zip2).unwrap();
        install_local_archive(&zip2, &root, "demo", "2.0.0", &sum2).unwrap();
        assert_eq!(current_body(&root), b"two");
        assert_eq!(anvil_update::install::current_version(&root).as_deref(), Some("2.0.0"));
        assert!(root.join("versions").join("1.0.0").join(&exe_name).is_file(), "прежняя версия — для отката");

        // Откат на предыдущую одним переключением `current`.
        anvil_update::install::activate(&root, "1.0.0").unwrap();
        assert_eq!(current_body(&root), b"one");
        assert!(anvil_update::install::activate(&root, "9.9.9").is_err());

        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn remotes_times_and_labels() {
        assert_eq!(github_slug("https://github.com/o/n.git").as_deref(), Some("o/n"));
        assert_eq!(github_slug("git@github.com:o/n.git").as_deref(), Some("o/n"));
        assert_eq!(github_slug("https://token@github.com/o/n").as_deref(), Some("o/n"));
        assert_eq!(github_slug("https://gitlab.com/o/n"), None);
        assert_eq!(github_slug("https://github.com/a b/n"), None);
        assert_eq!(github_slug("https://github.com/o/n/extra"), None);

        let config = "[core]\nbare = false\n[remote \"upstream\"]\nurl = https://github.com/u/p.git\n\
                      [remote \"origin\"]\nurl = git@github.com:o/n.git\nfetch = +refs/heads/*:refs/remotes/origin/*\n\
                      [branch \"main\"]\nremote = origin\n";
        assert_eq!(origin_url(config).as_deref(), Some("git@github.com:o/n.git"));
        assert_eq!(origin_url("[remote \"upstream\"]\nurl = x\n"), None);

        assert_eq!(parse_time("1970-01-01T00:00:00Z"), Some(0));
        assert_eq!(parse_time("2026-09-23T15:04:05Z"), Some(1_790_175_845));
        assert_eq!(parse_time("вчера"), None);

        assert_eq!(local_label("0.1.0", Some("abc1234"), false), "0.1.0-abc1234");
        assert_eq!(local_label("0.1.0", Some("abc1234"), true), "0.1.0-abc1234-dirty");
        assert_eq!(local_label("0.1.0", None, false), "0.1.0");
    }
}
