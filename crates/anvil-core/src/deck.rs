//! Пульт: что можно запустить — программы, службы и боты из проектов на Rust, проекты Godot и
//! Unity. Здесь модель, порядок и сборка предметов из уже прочитанных входов
//! (`items_from_inputs`): egui-оболочка подаёт их из `worker`/`registry`/`engines`,
//! GPUI-оболочка — вымышленные демо-входы; сами чтение проектов и запуск остаются в оболочках.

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

/// Один запускаемый бинарник на входе сборки предметов: то, что egui-оболочка
/// берёт из `cargo metadata`, а демо GPUI-оболочки задаёт вымышленным.
#[derive(Debug, Clone, PartialEq)]
pub struct BinInput {
    pub name: String,
    pub gui: bool,
    pub role_hint: Option<String>,
    pub name_hint: Option<String>,
    pub hidden: bool,
}

/// Один проект на входе сборки предметов. `bins = None` — сведения cargo ещё не
/// прочитаны (Rust-проект пропускается), `engine_version = None` — сведения движка
/// ещё не прочитаны (Godot/Unity пропускается): как в egui-`items`.
#[derive(Debug, Clone, PartialEq)]
pub struct ProjectInput {
    pub path: PathBuf,
    pub kind: Kind,
    pub bins: Option<Vec<BinInput>>,
    pub engine_version: Option<Option<String>>,
    pub no_git: bool,
    pub icon_name: Option<String>,
}

/// Роль бинарника: подсказка пакета, иначе оконный ли он, иначе — по имени.
pub fn role_of(name: &str, gui: bool, role_hint: Option<&str>) -> Role {
    match role_hint.map(str::to_lowercase).as_deref() {
        Some("program") => return Role::Program,
        Some("service") => return Role::Service,
        Some("tool") => return Role::Tool,
        _ => {}
    }
    if gui {
        return Role::Program;
    }
    let name = name.to_lowercase();
    if ["server", "bot", "daemon", "service"].iter().any(|w| name.contains(w)) { Role::Service } else { Role::Tool }
}

/// Имя проекта — имя папки с заглавной буквы (общий источник для обеих оболочек).
pub fn project_display_name(path: &Path) -> String {
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let mut chars = name.chars();
    chars.next().map(|c| c.to_uppercase().chain(chars).collect()).unwrap_or(name)
}

/// Имя бинарника для людей: `lantern-desktop` → `Lantern Desktop`.
pub fn bin_display_name(bin: &str) -> String {
    bin.split(['-', '_'])
        .filter(|w| !w.is_empty())
        .map(|w| {
            let mut chars = w.chars();
            chars.next().map(|c| c.to_uppercase().chain(chars).collect::<String>()).unwrap_or_default()
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// Главная программа проекта берёт имя проекта: единственная оконная, или названная как папка,
/// или `<папка>-desktop` / `-app` / `-gui` (`lantern-desktop` → «Lantern»).
fn main_program(project: &Path, names: &[&str]) -> Option<String> {
    if let [only] = names {
        return Some((*only).to_owned());
    }
    let folder = project.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default();
    let wanted = [folder.clone(), format!("{folder}-desktop"), format!("{folder}-app"), format!("{folder}-gui")];
    names.iter().find(|b| wanted.iter().any(|n| b.eq_ignore_ascii_case(n))).map(|b| (*b).to_owned())
}

/// Предметы из входов: общий источник egui и GPUI. Секретов и доступа к диску нет —
/// только имена, подсказки и версии, которые уже прочитала оболочка.
pub fn items_from_inputs<'a>(projects: impl IntoIterator<Item = &'a ProjectInput>) -> Vec<Item> {
    use crate::marks::family;
    let mut out = Vec::new();
    for project in projects {
        match project.kind {
            Kind::Rust => {
                let Some(bins) = &project.bins else { continue };
                let kept: Vec<(&BinInput, Role)> = bins
                    .iter()
                    .filter(|b| !b.hidden)
                    .map(|b| (b, role_of(&b.name, b.gui, b.role_hint.as_deref())))
                    .filter(|(_, r)| *r != Role::Tool)
                    .collect();
                let programs: Vec<&str> =
                    kept.iter().filter(|(_, r)| *r == Role::Program).map(|(b, _)| b.name.as_str()).collect();
                let main = main_program(&project.path, &programs);
                for (bin, role) in kept {
                    // Корневой workspace видит только резервный клиент. На Пульте
                    // сохраняем прежнюю карточку самого Anvil и ключ её истории.
                    let id = if bin.name == "anvil-egui" && !bins.iter().any(|b| b.name == "anvil") {
                        "anvil"
                    } else {
                        bin.name.as_str()
                    };
                    let name = match (&bin.name_hint, role) {
                        (Some(name), _) => name.clone(),
                        (None, Role::Program) if main.as_deref() == Some(bin.name.as_str()) => {
                            project_display_name(&project.path)
                        }
                        (None, Role::Program) => bin_display_name(id),
                        (None, _) => bin.name.clone(),
                    };
                    let mark = family::mark_of(id).unwrap_or(family::neutral(match role {
                        Role::Service => Icon::Broadcast,
                        _ => Icon::Window,
                    }));
                    out.push(Item {
                        key: key(&project.path, id),
                        project: project.path.clone(),
                        kind: Kind::Rust,
                        bin: Some(id.to_owned()),
                        group: if role == Role::Service { Group::Services } else { Group::Programs },
                        name,
                        caption: if role == Role::Service { String::new() } else { id.to_owned() },
                        mark,
                        no_git: project.no_git,
                    });
                }
            }
            Kind::Godot | Kind::Unity => {
                let Some(version) = &project.engine_version else { continue };
                let engine = if project.kind == Kind::Godot { "Godot" } else { "Unity" };
                let default = if project.kind == Kind::Godot { Icon::Cube } else { Icon::Gamepad };
                let icon = project.icon_name.as_deref().and_then(icon_named).unwrap_or(default);
                out.push(Item {
                    key: key(&project.path, "engine"),
                    project: project.path.clone(),
                    kind: project.kind,
                    bin: None,
                    group: Group::Games,
                    name: project_display_name(&project.path),
                    caption: version.clone().map_or_else(|| engine.to_owned(), |v| format!("{engine} {v}")),
                    mark: family::neutral(icon),
                    no_git: project.no_git,
                });
            }
            Kind::Git => {}
        }
    }
    out
}

/// Подпись группы Пульта через словарь ядра (RU/EN ставит язык ядра).
pub fn group_label(group: Group) -> &'static str {
    match group {
        Group::Programs => crate::i18n::t("Программы"),
        Group::Services => crate::i18n::t("Серверы и боты"),
        Group::Games => crate::i18n::t("Godot и Unity"),
    }
}

/// Предметы в порядке строк Пульта: [`order`] без стабильного кэша egui-оболочки
/// (он держит порядок, пока Пульт на экране; здесь порядок пересчитывается — для
/// демо GPUI и тестов паритета этого достаточно, семантика та же).
pub fn ordered_items(items: &[Item], deck: &DeckSettings) -> Vec<Item> {
    // Дубли ключей предметов не схлопываются (L8 паритета): каждый экземпляр идёт
    // на свою позицию порядка, как стабильная сортировка самих предметов в egui.
    let keys = order(items, deck);
    let mut indexed: Vec<(usize, usize, Item)> = items
        .iter()
        .enumerate()
        .filter_map(|(index, item)| keys.iter().position(|k| *k == item.key).map(|pos| (pos, index, item.clone())))
        .collect();
    indexed.sort_by_key(|(pos, index, _)| (*pos, *index));
    indexed.into_iter().map(|(_, _, item)| item).collect()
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Source;
    use crate::marks::family;

    fn bin(name: &str, gui: bool) -> BinInput {
        BinInput { name: name.into(), gui, role_hint: None, name_hint: None, hidden: false }
    }

    fn rust(path: &str, bins: Vec<BinInput>) -> ProjectInput {
        ProjectInput {
            path: PathBuf::from(path),
            kind: Kind::Rust,
            bins: Some(bins),
            engine_version: None,
            no_git: true,
            icon_name: None,
        }
    }

    #[test]
    fn inputs_build_items_like_egui() {
        // Тот же набор, что в egui-тесте amber: роли, имя главной, знаки, caption службы пуст.
        let amber = rust(
            "/dev/amber",
            vec![
                bin("amber-admin", true),
                bin("amber-bot", false),
                bin("amber-desktop", true),
                bin("amber-server", false),
                bin("uniffi-bindgen", false),
            ],
        );
        let mut godot = rust("/dev/IQube", Vec::new());
        godot.kind = Kind::Godot;
        godot.bins = None;
        godot.engine_version = Some(Some("4.7".into()));
        // metadata ещё не прочитана — 0 предметов (H4)
        let pending = ProjectInput { bins: None, ..rust("/dev/pending", vec![bin("pending", true)]) };
        let items = items_from_inputs([&amber, &godot, &pending]);
        let names: Vec<(&str, Group)> = items.iter().map(|i| (i.name.as_str(), i.group)).collect();
        assert_eq!(
            names,
            [
                ("Amber Admin", Group::Programs),
                ("amber-bot", Group::Services),
                ("Amber", Group::Programs),
                ("amber-server", Group::Services),
                ("IQube", Group::Games),
            ]
        );
        assert_eq!(items[2].mark.icon, Icon::Chat);
        assert_eq!(items[2].key, "/dev/amber|amber-desktop");
        assert_eq!(items[1].caption, "");
        assert_eq!(items[4].caption, "Godot 4.7");
        assert_eq!(items[4].mark, family::neutral(Icon::Cube));
        assert!(items.iter().all(|i| i.no_git));
        // T6 (H5,H6): движок не прочитан и git-проект дают 0 предметов.
        let pending_godot = ProjectInput { engine_version: None, ..godot.clone() };
        let git = ProjectInput { kind: Kind::Git, ..rust("/dev/repo", vec![bin("repo", true)]) };
        assert!(items_from_inputs([&pending_godot, &git]).is_empty());
    }

    #[test]
    fn self_is_last_and_unnumbered_even_pinned_t2() {
        // T2 (S6): пин и свежий запуск Anvil не поднимают его выше прочих программ.
        let items = vec![
            item("/dev/tools", "zeta", "Zeta", Group::Programs),
            item("/dev/anvil", "anvil", "Anvil", Group::Programs),
            item("/dev/tools", "beta", "Beta", Group::Programs),
        ];
        let deck = DeckSettings {
            pinned: vec![key(Path::new("/dev/anvil"), "anvil"), key(Path::new("/dev/tools"), "beta")],
            launched: [(key(Path::new("/dev/anvil"), "anvil"), 999)].into_iter().collect(),
            ..DeckSettings::default()
        };
        let ordered = ordered_items(&items, &deck);
        let bins: Vec<&str> = ordered.iter().map(|i| i.bin.as_deref().unwrap_or_default()).collect();
        assert_eq!(bins, ["beta", "zeta", "anvil"]);
        let numbered: Vec<&str> =
            numbered(&ordered, &deck).iter().map(|i| i.bin.as_deref().unwrap_or_default()).collect();
        assert_eq!(numbered, ["beta"]);
    }

    #[test]
    fn ordered_items_respect_settings() {
        let anvil = rust("/dev/Anvil", vec![bin("anvil-egui", true)]);
        let tools = rust("/dev/Tools", vec![bin("alpha", true), bin("beta", true), bin("gamma", true)]);
        let items = items_from_inputs([&anvil, &tools]);
        let mut deck = DeckSettings::default();
        deck.pinned.push(key(Path::new("/dev/Tools"), "gamma"));
        deck.launched.insert(key(Path::new("/dev/Tools"), "beta"), 100);
        deck.launched.insert(key(Path::new("/dev/Anvil"), "anvil"), 999);
        deck.removed.push(key(Path::new("/dev/Tools"), "alpha"));
        let ordered = ordered_items(&items, &deck);
        let names: Vec<&str> = ordered.iter().map(|i| i.bin.as_deref().unwrap_or_default()).collect();
        assert_eq!(names, ["gamma", "beta", "anvil"]);
        assert_eq!(numbered(&ordered, &deck).len(), 1);
    }

    fn item(project: &str, bin: &str, name: &str, group: Group) -> Item {
        Item {
            key: key(Path::new(project), bin),
            project: PathBuf::from(project),
            kind: Kind::Rust,
            bin: Some(bin.into()),
            group,
            name: name.into(),
            caption: bin.into(),
            mark: family::neutral(Icon::Window),
            no_git: false,
        }
    }

    #[test]
    fn equal_sort_keys_keep_input_order_t3() {
        // T3: имена после lower равны, пинов/запусков нет — стабильная сортировка хранит входной порядок.
        let items = vec![
            item("/dev/x", "zeta", "DELTA", Group::Programs),
            item("/dev/x", "mid", "Delta", Group::Programs),
            item("/dev/x", "alpha", "delta", Group::Programs),
        ];
        let ordered = ordered_items(&items, &DeckSettings::default());
        let keys: Vec<&str> = ordered.iter().map(|i| i.bin.as_deref().unwrap_or_default()).collect();
        assert_eq!(keys, ["zeta", "mid", "alpha"]);
    }

    #[test]
    fn pinned_removed_duplicates_and_restore_t7_t8() {
        let items = vec![item("/dev/x", "a", "A", Group::Programs), item("/dev/x", "b", "B", Group::Programs)];
        let ka = key(Path::new("/dev/x"), "a");
        let mut deck = DeckSettings {
            pinned: vec![ka.clone(), ka.clone()],
            removed: vec![ka.clone(), ka.clone()],
            launched: [(ka.clone(), 42)].into_iter().collect(),
            profile: [(ka.clone(), "test".to_owned())].into_iter().collect(),
            ..DeckSettings::default()
        };
        // T7/T8: в removed — не виден и не нумеруется, дубли пина не плодят строку.
        assert!(ordered_items(&items, &deck).iter().all(|i| i.key != ka));
        assert!(numbered(&ordered_items(&items, &deck), &deck).is_empty());
        deck.removed.remove(0); // возврат снимает ровно одну запись
        assert!(ordered_items(&items, &deck).iter().all(|i| i.key != ka));
        deck.removed.remove(0);
        let back = ordered_items(&items, &deck);
        assert_eq!(back[0].key, ka, "вернулся на пин-позицию");
        assert_eq!(deck.launched[&ka], 42);
        assert_eq!(deck.profile[&ka], "test");
    }

    #[test]
    fn removed_key_with_other_separator_is_orphan_t12() {
        // T12 (L6): ключ не нормализует разделители — чужой removed не скрывает предмет.
        let it = Item { key: r"c:\dev\x|b".into(), ..item(r"c:\dev\x", "b", "B", Group::Programs) };
        let deck = DeckSettings { removed: vec!["c:/dev/x|b".into()], ..DeckSettings::default() };
        assert_eq!(ordered_items(&[it], &deck).len(), 1);
        assert_eq!(deck.removed.len(), 1, "сиротская запись на месте");
    }

    #[test]
    fn profiles_skip_empty_dup_and_foreign_t9() {
        let it = item("/dev/x", "b", "B", Group::Programs);
        let preset = |name: &str, bin: &str, args: &str| Preset {
            name: name.into(),
            bin: bin.into(),
            args: args.into(),
            ..Preset::default()
        };
        let presets = vec![
            preset("", "b", "x"),
            preset("  ", "b", "x"),
            preset("test", "b", "A"),
            preset("test", "b", "B"),
            preset("other", "zzz", "C"),
        ];
        let list = profiles(&it, &presets, false);
        assert_eq!(list.len(), 2);
        assert_eq!(chosen(&list, Some("test")).args, "A");
        assert_eq!(chosen(&list, Some("gone")).name, "", "неизвестное имя — встроенный (H10)");
    }

    #[test]
    fn duplicate_item_keys_are_kept_separately() {
        // L2/L8: два предмета с одним ключом не схлопываются и не множатся.
        let dup = item("/dev/x", "same", "Same", Group::Programs);
        let other = item("/dev/x", "other", "Other", Group::Programs);
        let items = vec![dup.clone(), other, dup];
        let ordered = ordered_items(&items, &DeckSettings::default());
        assert_eq!(ordered.len(), 3);
        assert_eq!(ordered.iter().filter(|i| i.key == key(Path::new("/dev/x"), "same")).count(), 2);
    }

    #[test]
    fn input_roles_profiles_and_names() {
        assert_eq!(role_of("lantern-desktop", true, None), Role::Program);
        assert_eq!(role_of("lantern-server", false, None), Role::Service);
        assert_eq!(role_of("uniffi-bindgen", false, Some("program")), Role::Program);
        assert_eq!(role_of("w", false, Some("PROGRAM")), Role::Program); // T5: хинт без учёта регистра
        assert_eq!(role_of("tool", true, Some("tool")), Role::Tool);
        assert_eq!(project_display_name(Path::new("/dev/lantern")), "Lantern");
        assert_eq!(bin_display_name("lantern-desktop"), "Lantern Desktop");
        let item = items_from_inputs([&rust("/dev/lantern", vec![bin("lantern-desktop", true)])]).remove(0);
        let presets = vec![Preset {
            name: "test".into(),
            bin: "lantern-desktop".into(),
            args: "--profile test".into(),
            ..Preset::default()
        }];
        let list = profiles(&item, &presets, true);
        assert_eq!(list[0].source, Source::Installed);
        assert_eq!(chosen(&list, Some("test")).args, "--profile test");
        assert_eq!(chosen(&list, Some("gone")).name, "");
    }
}
