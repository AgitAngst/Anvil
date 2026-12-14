//! Адаптер словаря ядра на egui: дополнительно сообщает язык набору.
//!
//! Все строки и форматирование дат — в `anvil_core::i18n`; здесь только граница с окном.

pub use anvil_core::i18n::{
    after_launch, ago, already_running, ask_before_force, at, clock, close_then_force, count, crashed, crashed_at,
    crashed_short, date, date_at, force_question, from_project, is_english, more_in_forge, not_closed_in, now,
    on_github, since, source_word, span, started, stop_line, t, uptime, uptime_short, when,
};

/// Сменить язык Anvil и набора.
pub fn set(ctx: &eframe::egui::Context, lang: anvil_ui::Lang) {
    anvil_core::i18n::set(crate::adapter::lang_core(lang));
    anvil_ui::lang::set_language(ctx, lang);
}

#[cfg(test)]
pub(crate) mod tests {
    /// Для тестов: говорить по-русски.
    pub fn russian() {
        anvil_core::i18n::set_english(false);
    }
}
