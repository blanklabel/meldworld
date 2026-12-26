//! The agent's own account on each server it plays on, so what it earns is still there
//! next time. The password is made here and never shown to the agent.

use std::path::PathBuf;

use serde_json::{json, Value};

fn home() -> Result<PathBuf, String> {
    if let Some(dir) = std::env::var_os("MELD_AGENT_HOME") {
        return Ok(PathBuf::from(dir));
    }
    let home = std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE")).ok_or("no home folder to keep the agent's account in")?;
    Ok(PathBuf::from(home).join(".meldworld").join("agents"))
}

fn password_for(base: &str, name: &str) -> Result<String, String> {
    let dir = home()?;
    let key: String = format!("{base}-{name}").chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '_' }).collect();
    let file = dir.join(key);
    if let Ok(saved) = std::fs::read_to_string(&file) {
        return Ok(saved.trim().to_string());
    }
    let made = uuid::Uuid::new_v4().simple().to_string();
    std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let mut open = std::fs::OpenOptions::new();
    open.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut open, 0o600);
    let mut f = open.open(&file).map_err(|e| format!("{}: {e}", file.display()))?;
    std::io::Write::write_all(&mut f, made.as_bytes()).map_err(|e| format!("{}: {e}", file.display()))?;
    Ok(made)
}

/// `127.0.0.1:18090` or a full `http://` address, as `http://host:port`.
pub fn base_of(server: &str) -> Result<String, String> {
    let s = server.trim().trim_end_matches('/');
    if s.starts_with("https://") {
        return Err("only http:// servers can be joined so far".to_string());
    }
    let host = s.strip_prefix("http://").unwrap_or(s);
    if host.is_empty() || host.contains('/') || host.contains('@') || host.contains(char::is_whitespace) {
        return Err(format!("'{server}' is not a server address"));
    }
    Ok(format!("http://{host}"))
}

pub struct SignedIn {
    pub ticket: String,
    pub player_id: String,
}

pub async fn sign_in(base: &str, name: &str, password: &str) -> Result<SignedIn, String> {
    let http = reqwest::Client::new();
    let creds = json!({ "username": name, "password": password });
    http.post(format!("{base}/v1/auth/register"))
        .json(&creds)
        .send()
        .await
        .map_err(|_| format!("no Meldworld server answers at {base}. Is the game still running?"))?;
    let reply = http.post(format!("{base}/v1/auth/login")).json(&creds).send().await.map_err(|e| format!("login: {e}"))?;
    if !reply.status().is_success() {
        return Err(format!("'{name}' is somebody else's name on this server. Pick another."));
    }
    let login: Value = reply.json().await.map_err(|e| format!("login body: {e}"))?;
    let ticket = login["realtime_ticket"].as_str().ok_or("the server let us in without a ticket")?.to_string();
    Ok(SignedIn { ticket, player_id: login["player"]["player_id"].as_str().unwrap_or_default().to_string() })
}

pub async fn sign_in_as_agent(base: &str, name: &str) -> Result<SignedIn, String> {
    if !meld_proto::limits::is_valid_username(name) {
        return Err(format!("'{name}' cannot be a name here: 3 to 20 letters, digits or underscores"));
    }
    sign_in(base, name, &password_for(base, name)?).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_address_is_read_with_or_without_its_scheme() {
        assert_eq!(base_of("127.0.0.1:18090").unwrap(), "http://127.0.0.1:18090");
        assert_eq!(base_of(" http://localhost:8080/ ").unwrap(), "http://localhost:8080");
        for bad in ["", "https://example.com", "http://a@b", "host/path", "two words"] {
            assert!(base_of(bad).is_err(), "{bad} was taken for an address");
        }
    }
}
