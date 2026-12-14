//! Сигнал пробуждения окна живёт в ядре (`anvil_core::wake`): без `egui::Context`.

pub(crate) use anvil_core::wake::Wake;
