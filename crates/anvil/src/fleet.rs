//! Парк серверов и ботов: записи, проверка и команды — общая логика живёт в
//! `anvil_core::fleet` (её же зовёт GPUI-оболочка); здесь только реэкспорт,
//! чтобы egui-приложение не меняло ни вызовов, ни поведения.

pub use anvil_core::fleet::{
    Entry, Group, Probe, State, Status, What, check, parse_probe, run_command,
};
