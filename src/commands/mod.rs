//! Every command the CLI understands.

mod manage;
mod source;

use crate::{config, connect, local, output, session, tui};
use clap::{CommandFactory, Parser, Subcommand};
use clap_complete::{generate, Shell};
use std::{
    fs,
    io::{self, IsTerminal},
    path::PathBuf,
};

#[derive(Parser)]
#[command(
    name = "pawabase",
    version,
    about = "Start, connect and manage a Pawabase project",
    long_about = "Pawabase from the terminal. Start a local instance, connect with an access token or Cloud, manage the project, or open the terminal UI.",
    propagate_version = true,
    disable_help_subcommand = false
)]
pub struct Cli {
    /// The saved login to use
    #[arg(long, env = "PAWABASE_PROFILE", global = true)]
    pub profile: Option<String>,
    /// Print JSON instead of a table
    #[arg(long, global = true)]
    pub json: bool,
    #[command(subcommand)]
    pub command: Option<Command>,
}

#[derive(Subcommand)]
pub enum Command {
    /// Make a new project here and start it in Docker
    Init {
        #[arg(default_value = ".")]
        folder: PathBuf,
        /// The project's name
        #[arg(long)]
        name: Option<String>,
    },
    /// Start this project's container
    Start,
    /// Stop this project's container. The data stays
    Stop,
    /// What this folder and login are pointed at
    Status,
    /// Open the terminal UI
    Tui,
    /// Connect to a self-hosted project with an access token, or to Cloud in the browser
    Connect {
        /// A local or self-hosted address
        url: Option<String>,
        /// The project's secret key. Asked for when it is left out
        #[arg(long, env = "PAWABASE_KEY", hide_env_values = true)]
        token: Option<String>,
        /// Connect to Pawabase Cloud in the browser
        #[arg(long)]
        cloud: bool,
        #[arg(
            long,
            env = "PAWABASE_CLOUD_URL",
            default_value = "https://api.pawabase.com"
        )]
        cloud_url: String,
        #[arg(long)]
        project: Option<String>,
        #[arg(long)]
        no_browser: bool,
    },
    /// Forget the saved login
    Logout,
    /// Check the running project
    Doctor,
    /// Open Studio in the browser
    Open,
    /// The project at a glance
    Overview,
    /// Tables
    Tables {
        #[command(subcommand)]
        command: Option<manage::Tables>,
    },
    /// Policies
    Policies {
        #[command(subcommand)]
        command: Option<manage::Policies>,
    },
    /// Rows of a table
    Rows {
        #[command(subcommand)]
        command: manage::Rows,
    },
    /// Run SQL
    Sql {
        sql: String,
        #[arg(long)]
        write: bool,
    },
    /// Request logs
    Logs {
        #[arg(long)]
        q: Option<String>,
        #[arg(long, default_value = "50")]
        limit: u32,
    },
    /// The audit trail
    Audit {
        #[arg(long)]
        action: Option<String>,
    },
    /// Functions
    Functions {
        #[command(subcommand)]
        command: Option<manage::Functions>,
    },
    /// People of the project
    Users {
        #[command(subcommand)]
        command: Option<manage::Users>,
    },
    /// API keys
    Keys {
        #[command(subcommand)]
        command: Option<manage::Keys>,
    },
    /// Background jobs and function runs
    Jobs {
        #[command(subcommand)]
        command: Option<manage::Jobs>,
    },
    /// File buckets
    Buckets {
        #[command(subcommand)]
        command: Option<manage::Buckets>,
    },
    /// Incoming and outgoing webhooks
    Webhooks {
        #[command(subcommand)]
        command: Option<manage::Webhooks>,
    },
    /// Realtime channels
    Realtime,
    /// Mail log and insights
    Mail,
    /// Project settings
    Settings,
    /// Shell completions
    Completions { shell: Shell },
}

pub fn run(cli: Cli) -> Result<(), String> {
    let profile = config::profile_name(cli.profile.as_deref());
    match cli.command {
        None => {
            if std::io::stdout().is_terminal() && session::client(&profile).is_ok() {
                tui::run(&profile)
            } else {
                output::help();
                Ok(())
            }
        }
        Some(Command::Init { folder, name }) => init(folder, name, &profile),
        Some(Command::Start) => start_local(&profile),
        Some(Command::Stop) => {
            local::stop(&session::instance_name())?;
            output::ok("Stopped.");
            Ok(())
        }
        Some(Command::Status) => status(&profile),
        Some(Command::Tui) => tui::run(&profile),
        Some(Command::Connect {
            url,
            token,
            cloud,
            cloud_url,
            project,
            no_browser,
        }) => {
            if cloud {
                connect::cloud(&cloud_url, &profile, project.as_deref(), !no_browser)
            } else {
                let url = url
                    .or_else(|| std::env::var("PAWABASE_URL").ok())
                    .or_else(|| {
                        config::find_project()
                            .map(|(_, p)| p.url)
                            .filter(|u| !u.is_empty())
                    })
                    .or_else(|| {
                        config::current(&profile)
                            .map(|p| p.url)
                            .filter(|u| !u.is_empty())
                    })
                    .unwrap_or_else(|| "http://127.0.0.1:8000".into());
                let token = match token.filter(|t| !t.is_empty()) {
                    Some(token) => token,
                    None => connect::ask_token()?,
                };
                connect::hosted(&url, &token, &profile)
            }
        }
        Some(Command::Logout) => {
            config::forget(&profile);
            output::ok("Logged out.");
            Ok(())
        }
        Some(Command::Completions { shell }) => {
            let mut cmd = Cli::command();
            generate(shell, &mut cmd, "pawabase", &mut io::stdout());
            Ok(())
        }
        Some(other) => {
            let client = session::client(&profile)?;
            manage::run(&client, other, cli.json)
        }
    }
}

fn init(folder: PathBuf, name: Option<String>, profile: &str) -> Result<(), String> {
    fs::create_dir_all(&folder).map_err(|e| e.to_string())?;
    let folder = folder.canonicalize().unwrap_or(folder);
    let name = name.unwrap_or_else(|| {
        folder
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("app")
            .to_owned()
    });
    output::banner();
    output::heading(&format!("Starting {name}"));
    let instance = local::start(&name)?;
    local::scaffold(&folder, &name, &instance.url)?;
    connect::hosted(&instance.url, &instance.secret_key, profile)?;
    local::print_ready(&instance);
    Ok(())
}

fn start_local(profile: &str) -> Result<(), String> {
    output::heading("Starting the local instance");
    let instance = local::start(&session::instance_name())?;
    connect::hosted(&instance.url, &instance.secret_key, profile)?;
    local::print_ready(&instance);
    Ok(())
}

fn status(profile: &str) -> Result<(), String> {
    output::banner();
    let mut rows = Vec::new();
    if let Some((_, project)) = config::find_project() {
        rows.push(("project", project.name.clone()));
        if !project.url.is_empty() {
            rows.push(("url", project.url.clone()));
        }
        rows.push(("instance", local::status(&project.name)));
    }
    match config::current(profile) {
        Some(login) => {
            rows.push(("login", format!("{profile} ({})", login.kind)));
            rows.push(("api", login.url));
            if let Some(project) = login.project {
                rows.push(("cloud", project));
            }
        }
        None => rows.push(("login", "none. Run pawabase connect.".into())),
    }
    output::panel("Status", &rows);
    Ok(())
}
