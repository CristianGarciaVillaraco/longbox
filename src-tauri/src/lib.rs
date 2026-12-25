mod adapters;
mod commands;
mod domain;
mod ports;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    // Expone CDP en WebView2 solo en debug/Windows, para que los tests e2e
    // de Playwright puedan conectarse con chromium.connectOverCDP. No se
    // activa en builds de release.
    #[cfg(all(debug_assertions, target_os = "windows"))]
    unsafe {
        std::env::set_var(
            "WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS",
            "--remote-debugging-port=9222",
        );
    }

    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .setup(|app| {
            if cfg!(debug_assertions) {
                app.handle().plugin(
                    tauri_plugin_log::Builder::default()
                        .level(log::LevelFilter::Info)
                        .build(),
                )?;
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::scan_library,
            commands::save_library,
            commands::load_library,
            commands::get_title,
            commands::delete_title,
            commands::list_pages,
            commands::read_page,
            commands::save_progress,
            commands::load_progress,
            commands::load_roots,
            commands::add_root,
            commands::remove_root,
            commands::set_series_cover,
            commands::get_setting,
            commands::set_setting,
            commands::save_screenshot,
            commands::cache_cover_from_path,
            commands::cache_cover_from_bytes,
            commands::scan_image_folder,
            commands::build_pdfs_from_images,
            commands::import_dropped_paths
        ])
        .run(tauri::generate_context!())
        .expect("error while building tauri application");
}
