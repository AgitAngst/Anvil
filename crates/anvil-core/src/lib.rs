//! Общее ядро Anvil без egui: им пользуются egui-приложение (`crates/anvil`)
//! и GPUI-оболочка. Здесь данные, язык, настройки, модель Пульта и общий
//! локальный источник проектов/метаданных (`source`/`meta`, только чтение);
//! рисование, окно и фоновые потоки остаются в оболочках.

pub mod config;
pub mod deck;
pub mod deck_state;
pub mod fleet;
pub mod i18n;
pub mod installs;
pub mod lang;
pub mod launch;
pub mod machine;
pub mod marks;
pub mod meta;
pub mod navigation;
pub mod profile;
pub mod runs;
pub mod sections;
pub mod session;
pub mod source;
pub mod theme;
pub mod wake;

pub use lang::Lang;
pub use theme::ThemeChoice;
