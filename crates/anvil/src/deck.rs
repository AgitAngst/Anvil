//! Пульт: что можно запустить — программы, службы и боты из проектов на Rust, проекты Godot и
//! Unity. Здесь только адаптер egui-оболочки: из уже прочитанных `worker::Project` делаются
//! входы ядра, а предметы и порядок строит общий `anvil_core::deck` (тот же источник у GPUI).
//! Что сейчас запущено и что запустит Enter — в `ui::deck`.

use std::path::Path;

use anvil_core::deck::{BinInput, ProjectInput};

use crate::registry::Bin;
use crate::worker::Project;

pub use anvil_core::deck::{Group, Item, Profile, Role, chosen, key, numbered, order, profiles};

/// Роль бинарника: что сказал сам пакет в `[package.metadata.anvil]`, иначе — оконный ли он, иначе —
/// по имени (`server`, `bot`, `daemon` — служба), иначе инструмент. Логика — в ядре.
pub fn role(bin: &Bin) -> Role {
    anvil_core::deck::role_of(&bin.name, bin.gui, bin.hint.role.as_deref())
}

/// Предметы проектов. `icon_of` — значок проекта из настроек (для Godot и Unity).
pub fn items<'a>(
    projects: impl IntoIterator<Item = &'a Project>,
    icon_of: impl Fn(&Path) -> Option<String>,
) -> Vec<Item> {
    let inputs: Vec<ProjectInput> = projects
        .into_iter()
        .map(|project| ProjectInput {
            path: project.path.clone(),
            kind: project.kind,
            // Пока фоновый поток не прочитал проект, сведений нет: строка появится с ними.
            bins: project.meta().map(|meta| {
                meta.bins
                    .iter()
                    .map(|b| BinInput {
                        name: b.name.clone(),
                        gui: b.gui,
                        role_hint: b.hint.role.clone(),
                        name_hint: b.hint.name.clone(),
                        hidden: b.hint.hidden,
                    })
                    .collect()
            }),
            engine_version: project.engine.as_ref().map(|e| e.version.clone()),
            no_git: matches!(project.git, Ok(None)),
            icon_name: icon_of(&project.path),
        })
        .collect();
    anvil_core::deck::items_from_inputs(&inputs)
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use anvil_core::deck::ordered_items;
    use anvil_core::marks::{Icon, family};
    use anvil_core::meta::BinHint;

    use super::*;
    use crate::config::{DeckSettings, Preset, Source};
    use crate::registry::{Kind, Meta};

    fn bin(name: &str, gui: bool) -> Bin {
        Bin { name: name.into(), package: name.into(), gui, hint: BinHint::default() }
    }

    fn rust(path: &str, bins: Vec<Bin>) -> Project {
        Project {
            path: PathBuf::from(path),
            kind: Kind::Rust,
            meta: Some(Ok(Meta { bins, ..Meta::default() })),
            git: Ok(None),
            notes: Vec::new(),
            engine: None,
        }
    }

    #[test]
    fn roles_come_from_hint_then_window_then_name() {
        assert_eq!(role(&bin("lantern-desktop", true)), Role::Program);
        assert_eq!(role(&bin("lantern-server", false)), Role::Service);
        assert_eq!(role(&bin("lantern-bot", false)), Role::Service);
        assert_eq!(role(&bin("uniffi-bindgen", false)), Role::Tool);
        let mut hinted = bin("uniffi-bindgen", false);
        hinted.hint.role = Some("program".into());
        assert_eq!(role(&hinted), Role::Program);
    }

    #[test]
    fn amber_becomes_four_items_with_family_names() {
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
        let items = items([&amber], |_| None);
        let names: Vec<(&str, Group)> = items.iter().map(|i| (i.name.as_str(), i.group)).collect();
        assert_eq!(
            names,
            [
                ("Amber Admin", Group::Programs),
                ("amber-bot", Group::Services),
                ("Amber", Group::Programs),
                ("amber-server", Group::Services),
            ]
        );
        assert_eq!(items[2].mark.icon, Icon::Chat);
        assert_eq!(items[2].key, "/dev/amber|amber-desktop");
    }

    #[test]
    fn engines_get_neutral_marks_and_versions() {
        let mut godot = rust("/dev/IQube", Vec::new());
        godot.kind = Kind::Godot;
        godot.meta = None;
        godot.engine = Some(crate::engines::Info {
            engine: crate::engines::Engine::Godot,
            version: Some("4.7".into()),
            export: None,
            exported_at: None,
            open: false,
            editor: None,
            render: None,
            size: None,
        });
        let mut unity = godot.clone();
        unity.path = PathBuf::from("/dev/Claude_Sandbox");
        unity.kind = Kind::Unity;
        unity.engine.as_mut().unwrap().version = None;
        let items = items([&godot, &unity], |p| p.ends_with("Claude_Sandbox").then(|| "target".to_owned()));
        assert_eq!(items[0].caption, "Godot 4.7");
        assert_eq!(items[0].mark, family::neutral(Icon::Cube));
        assert_eq!(items[1].caption, "Unity");
        assert_eq!(items[1].mark.icon, Icon::Target);
        assert!(items.iter().all(|i| i.group == Group::Games && i.no_git));
    }

    #[test]
    fn default_profile_comes_first_and_follows_install() {
        let lantern = rust("/dev/lantern", vec![bin("lantern-desktop", true)]);
        let item = items([&lantern], |_| None).remove(0);
        let presets = vec![
            Preset {
                name: "test".into(),
                bin: "lantern-desktop".into(),
                args: "--profile test".into(),
                ..Preset::default()
            },
            Preset { name: "other".into(), bin: "lantern-server".into(), ..Preset::default() },
        ];
        let list = profiles(&item, &presets, true);
        assert_eq!(list.len(), 2);
        assert_eq!(list[0].source, Source::Installed);
        assert_eq!(chosen(&list, Some("test")).args, "--profile test");
        assert_eq!(chosen(&list, Some("gone")).name, "");
        assert_eq!(profiles(&item, &[], false)[0].source, Source::Code);
    }

    #[test]
    fn real_disk_source_matches_egui_adapter() {
        // Паритет на настоящем (вымышленном) диске: egui-путь (scan+meta+engines+items)
        // и общий источник ядра с того же дерева дают одинаковые упорядоченные предметы.
        fn w(path: &Path, text: &str) {
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        }
        let root = std::env::temp_dir().join(format!("anvil-deck-parity-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let lantern = root.join("lantern");
        w(
            &lantern.join("Cargo.toml"),
            "[package]\nname = \"lantern\"\nversion = \"0.1.0\"\nedition = \"2021\"\n\n\
             [package.metadata.anvil]\nname = \"Demo App\"\n\n\
             [[bin]]\nname = \"demoapp-desktop\"\npath = \"src/main.rs\"\n\n\
             [[bin]]\nname = \"demoapp-server\"\npath = \"src/bin/server.rs\"\n",
        );
        w(
            &lantern.join("src/main.rs"),
            "#![cfg_attr(not(debug_assertions), windows_subsystem = \"windows\")]\nfn main() {}\n",
        );
        w(&lantern.join("src/bin/server.rs"), "fn main() {}\n");
        w(&root.join("iqube").join("project.godot"), "config/features=PackedStringArray(\"4.7\")\n");

        let config = anvil_core::config::Config { roots: vec![root.clone()], ..Default::default() };
        let mut deck = DeckSettings::default();
        deck.pinned.push(key(&root.join("iqube"), "engine"));

        let core_items =
            ordered_items(&anvil_core::deck::items_from_inputs(&anvil_core::source::project_inputs(&config)), &deck);

        let found = crate::registry::scan(&config.roots, &config.kinds);
        let projects: Vec<Project> = found
            .iter()
            .map(|(path, kind)| Project {
                path: path.clone(),
                kind: *kind,
                meta: (*kind == Kind::Rust).then(|| crate::registry::meta(path)),
                git: Ok(crate::git::read(path).unwrap_or_else(|e| panic!("git read {path:?}: {e}"))),
                notes: Vec::new(),
                engine: crate::engines::read(path, *kind),
            })
            .collect();
        let egui_items = ordered_items(&items(&projects, |p| config.project(p).icon), &deck);
        assert_eq!(egui_items, core_items);
        let names: Vec<&str> = egui_items.iter().map(|i| i.name.as_str()).collect();
        assert_eq!(names, ["Demo App", "Demo App", "Iqube"]); // hint-имя пакета — у обоих бинарей
        std::fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn adapter_matches_core_source() {
        // Паритет: egui-адаптер отдаёт ровно то, что строит ядро из тех же входов (источник GPUI).
        let amber = rust(
            "/dev/amber",
            vec![bin("amber-desktop", true), bin("amber-server", false), bin("uniffi-bindgen", false)],
        );
        let via_adapter = items([&amber], |_| None);
        let direct = anvil_core::deck::items_from_inputs([&ProjectInput {
            path: PathBuf::from("/dev/amber"),
            kind: Kind::Rust,
            bins: Some(vec![
                BinInput { name: "amber-desktop".into(), gui: true, role_hint: None, name_hint: None, hidden: false },
                BinInput { name: "amber-server".into(), gui: false, role_hint: None, name_hint: None, hidden: false },
                BinInput { name: "uniffi-bindgen".into(), gui: false, role_hint: None, name_hint: None, hidden: false },
            ]),
            engine_version: None,
            no_git: true,
            icon_name: None,
        }]);
        assert_eq!(via_adapter, direct);
        assert_eq!(ordered_items(&via_adapter, &DeckSettings::default()), via_adapter);
    }

    #[test]
    fn pinned_first_then_recent_and_anvil_last() {
        let anvil = rust("/dev/Anvil", vec![bin("anvil", true)]);
        let tools = rust("/dev/Tools", vec![bin("alpha", true), bin("beta", true), bin("gamma", true)]);
        let items = items([&anvil, &tools], |_| None);
        let mut deck = DeckSettings::default();
        deck.pinned.push(key(Path::new("/dev/Tools"), "gamma"));
        deck.launched.insert(key(Path::new("/dev/Tools"), "beta"), 100);
        deck.launched.insert(key(Path::new("/dev/Anvil"), "anvil"), 999);
        deck.removed.push(key(Path::new("/dev/Tools"), "alpha"));
        let order = order(&items, &deck);
        let names: Vec<&str> = order.iter().map(|k| k.rsplit('|').next().unwrap()).collect();
        assert_eq!(names, ["gamma", "beta", "anvil"]);
    }
}
