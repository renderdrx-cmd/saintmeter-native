// the build line in the settings: the short commit this binary was built from.
// no dependency, git is already here when someone builds.
// on windows the same script puts the gear icon and the version block into the
// exe itself, so explorer, the start menu and the taskbar show them.

fn main() {
    println!("cargo:rerun-if-changed=.git/HEAD");
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=assets/saintmeter.ico");
    let hash = std::process::Command::new("git")
        .args(["rev-parse", "--short=7", "HEAD"])
        .output()
        .ok()
        .filter(|out| out.status.success())
        .and_then(|out| String::from_utf8(out.stdout).ok())
        .map(|text| text.trim().to_string())
        .filter(|text| !text.is_empty())
        .unwrap_or_else(|| "unknown".to_string());
    println!("cargo:rustc-env=SAINTMETER_BUILD={hash}");
    #[cfg(windows)]
    windows_resources();
}

/// the icon and the version block inside the exe.
#[cfg(windows)]
fn windows_resources() {
    let mut res = winresource::WindowsResource::new();
    res.set_icon("assets/saintmeter.ico");
    res.set("ProductName", "saintMeter");
    res.set("FileDescription", "saintMeter loudness meter");
    res.set("OriginalFilename", "saintmeter.exe");
    if let Err(error) = res.compile() {
        // a machine without the resource tool still builds an app, only a plain
        // one: the window works, the icon is missing.
        println!("cargo:warning=icon and version not embedded: {error}");
    }
}
