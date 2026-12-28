//! Talking to a Pawabase project, or to Cloud.

use serde_json::{json, Value};
use std::time::Duration;

const TIMEOUT: Duration = Duration::from_secs(60);
const MAX_BODY: u64 = 32 * 1024 * 1024;

pub struct Client {
    agent: ureq::Agent,
    pub base: String,
    key: String,
    token: String,
}

#[derive(Debug)]
pub struct Error {
    pub status: u16,
    pub code: String,
    pub message: String,
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        if self.status == 0 {
            write!(f, "{}", self.message)
        } else {
            write!(f, "{} ({})", self.message, self.status)
        }
    }
}

impl Client {
    pub fn new(url: &str, key: &str, token: &str) -> Self {
        let agent: ureq::Agent = ureq::Agent::config_builder()
            .http_status_as_error(false)
            .timeout_global(Some(TIMEOUT))
            .user_agent(concat!("pawabase-cli/", env!("CARGO_PKG_VERSION")))
            .build()
            .into();
        Self {
            agent,
            base: url.trim_end_matches('/').to_owned(),
            key: key.to_owned(),
            token: token.to_owned(),
        }
    }

    pub fn get(&self, path: &str) -> Result<Value, Error> {
        self.finish(self.signed(self.agent.get(self.url(path))).call())
    }

    pub fn post(&self, path: &str, body: &Value) -> Result<Value, Error> {
        self.finish(
            self.signed(self.agent.post(self.url(path)))
                .content_type("application/json")
                .send(body.to_string()),
        )
    }

    pub fn patch(&self, path: &str, body: &Value) -> Result<Value, Error> {
        self.finish(
            self.signed(self.agent.patch(self.url(path)))
                .content_type("application/json")
                .send(body.to_string()),
        )
    }

    #[allow(dead_code)]
    pub fn put(&self, path: &str, body: &Value) -> Result<Value, Error> {
        self.finish(
            self.signed(self.agent.put(self.url(path)))
                .content_type("application/json")
                .send(body.to_string()),
        )
    }

    pub fn delete(&self, path: &str) -> Result<Value, Error> {
        self.finish(self.signed(self.agent.delete(self.url(path))).call())
    }

    fn url(&self, path: &str) -> String {
        if path.starts_with("http") {
            path.to_owned()
        } else {
            format!("{}{path}", self.base)
        }
    }

    fn signed<B>(&self, request: ureq::RequestBuilder<B>) -> ureq::RequestBuilder<B> {
        let mut request = request;
        if !self.key.is_empty() {
            request = request.header("apikey", &self.key);
        }
        let bearer = if !self.token.is_empty() {
            &self.token
        } else {
            &self.key
        };
        if !bearer.is_empty() {
            request = request.header("authorization", format!("Bearer {bearer}"));
        }
        request
    }

    fn finish(
        &self,
        sent: Result<ureq::http::Response<ureq::Body>, ureq::Error>,
    ) -> Result<Value, Error> {
        let mut response = sent.map_err(|e| Error {
            status: 0,
            code: "unreachable".into(),
            message: format!("can't reach {}: {e}", self.base),
        })?;
        let status = response.status().as_u16();
        let text = response
            .body_mut()
            .with_config()
            .limit(MAX_BODY)
            .read_to_string()
            .unwrap_or_default();
        let body: Value = if text.trim().is_empty() {
            json!({})
        } else {
            serde_json::from_str(&text).unwrap_or(Value::String(text))
        };
        if (200..300).contains(&status) {
            return Ok(body);
        }
        let code = body
            .get("error")
            .and_then(Value::as_str)
            .unwrap_or("error")
            .to_owned();
        let message = body
            .get("message")
            .and_then(Value::as_str)
            .or_else(|| body.get("error_description").and_then(Value::as_str))
            .unwrap_or("The request failed.")
            .to_owned();
        Err(Error {
            status,
            code,
            message,
        })
    }
}

pub fn open_browser(url: &str) {
    let _ = if cfg!(target_os = "macos") {
        std::process::Command::new("open").arg(url).status()
    } else if cfg!(target_os = "windows") {
        std::process::Command::new("cmd")
            .args(["/C", "start", "", url])
            .status()
    } else {
        std::process::Command::new("xdg-open").arg(url).status()
    };
}
