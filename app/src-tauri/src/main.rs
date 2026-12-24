#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod commands;
#[cfg(feature = "demo-server")]
mod demo;
mod drag;
mod session;
mod terminal;
mod updates;

use butterfile_core::{Transfers, Vault};
use session::App;
use tauri::{Emitter, Manager};

fn main() {
    tauri::Builder::default()
        .plugin(tauri_plugin_updater::Builder::new().build())
        .setup(|app| {
            let handle = app.handle().clone();
            let transfers = Transfers::new(move |transfer| {
                let _ = handle.emit("transfer", transfer);
            });
            #[cfg(feature = "demo-server")]
            let (store, vault) = {
                let vault = Vault::memory();
                let (store, server) = tauri::async_runtime::block_on(demo::start(&vault))?;
                // Must stay alive for the whole process.
                app.manage(server);
                (Ok(store), vault)
            };
            #[cfg(not(feature = "demo-server"))]
            let (store, vault): (Result<butterfile_core::Store, _>, _) = (
                butterfile_core::Store::open(app.path().app_config_dir()?.join("settings.json")).map_err(|e| e.to_string()),
                Vault::System,
            );
            app.manage(App::new(store, vault, transfers));
            app.manage(updates::Updates::default());
            updates::start(app.handle());
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::load_settings,
            commands::save_server,
            commands::delete_server,
            commands::move_server,
            commands::delete_group,
            commands::set_group_open,
            commands::connect,
            commands::disconnect,
            commands::answer_host_key,
            commands::trust_changed_key,
            commands::list,
            commands::list_computer,
            commands::places,
            commands::move_entries,
            commands::create_folder,
            commands::rename_entry,
            commands::remove_entries,
            commands::stop_removal,
            commands::upload,
            commands::download,
            commands::steer_transfer,
            commands::retry_transfer,
            drag::start_drag,
            terminal::open_terminal,
            terminal::write_terminal,
            terminal::resize_terminal,
            terminal::ack_terminal,
            terminal::close_terminal,
            updates::update_state,
            updates::set_automatic_updates,
            updates::check_for_updates,
            updates::restart_to_update,
        ])
        .build(tauri::generate_context!())
        .expect("could not start the app")
        .run(|app, event| {
            if let tauri::RunEvent::Exit = event {
                updates::install_on_exit(app);
            }
        });
}
