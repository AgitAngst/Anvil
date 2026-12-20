//! Ресурсы ПК: место на дисках, размер сборок (`target`), SMART дисков.
//! Только читает; удаление сборок — дело оболочек (`cargo clean`).
//! Раньше жили в egui-оболочке (`crates/anvil/src/resources.rs`), переехали
//! сюда, чтобы GPUI-экран «Ресурсы и бюджет» читал тот же снимок.

use std::path::{Path, PathBuf};

use anvil_platform::storage::disk_space;

#[derive(Debug, Clone, PartialEq)]
pub struct Disk {
    pub letter: char,
    pub total: u64,
    pub free: u64,
}

impl Disk {
    /// Доля занятого места, 0..1 (свободного больше полного не бывает —
    /// но от кривых данных платформы страхуемся насыщающим вычитанием).
    pub fn used_fraction(&self) -> f32 {
        let used = self.total.saturating_sub(self.free);
        used as f32 / self.total.max(1) as f32
    }
}

/// Что Windows знает о физическом диске. Пороги не заданы — только показ.
#[derive(Debug, Clone, PartialEq)]
pub struct Smart {
    pub name: String,
    pub media: String,
    pub health: String,
    pub size: Option<u64>,
    /// Износ, процентов.
    pub wear: Option<u32>,
    /// Температура, °C.
    pub temp: Option<u32>,
    /// Часов работы.
    pub hours: Option<u64>,
    /// Ошибки чтения за всё время.
    pub errors: Option<u64>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Build {
    /// Папка проекта.
    pub project: PathBuf,
    pub target: PathBuf,
    pub bytes: u64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Snapshot {
    pub disks: Vec<Disk>,
    pub smart: Result<Vec<Smart>, String>,
    /// По убыванию размера.
    pub builds: Vec<Build>,
    /// Когда прочитали (секунды UNIX).
    pub read: i64,
}

/// Что прочитать: буквы дисков и пары «проект → папка сборки».
#[derive(Debug, Clone, Default)]
pub struct Input {
    pub letters: Vec<char>,
    pub builds: Vec<(PathBuf, PathBuf)>,
    /// SMART не читать (PowerShell не запускать): просмотр `--config`
    /// должен обходиться без побочных действий; снимок честно показывает
    /// «Windows не отдала сведения о дисках».
    pub skip_smart: bool,
}

pub fn read(input: &Input) -> Snapshot {
    let mut disks: Vec<Disk> = input
        .letters
        .iter()
        .filter_map(|l| disk_space(*l).map(|(total, free)| Disk { letter: l.to_ascii_uppercase(), total, free }))
        .collect();
    disks.sort_by_key(|d| d.letter);
    disks.dedup_by_key(|d| d.letter);
    let mut builds: Vec<Build> = input
        .builds
        .iter()
        .map(|(project, target)| Build { project: project.clone(), target: target.clone(), bytes: dir_size(target) })
        .collect();
    builds.sort_by_key(|b| std::cmp::Reverse(b.bytes));
    let smart = if input.skip_smart { Err("skipped".to_owned()) } else { read_smart() };
    Snapshot { disks, smart, builds, read: crate::i18n::now() }
}

/// Буква диска пути (`E:\…` → `E`).
pub fn drive_letter(path: &Path) -> Option<char> {
    let text = path.to_string_lossy();
    let mut chars = text.chars();
    match (chars.next(), chars.next()) {
        (Some(letter), Some(':')) if letter.is_ascii_alphabetic() => Some(letter.to_ascii_uppercase()),
        _ => None,
    }
}

/// Размер папки со всем внутри; ссылки не разворачиваются.
pub fn dir_size(root: &Path) -> u64 {
    let mut total = 0u64;
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else { continue };
        for entry in entries.flatten() {
            let Ok(kind) = entry.file_type() else { continue };
            if kind.is_symlink() {
                continue;
            }
            if kind.is_dir() {
                stack.push(entry.path());
            } else if let Ok(meta) = entry.metadata() {
                total += meta.len();
            }
        }
    }
    total
}

/// `12,3 ГБ`, `640 МБ` — как в egui-экране ресурсов.
pub fn bytes_text(bytes: u64) -> String {
    const GB: f64 = 1024.0 * 1024.0 * 1024.0;
    const MB: f64 = 1024.0 * 1024.0;
    let b = bytes as f64;
    if b >= GB {
        format!("{:.1} {}", b / GB, crate::i18n::t("ГБ"))
    } else {
        format!("{:.0} {}", b / MB, crate::i18n::t("МБ"))
    }
}

fn read_smart() -> Result<Vec<Smart>, String> {
    parse_smart(&anvil_platform::storage::smart_json()?)
}

/// Ответ `ConvertTo-Json`: один объект или массив; пустое — «нет данных».
pub fn parse_smart(json: &str) -> Result<Vec<Smart>, String> {
    let text = json.trim().trim_start_matches('\u{feff}');
    if text.is_empty() {
        return Err("no data".to_owned());
    }
    let value: serde_json::Value = serde_json::from_str(text).map_err(|e| e.to_string())?;
    let items = match value {
        serde_json::Value::Array(items) => items,
        other => vec![other],
    };
    let text_of = |v: &serde_json::Value, key: &str| v.get(key).and_then(|x| x.as_str()).unwrap_or_default().to_owned();
    let number = |v: &serde_json::Value, key: &str| v.get(key).and_then(|x| x.as_f64()).map(|n| n.max(0.0) as u64);
    Ok(items
        .iter()
        .map(|v| Smart {
            name: text_of(v, "Name"),
            media: text_of(v, "Media"),
            health: text_of(v, "Health"),
            size: number(v, "Size"),
            wear: number(v, "Wear").map(|n| n as u32),
            temp: number(v, "Temp").map(|n| n as u32),
            hours: number(v, "Hours"),
            errors: number(v, "Errors"),
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn drive_letters() {
        assert_eq!(drive_letter(Path::new(r"e:\dev\target")), Some('E'));
        assert_eq!(drive_letter(Path::new("/home/x")), None);
    }

    #[test]
    fn smart_one_object_and_array() {
        let one = r#"{"Name":"Disk A","Media":"SSD","Health":"Healthy","Size":1000204886016,"Wear":3,"Temp":41,"Hours":1200,"Errors":0}"#;
        let list = parse_smart(one).unwrap();
        assert_eq!(list.len(), 1);
        assert_eq!(
            (list[0].name.as_str(), list[0].wear, list[0].temp, list[0].hours),
            ("Disk A", Some(3), Some(41), Some(1200))
        );
        let two = r#"[{"Name":"A","Media":"HDD","Health":"Healthy","Size":2,"Wear":null,"Temp":null,"Hours":null,"Errors":null},{"Name":"B"}]"#;
        let list = parse_smart(two).unwrap();
        assert_eq!(list.len(), 2);
        assert_eq!((list[0].wear, list[0].temp, list[1].media.as_str()), (None, None, ""));
        assert!(parse_smart("  ").is_err());
        assert!(parse_smart("не json").is_err());
    }

    #[test]
    fn sizes_of_folders() {
        let dir = std::env::temp_dir().join(format!("anvil-res-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("a").join("b")).unwrap();
        std::fs::write(dir.join("one.bin"), vec![0u8; 1000]).unwrap();
        std::fs::write(dir.join("a").join("b").join("two.bin"), vec![0u8; 234]).unwrap();
        assert_eq!(dir_size(&dir), 1234);
        assert_eq!(dir_size(&dir.join("missing")), 0);
        let snapshot =
            read(&Input { letters: vec![], builds: vec![(PathBuf::from("p"), dir.clone())], skip_smart: true });
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(snapshot.builds[0].bytes, 1234);
    }

    #[test]
    fn used_fraction_is_saturated() {
        assert_eq!(Disk { letter: 'C', total: 100, free: 25 }.used_fraction(), 0.75);
        assert_eq!(Disk { letter: 'C', total: 100, free: 150 }.used_fraction(), 0.0);
        assert_eq!(Disk { letter: 'C', total: 0, free: 0 }.used_fraction(), 0.0);
    }

    #[test]
    fn bytes_text_scales_at_a_gigabyte() {
        const MB: u64 = 1024 * 1024;
        assert!(bytes_text(3 * MB).starts_with("3 "), "{}", bytes_text(3 * MB));
        assert!(bytes_text(1536 * MB).starts_with("1.5 "), "{}", bytes_text(1536 * MB));
    }

    #[cfg(windows)]
    #[test]
    fn the_system_drive_has_space() {
        let letter = std::env::var("SystemDrive").ok().and_then(|d| d.chars().next()).unwrap_or('C');
        let (total, free) = disk_space(letter).expect("system drive");
        assert!(total > 0 && free <= total);
        assert!(disk_space('#').is_none());
    }
}
