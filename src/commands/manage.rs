//! Managing a connected project.

use super::Command;
use crate::{api::Client, json, output};
use clap::Subcommand;
use serde_json::{json, Value};
use std::{fs, path::PathBuf};

#[derive(Subcommand)]
pub enum Tables {
    Show {
        name: String,
    },
    Create {
        name: String,
        #[arg(long = "column")]
        columns: Vec<String>,
    },
    Drop {
        name: String,
    },
}

#[derive(Subcommand)]
pub enum Policies {
    Create {
        name: String,
        #[arg(long)]
        condition: String,
        #[arg(long)]
        description: Option<String>,
    },
    Try {
        name: String,
        #[arg(long)]
        table: Option<String>,
    },
    Drop {
        name: String,
    },
}

#[derive(Subcommand)]
pub enum Rows {
    List {
        table: String,
        #[arg(long)]
        q: Option<String>,
        #[arg(long, default_value = "20")]
        limit: u32,
    },
    Get {
        table: String,
        id: String,
    },
    Insert {
        table: String,
        /// JSON object
        data: String,
    },
    Delete {
        table: String,
        id: String,
    },
}

#[derive(Subcommand)]
pub enum Functions {
    Show {
        name: String,
    },
    Deploy {
        file: PathBuf,
        #[arg(long)]
        name: Option<String>,
        #[arg(long, default_value = "key")]
        access: String,
    },
    Invoke {
        name: String,
    },
    Check {
        file: PathBuf,
    },
    Logs {
        name: Option<String>,
    },
    Drop {
        name: String,
    },
}

#[derive(Subcommand)]
pub enum Users {
    Show {
        id: String,
    },
    Create {
        email: String,
        #[arg(long)]
        password: Option<String>,
    },
}

#[derive(Subcommand)]
pub enum Keys {
    Create {
        name: String,
        #[arg(long, default_value = "secret")]
        kind: String,
    },
    Drop {
        id: String,
    },
}

#[derive(Subcommand)]
pub enum Jobs {
    Show { id: String },
    Replay { id: String },
}

#[derive(Subcommand)]
pub enum Buckets {
    Create {
        name: String,
        #[arg(long)]
        public: bool,
    },
    Objects {
        name: String,
    },
    Drop {
        name: String,
    },
}

#[derive(Subcommand)]
pub enum Webhooks {
    Incoming,
    Outgoing,
    Received,
    Deliveries,
}

pub fn run(client: &Client, command: Command, as_json: bool) -> Result<(), String> {
    match command {
        Command::Doctor => doctor(client, as_json),
        Command::Open => {
            let url = format!("{}/studio", client.base);
            crate::api::open_browser(&url);
            output::ok(format!("Opened {url}"));
            Ok(())
        }
        Command::Overview => overview(client, as_json),
        Command::Tables { command } => tables(client, command, as_json),
        Command::Policies { command } => policies(client, command, as_json),
        Command::Rows { command } => rows(client, command, as_json),
        Command::Sql { sql, write } => show(
            client.post("/rest/v1/manage/sql", &json!({"sql": sql, "write": write})),
            true,
        ),
        Command::Logs { q, limit } => logs(client, q, limit, as_json),
        Command::Audit { action } => {
            let mut path = "/control/v1/audit?page=1".to_owned();
            if let Some(action) = action {
                path.push_str(&format!("&action={}", json::encode(&action)));
            }
            list_cmd(
                client.get(&path),
                as_json,
                &["at", "actor", "action", "target"],
            )
        }
        Command::Functions { command } => functions(client, command, as_json),
        Command::Users { command } => users(client, command, as_json),
        Command::Keys { command } => keys(client, command, as_json),
        Command::Jobs { command } => jobs(client, command, as_json),
        Command::Buckets { command } => buckets(client, command, as_json),
        Command::Webhooks { command } => webhooks(client, command, as_json),
        Command::Realtime => list_cmd(
            client.get("/realtime/v1/manage/channels"),
            as_json,
            &["pattern", "subscribe", "publish"],
        ),
        Command::Mail => show(client.get("/mail/v1/manage/mail/insights"), as_json),
        Command::Settings => show(client.get("/control/v1/settings"), as_json),
        _ => Ok(()),
    }
}

fn doctor(client: &Client, as_json: bool) -> Result<(), String> {
    let health = client.get("/healthz").map_err(|e| e.to_string())?;
    let overview = client
        .get("/control/v1/overview")
        .map_err(|e| e.to_string())?;
    if as_json {
        output::json_out(&json!({"health": health, "overview": overview}));
        return Ok(());
    }
    output::panel(
        "Doctor",
        &[
            ("api", client.base.clone()),
            ("health", "ok".into()),
            ("version", json::cell(&overview, "version")),
            ("tables", json::text(&overview, &["database", "tables"])),
            ("users", json::cell(&overview, "users")),
            ("functions", json::cell(&overview, "functions")),
        ],
    );
    Ok(())
}

fn overview(client: &Client, as_json: bool) -> Result<(), String> {
    let body = client
        .get("/control/v1/overview")
        .map_err(|e| e.to_string())?;
    if as_json {
        output::json_out(&body);
        return Ok(());
    }
    output::panel(
        "Overview",
        &[
            ("version", json::cell(&body, "version")),
            ("tables", json::text(&body, &["database", "tables"])),
            ("bytes", json::text(&body, &["database", "bytes"])),
            ("users", json::cell(&body, "users")),
            ("functions", json::cell(&body, "functions")),
            ("files", json::text(&body, &["files", "count"])),
            ("jobs waiting", json::text(&body, &["jobs", "waiting"])),
            ("jobs running", json::text(&body, &["jobs", "running"])),
        ],
    );
    Ok(())
}

fn tables(client: &Client, command: Option<Tables>, as_json: bool) -> Result<(), String> {
    match command {
        None => list_cmd(
            client.get("/rest/v1/manage/tables"),
            as_json,
            &["name", "rows", "exposed"],
        ),
        Some(Tables::Show { name }) => {
            show(client.get(&format!("/rest/v1/manage/tables/{name}")), true)
        }
        Some(Tables::Create { name, columns }) => {
            let columns: Vec<Value> = columns
                .iter()
                .map(|c| {
                    let (name, kind) = c.split_once(':').unwrap_or((c, "text"));
                    json!({"name": name, "type": kind})
                })
                .collect();
            show(
                client.post(
                    "/rest/v1/manage/tables",
                    &json!({"name": name, "columns": columns}),
                ),
                as_json,
            )
        }
        Some(Tables::Drop { name }) => {
            client
                .delete(&format!("/rest/v1/manage/tables/{name}"))
                .map_err(|e| e.to_string())?;
            output::ok(format!("Dropped {name}"));
            Ok(())
        }
    }
}

fn policies(client: &Client, command: Option<Policies>, as_json: bool) -> Result<(), String> {
    match command {
        None => list_cmd(
            client.get("/rest/v1/manage/policies"),
            as_json,
            &["name", "description"],
        ),
        Some(Policies::Create {
            name,
            condition,
            description,
        }) => {
            let condition: Value =
                serde_json::from_str(&condition).map_err(|e| format!("condition: {e}"))?;
            show(
                client.post(
                    "/rest/v1/manage/policies",
                    &json!({"name": name, "condition": condition, "description": description}),
                ),
                as_json,
            )
        }
        Some(Policies::Try { name, table }) => show(
            client.post(
                "/rest/v1/manage/policies/try",
                &json!({"policy": name, "table": table}),
            ),
            true,
        ),
        Some(Policies::Drop { name }) => {
            client
                .delete(&format!("/rest/v1/manage/policies/{name}"))
                .map_err(|e| e.to_string())?;
            output::ok(format!("Dropped {name}"));
            Ok(())
        }
    }
}

fn rows(client: &Client, command: Rows, as_json: bool) -> Result<(), String> {
    match command {
        Rows::List { table, q, limit } => {
            let mut path = format!("/rest/v1/{table}?per_page={limit}");
            if let Some(q) = q {
                path.push_str(&format!("&q={}", json::encode(&q)));
            }
            show(client.get(&path), true)
        }
        Rows::Get { table, id } => show(client.get(&format!("/rest/v1/{table}/{id}")), true),
        Rows::Insert { table, data } => {
            let data: Value = serde_json::from_str(&data).map_err(|e| format!("data: {e}"))?;
            show(
                client.post(&format!("/rest/v1/{table}"), &data),
                as_json || true,
            )
        }
        Rows::Delete { table, id } => {
            client
                .delete(&format!("/rest/v1/{table}/{id}"))
                .map_err(|e| e.to_string())?;
            output::ok(format!("Deleted {id}"));
            Ok(())
        }
    }
}

fn logs(client: &Client, q: Option<String>, limit: u32, as_json: bool) -> Result<(), String> {
    let mut path = format!("/control/v1/logs?limit={limit}");
    if let Some(q) = q {
        path.push_str(&format!("&q={}", json::encode(&q)));
    }
    list_cmd(
        client.get(&path),
        as_json,
        &["at", "status", "method", "path"],
    )
}

fn functions(client: &Client, command: Option<Functions>, as_json: bool) -> Result<(), String> {
    match command {
        None => list_cmd(
            client.get("/functions/v1/manage/functions"),
            as_json,
            &["name", "access", "updated_at"],
        ),
        Some(Functions::Show { name }) => show(
            client.get(&format!("/functions/v1/manage/functions/{name}")),
            true,
        ),
        Some(Functions::Deploy { file, name, access }) => {
            let source = fs::read_to_string(&file).map_err(|e| e.to_string())?;
            let name = name.unwrap_or_else(|| {
                file.file_stem()
                    .and_then(|s| s.to_str())
                    .unwrap_or("hello")
                    .to_owned()
            });
            let existing = client.get(&format!("/functions/v1/manage/functions/{name}"));
            let body = json!({"name": name, "source": source, "access": access});
            if existing.is_ok() {
                show(
                    client.patch(&format!("/functions/v1/manage/functions/{name}"), &body),
                    as_json,
                )
            } else {
                show(
                    client.post("/functions/v1/manage/functions", &body),
                    as_json,
                )
            }
        }
        Some(Functions::Invoke { name }) => show(
            client.post(&format!("/functions/v1/{name}"), &json!({})),
            true,
        ),
        Some(Functions::Check { file }) => {
            let source = fs::read_to_string(&file).map_err(|e| e.to_string())?;
            show(
                client.post(
                    "/functions/v1/manage/functions/check",
                    &json!({"source": source}),
                ),
                true,
            )
        }
        Some(Functions::Logs { name }) => {
            let mut path = "/functions/v1/manage/runs?per_page=20".to_owned();
            if let Some(name) = name {
                path.push_str(&format!("&function={name}"));
            }
            show(client.get(&path), true)
        }
        Some(Functions::Drop { name }) => {
            client
                .delete(&format!("/functions/v1/manage/functions/{name}"))
                .map_err(|e| e.to_string())?;
            output::ok(format!("Dropped {name}"));
            Ok(())
        }
    }
}

fn users(client: &Client, command: Option<Users>, as_json: bool) -> Result<(), String> {
    match command {
        None => list_cmd(
            client.get("/auth/v1/manage/users"),
            as_json,
            &["email", "id", "created_at"],
        ),
        Some(Users::Show { id }) => show(client.get(&format!("/auth/v1/manage/users/{id}")), true),
        Some(Users::Create { email, password }) => show(
            client.post(
                "/auth/v1/manage/users",
                &json!({"email": email, "password": password}),
            ),
            as_json,
        ),
    }
}

fn keys(client: &Client, command: Option<Keys>, as_json: bool) -> Result<(), String> {
    match command {
        None => list_cmd(
            client.get("/control/v1/keys"),
            as_json,
            &["name", "kind", "shown", "id"],
        ),
        Some(Keys::Create { name, kind }) => show(
            client.post("/control/v1/keys", &json!({"name": name, "kind": kind})),
            true,
        ),
        Some(Keys::Drop { id }) => {
            client
                .delete(&format!("/control/v1/keys/{id}"))
                .map_err(|e| e.to_string())?;
            output::ok("Key removed.");
            Ok(())
        }
    }
}

fn jobs(client: &Client, command: Option<Jobs>, as_json: bool) -> Result<(), String> {
    match command {
        None => list_cmd(
            client.get("/functions/v1/manage/runs?per_page=20"),
            as_json,
            &["id", "kind", "target", "state"],
        ),
        Some(Jobs::Show { id }) => {
            show(client.get(&format!("/functions/v1/manage/runs/{id}")), true)
        }
        Some(Jobs::Replay { id }) => show(
            client.post(
                &format!("/functions/v1/manage/runs/{id}/replay"),
                &json!({}),
            ),
            as_json,
        ),
    }
}

fn buckets(client: &Client, command: Option<Buckets>, as_json: bool) -> Result<(), String> {
    match command {
        None => list_cmd(
            client.get("/storage/v1/manage/buckets"),
            as_json,
            &["name", "public", "files", "bytes"],
        ),
        Some(Buckets::Create { name, public }) => show(
            client.post(
                "/storage/v1/manage/buckets",
                &json!({"name": name, "public": public}),
            ),
            as_json,
        ),
        Some(Buckets::Objects { name }) => show(
            client.get(&format!("/storage/v1/manage/buckets/{name}/objects")),
            true,
        ),
        Some(Buckets::Drop { name }) => {
            client
                .delete(&format!("/storage/v1/manage/buckets/{name}"))
                .map_err(|e| e.to_string())?;
            output::ok(format!("Dropped {name}"));
            Ok(())
        }
    }
}

fn webhooks(client: &Client, command: Option<Webhooks>, as_json: bool) -> Result<(), String> {
    match command.unwrap_or(Webhooks::Incoming) {
        Webhooks::Incoming => list_cmd(
            client.get("/webhooks/v1/manage/incoming"),
            as_json,
            &["name", "kind", "function"],
        ),
        Webhooks::Outgoing => list_cmd(
            client.get("/webhooks/v1/manage/outgoing"),
            as_json,
            &["url", "enabled", "id"],
        ),
        Webhooks::Received => show(client.get("/webhooks/v1/manage/received"), true),
        Webhooks::Deliveries => show(client.get("/webhooks/v1/manage/deliveries"), true),
    }
}

fn list_cmd(
    result: Result<Value, crate::api::Error>,
    as_json: bool,
    headers: &[&str],
) -> Result<(), String> {
    let body = result.map_err(|e| e.to_string())?;
    if as_json {
        output::json_out(&body);
        return Ok(());
    }
    let rows = json::list(&body)
        .iter()
        .map(|row| headers.iter().map(|h| json::cell(row, h)).collect())
        .collect::<Vec<_>>();
    output::table(headers, &rows);
    Ok(())
}

fn show(result: Result<Value, crate::api::Error>, _as_json: bool) -> Result<(), String> {
    let body = result.map_err(|e| e.to_string())?;
    output::json_out(&body);
    Ok(())
}
