//! The login this machine is using, and a client for it.

use crate::{api::Client, config};

pub fn client(profile: &str) -> Result<Client, String> {
    if let (Ok(url), Ok(key)) = (std::env::var("PAWABASE_URL"), std::env::var("PAWABASE_KEY")) {
        return Ok(Client::new(&url, &key, &key));
    }
    let mut login = config::current(profile).ok_or("Not connected. Run pawabase connect.")?;
    if login.kind == "cloud" {
        refresh_cloud(&mut login, profile)?;
    }
    let key = if login.key.is_empty() {
        login.token.clone()
    } else {
        login.key.clone()
    };
    Ok(Client::new(&login.url, &key, &login.token))
}

pub fn refresh_cloud(login: &mut config::Profile, profile: &str) -> Result<(), String> {
    let (Some(cloud_url), Some(cloud_token), Some(project)) =
        (&login.cloud_url, &login.cloud_token, &login.project)
    else {
        return Ok(());
    };
    let cloud = Client::new(cloud_url, "", cloud_token);
    let studio = cloud
        .get(&format!("/v1/projects/{project}/studio"))
        .map_err(|e| e.to_string())?;
    if let Some(url) = studio["api_url"].as_str() {
        login.url = url.to_owned();
    }
    if let Some(token) = studio["token"].as_str() {
        login.token = token.to_owned();
    }
    config::put(profile, login.clone());
    Ok(())
}

pub fn instance_name() -> String {
    config::find_project()
        .map(|(_, p)| p.name)
        .filter(|n| !n.is_empty())
        .unwrap_or_else(|| "app".into())
}
