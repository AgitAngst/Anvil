//! Рабочий режим и защищённое сохранение настроек GPUI-оболочки (задачи 5.2/5.4):
//! разбор режима запуска и единственный владелец записи одного файла `anvil.toml`.
//!
//! `Profile` держит последнее успешно прочитанное или записанное состояние.
//! Сохранение поверх исходника разрешено только пока файл на диске совпадает
//! со снимком загрузки: изменился, появился или исчез снаружи — запись
//! запрещена до нового `Profile::load` (перечитывание по F5 у владельца).

use std::path::{Path, PathBuf};

use anvil_core::config::{Config, Loaded, load_working, save_guarded};

/// Режим запуска оболочки. `Demo` — заполненное демо в памяти, `Empty` — пустое
/// демо, `ReadOnly` — явный `--config` без записи, `Working` — файл настроек,
/// который разрешено сохранять.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Mode {
    Demo,
    Empty,
    ReadOnly(PathBuf),
    Working(PathBuf),
}

impl Mode {
    /// Разобрать режим по аргументам: `--demo`, `--demo-empty`, `--config PATH`,
    /// `--working PATH` и формы `--config=PATH`/`--working=PATH` (путь может
    /// быть относительным). Нет режима — `Demo`.
    ///
    /// Конфликт двух режимных флагов (включая повтор), отсутствующий или пустой
    /// путь и значение у флагов без значения — ошибка. Остальные аргументы
    /// (тема, язык и пр.) режим не трогают: их разбирает оболочка.
    pub(super) fn parse(args: &[String]) -> Result<Self, String> {
        let mut mode: Option<Mode> = None;
        let mut i = 0;
        while i < args.len() {
            let arg = args[i].as_str();
            if arg == "--demo" {
                claim(&mut mode, "--demo", Mode::Demo)?;
            } else if arg == "--demo-empty" {
                claim(&mut mode, "--demo-empty", Mode::Empty)?;
            } else if arg == "--config" || arg == "--working" {
                let path = PathBuf::from(path_value(args, i, arg)?);
                let mode_flag = if arg == "--config" { Mode::ReadOnly(path) } else { Mode::Working(path) };
                claim(&mut mode, arg, mode_flag)?;
                i += 1;
            } else if let Some(value) = arg.strip_prefix("--config=") {
                if value.is_empty() {
                    return Err("--config requires a path".to_owned());
                }
                claim(&mut mode, "--config", Mode::ReadOnly(PathBuf::from(value)))?;
            } else if let Some(value) = arg.strip_prefix("--working=") {
                if value.is_empty() {
                    return Err("--working requires a path".to_owned());
                }
                claim(&mut mode, "--working", Mode::Working(PathBuf::from(value)))?;
            } else if arg.starts_with("--demo=") || arg.starts_with("--demo-empty=") {
                let flag = arg.split('=').next().unwrap_or(arg);
                return Err(format!("{flag} does not take a value"));
            }
            i += 1;
        }
        Ok(mode.unwrap_or(Mode::Demo))
    }
}

/// Занять единственный слот режима: второй режимный флаг — конфликт.
fn claim(slot: &mut Option<Mode>, flag: &str, new: Mode) -> Result<(), String> {
    if let Some(existing) = slot.as_ref() {
        return Err(format!("conflicting mode flags: {flag} conflicts with {existing:?}"));
    }
    *slot = Some(new);
    Ok(())
}

/// Значение следующим аргументом: отсутствует, пусто или похоже на следующий
/// флаг (`--…`) — путь пропущен.
fn path_value<'a>(args: &'a [String], index: usize, flag: &str) -> Result<&'a str, String> {
    args.get(index + 1)
        .filter(|value| !value.is_empty() && !value.starts_with("--"))
        .map(String::as_str)
        .ok_or_else(|| format!("{flag} requires a path"))
}

/// Снимок исходного файла: отсутствовал, есть (хэш содержимого) или не читался.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SourceState {
    Missing,
    Present(u64),
    Unreadable,
}

/// Хэш содержимого файла (FNV-1a с длиной): правка того же размера тоже ловится.
fn fingerprint(bytes: &[u8]) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325 ^ (bytes.len() as u64).wrapping_mul(0x9e37_79b9_7f4a_7c15);
    for byte in bytes {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    hash
}

fn capture_source(path: &Path) -> Result<SourceState, String> {
    match std::fs::read(path) {
        Ok(bytes) => Ok(SourceState::Present(fingerprint(&bytes))),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(SourceState::Missing),
        Err(e) => Err(e.to_string()),
    }
}

/// Загруженные рабочие настройки одного файла и точка их записи.
///
/// `config` — последнее успешно прочитанное или записанное состояние:
/// неудачное сохранение его не меняет. `loaded` — снимок загрузки для
/// `save_guarded`, после успешной записи заменяется записанным состоянием,
/// поэтому сохранения можно продолжать цепочкой без перечитывания.
#[derive(Debug)]
pub(super) struct Profile {
    path: PathBuf,
    config: Config,
    loaded: Loaded,
    source: SourceState,
    stale: bool,
    error: Option<String>,
}

impl Profile {
    /// Загрузить файл рабочим путём ядра (`load_working`) и снять отпечаток
    /// исходника. Битый файл даёт ошибку и запрет правок; отсутствующий —
    /// первый запуск с разрешённой записью.
    pub(super) fn load(path: PathBuf) -> Self {
        let loaded = load_working(&path);
        let source = capture_source(&path).unwrap_or(SourceState::Unreadable);
        Self { config: loaded.config.clone(), error: loaded.error.clone(), loaded, source, stale: false, path }
    }

    /// Последнее успешно прочитанное или записанное состояние.
    pub(super) fn config(&self) -> &Config {
        &self.config
    }

    /// Ошибка загрузки; после внешнего изменения исходника — причина запрета
    /// записи до перечитывания.
    pub(super) fn error(&self) -> Option<&str> {
        self.error.as_deref()
    }

    /// Правки и сохранение разрешены: снимок загрузки был успешным (или файла
    /// ещё не было) и внешнего изменения с тех пор не обнаружено.
    pub(super) fn can_edit(&self) -> bool {
        !self.stale && self.loaded.can_save()
    }

    /// Сохранить поверх файла загрузки — только если исходник не тронут и
    /// снимок загрузки допускает запись. При любой ошибке байтов файла и
    /// состояния профиля не меняются; следующее сохранение — после перечитывания.
    pub(super) fn save(&mut self, config: &Config) -> Result<(), String> {
        if !self.can_edit() {
            return Err(self
                .error
                .clone()
                .unwrap_or_else(|| "settings file was not loaded successfully; refusing to overwrite it".to_owned()));
        }
        let current = match capture_source(&self.path) {
            Ok(state) => state,
            Err(e) => {
                let message = format!("settings file could not be read before saving ({e}); reload required");
                self.stale = true;
                self.error = Some(message.clone());
                return Err(message);
            }
        };
        if current != self.source {
            let message = "settings file changed on disk since it was loaded; reload required".to_owned();
            self.stale = true;
            self.error = Some(message.clone());
            return Err(message);
        }
        save_guarded(&self.path, config, &self.loaded)?;
        self.config = config.clone();
        self.loaded = Loaded { config: config.clone(), error: None, migrated: false, writable: true };
        self.error = None;
        self.stale = false;
        self.source = match capture_source(&self.path) {
            Ok(present @ SourceState::Present(_)) => present,
            _ => {
                // Запись прошла, но снимок нового файла недоступен: дальше
                // только после перечитывания.
                self.stale = true;
                self.error = Some("settings file was written but could not be re-read; reload required".to_owned());
                SourceState::Unreadable
            }
        };
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use anvil_core::{Lang, ThemeChoice};

    fn argv(items: &[&str]) -> Vec<String> {
        items.iter().map(|item| item.to_string()).collect()
    }

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("anvil-profile-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    // 5.2: все режимы, обе формы пути, относительный путь как задан.
    #[test]
    fn parse_maps_all_modes() {
        assert_eq!(Mode::parse(&argv(&[])).unwrap(), Mode::Demo);
        assert_eq!(Mode::parse(&argv(&["--demo"])).unwrap(), Mode::Demo);
        assert_eq!(Mode::parse(&argv(&["--demo-empty"])).unwrap(), Mode::Empty);
        assert_eq!(
            Mode::parse(&argv(&["--config", "demo.toml"])).unwrap(),
            Mode::ReadOnly(PathBuf::from("demo.toml"))
        );
        assert_eq!(
            Mode::parse(&argv(&["--config=demo.toml"])).unwrap(),
            Mode::ReadOnly(PathBuf::from("demo.toml"))
        );
        assert_eq!(
            Mode::parse(&argv(&["--working", "profiles/demo/anvil.toml"])).unwrap(),
            Mode::Working(PathBuf::from("profiles/demo/anvil.toml"))
        );
        assert_eq!(
            Mode::parse(&argv(&["--working=E:/demo/profile/anvil.toml"])).unwrap(),
            Mode::Working(PathBuf::from("E:/demo/profile/anvil.toml"))
        );
        // Чужие флаги режим не меняют и не ломают разбор.
        assert_eq!(Mode::parse(&argv(&["--ru", "--light", "--demo"])).unwrap(), Mode::Demo);
        assert_eq!(Mode::parse(&argv(&["--bogus=x", "--demo-empty"])).unwrap(), Mode::Empty);
    }

    // 5.2: два режима сразу и пропущенные пути отвергаются.
    #[test]
    fn parse_rejects_conflicts_and_missing_paths() {
        for args in [
            &["--demo", "--demo-empty"][..],
            &["--demo", "--config", "a.toml"],
            &["--demo-empty", "--working", "a.toml"],
            &["--config", "a.toml", "--working", "b.toml"],
            &["--demo", "--demo"],
            &["--config"],
            &["--config", "--ru"],
            &["--config="],
            &["--working"],
            &["--working", ""],
            &["--working="],
            &["--demo=yes"],
        ] {
            assert!(Mode::parse(&argv(args)).is_err(), "{args:?}");
        }
    }

    // 5.4: правки темы, языка, корней и Пульта переживают перезапуск.
    #[test]
    fn save_round_trips_through_restart() {
        let dir = temp_dir("round-trip");
        let path = dir.join("anvil.toml");
        let mut profile = Profile::load(path.clone());
        assert!(profile.can_edit() && profile.error().is_none());

        let mut changed = profile.config().clone();
        changed.roots = vec![PathBuf::from("E:/demo/src")];
        changed.common.theme = ThemeChoice::Dark;
        changed.common.language = Lang::En;
        changed.deck.pinned = vec!["e:/demo/src|demo".into()];
        profile.save(&changed).unwrap();
        assert_eq!(profile.config(), &changed, "состояние — последнее записанное");

        let restarted = Profile::load(path);
        assert!(restarted.can_edit() && restarted.error().is_none());
        assert_eq!(restarted.config(), &changed);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    // 5.4: цепочка сохранений без перечитывания идёт от последнего записанного.
    #[test]
    fn second_save_chains_from_first() {
        let dir = temp_dir("chain");
        let path = dir.join("anvil.toml");
        let mut profile = Profile::load(path.clone());
        let mut first = profile.config().clone();
        first.fetch_minutes = 5;
        profile.save(&first).unwrap();

        let mut second = first.clone();
        second.fetch_minutes = 9;
        second.roots = vec![PathBuf::from("E:/demo/other")];
        profile.save(&second).unwrap();
        assert_eq!(profile.config(), &second);
        assert_eq!(Profile::load(path).config(), &second);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    // 5.2/5.4: битый файл — ошибка, правки запрещены, байты и состояние целы.
    #[test]
    fn broken_file_blocks_save_and_stays_intact() {
        let dir = temp_dir("broken");
        let path = dir.join("anvil.toml");
        let broken = "roots = [oops\n";
        std::fs::write(&path, broken).unwrap();

        let mut profile = Profile::load(path.clone());
        assert!(profile.error().is_some() && !profile.can_edit());
        assert_eq!(profile.config(), &Config::default());

        let mut changed = profile.config().clone();
        changed.fetch_minutes = 3;
        assert!(profile.save(&changed).is_err());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), broken);
        assert_eq!(profile.config(), &Config::default(), "неудачная запись состояние не меняет");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    // 5.4: внешняя правка после загрузки запрещает запись; перечитывание (F5) чинит.
    #[test]
    fn external_change_blocks_save_until_reload() {
        let dir = temp_dir("external-change");
        let path = dir.join("anvil.toml");
        std::fs::write(&path, "roots = ['C:/src']\n").unwrap();
        let mut profile = Profile::load(path.clone());
        assert!(profile.can_edit());
        assert_eq!(profile.config().roots, vec![PathBuf::from("C:/src")]);

        let external = "roots = ['D:/other']\nkinds = ['rust']\n";
        std::fs::write(&path, external).unwrap();
        let mut changed = profile.config().clone();
        changed.fetch_minutes = 1;
        assert!(profile.save(&changed).is_err());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), external, "чужая версия не затёрта");
        assert_eq!(profile.config().roots, vec![PathBuf::from("C:/src")], "состояние — последнее успешное");
        assert!(!profile.can_edit() && profile.error().is_some());

        let mut reloaded = Profile::load(path.clone());
        assert!(reloaded.can_edit() && reloaded.error().is_none());
        assert_eq!(reloaded.config().roots, vec![PathBuf::from("D:/other")]);
        let mut next = reloaded.config().clone();
        next.fetch_minutes = 1;
        reloaded.save(&next).unwrap();
        assert_eq!(Profile::load(path).config().fetch_minutes, 1);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    // 5.4: файл, созданный снаружи после загрузки отсутствующего, не затирается.
    #[test]
    fn external_creation_after_missing_load_blocks_save() {
        let dir = temp_dir("external-create");
        let path = dir.join("anvil.toml");
        let mut profile = Profile::load(path.clone());
        assert!(profile.can_edit());

        let external = "roots = ['E:/ext']\n";
        std::fs::write(&path, external).unwrap();
        let unchanged = profile.config().clone();
        assert!(profile.save(&unchanged).is_err());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), external);
        assert!(!profile.can_edit());

        let mut reloaded = Profile::load(path);
        assert!(reloaded.can_edit());
        assert_eq!(reloaded.config().roots, vec![PathBuf::from("E:/ext")]);
        let current = reloaded.config().clone();
        reloaded.save(&current).unwrap();
        std::fs::remove_dir_all(&dir).unwrap();
    }

    // 5.4: удаление исходника снаружи не даёт молча пересоздать его из старого снимка.
    #[test]
    fn external_deletion_blocks_save() {
        let dir = temp_dir("external-delete");
        let path = dir.join("anvil.toml");
        std::fs::write(&path, "fetch_minutes = 7\n").unwrap();
        let mut profile = Profile::load(path.clone());
        assert_eq!(profile.config().fetch_minutes, 7);

        std::fs::remove_file(&path).unwrap();
        let mut changed = profile.config().clone();
        changed.fetch_minutes = 8;
        assert!(profile.save(&changed).is_err());
        assert!(!path.exists());
        assert_eq!(profile.config().fetch_minutes, 7);

        let reloaded = Profile::load(path);
        assert!(reloaded.can_edit() && reloaded.error().is_none(), "перечитывание — снова первый запуск");
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
