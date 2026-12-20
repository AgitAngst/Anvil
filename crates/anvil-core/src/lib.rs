//! Общее ядро Anvil без egui: им пользуются egui-приложение (`crates/anvil`)
//! и GPUI-оболочка. Здесь данные, язык, настройки, модель Пульта и общий
//! локальный источник проектов/метаданных (`source`/`meta`, только чтение);
//! рисование, окно и фоновые потоки остаются в оболочках.

pub mod amber;
pub mod config;
pub mod deck;
pub mod deck_state;
pub mod deps;
pub mod fleet;
pub mod github;
pub mod guard;
pub mod i18n;
pub mod installs;
pub mod jobs;
pub mod lang;
pub mod launch;
pub mod layout;
pub mod machine;
pub mod marks;
pub mod meta;
pub mod navigation;
pub mod notify;
pub mod profile;
pub mod release;
pub mod resources;
pub mod runs;
pub mod sections;
pub mod servers;
pub mod session;
pub mod source;
pub mod sources;
pub mod store;
pub mod theme;
pub mod wake;
pub mod work;

pub use lang::Lang;
pub use theme::ThemeChoice;
