//! Страж правил: реализация живёт в общем ядре (`anvil_core::guard`), здесь
//! только реэкспорт прежнего пути `crate::guard` для egui-оболочки.

pub use anvil_core::guard::*;
