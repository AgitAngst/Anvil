/// Всего и свободно байт на диске.
#[cfg(windows)]
pub fn disk_space(letter: char) -> Option<(u64, u64)> {
    use windows_sys::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;
    let root: Vec<u16> = format!("{}:\\", letter.to_ascii_uppercase()).encode_utf16().chain(Some(0)).collect();
    let (mut available, mut total, mut free) = (0u64, 0u64, 0u64);
    // SAFETY: `root` — строка с нулём на конце, три указателя — на живые локальные переменные.
    let ok = unsafe { GetDiskFreeSpaceExW(root.as_ptr(), &mut available, &mut total, &mut free) };
    (ok != 0 && total > 0).then_some((total, available))
}

#[cfg(not(windows))]
pub use unsupported::{disk_space, smart_json};

#[cfg(windows)]
pub fn smart_json() -> Result<String, String> {
    let script = "[Console]::OutputEncoding=[Text.Encoding]::UTF8; $ErrorActionPreference='SilentlyContinue'; \
        Get-PhysicalDisk | ForEach-Object { $c = $_ | Get-StorageReliabilityCounter; \
        [pscustomobject]@{ Name=$_.FriendlyName; Media=[string]$_.MediaType; Health=[string]$_.HealthStatus; Size=$_.Size; \
        Wear=$c.Wear; Temp=$c.Temperature; Hours=$c.PowerOnHours; Errors=$c.ReadErrorsTotal } } | ConvertTo-Json -Compress";
    use std::os::windows::process::CommandExt;
    let out = std::process::Command::new("powershell")
        .creation_flags(0x0800_0000)
        .args(["-NoProfile", "-NonInteractive", "-Command", script])
        .output()
        .map_err(|e| e.to_string())?;
    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr).trim().to_owned());
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

#[cfg(any(not(windows), test))]
mod unsupported {
    pub fn disk_space(_: char) -> Option<(u64, u64)> {
        None
    }

    pub fn smart_json() -> Result<String, String> {
        Err("SMART is read on Windows only".to_owned())
    }

    #[test]
    fn missing_storage_is_not_an_empty_disk() {
        assert_eq!(disk_space('E'), None);
        assert!(smart_json().is_err());
    }
}
