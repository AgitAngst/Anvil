pub(super) fn in_foreground() -> Option<bool> {
    None
}

pub(super) fn enabled(_: &str, _: &str) -> Option<bool> {
    None
}

pub(super) fn set(_: &str, _: &str, _: bool) -> Result<(), String> {
    Err("autostart is Windows only".to_owned())
}

#[cfg(test)]
#[test]
fn unsupported_is_not_disabled_or_successful() {
    assert_eq!(in_foreground(), None);
    assert_eq!(enabled("Example", "--tray"), None);
    for on in [false, true] {
        assert!(set("Example", "--tray", on).is_err());
    }
}
