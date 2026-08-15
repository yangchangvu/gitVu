use crate::account::{Account, AccountInput, AccountStore, SharedStore};
use crate::ssh::{GenerateSshResult, SshKeyInfo};
use crate::switcher::{self, CurrentIdentity};
use tauri::{Emitter, State};

#[tauri::command]
pub async fn list_accounts(store: State<'_, SharedStore>) -> Result<Vec<Account>, String> {
    let s = store.lock().map_err(|e| e.to_string())?;
    Ok(s.accounts.clone())
}

#[tauri::command]
pub async fn add_account(
    input: AccountInput,
    store: State<'_, SharedStore>,
) -> Result<Account, String> {
    let mut s = store.lock().map_err(|e| e.to_string())?;
    s.add(input)
}

#[tauri::command]
pub async fn update_account(
    id: String,
    input: AccountInput,
    store: State<'_, SharedStore>,
) -> Result<Account, String> {
    let mut s = store.lock().map_err(|e| e.to_string())?;
    s.update(&id, input)
}

#[tauri::command]
pub async fn delete_account(
    id: String,
    store: State<'_, SharedStore>,
) -> Result<(), String> {
    // Snapshot the account's key before removal so we can clean up its file.
    let (key_path, use_ssh) = {
        let s = store.lock().map_err(|e| e.to_string())?;
        let acc = s.get(&id).ok_or("Account not found")?;
        (acc.ssh_key_path.clone(), acc.use_ssh)
    };

    {
        let mut s = store.lock().map_err(|e| e.to_string())?;
        s.delete(&id)?;
    }

    // Delete the SSH key pair from disk only if no remaining account references it.
    if use_ssh {
        if let Some(path) = key_path {
            let still_used = {
                let s = store.lock().map_err(|e| e.to_string())?;
                let target = switcher::expand_tilde_str(&path);
                s.accounts.iter().any(|a| {
                    a.ssh_key_path
                        .as_ref()
                        .map(|p| switcher::expand_tilde_str(p) == target)
                        .unwrap_or(false)
                })
            };
            if !still_used {
                // Best-effort: ignore errors (e.g. file already gone).
                let _ = crate::ssh::delete_key(&path);
            }
        }
    }

    Ok(())
}

#[tauri::command]
pub async fn switch_account(
    id: String,
    store: State<'_, SharedStore>,
    app: tauri::AppHandle,
) -> Result<(), String> {
    let account = {
        let mut s = store.lock().map_err(|e| e.to_string())?;
        let account = s.get(&id).ok_or("Account not found")?;
        switcher::switch_account(&account)?;
        s.set_active(&id)?;
        account
    };

    let _ = app.emit("account-switched", &account);
    Ok(())
}

#[tauri::command]
pub async fn get_active_account(
    store: State<'_, SharedStore>,
) -> Result<Option<Account>, String> {
    let s = store.lock().map_err(|e| e.to_string())?;
    match &s.active_id {
        Some(id) => Ok(s.get(id)),
        None => Ok(None),
    }
}

#[tauri::command]
pub async fn detect_current_git_identity(
    store: State<'_, SharedStore>,
) -> Result<CurrentIdentity, String> {
    let s = store.lock().map_err(|e| e.to_string())?;
    Ok(switcher::detect_current(&s))
}

#[tauri::command]
pub async fn generate_ssh_key(
    label: String,
    email: String,
    key_type: Option<String>,
) -> Result<GenerateSshResult, String> {
    crate::ssh::generate_key(&label, &email, key_type.as_deref())
}

#[tauri::command]
pub async fn ssh_key_exists(path: String) -> Result<bool, String> {
    Ok(crate::switcher::expand_tilde_str(&path).exists())
}

#[tauri::command]
pub async fn read_public_key(path: String) -> Result<String, String> {
    let expanded = crate::switcher::expand_tilde_str(&path);
    std::fs::read_to_string(&expanded)
        .map_err(|e| format!("Failed to read public key {}: {e}", expanded.display()))
}

#[tauri::command]
pub async fn open_ssh_dir() -> Result<(), String> {
    let home = dirs::home_dir().ok_or("Cannot find home directory")?;
    let ssh_dir = home.join(".ssh");
    std::fs::create_dir_all(&ssh_dir).map_err(|e| e.to_string())?;
    tauri_plugin_opener::open_path(ssh_dir.to_string_lossy().to_string(), None::<&str>)
        .map(|_| ())
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn test_ssh_connection(host: String) -> Result<String, String> {
    let out = std::process::Command::new("ssh")
        .args(["-T", &host, "-o", "StrictHostKeyChecking=accept-new"])
        .output()
        .map_err(|e| format!("Failed to run ssh: {e}"))?;

    let stdout = String::from_utf8_lossy(&out.stdout).to_string();
    let stderr = String::from_utf8_lossy(&out.stderr).to_string();

    if stderr.to_lowercase().contains("successfully authenticated")
        || stdout.to_lowercase().contains("successfully authenticated")
    {
        Ok(format!("Connected to {host} successfully"))
    } else if out.status.success() {
        Ok(format!("Connected to {host}"))
    } else {
        Err(format!("SSH test failed:\n{stderr}{stdout}"))
    }
}

#[tauri::command]
pub async fn read_account_public_key(ssh_key_path: String) -> Result<String, String> {
    let expanded = crate::switcher::expand_tilde_str(&ssh_key_path);
    let pub_path = {
        let mut p = expanded.clone();
        p.set_extension("pub");
        p
    };
    std::fs::read_to_string(&pub_path)
        .map_err(|e| format!("Failed to read public key {}: {e}", pub_path.display()))
}

#[tauri::command]
pub async fn list_ssh_keys(
    store: State<'_, SharedStore>,
) -> Result<Vec<SshKeyInfo>, String> {
    let used_paths: Vec<String> = {
        let s = store.lock().map_err(|e| e.to_string())?;
        s.accounts
            .iter()
            .filter_map(|a| a.ssh_key_path.clone())
            .collect()
    };
    let mut keys = crate::ssh::list_keys()?;
    for k in &mut keys {
        let k_expanded = switcher::expand_tilde_str(&k.private_path);
        k.used_by = used_paths
            .iter()
            .filter(|p| switcher::expand_tilde_str(p) == k_expanded)
            .count();
    }
    Ok(keys)
}

#[tauri::command]
pub async fn delete_ssh_key(path: String) -> Result<(), String> {
    crate::ssh::delete_key(&path)
}

#[tauri::command]
pub async fn rename_ssh_key(
    path: String,
    new_label: String,
    store: State<'_, SharedStore>,
) -> Result<RenameSshKeyResult, String> {
    let new_path = crate::ssh::rename_key(&path, &new_label)?;
    let accounts_updated = {
        let mut s = store.lock().map_err(|e| e.to_string())?;
        s.rewrite_key_paths(&path, &new_path)?
    };
    Ok(RenameSshKeyResult {
        new_path,
        accounts_updated,
    })
}

#[derive(serde::Serialize)]
pub struct RenameSshKeyResult {
    pub new_path: String,
    pub accounts_updated: usize,
}
