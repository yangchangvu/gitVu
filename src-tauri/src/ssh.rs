use serde::Serialize;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

#[derive(Debug, Clone, Serialize)]
pub struct GenerateSshResult {
    pub private_key_path: String,
    pub public_key_path: String,
    pub public_key_content: String,
}

/// A single SSH key pair found on disk under ~/.ssh.
#[derive(Debug, Clone, Serialize)]
pub struct SshKeyInfo {
    /// File name of the private key, e.g. "id_ed25519_work".
    pub filename: String,
    /// Tilde form path of the private key, e.g. "~/.ssh/id_ed25519_work".
    pub private_path: String,
    /// Tilde form path of the public key if it exists.
    pub public_path: Option<String>,
    /// Full public key line (algo + base64 + comment) when a .pub exists.
    pub public_key_content: Option<String>,
    /// Best-effort key type parsed from the .pub first token (e.g. "ssh-ed25519").
    pub key_type: Option<String>,
    /// Comment portion of the .pub (often the email), if any.
    pub comment: Option<String>,
    /// Number of accounts whose ssh_key_path points to this key.
    #[serde(default)]
    pub used_by: usize,
}

fn ssh_dir() -> Result<PathBuf, String> {
    let home = dirs::home_dir().ok_or("Cannot find home directory")?;
    let dir = home.join(".ssh");
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    Ok(dir)
}

pub fn generate_key(label: &str, email: &str, key_type: Option<&str>) -> Result<GenerateSshResult, String> {
    let dir = ssh_dir()?;
    let slug = label
        .to_lowercase()
        .chars()
        .map(|c| if c.is_alphanumeric() { c } else { '_' })
        .collect::<String>();
    let private = dir.join(format!("id_ed25519_{}", slug));
    let public = dir.join(format!("id_ed25519_{}.pub", slug));

    if private.exists() {
        return Err(format!("Key already exists: {}. Remove it or use a different label.", private.display()));
    }

    let algo = key_type.unwrap_or("ed25519");
    let out = Command::new("ssh-keygen")
        .args([
            "-t", algo,
            "-C", &format!("{email}"),
            "-f", private.to_str().unwrap(),
            "-N", "",
        ])
        .output()
        .map_err(|e| format!("Failed to run ssh-keygen: {e}. Is OpenSSH installed?"))?;

    if !out.status.success() {
        return Err(format!(
            "ssh-keygen failed: {}",
            String::from_utf8_lossy(&out.stderr)
        ));
    }

    let pub_content = fs::read_to_string(&public).map_err(|e| e.to_string())?;

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(&private, fs::Permissions::from_mode(0o600));
    }

    Ok(GenerateSshResult {
        private_key_path: format!("~/.ssh/{}", private.file_name().unwrap().to_string_lossy()),
        public_key_path: format!("~/.ssh/{}", public.file_name().unwrap().to_string_lossy()),
        public_key_content: pub_content.trim().to_string(),
    })
}

fn ssh_config_path() -> Result<PathBuf, String> {
    let home = dirs::home_dir().ok_or("Cannot find home directory")?;
    let ssh_dir = home.join(".ssh");
    fs::create_dir_all(&ssh_dir).map_err(|e| e.to_string())?;
    Ok(ssh_dir.join("config"))
}

enum Block {
    Host {
        host: String,
        lines: Vec<(String, String)>,
    },
    Raw(String),
}

fn parse_config(content: &str) -> Vec<Block> {
    let mut blocks: Vec<Block> = Vec::new();
    let mut current_host: Option<(String, Vec<(String, String)>)> = None;

    for line in content.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            if let Some((host, lines)) = current_host.take() {
                blocks.push(Block::Host { host, lines });
            }
            blocks.push(Block::Raw(line.to_string()));
            continue;
        }

        let parts: Vec<&str> = trimmed.splitn(2, char::is_whitespace).collect();
        if parts.len() < 2 {
            if let Some((host, lines)) = current_host.take() {
                blocks.push(Block::Host { host, lines });
            }
            blocks.push(Block::Raw(line.to_string()));
            continue;
        }

        let key = parts[0];
        let value = parts[1].trim();

        if key.eq_ignore_ascii_case("host") {
            if let Some((host, lines)) = current_host.take() {
                blocks.push(Block::Host { host, lines });
            }
            current_host = Some((value.to_string(), vec![]));
        } else {
            match &mut current_host {
                Some((_, lines)) => lines.push((key.to_string(), value.to_string())),
                None => blocks.push(Block::Raw(line.to_string())),
            }
        }
    }

    if let Some((host, lines)) = current_host.take() {
        blocks.push(Block::Host { host, lines });
    }

    blocks
}

fn serialize(blocks: &[Block]) -> String {
    let mut out = String::new();
    for block in blocks {
        match block {
            Block::Host { host, lines } => {
                out.push_str(&format!("Host {host}\n"));
                for (k, v) in lines {
                    out.push_str(&format!("  {k} {v}\n"));
                }
            }
            Block::Raw(line) => {
                out.push_str(line);
                out.push('\n');
            }
        }
    }
    out
}

pub fn update_identity_file(host: &str, key_path: &str) -> Result<(), String> {
    let path = ssh_config_path()?;

    let content = if path.exists() {
        fs::read_to_string(&path).map_err(|e| e.to_string())?
    } else {
        String::new()
    };

    if path.exists() {
        let backup = path.with_extension("config.gitvu.bak");
        let _ = fs::copy(&path, &backup);
    }

    let mut blocks = parse_config(&content);

    let mut found = false;
    let normalized = key_path.replace('\\', "/");
    for block in &mut blocks {
        if let Block::Host { host: h, lines } = block {
            if h == host {
                let mut has_identity = false;
                for (k, v) in lines.iter_mut() {
                    if k.eq_ignore_ascii_case("IdentityFile") {
                        *v = normalized.clone();
                        has_identity = true;
                        break;
                    }
                }
                if !has_identity {
                    lines.push(("IdentityFile".into(), normalized.clone()));
                }
                found = true;
                break;
            }
        }
    }

    if !found {
        blocks.push(Block::Raw(String::new()));
        blocks.push(Block::Host {
            host: host.to_string(),
            lines: vec![
                ("HostName".into(), host.to_string()),
                ("User".into(), "git".into()),
                ("IdentityFile".into(), normalized),
            ],
        });
    }

    let new_content = serialize(&blocks);
    fs::write(&path, new_content).map_err(|e| e.to_string())?;
    Ok(())
}

pub fn get_identity_file(host: &str) -> Option<String> {
    let path = ssh_config_path().ok()?;
    let content = fs::read_to_string(&path).ok()?;
    let blocks = parse_config(&content);
    for block in blocks {
        if let Block::Host { host: h, lines } = block {
            if h == host {
                for (k, v) in lines {
                    if k.eq_ignore_ascii_case("IdentityFile") {
                        return Some(v);
                    }
                }
            }
        }
    }
    None
}

/// File names inside ~/.ssh that are never SSH key pairs and must be skipped.
fn is_non_key_file(name: &str) -> bool {
    matches!(
        name,
        "config"
            | "known_hosts"
            | "known_hosts.old"
            | "authorized_keys"
            | "environment"
            | "rc"
    ) || name.ends_with(".bak")
        || name.ends_with(".old")
        || name.ends_with(".gitvu.bak")
}

/// Convert an absolute path under the home dir to a tilde form string.
fn to_tilde(path: &Path) -> String {
    if let Some(home) = dirs::home_dir() {
        if let Ok(rel) = path.strip_prefix(&home) {
            return format!("~/{}", rel.to_string_lossy().replace('\\', "/"));
        }
    }
    path.to_string_lossy().to_string()
}

/// List every SSH private key present in ~/.ssh.
///
/// Detection heuristic: a file is treated as a private key if it is a regular
/// file, not a known non-key file, not a `.pub`, and either has a matching
/// `.pub` sibling OR its contents start with the OpenSSH/PEM private key
/// header. This catches both modern ed25519/ecdsa keys and legacy PEM keys,
/// while ignoring config/known_hosts/public-only files.
pub fn list_keys() -> Result<Vec<SshKeyInfo>, String> {
    let dir = ssh_dir()?;
    let entries = fs::read_dir(&dir).map_err(|e| format!("Cannot read ~/.ssh: {e}"))?;

    let mut keys: Vec<SshKeyInfo> = Vec::new();

    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let name = match path.file_name().and_then(|n| n.to_str()) {
            Some(n) => n.to_string(),
            None => continue,
        };
        if is_non_key_file(&name) || name.ends_with(".pub") {
            continue;
        }

        let pub_path = dir.join(format!("{name}.pub"));
        let has_pub = pub_path.is_file();

        // Decide whether this is a private key: prefer the .pub sibling;
        // otherwise peek at the file header.
        let looks_like_key = if has_pub {
            true
        } else {
            match fs::read_to_string(&path) {
                Ok(content) => {
                    let head = content.trim_start();
                    head.starts_with("-----BEGIN") || head.starts_with("openssh-key-v1")
                }
                Err(_) => false,
            }
        };

        if !looks_like_key {
            continue;
        }

        let (public_content, key_type, comment) = if has_pub {
            match fs::read_to_string(&pub_path) {
                Ok(line) => {
                    let trimmed = line.trim();
                    let mut parts = trimmed.splitn(3, char::is_whitespace);
                    let kt = parts.next().map(|s| s.to_string());
                    let _blob = parts.next();
                    let cm = parts.next().map(|s| s.to_string()).filter(|s| !s.is_empty());
                    (Some(trimmed.to_string()), kt, cm)
                }
                Err(_) => (None, None, None),
            }
        } else {
            (None, None, None)
        };

        keys.push(SshKeyInfo {
            filename: name,
            private_path: to_tilde(&path),
            public_path: if has_pub { Some(to_tilde(&pub_path)) } else { None },
            public_key_content: public_content,
            key_type,
            comment,
            used_by: 0,
        });
    }

    keys.sort_by(|a, b| a.filename.cmp(&b.filename));
    Ok(keys)
}

/// Resolve a tilde/relative key path to an absolute path and verify it lives
/// inside ~/.ssh. Returns an error for any path outside ~/.ssh to prevent
/// destructive ops from escaping the ssh directory.
fn resolve_key_path_in_ssh_dir(key_path: &str) -> Result<PathBuf, String> {
    let expanded = crate::switcher::expand_tilde_str(key_path);
    let dir = ssh_dir()?;
    let canonical_dir = dir.canonicalize().unwrap_or(dir.clone());
    let abs = if expanded.is_absolute() {
        expanded.clone()
    } else {
        dir.join(&expanded)
    };
    let canonical = abs.canonicalize().unwrap_or(abs.clone());
    if !canonical.starts_with(&canonical_dir) {
        return Err(format!(
            "Refusing to operate on a path outside ~/.ssh: {}",
            expanded.display()
        ));
    }
    if is_non_key_file(
        &canonical
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("")
            .to_string(),
    ) {
        return Err(format!(
            "Refusing to operate on reserved file: {}",
            canonical.display()
        ));
    }
    Ok(canonical)
}

/// Delete a private key and its matching .pub. Both files must be inside ~/.ssh.
pub fn delete_key(key_path: &str) -> Result<(), String> {
    let private = resolve_key_path_in_ssh_dir(key_path)?;
    if !private.is_file() {
        return Err(format!("Key not found: {}", private.display()));
    }
    let mut pub_path = private.clone();
    let had_pub_ext = pub_path.extension().map(|e| e == "pub").unwrap_or(false);
    if !had_pub_ext {
        pub_path.set_extension(""); // no-op safety
        let candidate = private.with_file_name(format!(
            "{}.pub",
            private.file_name().unwrap().to_string_lossy()
        ));
        pub_path = candidate;
    }

    fs::remove_file(&private).map_err(|e| format!("Failed to delete {}: {e}", private.display()))?;
    if pub_path.is_file() {
        let _ = fs::remove_file(&pub_path);
    }
    Ok(())
}

/// Rename a key pair (private + .pub) to a new label-derived name.
/// Returns the new private key path in tilde form. The new name is
/// `id_ed25519_{slug}` where slug is derived from `new_label`.
/// Errors if the target already exists or the source is missing.
pub fn rename_key(key_path: &str, new_label: &str) -> Result<String, String> {
    let private = resolve_key_path_in_ssh_dir(key_path)?;
    if !private.is_file() {
        return Err(format!("Key not found: {}", private.display()));
    }
    let slug = new_label
        .to_lowercase()
        .chars()
        .map(|c| if c.is_alphanumeric() { c } else { '_' })
        .collect::<String>();
    if slug.is_empty() {
        return Err("Label must contain at least one alphanumeric character".into());
    }

    let dir = private.parent().unwrap().to_path_buf();
    let new_private = dir.join(format!("id_ed25519_{slug}"));
    let new_public = dir.join(format!("id_ed25519_{slug}.pub"));

    if new_private.exists() {
        return Err(format!(
            "A key named {} already exists. Use a different label.",
            new_private.file_name().unwrap().to_string_lossy()
        ));
    }

    let old_public = private.with_file_name(format!(
        "{}.pub",
        private.file_name().unwrap().to_string_lossy()
    ));

    fs::rename(&private, &new_private)
        .map_err(|e| format!("Failed to rename private key: {e}"))?;
    if old_public.is_file() && !new_public.exists() {
        let _ = fs::rename(&old_public, &new_public);
    }

    Ok(to_tilde(&new_private))
}
