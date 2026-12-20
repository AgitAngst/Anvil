pub(super) fn in_foreground() -> Option<bool> {
    None
}

pub(super) fn system_is_russian() -> bool {
    // Переносимый путь без ОС: первый непустой из LC_ALL / LC_MESSAGES / LANG.
    let vars = ["LC_ALL", "LC_MESSAGES", "LANG"].iter().map(|v| std::env::var(v).ok()).collect::<Vec<_>>();
    super::choose_russian(vars.iter().map(Option::as_deref))
}

pub(super) fn local_components(timestamp: i64) -> super::LocalComponents {
    // Без ОС местного времени нет: UTC тем же гражданским алгоритмом, что раньше жил в ядре.
    super::utc_components(timestamp)
}

pub(super) fn apply_child_options(_: &mut std::process::Command, _: super::ChildOptions) {
    // Флагов создания процесса вне Windows std не даёт; команда остаётся как была.
}

pub(super) fn enabled(_: &str, _: &str) -> Option<bool> {
    None
}

pub(super) fn set(_: &str, _: &str, _: bool) -> Result<(), String> {
    Err("autostart is Windows only".to_owned())
}

#[test]
fn portable_fallbacks_fixed() {
    // Запасной путь времени — UTC на фиксированных моментах; настройка процесса — без побочных эффектов.
    assert_eq!(local_components(0), super::utc_components(0));
    assert_eq!(local_components(1_700_000_000), super::utc_components(1_700_000_000));
    let mut cmd = std::process::Command::new("true");
    apply_child_options(&mut cmd, super::ChildOptions::hidden());
    apply_child_options(&mut cmd, super::ChildOptions::default());
    // Язык читается из среды без ОС: значение зависит от машины, проверяем только что не падаем.
    let _ = system_is_russian();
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
