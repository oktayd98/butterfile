#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod commands;
#[cfg(feature = "demo-server")]
mod demo;
mod drag;
mod files;
mod session;
mod terminal;
mod theme;
mod updates;

use butterfile_core::{Transfers, Vault};
use session::App;
use tauri::{Emitter, Manager};

/// The app is in English, and so are the windows that Windows shows for it, if it has the texts.
#[cfg(windows)]
fn speak_english() {
    use windows::Win32::Globalization::{MUI_LANGUAGE_NAME, SetProcessPreferredUILanguages};
    // A list of names, each of which ends with a zero.
    let _ = unsafe { SetProcessPreferredUILanguages(MUI_LANGUAGE_NAME, windows::core::w!("en-US\0"), None) };
}

fn main() {
    #[cfg(windows)]
    speak_english();
    tauri::Builder::default()
        .plugin(tauri_plugin_updater::Builder::new().build())
        .register_asynchronous_uri_scheme_protocol("remote", |context, request, responder| {
            let (app, window) = (context.app_handle().clone(), context.webview_label().to_owned());
            tauri::async_runtime::spawn(async move { responder.respond(files::serve(app, window, request).await) });
        })
        .on_window_event(|window, event| {
            theme::on_window_event(window, event);
            files::on_window_event(window, event);
        })
        .setup(|app| {
            #[cfg(target_os = "macos")]
            own_quit(app.handle())?;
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
            app.manage(files::Files::default());
            app.manage(updates::Updates::default());
            theme::open_main(app)?;
            updates::start(app.handle());
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::load_settings,
            commands::save_server,
            commands::delete_server,
            commands::move_server,
            commands::save_group,
            commands::move_group,
            commands::delete_group,
            commands::set_group_open,
            commands::connect,
            commands::disconnect,
            commands::answer_host_key,
            commands::answer_login,
            commands::stop_and_close,
            commands::trust_changed_key,
            commands::list,
            commands::list_computer,
            commands::places,
            commands::ssh_keys,
            commands::browse_key,
            commands::move_entries,
            commands::create_folder,
            commands::create_file,
            commands::find_path,
            commands::read_permissions,
            commands::change_permissions,
            commands::rename_entry,
            commands::remove_entries,
            commands::stop_removal,
            commands::upload,
            commands::download,
            commands::steer_transfer,
            commands::retry_transfer,
            theme::theme,
            theme::set_theme,
            drag::start_drag,
            files::open_file,
            files::file_info,
            files::file_size,
            files::read_file,
            files::write_file,
            files::mark_file,
            files::close_file,
            files::keep_file,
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

/// The system's own "Quit" ends the app without closing the windows, which would lose unsaved
/// changes in open files. This one closes the main window, and that asks.
#[cfg(target_os = "macos")]
fn own_quit(app: &tauri::AppHandle) -> tauri::Result<()> {
    use tauri::menu::{Menu, MenuItem, MenuItemKind};
    let menu = Menu::default(app)?;
    if let Some(MenuItemKind::Submenu(first)) = menu.items()?.first() {
        first.remove_at(first.items()?.len() - 1)?;
        first.append(&MenuItem::with_id(app, "quit", "Quit Butterfile", true, Some("Cmd+Q"))?)?;
    }
    app.set_menu(menu)?;
    app.on_menu_event(|app, event| {
        if event.id() == "quit" {
            files::close_main(app);
        }
    });
    Ok(())
}
