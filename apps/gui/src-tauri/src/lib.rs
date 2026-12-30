mod automation;
mod background;
mod blocking;
mod care_state;
mod commands;
mod file_finds;
mod fresh_installs;
mod open_programs;
mod programs;
mod scanning;
mod state;
mod texts;
mod tools;
mod tray;
mod undo;
mod window;

use tauri::Manager;
use tracing_subscriber::EnvFilter;
use tracing_subscriber::prelude::*;

/// Threads for everything that waits. What computes or blocks has its own.
const MAX_THREADS: usize = 4;

pub fn run() {
    let dirs = directories::ProjectDirs::from("dev", "SenseiIssei", "Odysync");
    let file_writer = dirs.and_then(|d| {
        let log = d.data_dir().join("logs").join("odysync.log");
        let mut as_log = std::fs::OpenOptions::new();
        as_log.append(true).create(true);
        odysync_core::files::open(&log, &mut as_log)
            .inspect_err(|e| eprintln!("nothing is logged: {e}"))
            .ok()
    });

    let file_layer = file_writer.map(|w| {
        tracing_subscriber::fmt::layer()
            .with_writer(std::sync::Mutex::new(w))
            .with_ansi(false)
    });

    let console_layer = tracing_subscriber::fmt::layer().with_writer(std::io::stderr);

    tracing_subscriber::registry()
        .with(EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info")))
        .with(console_layer)
        .with(file_layer)
        .init();

    // Nearly all of the work is waiting, for other programs and the network.
    // One thread for every processor would only cost memory.
    let threads = std::thread::available_parallelism().map_or(1, |n| n.get().min(MAX_THREADS));
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(threads)
        .enable_all()
        .build()
        .expect("error while starting the runtime");
    tauri::async_runtime::set(runtime.handle().clone());

    tauri::Builder::default()
        .manage(state::AppState::new())
        .manage(file_finds::FileFinds::default())
        .manage(programs::Removed::default())
        .manage(open_programs::OpenPrograms::default())
        .manage(blocking::Blocking::default())
        .setup(|app| {
            // Launched by the Windows "Run" key with --minimized: stay in the
            // tray instead of stealing focus during login, without a window.
            // Otherwise the window comes first: everything below would only
            // take processor time away from it.
            if std::env::args().any(|a| a == "--minimized") {
                tracing::info!("started in the tray");
            } else {
                window::build(app.handle(), None)?;
            }
            care_state::start(app.handle());
            tray::setup(app.handle())?;
            background::start(app.handle().clone());
            automation::move_old_tasks();
            Ok(())
        })
        .on_window_event(|window, event| {
            if let tauri::WindowEvent::CloseRequested { api, .. } = event
                && window::keep_on_close(window.app_handle())
            {
                api.prevent_close();
            }
        })
        .invoke_handler(tauri::generate_handler![
            commands::scan,
            commands::cancel_scan,
            commands::apply,
            commands::cancel_apply,
            commands::list_backends,
            commands::refresh_backends,
            commands::get_config,
            commands::save_config,
            commands::set_language,
            commands::hold,
            commands::unhold,
            commands::run_maintenance,
            commands::list_maintenance,
            commands::create_schedule,
            commands::remove_schedule,
            commands::check_schedule,
            automation::automation_status,
            automation::automation_set,
            automation::automation_pause,
            automation::automation_reports,
            automation::automation_run_now,
            commands::create_diagnostics,
            commands::get_system_info,
            commands::report_frontend_error,
            commands::get_update_history,
            commands::clear_update_history,
            commands::get_hardware_info,
            commands::list_installed_packages,
            commands::get_logs,
            commands::open_log_folder,
            commands::list_profiles,
            commands::create_profile,
            commands::delete_profile,
            commands::get_offline_cache_status,
            commands::list_offline_cache,
            commands::prune_offline_cache,
            commands::clear_offline_manifest,
            commands::remove_offline_entry,
            commands::download_offline_installer,
            commands::verify_offline_cache,
            commands::quit_app,
            commands::restart_as_admin,
            commands::security_scan,
            commands::get_defender_status,
            commands::defender_quick_scan,
            commands::defender_full_scan,
            commands::update_defender_signatures,
            commands::apply_remediation,
            commands::get_autostart,
            commands::enable_autostart,
            commands::disable_autostart,
            commands::list_startup_programs,
            commands::toggle_startup_program,
            commands::list_changes,
            commands::undo_change,
            commands::list_backups,
            commands::create_backup,
            commands::restore_backup,
            commands::is_system_protection_enabled,
            tools::cleanup_scan,
            tools::cleanup_run,
            file_finds::large_files,
            file_finds::duplicate_files,
            file_finds::old_installers,
            file_finds::full_drives,
            file_finds::stop_files,
            file_finds::trash_files,
            file_finds::find_orphans,
            file_finds::remove_orphans,
            file_finds::folder_places,
            file_finds::folder_sizes,
            file_finds::stop_folder_sizes,
            tools::background_items,
            programs::installed_details,
            programs::uninstall_program,
            programs::find_leftovers,
            programs::trash_leftovers,
            programs::windows_apps,
            programs::remove_windows_app,
            tools::reveal_path,
            tools::open_paypal,
            tools::open_kofi,
            tools::components_status,
            tools::component_install,
            tools::device_problems,
            tools::device_health,
            tools::hardware,
            tools::open_hardware_page,
            tools::privacy_switches,
            tools::set_privacy_switch,
            tools::open_privacy_settings,
            fresh_installs::installable_programs,
            fresh_installs::plan_installs,
            fresh_installs::install_programs,
            fresh_installs::export_program_list,
            fresh_installs::read_program_list,
            fresh_installs::open_program_page,
            commands::optional_drivers,
            commands::install_optional_driver,
            tools::driver_backups,
            tools::driver_backup_create,
            tools::driver_backup_restore,
            tools::driver_backup_remove_newer,
            tools::driver_backup_prune,
            tools::disk_optimization_plan,
            tools::disk_optimization_run,
            tools::disk_optimization_schedule,
            tools::boot_times,
            blocking::blocking_pick,
            blocking::blocking_find,
            blocking::blocking_close,
            blocking::blocking_cancel,
            open_programs::open_program,
            open_programs::close_and_update,
            open_programs::wait_and_update,
            open_programs::waiting_updates,
            open_programs::stop_waiting,
            undo::undo_outlook,
            undo::kept_versions,
            undo::undo_update,
            undo::forget_kept_version,
        ])
        .build(tauri::generate_context!())
        .expect("error while starting Odysync GUI")
        .run(|app, event| match event {
            // The last window was closed. The tray icon keeps the app alive;
            // only `exit`, which gives a code, ends it.
            tauri::RunEvent::ExitRequested {
                code: None, api, ..
            } => {
                api.prevent_exit();
                window::rest(app);
            }
            #[cfg(target_os = "macos")]
            tauri::RunEvent::Reopen { .. } => {
                window::show(app, None);
            }
            _ => {
                let _ = app;
            }
        });
}
