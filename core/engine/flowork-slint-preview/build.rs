fn main() {
    for path in [
        "ui/app.slint",
        "ui/theme.slint",
        "ui/icons.slint",
        "ui/top_panel.slint",
        "ui/launcher.slint",
        "ui/file_browser.slint",
        "ui/context_menu.slint",
        "ui/agent_dock.slint",
        "ui/agent_chat.slint",
        "assets/wallpaper-2560x1440.png",
        "assets/wallpaper-2560x1440.svg",
    ] {
        println!("cargo:rerun-if-changed={path}");
    }

    let debug_info = std::env::var("PROFILE").is_ok_and(|profile| profile != "release");
    let config = slint_build::CompilerConfiguration::new().with_debug_info(debug_info);
    slint_build::compile_with_config("ui/app.slint", config).expect("failed to compile Slint UI");
}
