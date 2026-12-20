//! Хранилище учётных данных. Выбор источника и имени записи остаётся за приложением.

#[cfg(windows)]
pub fn read(service: &str, user: &str) -> Result<Option<String>, String> {
    let entry = keyring::Entry::new(service, user).map_err(|e| e.to_string())?;
    match entry.get_password() {
        Ok(value) => Ok(Some(value)),
        Err(keyring::Error::NoEntry) => Ok(None),
        Err(e) => Err(e.to_string()),
    }
}

#[cfg(windows)]
pub fn write(service: &str, user: &str, value: Option<&str>) -> Result<(), String> {
    let entry = keyring::Entry::new(service, user).map_err(|e| e.to_string())?;
    match value {
        Some(text) => entry.set_password(text).map_err(|e| e.to_string()),
        None => match entry.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(e) => Err(e.to_string()),
        },
    }
}

#[cfg(not(windows))]
pub use unsupported::{read, write};

#[cfg(any(not(windows), test))]
mod unsupported {
    pub fn read(_: &str, _: &str) -> Result<Option<String>, String> {
        Err("own token storage is available on Windows only".into())
    }

    pub fn write(_: &str, _: &str, _: Option<&str>) -> Result<(), String> {
        Err("own token storage is available on Windows only".into())
    }

    #[test]
    fn unsupported_store_never_acknowledges_a_write() {
        assert!(read("example", "user").is_err());
        assert!(write("example", "user", Some("example")).is_err());
        assert!(write("example", "user", None).is_err());
    }
}
