//! Навигация и выбор окна без типов окна: режим (Пульт/Кузница), экран Кузницы,
//! вкладка проекта, выбранный проект, выбранный предмет Пульта и его страница,
//! окно настроек и выбор профиля запуска предмета.
//!
//! Правила переходов — здесь (`switch_mode`, `toggle_forge_view`, `open_deck_page`),
//! общая логика egui и GPUI. egui пока держит поля в `App`: это проекция
//! `Navigation`, снимок собирается при каждом переходе (`nav_snapshot`/`apply_nav`
//! в `app.rs`), а запись в настройки (`config.selected`, «где был») и на диск
//! остаётся делом оболочки — ядро путь сохранения не знает.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use crate::config::OpenOn;
use crate::deck::Item;

/// Режим окна: Пульт — запускать, Кузница — собирать и выпускать.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Deck,
    Forge,
}

impl Mode {
    /// На чём открываться — настройка «Запуск»: Пульт, Кузница или где был.
    pub fn initial(open_on: OpenOn, last: OpenOn) -> Mode {
        match (open_on, last) {
            (OpenOn::Forge, _) | (OpenOn::Last, OpenOn::Forge) => Mode::Forge,
            _ => Mode::Deck,
        }
    }

    /// Что записать в «где был» при входе в режим.
    pub fn open_on(self) -> OpenOn {
        match self {
            Mode::Deck => OpenOn::Deck,
            Mode::Forge => OpenOn::Forge,
        }
    }
}

/// Экран внутри Кузницы: карточка выбранного проекта или другой раздел.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ForgeView {
    Project,
    Overview,
    /// Ход работы: планы долгих задач и сессии Claude.
    Work,
    /// Ресурсы и бюджет: диски, сборки, минуты Actions.
    Resources,
    /// Парк серверов и ботов.
    Fleet,
    /// Серверы на Linux-машинах: установка и управление по SSH.
    Servers,
    /// Магазин программ: программы из выпусков репозиториев.
    Store,
}

/// Вкладка карточки проекта в Кузнице.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProjectTab {
    Commits,
    Changes,
    Ci,
    Releases,
    Install,
    Deps,
    Rules,
    Notes,
}

/// Состояние навигации и выбора. Порядок строк Пульта, прокрутка к выбору и
/// журнал страницы — презентуемые детали Пульта, здесь их нет.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Navigation {
    pub mode: Mode,
    /// Экран Кузницы (значим в `Mode::Forge`; на Пульте не сбрасывается).
    pub forge_view: ForgeView,
    pub project_tab: ProjectTab,
    /// Выбранный проект Кузницы и `config.selected` (пишет оболочка).
    pub selected_project: Option<PathBuf>,
    /// Выбранный предмет Пульта (ключ).
    pub deck_selected: Option<String>,
    /// Открытая страница предмета Пульта (ключ); `None` — список Пульта.
    pub deck_page: Option<String>,
    /// Вкладка страницы предмета.
    pub deck_page_tab: usize,
    /// Окно настроек открыто.
    pub settings_open: bool,
    /// Вкладка настроек.
    pub settings_tab: usize,
}

impl Navigation {
    pub fn new(mode: Mode, selected_project: Option<PathBuf>) -> Self {
        Navigation {
            mode,
            forge_view: ForgeView::Project,
            project_tab: ProjectTab::Commits,
            selected_project,
            deck_selected: None,
            deck_page: None,
            deck_page_tab: 0,
            settings_open: false,
            settings_tab: 0,
        }
    }

    /// Выбрать проект. `true` — выбор изменился: оболочка пишет `config.selected` и сохраняет.
    pub fn select_project(&mut self, path: PathBuf) -> bool {
        if self.selected_project.as_ref() == Some(&path) {
            return false;
        }
        self.selected_project = Some(path);
        true
    }

    /// Обзор ↔ карточка проекта (`Ctrl+0`) внутри Кузницы: любой служебный экран — на карточку.
    pub fn toggle_forge_view(&mut self) {
        self.forge_view = match self.forge_view {
            ForgeView::Project => ForgeView::Overview,
            ForgeView::Overview
            | ForgeView::Work
            | ForgeView::Resources
            | ForgeView::Fleet
            | ForgeView::Servers
            | ForgeView::Store => ForgeView::Project,
        };
    }

    /// Показать экран Кузницы (режим при этом не меняется — его ставит `switch_mode`).
    pub fn show_forge(&mut self, view: ForgeView) {
        self.forge_view = view;
    }

    /// Сменить режим. Выбор общий: в Кузнице открывается проект выбранной строки
    /// Пульта (нет строки — первый предмет), на Пульте выбирается строка проекта,
    /// открытого в Кузнице; страница чужого предмета при этом закрывается.
    /// `current_project` — проект, на котором Пульт остановится (выбор оболочки
    /// среди видимых). Оболочка по итогам чистит порядок строк, ставит прокрутку
    /// к выбору и сохраняет выбранный проект, если `select_project` задан.
    pub fn switch_mode(&mut self, target: Mode, items: &[Item], current_project: Option<&Path>) -> ModeSwitch {
        let mut out = ModeSwitch::default();
        if target == self.mode {
            return out;
        }
        match target {
            Mode::Forge => {
                let item = self
                    .deck_selected
                    .as_ref()
                    .and_then(|k| items.iter().find(|i| &i.key == k))
                    .or_else(|| items.first());
                if let Some(project) = item.map(|i| i.project.clone()) {
                    if self.selected_project.as_ref() != Some(&project) {
                        self.forge_view = ForgeView::Project;
                    }
                    if self.select_project(project.clone()) {
                        out.select_project = Some(project);
                    }
                }
            }
            Mode::Deck => {
                // Порядок строк Пульта пересобирается на входе (дело оболочки).
                out.clear_deck_order = true;
                if let Some(project) = current_project {
                    let ours = |k: &String| items.iter().any(|i| &i.key == k && i.project == project);
                    // В Кузнице выбрали другой проект — страница прежнего предмета закрывается.
                    if self.deck_page.as_ref().is_some_and(|k| !ours(k)) {
                        self.deck_page = None;
                    }
                    if !self.deck_selected.as_ref().is_some_and(ours) {
                        self.deck_selected = items.iter().find(|i| i.project == project).map(|i| i.key.clone());
                    }
                    out.scroll_deck = true;
                }
            }
        }
        self.mode = target;
        out
    }

    /// Открыть страницу предмета: выбор Пульта за строкой, вкладка страницы — с начала,
    /// если страница другая. `true` — страница сменилась (оболочка чистит поиск в журнале).
    pub fn open_deck_page(&mut self, key: String) -> bool {
        self.deck_selected = Some(key.clone());
        let changed = self.deck_page.as_ref() != Some(&key);
        if changed {
            self.deck_page_tab = 0;
        }
        self.deck_page = Some(key);
        changed
    }

    /// Открыть настройки; `tab = None` — вкладку не трогать.
    pub fn open_settings(&mut self, tab: Option<usize>) {
        self.settings_open = true;
        if let Some(tab) = tab {
            self.settings_tab = tab;
        }
    }

    pub fn close_settings(&mut self) {
        self.settings_open = false;
    }
}

/// Что оболочка должна сделать кроме самого перехода: сохранить выбранный проект,
/// пересобрать порядок строк Пульта, прокрутить к выбору.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct ModeSwitch {
    /// Проект сменился — вписать в настройки и сохранить.
    pub select_project: Option<PathBuf>,
    /// На Пульт вернулись: порядок строк пересобрать при показе.
    pub clear_deck_order: bool,
    /// На Пульт вернулись с текущим проектом: прокрутить к выбранной строке.
    pub scroll_deck: bool,
}

/// Сделать профиль предмета выбранным в карте настроек (без записи на диск —
/// сохранение остаётся за оболочкой). Пустое имя — «обычный» профиль: запись
/// убирается. `true` — выбор изменился.
pub fn choose_profile(profiles: &mut BTreeMap<String, String>, key: &str, name: &str) -> bool {
    let changed = profiles.get(key).map_or("", String::as_str) != name;
    if name.is_empty() {
        profiles.remove(key);
    } else {
        profiles.insert(key.to_owned(), name.to_owned());
    }
    changed
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::OpenOn;
    use crate::deck::{Group, Kind};
    use crate::marks::{Icon, family};

    fn item(key: &str, project: &str) -> Item {
        Item {
            key: key.into(),
            project: PathBuf::from(project),
            kind: Kind::Rust,
            bin: Some("b".into()),
            group: Group::Programs,
            name: "b".into(),
            caption: "b".into(),
            mark: family::neutral(Icon::Window),
            no_git: false,
        }
    }

    fn items() -> Vec<Item> {
        vec![item("a|b", "/dev/a"), item("b|b", "/dev/b"), item("b|srv", "/dev/b")]
    }

    #[test]
    fn initial_mode_from_open_on() {
        assert_eq!(Mode::initial(OpenOn::Forge, OpenOn::Deck), Mode::Forge);
        assert_eq!(Mode::initial(OpenOn::Forge, OpenOn::Forge), Mode::Forge);
        assert_eq!(Mode::initial(OpenOn::Last, OpenOn::Forge), Mode::Forge);
        assert_eq!(Mode::initial(OpenOn::Last, OpenOn::Deck), Mode::Deck);
        assert_eq!(Mode::initial(OpenOn::Last, OpenOn::Last), Mode::Deck);
        assert_eq!(Mode::initial(OpenOn::Deck, OpenOn::Forge), Mode::Deck);
        assert_eq!(Mode::Deck.open_on(), OpenOn::Deck);
        assert_eq!(Mode::Forge.open_on(), OpenOn::Forge);
    }

    #[test]
    fn select_project_reports_change() {
        let mut nav = Navigation::new(Mode::Forge, Some(PathBuf::from("/dev/a")));
        assert!(!nav.select_project(PathBuf::from("/dev/a")));
        assert!(nav.select_project(PathBuf::from("/dev/b")));
        assert_eq!(nav.selected_project.as_deref(), Some(Path::new("/dev/b")));
    }

    #[test]
    fn to_forge_opens_project_of_deck_selection() {
        let items = items();
        // Выбрана строка проекта B, открыт обзор: проект сменился — на карточку B.
        let mut nav = Navigation::new(Mode::Deck, Some(PathBuf::from("/dev/a")));
        nav.deck_selected = Some("b|srv".into());
        nav.forge_view = ForgeView::Overview;
        let out = nav.switch_mode(Mode::Forge, &items, None);
        assert_eq!(nav.mode, Mode::Forge);
        assert_eq!(nav.forge_view, ForgeView::Project);
        assert_eq!(out.select_project.as_deref(), Some(Path::new("/dev/b")));
        assert_eq!(nav.selected_project.as_deref(), Some(Path::new("/dev/b")));
        assert!(!out.clear_deck_order && !out.scroll_deck);
    }

    #[test]
    fn to_forge_keeps_view_when_project_already_selected() {
        let items = items();
        let mut nav = Navigation::new(Mode::Deck, Some(PathBuf::from("/dev/b")));
        nav.deck_selected = Some("b|b".into());
        nav.forge_view = ForgeView::Store;
        let out = nav.switch_mode(Mode::Forge, &items, None);
        assert_eq!(nav.forge_view, ForgeView::Store, "тот же проект — экран не трогаем");
        assert_eq!(out.select_project, None, "выбор не изменился — сохранять нечего");
    }

    #[test]
    fn to_forge_falls_back_to_first_item_without_selection() {
        let items = items();
        for stale in [None, Some("gone|b".to_owned())] {
            let mut nav = Navigation::new(Mode::Deck, None);
            nav.deck_selected = stale;
            let out = nav.switch_mode(Mode::Forge, &items, None);
            assert_eq!(nav.mode, Mode::Forge);
            assert_eq!(out.select_project.as_deref(), Some(Path::new("/dev/a")));
            assert_eq!(nav.forge_view, ForgeView::Project);
        }
        // Предметов нет вовсе: только режим, выбора нет.
        let mut nav = Navigation::new(Mode::Deck, Some(PathBuf::from("/dev/a")));
        let out = nav.switch_mode(Mode::Forge, &[], None);
        assert_eq!(nav.mode, Mode::Forge);
        assert_eq!(out.select_project, None);
        assert_eq!(nav.selected_project.as_deref(), Some(Path::new("/dev/a")));
    }

    #[test]
    fn to_deck_syncs_selection_and_closes_foreign_page() {
        let items = items();
        // В Кузнице открыт проект B, страница — предмет проекта A: чужую закрыть,
        // выбор поставить на первую строку проекта B.
        let mut nav = Navigation::new(Mode::Forge, Some(PathBuf::from("/dev/b")));
        nav.deck_selected = Some("a|b".into());
        nav.deck_page = Some("a|b".into());
        nav.deck_page_tab = 3;
        let out = nav.switch_mode(Mode::Deck, &items, Some(Path::new("/dev/b")));
        assert_eq!(nav.mode, Mode::Deck);
        assert!(out.clear_deck_order && out.scroll_deck);
        assert_eq!(out.select_project, None);
        assert_eq!(nav.deck_page, None);
        assert_eq!(nav.deck_selected.as_deref(), Some("b|b"));
        assert_eq!(nav.deck_page_tab, 3, "вкладку закрытой страницы не трогаем");

        // Страница своего проекта остаётся, выбор свой — тоже.
        let mut nav = Navigation::new(Mode::Forge, Some(PathBuf::from("/dev/b")));
        nav.deck_selected = Some("b|srv".into());
        nav.deck_page = Some("b|srv".into());
        nav.switch_mode(Mode::Deck, &items, Some(Path::new("/dev/b")));
        assert_eq!(nav.deck_page.as_deref(), Some("b|srv"));
        assert_eq!(nav.deck_selected.as_deref(), Some("b|srv"));

        // Текущего проекта нет (пустой список): порядок чистят, выбора и прокрутки нет.
        let mut nav = Navigation::new(Mode::Forge, None);
        nav.deck_selected = Some("a|b".into());
        let out = nav.switch_mode(Mode::Deck, &items, None);
        assert!(out.clear_deck_order && !out.scroll_deck);
        assert_eq!(nav.deck_selected.as_deref(), Some("a|b"));
    }

    #[test]
    fn switch_to_same_mode_is_noop() {
        let items = items();
        let mut nav = Navigation::new(Mode::Deck, Some(PathBuf::from("/dev/a")));
        nav.deck_selected = Some("a|b".into());
        let before = nav.clone();
        let out = nav.switch_mode(Mode::Deck, &items, Some(Path::new("/dev/b")));
        assert_eq!(out, ModeSwitch::default());
        assert_eq!(nav, before);
    }

    #[test]
    fn toggle_forge_view_round_trip() {
        let mut nav = Navigation::new(Mode::Forge, None);
        nav.toggle_forge_view();
        assert_eq!(nav.forge_view, ForgeView::Overview);
        nav.toggle_forge_view();
        assert_eq!(nav.forge_view, ForgeView::Project);
        for view in [ForgeView::Work, ForgeView::Resources, ForgeView::Fleet, ForgeView::Servers, ForgeView::Store] {
            nav.show_forge(view);
            nav.toggle_forge_view();
            assert_eq!(nav.forge_view, ForgeView::Project, "{view:?} — на карточку проекта");
        }
    }

    #[test]
    fn open_deck_page_resets_tab_only_on_change() {
        let mut nav = Navigation::new(Mode::Deck, None);
        assert!(nav.open_deck_page("a|b".into()));
        assert_eq!(nav.deck_selected.as_deref(), Some("a|b"));
        assert_eq!(nav.deck_page.as_deref(), Some("a|b"));
        nav.deck_page_tab = 2;
        assert!(!nav.open_deck_page("a|b".into()), "та же страница — вкладку не сбрасываем");
        assert_eq!(nav.deck_page_tab, 2);
        assert!(nav.open_deck_page("b|b".into()));
        assert_eq!(nav.deck_page_tab, 0);
        assert_eq!(nav.deck_selected.as_deref(), Some("b|b"));
    }

    #[test]
    fn settings_open_close() {
        let mut nav = Navigation::new(Mode::Deck, None);
        nav.open_settings(Some(4));
        assert!(nav.settings_open);
        assert_eq!(nav.settings_tab, 4);
        nav.close_settings();
        assert!(!nav.settings_open);
        nav.open_settings(None);
        assert!(nav.settings_open);
        assert_eq!(nav.settings_tab, 4, "без вкладки — прежняя");
    }

    #[test]
    fn choose_profile_change_semantics() {
        let mut profiles: BTreeMap<String, String> = BTreeMap::new();
        assert!(!choose_profile(&mut profiles, "a|b", ""), "обычный и был обычным");
        assert!(profiles.is_empty());
        assert!(choose_profile(&mut profiles, "a|b", "test"));
        assert_eq!(profiles.get("a|b").map(String::as_str), Some("test"));
        assert!(!choose_profile(&mut profiles, "a|b", "test"), "тот же профиль — без изменения");
        assert!(choose_profile(&mut profiles, "a|b", ""));
        assert!(!profiles.contains_key("a|b"), "пустое имя убирает запись");
    }

    #[test]
    fn egui_session_sequence() {
        // Последовательность как в egui: Пульт (проект A) → страница → Кузница →
        // в Кузнице выбран проект B → назад на Пульт.
        let items = items();
        let mut nav = Navigation::new(Mode::initial(OpenOn::Deck, OpenOn::Deck), Some(PathBuf::from("/dev/a")));
        nav.open_deck_page("a|b".into());
        let out = nav.switch_mode(Mode::Forge, &items, None);
        assert_eq!(out.select_project, None, "строка проекта A — выбор уже A");
        assert_eq!(nav.forge_view, ForgeView::Project);
        assert!(nav.select_project(PathBuf::from("/dev/b")));
        nav.project_tab = ProjectTab::Deps;
        let out = nav.switch_mode(Mode::Deck, &items, Some(Path::new("/dev/b")));
        assert!(out.clear_deck_order && out.scroll_deck);
        assert_eq!(nav.deck_page, None, "страница проекта A закрыта");
        assert_eq!(nav.deck_selected.as_deref(), Some("b|b"), "первая строка проекта B");
        assert_eq!(nav.project_tab, ProjectTab::Deps, "вкладка Кузницы не сброшена");
    }
}
