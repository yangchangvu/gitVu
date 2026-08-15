use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;
use std::sync::Mutex;
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Account {
    pub id: String,
    pub label: String,
    pub name: String,
    pub email: String,
    pub provider: String,
    pub ssh_key_path: Option<String>,
    pub https_token_label: Option<String>,
    pub https_username: Option<String>,
    pub use_ssh: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AccountInput {
    pub label: String,
    pub name: String,
    pub email: String,
    pub provider: String,
    pub ssh_key_path: Option<String>,
    pub https_token: Option<String>,
    pub https_username: Option<String>,
    pub use_ssh: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AccountStoreFile {
    pub accounts: Vec<Account>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StateFile {
    pub active_account_id: Option<String>,
}

#[derive(Debug)]
pub struct AccountStore {
    pub data_dir: PathBuf,
    pub accounts: Vec<Account>,
    pub active_id: Option<String>,
}

pub fn app_data_dir() -> PathBuf {
    let home = dirs::home_dir().unwrap_or_else(|| PathBuf::from("."));
    home.join(".gitred")
}

impl AccountStore {
    pub fn load() -> Self {
        let data_dir = app_data_dir();
        let _ = fs::create_dir_all(&data_dir);

        let accounts_path = data_dir.join("accounts.json");
        let accounts: Vec<Account> = if accounts_path.exists() {
            match fs::read_to_string(&accounts_path) {
                Ok(s) => serde_json::from_str::<AccountStoreFile>(&s)
                    .unwrap_or_else(|_| AccountStoreFile { accounts: vec![] })
                    .accounts,
                Err(_) => vec![],
            }
        } else {
            vec![]
        };

        let state_path = data_dir.join("state.json");
        let active_id: Option<String> = if state_path.exists() {
            match fs::read_to_string(&state_path) {
                Ok(s) => serde_json::from_str::<StateFile>(&s)
                    .ok()
                    .and_then(|f| f.active_account_id),
                Err(_) => None,
            }
        } else {
            None
        };

        AccountStore {
            data_dir,
            accounts,
            active_id,
        }
    }

    pub fn persist(&self) -> Result<(), String> {
        let f = AccountStoreFile {
            accounts: self.accounts.clone(),
        };
        let s = serde_json::to_string_pretty(&f).map_err(|e| e.to_string())?;
        fs::write(self.data_dir.join("accounts.json"), s).map_err(|e| e.to_string())?;

        let st = StateFile {
            active_account_id: self.active_id.clone(),
        };
        let ss = serde_json::to_string_pretty(&st).map_err(|e| e.to_string())?;
        fs::write(self.data_dir.join("state.json"), ss).map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn add(&mut self, input: AccountInput) -> Result<Account, String> {
        if input.label.trim().is_empty() {
            return Err("Label is required".into());
        }
        if input.name.trim().is_empty() {
            return Err("Git user.name is required".into());
        }
        if input.email.trim().is_empty() {
            return Err("Git user.email is required".into());
        }
        if input.use_ssh && input.ssh_key_path.is_none() {
            return Err("SSH key path required when use_ssh is true".into());
        }
        if !input.use_ssh {
            if input.https_username.is_none() || input.https_token.is_none() {
                return Err("HTTPS username and token required when use_ssh is false".into());
            }
        }

        let id = format!("acc_{}", Uuid::new_v4().simple());

        let account = Account {
            id: id.clone(),
            label: input.label,
            name: input.name,
            email: input.email,
            provider: input.provider,
            ssh_key_path: input.ssh_key_path,
            https_token_label: Some(format!("git:https://{}", "github.com")),
            https_username: input.https_username,
            use_ssh: input.use_ssh,
        };

        if !account.use_ssh {
            if let (Some(username), Some(token)) =
                (account.https_username.as_ref(), input.https_token.as_ref())
            {
                crate::credential::store_credential("github.com", username, token)?;
            }
        }

        self.accounts.push(account.clone());
        self.persist()?;
        Ok(account)
    }

    pub fn update(&mut self, id: &str, input: AccountInput) -> Result<Account, String> {
        let idx = self
            .accounts
            .iter()
            .position(|a| a.id == id)
            .ok_or("Account not found")?;

        let mut account = self.accounts[idx].clone();
        account.label = input.label;
        account.name = input.name;
        account.email = input.email;
        account.provider = input.provider;
        account.ssh_key_path = input.ssh_key_path;
        account.https_username = input.https_username;
        account.use_ssh = input.use_ssh;

        if !account.use_ssh {
            if let (Some(username), Some(token)) = (
                account.https_username.as_ref(),
                input.https_token.as_ref(),
            ) {
                crate::credential::store_credential("github.com", username, token)?;
            }
        }

        self.accounts[idx] = account.clone();
        self.persist()?;
        Ok(account)
    }

    pub fn delete(&mut self, id: &str) -> Result<(), String> {
        let account = self
            .accounts
            .iter()
            .find(|a| a.id == id)
            .ok_or("Account not found")?
            .clone();

        if !account.use_ssh {
            if let Some(label) = &account.https_token_label {
                let _ = crate::credential::delete_credential(label);
            }
        }

        self.accounts.retain(|a| a.id != id);
        if self.active_id.as_deref() == Some(id) {
            self.active_id = None;
        }
        self.persist()?;
        Ok(())
    }

    pub fn get(&self, id: &str) -> Option<Account> {
        self.accounts.iter().find(|a| a.id == id).cloned()
    }

    pub fn set_active(&mut self, id: &str) -> Result<(), String> {
        if !self.accounts.iter().any(|a| a.id == id) {
            return Err("Account not found".into());
        }
        self.active_id = Some(id.to_string());
        self.persist()?;
        Ok(())
    }

    /// Update every account whose ssh_key_path resolves to `old` so it points
    /// to `new` instead. Comparison is done on expanded (tilde-resolved) paths
    /// so "~/.ssh/foo" and an absolute path match. Returns the number changed.
    pub fn rewrite_key_paths(&mut self, old: &str, new: &str) -> Result<usize, String> {
        let old_exp = crate::switcher::expand_tilde_str(old);
        let mut changed = 0usize;
        for acc in &mut self.accounts {
            if let Some(p) = &acc.ssh_key_path {
                if crate::switcher::expand_tilde_str(p) == old_exp {
                    acc.ssh_key_path = Some(new.to_string());
                    changed += 1;
                }
            }
        }
        if changed > 0 {
            self.persist()?;
        }
        Ok(changed)
    }
}

pub type SharedStore = Mutex<AccountStore>;
