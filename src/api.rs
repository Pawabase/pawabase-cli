//! The Platform API calls the CLI makes, all under `/platform/v1/envs/{env}/code`.

use std::time::Duration;

use serde_json::{json, Value};

use crate::output;

/// Most deploys finish in seconds; installing a large app with seeds can take a few minutes.
const TIMEOUT: Duration = Duration::from_secs(300);
/// Pulled files with `--data` can be large.
const MAX_BODY: u64 = 200 * 1024 * 1024;

pub struct Client {
    agent: ureq::Agent,
    base: String,
    key: String,
}

/// A refusal from the server: its status, its code (`stale`, `confirm_destructive`, …) and the whole body.
#[derive(Debug)]
pub struct Refusal {
    pub status: u16,
    pub code: String,
    pub message: String,
    pub body: Value,
}

#[derive(Debug)]
pub enum Error {
    Refused(Box<Refusal>),
    Unreachable(String),
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Error::Refused(r) => write!(f, "error {}: {}", r.status, r.message),
            Error::Unreachable(why) => write!(f, "{why}"),
        }
    }
}

impl Client {
    pub fn new(url: &str, env: &str, key: &str) -> Self {
        let agent: ureq::Agent = ureq::Agent::config_builder()
            .http_status_as_error(false)
            .timeout_global(Some(TIMEOUT))
            .user_agent(concat!("pawabase-cli/", env!("CARGO_PKG_VERSION")))
            .build()
            .into();
        Client {
            agent,
            base: format!(
                "{}/platform/v1/envs/{}/code",
                url.trim_end_matches('/'),
                env
            ),
            key: key.to_string(),
        }
    }

    pub fn get(&self, path: &str) -> Result<Value, Error> {
        let request = self
            .agent
            .get(format!("{}{}", self.base, path))
            .header("apikey", &self.key)
            .header("authorization", format!("Bearer {}", self.key));
        self.finish(request.call())
    }

    pub fn post(&self, path: &str, body: &Value) -> Result<Value, Error> {
        let request = self
            .agent
            .post(format!("{}{}", self.base, path))
            .header("apikey", &self.key)
            .header("authorization", format!("Bearer {}", self.key))
            .content_type("application/json");
        self.finish(request.send(body.to_string()))
    }

    fn finish(
        &self,
        sent: Result<ureq::http::Response<ureq::Body>, ureq::Error>,
    ) -> Result<Value, Error> {
        let mut response = sent.map_err(|e| Error::Unreachable(reach_problem(&self.base, &e)))?;
        let status = response.status().as_u16();
        let text = response
            .body_mut()
            .with_config()
            .limit(MAX_BODY)
            .read_to_string()
            .map_err(|e| {
                Error::Unreachable(format!("the server's answer could not be read: {e}"))
            })?;
        let body: Value = if text.trim().is_empty() {
            json!({})
        } else {
            serde_json::from_str(&text).unwrap_or(Value::String(text))
        };
        if (200..300).contains(&status) {
            return Ok(body);
        }
        Err(Error::Refused(Box::new(refusal(status, body))))
    }
}

fn reach_problem(base: &str, error: &ureq::Error) -> String {
    let host = base.split("/platform/").next().unwrap_or(base);
    format!("can't reach {host}: {error}")
}

/// The API sends a problem as the body itself; framework errors put it under `detail`, sometimes as a bare string.
pub fn refusal(status: u16, body: Value) -> Refusal {
    let detail = match &body {
        Value::Object(map) if map.contains_key("detail") => map["detail"].clone(),
        other => other.clone(),
    };
    let (code, message) = match &detail {
        Value::Object(map) => (
            map.get("code")
                .or_else(|| map.get("error"))
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string(),
            map.get("message")
                .and_then(Value::as_str)
                .map(str::to_string)
                .unwrap_or_else(|| detail.to_string()),
        ),
        Value::String(text) => (String::new(), text.clone()),
        Value::Array(items) => (String::from("invalid"), output::validation(items)),
        other => (String::new(), other.to_string()),
    };
    let message = match status {
        401 => format!("{message} (check the key: `pawabase login` or PAWABASE_KEY)"),
        403 if message.is_empty() || message == "Forbidden" => {
            "this key may not change code: it needs Code: read and Code: write".to_string()
        }
        _ => message,
    };
    Refusal {
        status,
        code,
        message,
        body: detail,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_a_problem_in_each_shape_the_server_sends() {
        let r = refusal(
            409,
            json!({"detail": {"message": "reload it first", "code": "stale"}}),
        );
        assert_eq!(
            (r.code.as_str(), r.message.as_str()),
            ("stale", "reload it first")
        );

        let r = refusal(400, json!({"error": "bad_request", "message": "nope"}));
        assert_eq!(
            (r.code.as_str(), r.message.as_str()),
            ("bad_request", "nope")
        );

        let r = refusal(404, json!("no such deploy"));
        assert_eq!(r.message, "no such deploy");

        let r = refusal(401, json!({"detail": "Unauthorized"}));
        assert!(r.message.starts_with("Unauthorized (check the key"));
    }
}
