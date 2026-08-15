use crate::account::{Account, AccountStore};
use crate::credential;
use crate::git_config;
use crate::ssh;

pub fn switch_account(account: &Account) -> Result<(), String> {
    git_config::set_global("user.name", &account.name)?;
    git_config::set_global("user.email", &account.email)?;

    let host = match account.provider.as_str() {
        "github" => "github.com",
        "gitlab" => "gitlab.com",
        "bitbucket" => "bitbucket.org",
        _ => "github.com",
    };

    if account.use_ssh {
        if let Some(path) = &account.ssh_key_path {
            let expanded = expand_tilde(path);
            if !expanded.exists() {
                return Err(format!(
                    "SSH key not found: {}. Edit the account to pick an existing key, or generate a new one.",
                    expanded.display()
                ));
            }
            let path_str = expanded.to_string_lossy().to_string();
            ssh::update_identity_file(host, &path_str)?;
            let _ = credential::delete_credential(host);
        }
    } else {
        if let Some(username) = &account.https_username {
            if let Some(token_label) = &account.https_token_label {
                if let Some(token) = credential::get_credential_username(host) {
                    let _ = token_label;
                    let _ = credential::store_credential(host, username, &token);
                }
            }
        }
    }

    Ok(())
}

fn expand_tilde(path: &str) -> std::path::PathBuf {
    expand_tilde_str(path)
}

pub fn expand_tilde_str(path: &str) -> std::path::PathBuf {
    if path.starts_with("~/") || path == "~" {
        if let Some(home) = dirs::home_dir() {
            if path == "~" {
                return home;
            }
            return home.join(&path[2..]);
        }
    }
    std::path::PathBuf::from(path)
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct CurrentIdentity {
    pub name: String,
    pub email: String,
    pub provider: String,
    pub ssh_identity: Option<String>,
    pub matched_account_id: Option<String>,
}

pub fn detect_current(store: &AccountStore) -> CurrentIdentity {
    let name = git_config::get_global("user.name").unwrap_or_default();
    let email = git_config::get_global("user.email").unwrap_or_default();

    let ssh_identity = ssh::get_identity_file("github.com");

    let matched_account_id = store
        .accounts
        .iter()
        .find(|a| a.name == name && a.email == email)
        .map(|a| a.id.clone());

    let provider = matched_account_id
        .as_ref()
        .and_then(|id| store.get(id))
        .map(|a| a.provider)
        .unwrap_or_else(|| "github".into());

    CurrentIdentity {
        name,
        email,
        provider,
        ssh_identity,
        matched_account_id,
    }
}

#[cfg(test)]
mod tests {
    use super::expand_tilde;

    #[test]
    fn test_expand_tilde() {
        let path = expand_tilde("~/test");
        assert!(path.to_string_lossy().contains("test") || path.ends_with("test"));
        assert!(!path.to_string_lossy().contains("~"));
    }
}
