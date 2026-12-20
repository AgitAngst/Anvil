fn main() {
    // У приложения своя версия; версия workspace относится к набору GPUI.
    let manifest = "../../../anvil/Cargo.toml";
    println!("cargo:rerun-if-changed={manifest}");
    let text = std::fs::read_to_string(manifest).expect("read Anvil manifest");
    let version = text
        .lines()
        .skip_while(|line| line.trim() != "[package]")
        .skip(1)
        .take_while(|line| !line.trim_start().starts_with('['))
        .filter_map(|line| line.split_once('='))
        .find(|(key, _)| key.trim() == "version")
        .and_then(|(_, value)| value.split('"').nth(1))
        .expect("missing Anvil package version");
    println!("cargo:rustc-env=ANVIL_APP_VERSION={version}");
}
