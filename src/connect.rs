//! Connecting this machine to a project.
//!
//! Self-hosted Pawabase takes an access token (a secret key). Pawabase Cloud opens a browser.

use crate::{api, config, output};
use serde_json::json;
use std::{thread, time::Duration};

/// Saves a self-hosted login after checking the token against the project.
pub fn hosted(url: &str, token: &str, profile: &str) -> Result<(), String> {
    let url = url.trim_end_matches('/');
    let token = token.trim();
    if token.is_empty() {
        return Err("A self-hosted Pawabase needs an access token.".into());
    }
    let client = api::Client::new(url, token, token);
    client
        .get("/control/v1/overview")
        .map_err(|e| format!("that token was refused: {e}"))?;
    config::put(
        profile,
        config::Profile {
            kind: "hosted".into(),
            url: url.to_owned(),
            token: token.to_owned(),
            key: token.to_owned(),
            ..Default::default()
        },
    );
    output::ok(format!("Connected to {url}."));
    Ok(())
}

/// Asks for the token when it was not given.
pub fn ask_token() -> Result<String, String> {
    if let Ok(token) = std::env::var("PAWABASE_KEY") {
        if !token.is_empty() {
            return Ok(token);
        }
    }
    rpassword::prompt_password("Access token: ").map_err(|e| e.to_string())
}

pub fn cloud(
    cloud_url: &str,
    profile: &str,
    project: Option<&str>,
    open: bool,
) -> Result<(), String> {
    let client = api::Client::new(cloud_url, "", "");
    let started = client
        .post("/oauth/device", &json!({}))
        .map_err(|e| e.to_string())?;
    let device = started["device_code"].as_str().unwrap_or("").to_owned();
    let code = started["user_code"].as_str().unwrap_or("").to_owned();
    let page = started["verification_uri_complete"]
        .as_str()
        .or_else(|| started["verification_uri"].as_str())
        .unwrap_or(cloud_url)
        .to_owned();
    let interval = started["interval"].as_u64().unwrap_or(2);
    output::say(format!("Open {page}"));
    output::say(format!("Code: {code}"));
    if open {
        api::open_browser(&page);
    }
    let session = loop {
        thread::sleep(Duration::from_secs(interval.max(1)));
        match client.post("/oauth/device/token", &json!({ "device_code": device })) {
            Ok(session) => break session,
            Err(error)
                if error.code == "authorization_pending"
                    || error.code == "slow_down"
                    || error.status == 429 => {}
            Err(error) => return Err(error.to_string()),
        }
    };
    let cloud_token = session["access_token"].as_str().unwrap_or("").to_owned();
    let org = session["organization"].as_str().unwrap_or("").to_owned();
    let cloud = api::Client::new(cloud_url, "", &cloud_token);
    let projects = cloud.get("/v1/projects").map_err(|e| e.to_string())?;
    let list = projects.as_array().cloned().unwrap_or_default();
    if list.is_empty() {
        return Err("this organization has no projects yet".into());
    }
    let chosen = if let Some(name) = project {
        list.iter()
            .find(|p| p["slug"] == name || p["ref"] == name || p["name"] == name)
            .cloned()
            .ok_or_else(|| format!("no project named {name}"))?
    } else if list.len() == 1 {
        list[0].clone()
    } else {
        output::say("Projects:");
        for (i, p) in list.iter().enumerate() {
            output::say(format!(
                "  {}) {} ({})",
                i + 1,
                p["name"].as_str().unwrap_or(""),
                p["slug"].as_str().unwrap_or("")
            ));
        }
        let pick = output::ask("Which project? ");
        let index: usize = pick.parse().unwrap_or(0);
        list.get(index.saturating_sub(1))
            .cloned()
            .ok_or("pick a project from the list")?
    };
    let slug = chosen["slug"]
        .as_str()
        .or_else(|| chosen["ref"].as_str())
        .unwrap_or("")
        .to_owned();
    let studio = cloud
        .get(&format!("/v1/projects/{slug}/studio"))
        .map_err(|e| e.to_string())?;
    let url = studio["api_url"].as_str().unwrap_or("").to_owned();
    let token = studio["token"].as_str().unwrap_or("").to_owned();
    if url.is_empty() || token.is_empty() {
        return Err("Cloud did not give a Studio session for that project.".into());
    }
    config::put(
        profile,
        config::Profile {
            kind: "cloud".into(),
            url,
            token,
            cloud_url: Some(cloud_url.trim_end_matches('/').to_owned()),
            cloud_token: Some(cloud_token),
            org: Some(org),
            project: Some(slug),
            ..Default::default()
        },
    );
    output::ok("Connected to Pawabase Cloud.");
    Ok(())
}
