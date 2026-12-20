//! Свой токен GitHub в GPUI-настройках (задача 10.8 OpenSpec `migrate-anvil-desktop`):
//! ручной ввод, сохранение и удаление — тем же путём, что egui-настройки
//! (`crates/anvil/src/github.rs`): запись «свой токен» в хранилище учётных
//! данных ОС, служба `anvil`, пользователь `github`. Читает её то же ядро
//! (`anvil_core::github::find_token`), поэтому потребители GPUI (Кузница,
//! список аккаунта, выпуски) после сохранения берут новый токен при следующем
//! запросе без перезапуска. В конфиг, ошибки и журналы значение не попадает:
//! системная ошибка может содержать переданные аргументы, поэтому заменяем её.

/// Служба записи своего токена — та же, что у egui и ядра: одна запись на все
/// оболочки, иначе сохранённый в GPUI токен не увидел бы никто другой.
const KEYRING_SERVICE: &str = "anvil";
/// Пользователь (имя записи) своего токена — как у egui и ядра.
const KEYRING_USER: &str = "github";

/// Хранилище своего токена: запись (`Some`) или забывание (`None`, как пустой
/// токен у egui), плюс только сам факт наличия — значение наружу не отдаём.
/// Подменяется в тестах, настоящего хранилища тесты не трогают.
pub(super) trait TokenStore {
    fn write(&self, token: Option<&str>) -> Result<(), String>;
    fn own_present(&self) -> bool;
}

/// Настоящее хранилище учётных данных ОС (на Windows — Credential Manager).
pub(super) struct SystemTokenStore;

impl TokenStore for SystemTokenStore {
    fn write(&self, token: Option<&str>) -> Result<(), String> {
        anvil_platform::credentials::write(KEYRING_SERVICE, KEYRING_USER, token)
    }

    fn own_present(&self) -> bool {
        // Значение нужно только на месте: наружу — лишь «есть или нет».
        anvil_platform::credentials::read(KEYRING_SERVICE, KEYRING_USER)
            .map(|value| value.is_some_and(|text| !text.trim().is_empty()))
            .unwrap_or(false)
    }
}

/// Сохранить введённый токен (обрезанный, как в egui). Без права менять
/// настройки (`can_edit` ложен: демо или файл недоступен) хранилище не
/// трогаем вовсе; пустой ввод — отказ, а не молчаливое удаление: удаление —
/// отдельное действие ([`delete_token`]).
pub(super) fn save_token(store: &dyn TokenStore, can_edit: bool, raw: &str) -> Result<(), String> {
    if !can_edit {
        return Err("settings are read-only".into());
    }
    let token = raw.trim();
    if token.is_empty() {
        return Err("token is empty".into());
    }
    store.write(Some(token)).map_err(|_| "credential write failed".to_owned())
}

/// Забыть свой токен. Без права менять настройки хранилище не трогаем.
pub(super) fn delete_token(store: &dyn TokenStore, can_edit: bool) -> Result<(), String> {
    if !can_edit {
        return Err("settings are read-only".into());
    }
    store.write(None).map_err(|_| "credential removal failed".to_owned())
}

/// Есть ли свой токен в хранилище (значение при этом наружу не выходит).
pub(super) fn own_present(store: &dyn TokenStore, can_edit: bool) -> bool {
    can_edit && store.own_present()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::{Cell, RefCell};

    /// Подмена хранилища в памяти: настоящее ОС-хранилище тесты не трогают.
    struct Stub {
        stored: RefCell<Option<String>>,
        calls: Cell<usize>,
        fail: Cell<bool>,
    }

    impl Stub {
        fn new(stored: Option<&str>) -> Self {
            Self { stored: RefCell::new(stored.map(str::to_owned)), calls: Cell::new(0), fail: Cell::new(false) }
        }
        fn value(&self) -> Option<String> {
            self.stored.borrow().clone()
        }
    }

    impl TokenStore for Stub {
        fn write(&self, token: Option<&str>) -> Result<(), String> {
            self.calls.set(self.calls.get() + 1);
            if self.fail.get() {
                return Err(format!("rejected {token:?}"));
            }
            *self.stored.borrow_mut() = token.map(str::to_owned);
            Ok(())
        }

        fn own_present(&self) -> bool {
            self.stored.borrow().as_deref().is_some_and(|text| !text.trim().is_empty())
        }
    }

    #[test]
    fn save_writes_the_trimmed_token() {
        let store = Stub::new(None);
        save_token(&store, true, "  ghp_example  ").expect("saved");
        assert_eq!(store.value().as_deref(), Some("ghp_example"), "token stored trimmed");
        assert!(own_present(&store, true), "own token is present after saving");
    }

    #[test]
    fn delete_forgets_the_token() {
        let store = Stub::new(Some("ghp_example"));
        assert!(own_present(&store, true));
        delete_token(&store, true).expect("deleted");
        assert_eq!(store.value(), None);
        assert!(!own_present(&store, true));
    }

    #[test]
    fn without_permission_nothing_is_written_or_deleted() {
        let store = Stub::new(Some("ghp_old"));
        let secret = "ghp_new_secret";
        assert!(!own_present(&store, false));
        let save_err = save_token(&store, false, secret).expect_err("refused without can_edit");
        let delete_err = delete_token(&store, false).expect_err("refused without can_edit");
        assert_eq!(store.value().as_deref(), Some("ghp_old"), "stored token untouched");
        assert_eq!(store.calls.get(), 0, "the store is not called at all");
        assert!(!save_err.contains(secret) && !delete_err.contains(secret), "no secret in the refusal");
    }

    #[test]
    fn an_empty_input_is_refused_not_a_delete() {
        let store = Stub::new(Some("ghp_old"));
        assert!(save_token(&store, true, "   ").is_err());
        assert_eq!(store.value().as_deref(), Some("ghp_old"), "old token kept");
        assert_eq!(store.calls.get(), 0);
    }

    #[test]
    fn a_store_failure_propagates_without_the_secret() {
        let store = Stub::new(None);
        store.fail.set(true);
        let secret = "ghp_failing_secret";
        let err = save_token(&store, true, secret).expect_err("store refuses");
        assert_eq!(err, "credential write failed");
        assert!(!err.contains(secret), "the secret must not leak into the reason");
        assert_eq!(store.value(), None);
    }
}
