//! Общее ядро Anvil без egui: им пользуются egui-приложение (`crates/anvil`)
//! и GPUI-оболочка. Здесь только данные, язык, настройки и модель Пульта;
//! рисование, окно и фоновые потоки остаются в оболочках.

pub mod config;
pub mod deck;
pub mod fleet;
pub mod i18n;
pub mod lang;
pub mod machine;
pub mod marks;
pub mod sections;
pub mod theme;
pub mod wake;

pub use lang::Lang;
pub use theme::ThemeChoice;
