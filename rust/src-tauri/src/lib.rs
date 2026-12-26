#![recursion_limit = "256"]
#![allow(dead_code)]
#![allow(clippy::module_inception)]

use tauri::Manager;

mod cache;
mod commands;
mod engine;
pub mod media_engine;
pub mod operations;
mod models;
pub mod paths;
mod persistent_cache;
mod plugin_system;
mod process_output;
mod process_pause;
pub mod settings;
pub mod system_specs;
pub mod validation;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_shell::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_fs::init())
        .plugin(tauri_plugin_os::init())
        .setup(|app| {
            #[cfg(desktop)]
            {
                app.handle().plugin(tauri_plugin_updater::Builder::new().build())?;
                app.handle().plugin(tauri_plugin_process::init())?;
            }
            Ok(())
        })
        .on_window_event(|window, event| {
            if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                api.prevent_close();
                log::info!("Window close requested — cancelling all operations");
                if let Some(ops) = window.try_state::<operations::Operations>() {
                    ops.cancel_all();
                    log::info!("All operation flags set to cancelled");
                }
                let closing_window = window.clone();
                tauri::async_runtime::spawn(async move {
                    persistent_cache::PersistentCache::global().flush().await;
                    log::info!("Cache flushed");
                    let _ = closing_window.destroy();
                });
            }
        })
        .manage(operations::Operations::from_limits(&system_specs::compute_concurrency()))
        .manage(cache::AppCache::default())
        .manage(persistent_cache::PersistentCache::global().clone())
        .invoke_handler(tauri::generate_handler![
            commands::updater::get_update_distribution,
            operations::set_queue_paused,
            commands::detect::detect_file,
            commands::detect::detect_url,
            commands::detect::detect_gpu,
            commands::media::start_convert,
            commands::media::start_download,
            commands::media::start_transcoder,
            commands::media::start_upscale,
            commands::media::start_enhance,
            engine::cancel_operation,
            engine::cancel_operation_by_id,
            commands::config::get_settings,
            commands::config::save_settings,
            commands::config::reset_settings,
            commands::config::get_default_download_dir,
            commands::config::get_default_output_dir,
            cache::get_cache_stats,
            cache::clear_cache,
            commands::media::get_concurrency,
            system_specs::check_upscale,
            persistent_cache::get_persistent_cache_stats,
            persistent_cache::clear_persistent_cache,
            plugin_system::plugin_list,
            plugin_system::plugin_load,
            plugin_system::plugin_unload,
            plugin_system::plugin_process,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
