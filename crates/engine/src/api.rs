//! Client for sing-box's local Clash-compatible API.

use serde_json::Value;
use std::time::Duration;

#[derive(Debug, Clone)]
pub struct Connection {
    pub id: String,
    /// Lowercase process file name, e.g. `discord.exe`; empty when unknown.
    pub exe: String,
    /// First outbound in the chain, e.g. `mobile` or `home-1`.
    pub outbound: String,
    pub download: u64,
    pub upload: u64,
    pub bytes: u64,
}

impl Connection {
    pub fn on_mobile(&self) -> bool {
        self.outbound
            .starts_with(netroute_core::singbox::TAG_MOBILE)
    }
}

#[derive(Debug, Clone)]
pub struct Api {
    base: String,
    secret: String,
}

impl Api {
    pub fn new(listen: &str, secret: &str) -> Self {
        Self {
            base: format!("http://{listen}"),
            secret: secret.to_owned(),
        }
    }

    fn agent() -> ureq::Agent {
        ureq::Agent::config_builder()
            .timeout_global(Some(Duration::from_secs(3)))
            .build()
            .into()
    }

    fn auth(&self) -> String {
        format!("Bearer {}", self.secret)
    }

    /// True when sing-box answers on the API.
    pub fn alive(&self) -> bool {
        Self::agent()
            .get(format!("{}/version", self.base))
            .header("Authorization", self.auth())
            .call()
            .is_ok()
    }

    pub fn connections(&self) -> Result<Vec<Connection>, ureq::Error> {
        let v: Value = Self::agent()
            .get(format!("{}/connections", self.base))
            .header("Authorization", self.auth())
            .call()?
            .body_mut()
            .read_json()?;
        Ok(parse_connections(&v))
    }

    /// Closes every connection of the given executables (lowercase). Returns how many.
    pub fn close_for(&self, exes: &[String]) -> Result<usize, ureq::Error> {
        let mut n = 0;
        for c in self.connections()?.iter().filter(|c| exes.contains(&c.exe)) {
            if Self::agent()
                .delete(format!("{}/connections/{}", self.base, c.id))
                .header("Authorization", self.auth())
                .call()
                .is_ok()
            {
                n += 1;
            }
        }
        Ok(n)
    }
}

pub fn parse_connections(v: &Value) -> Vec<Connection> {
    v["connections"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|c| {
            let path = c["metadata"]["processPath"].as_str().unwrap_or("");
            Connection {
                id: c["id"].as_str().unwrap_or("").to_owned(),
                exe: path
                    .rsplit(['\\', '/'])
                    .next()
                    .unwrap_or("")
                    .to_ascii_lowercase(),
                outbound: c["chains"][0].as_str().unwrap_or("").to_owned(),
                download: c["download"].as_u64().unwrap_or(0),
                upload: c["upload"].as_u64().unwrap_or(0),
                bytes: c["download"].as_u64().unwrap_or(0) + c["upload"].as_u64().unwrap_or(0),
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_clash_connections() {
        let v = serde_json::json!({
            "downloadTotal": 1, "uploadTotal": 1,
            "connections": [
                { "id": "a1", "download": 100, "upload": 20, "chains": ["mobile"],
                  "metadata": { "processPath": "C:\\Users\\x\\AppData\\Local\\Discord\\app-1\\Discord.exe" } },
                { "id": "b2", "download": 5, "upload": 0, "chains": ["home-1", "home"],
                  "metadata": {} }
            ]
        });
        let c = parse_connections(&v);
        assert_eq!(c.len(), 2);
        assert_eq!(
            (c[0].exe.as_str(), c[0].bytes, c[0].on_mobile()),
            ("discord.exe", 120, true)
        );
        assert_eq!((c[1].exe.as_str(), c[1].on_mobile()), ("", false));
    }
}
