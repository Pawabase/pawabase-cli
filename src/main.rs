//! `pawabase`: build and deploy Pawabase apps written in `.pwa`.

mod api;
mod config;
mod folder;
mod output;

use std::collections::BTreeMap;
use std::io::{IsTerminal, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use clap::{Args, Parser, Subcommand};
use serde_json::{json, Value};

use api::{Client, Error};
use output::dim;

#[derive(Parser)]
#[command(
    name = "pawabase",
    version,
    about = "Build and deploy Pawabase apps written in .pwa",
    propagate_version = true
)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Args, Clone, Default)]
struct Target {
    /// The Pawabase API address, such as https://api.pawabase.com
    #[arg(long, env = "PAWABASE_URL", global = true)]
    url: Option<String>,
    /// The environment to work on
    #[arg(long, env = "PAWABASE_ENV", global = true)]
    env: Option<String>,
    /// A secret key with Code: read and Code: write. Prefer `pawabase login` or PAWABASE_KEY, which keep it out of your shell history
    #[arg(long, env = "PAWABASE_KEY", global = true, hide_env_values = true)]
    key: Option<String>,
    /// The saved login to use
    #[arg(long, env = "PAWABASE_PROFILE", global = true, default_value = config::DEFAULT_PROFILE)]
    profile: String,
}

#[derive(Args, Default)]
struct Values {
    /// A value for one of the app's `variable` declarations, as NAME=value. PAWABASE_VAR_NAME works too
    #[arg(long = "var", value_name = "NAME=value")]
    vars: Vec<String>,
}

#[derive(Subcommand)]
enum Command {
    /// Save the API address, environment and key for this machine
    Login {
        #[command(flatten)]
        target: Target,
    },
    /// Forget a saved login
    Logout {
        #[command(flatten)]
        target: Target,
    },
    /// Show which API, environment and key a folder would use
    Status {
        #[arg(default_value = ".")]
        folder: PathBuf,
        #[command(flatten)]
        target: Target,
    },
    /// Start a new app in a folder
    Init {
        #[arg(default_value = ".")]
        folder: PathBuf,
        /// The app's name
        #[arg(long)]
        name: Option<String>,
    },
    /// Write the environment's code into a folder
    Pull {
        #[arg(default_value = ".")]
        folder: PathBuf,
        /// Also write up to 200 rows of each table as `seed` declarations
        #[arg(long)]
        data: bool,
        #[command(flatten)]
        target: Target,
    },
    /// Show what deploying the folder would change, changing nothing
    Plan {
        #[arg(default_value = ".")]
        folder: PathBuf,
        #[command(flatten)]
        values: Values,
        #[command(flatten)]
        target: Target,
    },
    /// Make the environment match the folder
    Deploy {
        #[arg(default_value = ".")]
        folder: PathBuf,
        /// Deploy changes that delete things or lose data without asking
        #[arg(long, short)]
        yes: bool,
        /// A note kept with the deploy in its history
        #[arg(long, default_value = "")]
        note: String,
        #[command(flatten)]
        values: Values,
        #[command(flatten)]
        target: Target,
    },
    /// Install the app into an environment that is still empty, with its seed rows
    Install {
        #[arg(default_value = ".")]
        folder: PathBuf,
        #[command(flatten)]
        values: Values,
        #[command(flatten)]
        target: Target,
    },
    /// List the environment's recent deploys
    History {
        #[command(flatten)]
        target: Target,
    },
    /// Put the code back as it was before a deploy
    Rollback {
        /// The deploy to undo, from `pawabase history`
        deploy: String,
        #[arg(long, short)]
        yes: bool,
        #[command(flatten)]
        target: Target,
    },
}

type Outcome = Result<ExitCode, String>;

fn main() -> ExitCode {
    let cli = Cli::parse();
    let result = match cli.command {
        Command::Login { target } => login(target),
        Command::Logout { target } => logout(&target),
        Command::Status { folder, target } => status(&folder, target),
        Command::Init { folder, name } => init(&folder, name),
        Command::Pull {
            folder,
            data,
            target,
        } => pull(&folder, data, target),
        Command::Plan {
            folder,
            values,
            target,
        } => plan(&folder, &values, target),
        Command::Deploy {
            folder,
            yes,
            note,
            values,
            target,
        } => deploy(&folder, yes, &note, &values, target),
        Command::Install {
            folder,
            values,
            target,
        } => install(&folder, &values, target),
        Command::History { target } => history(target),
        Command::Rollback {
            deploy,
            yes,
            target,
        } => rollback(&deploy, yes, target),
    };
    match result {
        Ok(code) => code,
        Err(message) => {
            eprintln!("pawabase: {message}");
            ExitCode::FAILURE
        }
    }
}

/// The URL, environment and key to use, each from the first place that has it.
struct Resolved {
    url: String,
    env: String,
    key: String,
}

fn resolve(target: &Target, folder: Option<&Path>) -> Result<Resolved, String> {
    let saved = config::load()
        .profiles
        .get(&target.profile)
        .cloned()
        .unwrap_or_default();
    let state = folder.map(folder::state).unwrap_or_default();
    let pick = |given: &Option<String>, here: Option<String>, profile: Option<String>| {
        given
            .clone()
            .filter(|v| !v.is_empty())
            .or(here)
            .or(profile)
            .filter(|v| !v.is_empty())
    };
    let url = pick(&target.url, state.url, Some(saved.url));
    let env = pick(&target.env, state.env, saved.env);
    let key = pick(&target.key, None, Some(saved.key));
    match (url, env, key) {
        (Some(url), Some(env), Some(key)) => Ok(Resolved { url, env, key }),
        (url, env, key) => {
            let missing: Vec<&str> = [
                ("the API address (--url)", url.is_none()),
                ("the environment (--env)", env.is_none()),
                ("a key", key.is_none()),
            ]
            .into_iter()
            .filter_map(|(what, gone)| gone.then_some(what))
            .collect();
            Err(format!("missing {}: run `pawabase login`, or set PAWABASE_URL, PAWABASE_ENV and PAWABASE_KEY", missing.join(", ")))
        }
    }
}

fn changes(n: usize) -> String {
    if n == 1 {
        "1 change".into()
    } else {
        format!("{n} changes")
    }
}

fn client(r: &Resolved) -> Client {
    Client::new(&r.url, &r.env, &r.key)
}

fn variables(values: &Values) -> Result<BTreeMap<String, String>, String> {
    let mut found: BTreeMap<String, String> = std::env::vars()
        .filter_map(|(k, v)| {
            k.strip_prefix("PAWABASE_VAR_")
                .map(|name| (name.to_string(), v))
        })
        .collect();
    for pair in &values.vars {
        let (name, value) = pair
            .split_once('=')
            .ok_or_else(|| format!("--var takes NAME=value, not `{pair}`"))?;
        found.insert(name.to_string(), value.to_string());
    }
    Ok(found)
}

fn ask(question: &str) -> bool {
    if !std::io::stdin().is_terminal() {
        return false;
    }
    print!("{question} [y/N] ");
    let _ = std::io::stdout().flush();
    let mut answer = String::new();
    std::io::stdin().read_line(&mut answer).is_ok()
        && matches!(answer.trim(), "y" | "Y" | "yes" | "Yes")
}

fn prompt(label: &str) -> Result<String, String> {
    print!("{label}: ");
    let _ = std::io::stdout().flush();
    let mut answer = String::new();
    std::io::stdin()
        .read_line(&mut answer)
        .map_err(|e| e.to_string())?;
    Ok(answer.trim().to_string())
}

/// Print a refusal the way a person can act on it, and turn it into the CLI's error.
fn explain(error: Error) -> String {
    let Error::Refused(r) = error else {
        return error.to_string();
    };
    output::problems(r.body.get("errors"));
    match r.code.as_str() {
        "stale" => format!("{}\n  Someone changed the environment since your last pull. Run `pawabase pull` (your edits are overwritten, so commit them first) and deploy again.", r.message),
        "invalid_code" => "the files have problems (above); nothing was changed".to_string(),
        _ => {
            if let Some(failed) = r.body.get("failed") {
                let applied = r.body.get("applied").and_then(Value::as_array).map(Vec::len).unwrap_or(0);
                return format!("{}\n  {} made before {} failed.", r.message, changes(applied), output::change(failed).trim());
            }
            format!("error {}: {}", r.status, r.message)
        }
    }
}

fn login(mut target: Target) -> Outcome {
    let mut credentials = config::load();
    let saved = credentials
        .profiles
        .get(&target.profile)
        .cloned()
        .unwrap_or_default();
    if target.url.is_none() {
        let shown = if saved.url.is_empty() {
            String::new()
        } else {
            format!(" [{}]", saved.url)
        };
        let given = prompt(&format!("API address{shown}"))?;
        target.url = Some(if given.is_empty() {
            saved.url.clone()
        } else {
            given
        });
    }
    if target.env.is_none() {
        let shown = saved
            .env
            .as_deref()
            .map(|e| format!(" [{e}]"))
            .unwrap_or_default();
        let given = prompt(&format!("Environment{shown}"))?;
        target.env = Some(if given.is_empty() {
            saved.env.clone().unwrap_or_default()
        } else {
            given
        });
    }
    if target.key.is_none() {
        let key = if std::io::stdin().is_terminal() {
            rpassword::prompt_password("Secret key (hidden): ").map_err(|e| e.to_string())?
        } else {
            let mut line = String::new();
            std::io::stdin()
                .read_line(&mut line)
                .map_err(|e| e.to_string())?;
            line
        };
        target.key = Some(key.trim().to_string());
    }
    let r = resolve(&target, None)?;
    client(&r).get("/history").map_err(explain)?;
    credentials.profiles.insert(
        target.profile.clone(),
        config::Profile {
            url: r.url.clone(),
            env: Some(r.env.clone()),
            key: r.key.clone(),
        },
    );
    let path = config::save(&credentials)?;
    println!(
        "Logged in to {} as {} ({}).",
        r.env,
        config::masked(&r.key),
        r.url
    );
    println!("{}", dim(&format!("Saved in {}", path.display())));
    Ok(ExitCode::SUCCESS)
}

fn logout(target: &Target) -> Outcome {
    let mut credentials = config::load();
    if credentials.profiles.remove(&target.profile).is_none() {
        println!("No saved login called `{}`.", target.profile);
        return Ok(ExitCode::SUCCESS);
    }
    config::save(&credentials)?;
    println!("Forgot `{}`.", target.profile);
    Ok(ExitCode::SUCCESS)
}

fn status(folder: &Path, target: Target) -> Outcome {
    let r = resolve(&target, Some(folder))?;
    println!("API          {}", r.url);
    println!("Environment  {}", r.env);
    println!("Key          {}", config::masked(&r.key));
    if let Some(revision) = folder::state(folder).revision {
        println!("Pulled at    {revision}");
    }
    Ok(ExitCode::SUCCESS)
}

fn init(folder: &Path, name: Option<String>) -> Outcome {
    std::fs::create_dir_all(folder)
        .map_err(|e| format!("can't create {}: {e}", folder.display()))?;
    if folder::read(folder).is_ok() {
        return Err(format!("{} already has .pwa files", folder.display()));
    }
    let name = name.unwrap_or_else(|| {
        let dir = std::fs::canonicalize(folder).unwrap_or_else(|_| folder.to_path_buf());
        dir.file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| "My app".into())
    });
    let project = format!(
        "project \"{}\" {{\n    description: \"\"\n    version: \"0.1.0\"\n    environments: [\"development\", \"production\"]\n}}\n",
        name.replace('"', "'")
    );
    let tables = "resource notes {\n    description: \"Notes people write\"\n    fields {\n        title  string  required\n        body   text\n    }\n    operations: {\n        list: { enabled: true, policy: \"authenticated\" }\n        get: { enabled: true, policy: \"authenticated\" }\n        create: { enabled: true, policy: \"authenticated\" }\n        update: { enabled: true, policy: \"authenticated\" }\n        delete: { enabled: true, policy: \"authenticated\" }\n    }\n}\n";
    std::fs::write(folder.join("project.pwa"), project).map_err(|e| e.to_string())?;
    std::fs::write(folder.join("tables.pwa"), tables).map_err(|e| e.to_string())?;
    println!("Wrote project.pwa and tables.pwa to {}.", folder.display());
    println!("Next: `pawabase login`, then `pawabase plan` and `pawabase install` (an empty environment) or `pawabase deploy`.");
    Ok(ExitCode::SUCCESS)
}

/// The revision the folder was pulled at, but only when deploying back to that environment: a folder pulled from
/// staging and deployed to production has no revision of production's, and sending staging's would always be stale.
fn revision_for(folder: &Path, r: &Resolved) -> Option<String> {
    let state = folder::state(folder);
    // A file that names no environment (written by an older tool) is taken to be for this one.
    let same_env = state.env.as_deref().is_none_or(|env| env == r.env);
    let same_api = state
        .url
        .as_deref()
        .is_none_or(|url| url.trim_end_matches('/') == r.url.trim_end_matches('/'));
    if same_env && same_api {
        state.revision
    } else {
        None
    }
}

fn files_of(result: &Value) -> Result<BTreeMap<String, String>, String> {
    serde_json::from_value(result.get("files").cloned().unwrap_or(json!({}))).map_err(|_| {
        "the server sent files in a shape this version does not know: update pawabase".to_string()
    })
}

/// Keep the environment, URL and revision with the folder, so the next command there needs no flags.
fn remember(folder: &Path, r: &Resolved, result: &Value) -> Result<(), String> {
    let mut state = folder::state(folder);
    state.url = Some(r.url.clone());
    state.env = Some(r.env.clone());
    if let Some(revision) = result.get("revision").and_then(Value::as_str) {
        state.revision = Some(revision.to_string());
    }
    folder::save_state(folder, &state)
}

fn pull(folder: &Path, data: bool, target: Target) -> Outcome {
    let r = resolve(&target, Some(folder))?;
    let result = client(&r)
        .get(if data { "?data=true" } else { "" })
        .map_err(explain)?;
    let files = files_of(&result)?;
    folder::write(folder, &files)?;
    remember(folder, &r, &result)?;
    println!(
        "Pulled {} files from {} into {}.",
        files.len(),
        r.env,
        folder.display()
    );
    Ok(ExitCode::SUCCESS)
}

fn plan(folder: &Path, values: &Values, target: Target) -> Outcome {
    let r = resolve(&target, Some(folder))?;
    let files = folder::read(folder)?;
    let report = client(&r)
        .post(
            "/plan",
            &json!({"files": files, "variables": variables(values)?}),
        )
        .map_err(explain)?;
    output::problems(report.get("errors"));
    output::problems(report.get("warnings"));
    if !report.get("ok").and_then(Value::as_bool).unwrap_or(false) {
        eprintln!("The files have problems; deploying them would change nothing.");
        return Ok(ExitCode::FAILURE);
    }
    let count = output::changes(report.get("changes"));
    if count == 0 {
        println!("Nothing to change in {}.", r.env);
    } else {
        let destructive = report
            .get("changes")
            .and_then(Value::as_array)
            .map(|c| {
                c.iter()
                    .filter(|c| c.get("destructive").and_then(Value::as_bool) == Some(true))
                    .count()
            })
            .unwrap_or(0);
        let warn = if destructive > 0 {
            format!(", {destructive} of them deleting things or losing data")
        } else {
            String::new()
        };
        println!(
            "{} to {}{warn}. Run `pawabase deploy` to make them.",
            changes(count),
            r.env
        );
    }
    Ok(ExitCode::SUCCESS)
}

fn deploy(folder: &Path, yes: bool, note: &str, values: &Values, target: Target) -> Outcome {
    let r = resolve(&target, Some(folder))?;
    let files = folder::read(folder)?;
    let mut body = json!({
        "files": files,
        "variables": variables(values)?,
        "revision": revision_for(folder, &r),
        "allow_destructive": yes,
        "note": note,
    });
    let api = client(&r);
    let result = match api.post("/deploy", &body) {
        Err(Error::Refused(refusal)) if refusal.code == "confirm_destructive" => {
            println!("This deploy deletes things or loses data:");
            output::changes(refusal.body.get("changes"));
            if !ask(&format!("Deploy to {} anyway?", r.env)) {
                return Err("nothing was deployed (pass --yes to confirm without asking)".into());
            }
            body["allow_destructive"] = json!(true);
            api.post("/deploy", &body).map_err(explain)?
        }
        other => other.map_err(explain)?,
    };
    folder::write(folder, &files_of(&result)?)?;
    remember(folder, &r, &result)?;
    let applied = output::changes(result.get("applied"));
    output::revealed(result.get("revealed"));
    println!("Deployed {} to {}.", changes(applied), r.env);
    Ok(ExitCode::SUCCESS)
}

fn install(folder: &Path, values: &Values, target: Target) -> Outcome {
    let r = resolve(&target, Some(folder))?;
    let files = folder::read(folder)?;
    let result = client(&r)
        .post(
            "/install",
            &json!({"files": files, "variables": variables(values)?}),
        )
        .map_err(explain)?;
    output::revealed(result.get("revealed"));
    let counts = output::counts(result.get("counts"));
    println!(
        "Installed into {}{}.",
        r.env,
        if counts.is_empty() {
            String::new()
        } else {
            format!(": {counts}")
        }
    );
    // Pull what was installed, so the folder and its revision match the environment for the next deploy.
    let pulled = client(&r).get("").map_err(explain)?;
    folder::write(folder, &files_of(&pulled)?)?;
    remember(folder, &r, &pulled)?;
    Ok(ExitCode::SUCCESS)
}

fn history(target: Target) -> Outcome {
    let r = resolve(&target, Some(Path::new(".")))?;
    let result = client(&r).get("/history").map_err(explain)?;
    let rows = result
        .get("data")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    if rows.is_empty() {
        println!("Nothing has been deployed to {} yet.", r.env);
    }
    for row in rows {
        let field = |k: &str| {
            row.get(k)
                .map(|v| {
                    v.as_str()
                        .map(str::to_string)
                        .unwrap_or_else(|| v.to_string())
                })
                .unwrap_or_default()
        };
        let count = row
            .get("changes")
            .and_then(Value::as_array)
            .map(Vec::len)
            .unwrap_or(0);
        let note = field("note");
        println!(
            "{}  {}  {:>11}  {}{}",
            field("id"),
            field("at").get(..19).unwrap_or(""),
            changes(count),
            field("actor"),
            if note.is_empty() {
                String::new()
            } else {
                format!("  {}", dim(&note))
            }
        );
    }
    Ok(ExitCode::SUCCESS)
}

fn rollback(deploy_id: &str, yes: bool, target: Target) -> Outcome {
    let r = resolve(&target, Some(Path::new(".")))?;
    let api = client(&r);
    let path = format!("/history/{deploy_id}/rollback");
    let result = match api.post(&path, &json!({"allow_destructive": yes})) {
        Err(Error::Refused(refusal)) if refusal.code == "confirm_destructive" => {
            println!("Rolling back deletes things or loses data:");
            output::changes(refusal.body.get("changes"));
            if !ask(&format!("Roll back {} anyway?", r.env)) {
                return Err("nothing was changed (pass --yes to confirm without asking)".into());
            }
            api.post(&path, &json!({"allow_destructive": true}))
                .map_err(explain)?
        }
        other => other.map_err(explain)?,
    };
    let applied = output::changes(result.get("applied"));
    println!(
        "Rolled back {} ({}). Run `pawabase pull` to update your folder.",
        r.env,
        changes(applied)
    );
    Ok(ExitCode::SUCCESS)
}
