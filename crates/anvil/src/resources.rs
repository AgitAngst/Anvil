//! Ресурсы ПК: место на дисках, размер сборок (`target`), SMART дисков.
//! Данные и чтение живут в ядре (`anvil_core::resources`, задача 7.1
//! переезда на GPUI), здесь — только реэкспорт под прежние пути egui.

pub use anvil_core::resources::{
    Build, Disk, Input, Snapshot, Smart, bytes_text, dir_size, drive_letter, parse_smart, read,
};
