mod account;
mod commands;
mod credential;
mod git_config;
mod ssh;
mod switcher;

use account::AccountStore;
use tauri::{
    menu::{Menu, MenuItem, PredefinedMenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    Emitter, Manager,
};

fn build_menu(app: &tauri::AppHandle) -> Menu<tauri::Wry> {
    let store = app.state::<account::SharedStore>();
    let s = store.lock().unwrap();
    let accounts = s.accounts.clone();
    drop(s);

    let mut items: Vec<Box<dyn tauri::menu::IsMenuItem<tauri::Wry>>> = Vec::new();

    if accounts.is_empty() {
        if let Ok(item) = MenuItem::with_id(app, "no-accounts", "No accounts yet", false, None::<&str>) {
            items.push(Box::new(item));
        }
    } else {
        for acc in &accounts {
            let prefix = if Some(&acc.id) == s_active_id(app).as_ref() {
                "● "
            } else {
                "  "
            };
            let text = format!("{prefix}{}", acc.label);
            if let Ok(item) = MenuItem::with_id(app, &acc.id, text, true, None::<&str>) {
                items.push(Box::new(item));
            }
        }
    }

    if let Ok(sep) = PredefinedMenuItem::separator(app) {
        items.push(Box::new(sep));
    }
    if let Ok(item) = MenuItem::with_id(app, "show", "Show GitRed", true, None::<&str>) {
        items.push(Box::new(item));
    }
    if let Ok(item) = MenuItem::with_id(app, "quit", "Quit", true, None::<&str>) {
        items.push(Box::new(item));
    }

    let refs: Vec<&dyn tauri::menu::IsMenuItem<tauri::Wry>> =
        items.iter().map(|b| b.as_ref()).collect();
    Menu::with_items(app, &refs).unwrap_or_else(|_| Menu::new(app).unwrap_or_else(|_| {
        panic!("Failed to create menu")
    }))
}

fn s_active_id(app: &tauri::AppHandle) -> Option<String> {
    let store = app.state::<account::SharedStore>();
    let s = store.lock().ok()?;
    s.active_id.clone()
}

fn rebuild_tray_menu(app: &tauri::AppHandle) {
    let menu = build_menu(app);
    let _ = app.tray_by_id("main").map(|t| t.set_menu(Some(menu)));
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .manage(account::SharedStore::new(
            account::AccountStore::load(),
        ))
        .setup(|app| {
            let menu = build_menu(app.handle());

            TrayIconBuilder::with_id("main")
                .menu(&menu)
                .show_menu_on_left_click(false)
                .on_menu_event(|app, event| {
                    let id = event.id().as_ref().to_string();
                    match id.as_str() {
                        "show" => {
                            if let Some(w) = app.get_webview_window("main") {
                                let _ = w.show();
                                let _ = w.set_focus();
                            }
                        }
                        "quit" => {
                            app.exit(0);
                        }
                        _ => {
                            let app = app.clone();
                            tauri::async_runtime::spawn(async move {
                                match commands::switch_account(
                                    id.clone(),
                                    app.state::<account::SharedStore>(),
                                    app.clone(),
                                )
                                .await
                                {
                                    Ok(_) => {
                                        rebuild_tray_menu(&app);
                                    }
                                    Err(e) => {
                                        eprintln!("Switch error: {e}");
                                    }
                                }
                            });
                        }
                    }
                })
                .on_tray_icon_event(|tray, event| {
                    if let TrayIconEvent::Click {
                        button: MouseButton::Left,
                        button_state: MouseButtonState::Up,
                        ..
                    } = event
                    {
                        let app = tray.app_handle();
                        if let Some(w) = app.get_webview_window("main") {
                            let _ = w.show();
                            let _ = w.set_focus();
                        }
                    }
                })
                .build(app)?;

            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::list_accounts,
            commands::add_account,
            commands::update_account,
            commands::delete_account,
            commands::switch_account,
            commands::get_active_account,
            commands::detect_current_git_identity,
            commands::generate_ssh_key,
            commands::ssh_key_exists,
            commands::read_public_key,
            commands::open_ssh_dir,
            commands::test_ssh_connection,
            commands::read_account_public_key,
            commands::list_ssh_keys,
            commands::delete_ssh_key,
            commands::rename_ssh_key,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
