fn main() {
    // Lista explícita: al declarar comandos, Tauri deja de permitirlos
    // todos en local y solo salen los que una capability nombra. La barra
    // (`main`) recibe estos; las pestañas remotas no, salvo `grid_wheel`.
    tauri_build::try_build(tauri_build::Attributes::new().app_manifest(
        tauri_build::AppManifest::new().commands(&[
            "open_tabs",
            "close_tab",
            "refresh_tab",
            "clear_tab_data",
            "set_tab_zoom",
            "close_all",
            "tab_count",
            "set_focus",
            "set_preset",
            "set_scale",
            "set_scroll",
            "set_control_bar_height",
            "get_layout",
            "create_group",
            "rename_group",
            "delete_group",
            "set_active_group",
            "assign_group",
            "rename_tab",
            "split_groups",
            "grid_wheel",
        ]),
    ))
    .expect("failed to run tauri build script");
}
