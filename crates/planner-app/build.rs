//! Gives `planner.exe` its icon.

fn main() {
    println!("cargo::rerun-if-changed=../../assets/icons/icon.ico");
    #[cfg(windows)]
    winresource::WindowsResource::new()
        .set_icon("../../assets/icons/icon.ico")
        .compile()
        .expect("the icon is embedded");
}
