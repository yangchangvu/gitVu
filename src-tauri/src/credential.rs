use std::process::Command;

fn git_credential_label(host: &str) -> String {
    format!("git:https://{host}")
}

pub fn store_credential(host: &str, username: &str, token: &str) -> Result<(), String> {
    let label = git_credential_label(host);

    let _ = Command::new("cmdkey")
        .args(["/delete", &format!("LegacyGeneric:target={}", label)])
        .output();

    let out = Command::new("cmdkey")
        .args([
            "/generic",
            &format!("LegacyGeneric:target={}", label),
            &format!("/user:{}", username),
            &format!("/pass:{}", token),
        ])
        .output()
        .map_err(|e| format!("Failed to run cmdkey: {e}"))?;

    if !out.status.success() {
        return Err(format!(
            "cmdkey failed: {}",
            String::from_utf8_lossy(&out.stderr)
        ));
    }
    Ok(())
}

pub fn delete_credential(host: &str) -> Result<(), String> {
    let label = git_credential_label(host);
    let out = Command::new("cmdkey")
        .args(["/delete", &format!("LegacyGeneric:target={}", label)])
        .output()
        .map_err(|e| format!("Failed to run cmdkey: {e}"))?;

    if !out.status.success() {
        let stderr = String::from_utf8_lossy(&out.stderr);
        if !stderr.contains("not exist") {
            return Err(format!("cmdkey delete failed: {stderr}"));
        }
    }
    Ok(())
}

pub fn get_credential_username(host: &str) -> Option<String> {
    let label = git_credential_label(host);
    let out = Command::new("cmdkey")
        .args(["/list", &format!("LegacyGeneric:target={}", label)])
        .output()
        .ok()?;

    if !out.status.success() {
        return None;
    }

    let stdout = String::from_utf8_lossy(&out.stdout);
    for line in stdout.lines() {
        if line.contains("User:") {
            return line.split("User:").nth(1).map(|s| s.trim().to_string());
        }
    }
    None
}
