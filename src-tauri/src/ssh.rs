use serde::Serialize;
use std::fs;
use std::path::PathBuf;
use std::process::Command;

#[derive(Debug, Clone, Serialize)]
pub struct GenerateSshResult {
    pub private_key_path: String,
    pub public_key_path: String,
    pub public_key_content: String,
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
