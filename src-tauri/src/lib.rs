mod adapters;
mod commands;
mod domain;
mod ports;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    // Trazas incondicionales (no dependen de tauri_plugin_log ni de
    // debug_assertions) para poder ver en CI por dónde se queda parado un
    // arranque que nunca llega a exponer CDP — sin esto, un fallo
    // silencioso ahí no deja ningún rastro en el log del runner.
    eprintln!("[longbox] run() arrancando");

    // Expone CDP en WebView2 solo en debug/Windows, para que los tests e2e
    // de Playwright puedan conectarse con chromium.connectOverCDP. No se
    // activa en builds de release.
    #[cfg(all(debug_assertions, target_os = "windows"))]
    {
        unsafe {
            std::env::set_var(
                "WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS",
                // --disable-gpu: en una VM de CI sin GPU real, el proceso
                // de render de WebView2 se queda colgado inicializando
                // compositing por GPU — nunca llega a abrir el puerto de
                // depuración remota ni a dar ningún error, simplemente no
                // avanza. No afecta a una máquina de desarrollo normal.
                "--remote-debugging-port=9222 --disable-gpu",
            );
        }
        eprintln!("[longbox] CDP habilitado (debug + windows)");
    }
    #[cfg(not(all(debug_assertions, target_os = "windows")))]
    eprintln!("[longbox] CDP NO habilitado (no es debug+windows)");

    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .setup(|app| {
            eprintln!("[longbox] dentro de .setup()");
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
            commands::remap_library_root,
            commands::export_library,
            commands::import_library,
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
        .build(tauri::generate_context!())
        .inspect(|_| eprintln!("[longbox] build() ok, entrando al bucle de eventos"))
        .expect("error while building tauri application")
        .run(|_, _| {});
}
