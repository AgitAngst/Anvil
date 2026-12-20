//! Серверы на Linux-машинах в egui-оболочке: реэкспорт ядра и преобразование его тона.
//!
//! Вся логика (машины, цепочки по SSH, журнал, консоль, вопросы владельцу) — в
//! `anvil_core::servers`; здесь только граница с egui: тон ядра превращается в тон набора,
//! остальное рисует `ui/servers.rs`.

pub use anvil_core::servers::*;

/// Тон ядра — в тон набора egui.
pub fn ui_tone(tone: Tone) -> anvil_ui::Tone {
    match tone {
        Tone::Neutral => anvil_ui::Tone::Neutral,
        Tone::Accent => anvil_ui::Tone::Accent,
        Tone::Success => anvil_ui::Tone::Success,
        Tone::Warning => anvil_ui::Tone::Warning,
        Tone::Danger => anvil_ui::Tone::Danger,
    }
}
