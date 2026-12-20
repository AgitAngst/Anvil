//! Глобальное сочетание быстрого запуска. Регистрацию, смену и снятие выполняет `anvil-platform`;
//! здесь только типы, которыми приложение пользуется как `crate::hotkey::*`.

pub use anvil_platform::hotkey::{Combo, Hotkey, State};
