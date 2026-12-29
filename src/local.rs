//! A Pawabase on this computer: one Docker container for each project, with its database inside.

use crate::{config, output};
use serde_json::json;
use std::{
    env, fs,
    net::TcpListener,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    thread,
    time::{Duration, Instant},
};

pub struct Instance {
    pub name: String,
    pub dir: PathBuf,
    pub url: String,
    pub secret_key: String,
    pub admin_email: String,
    #[allow(dead_code)]
    pub admin_password: String,
}

pub fn dir_for(name: &str) -> PathBuf {
    config::data_dir().join("instances").join(name)
}

/// The image a project runs, unless `PAWABASE_IMAGE` names another.
const IMAGE: &str = "pawabase/pawabase:2.3.0";
/// Put on the containers made here, so one made by something else is never touched.
const LABEL: &str = "com.pawabase.cli";

fn image() -> String {
    env::var("PAWABASE_IMAGE")
        .ok()
        .filter(|i| !i.is_empty())
        .unwrap_or_else(|| IMAGE.to_owned())
}

/// The name of a project's container and of its volume. Docker allows fewer characters than a
/// folder name does.
fn container(name: &str) -> String {
    let safe: String = name
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || "_.-".contains(c) {
                c
            } else {
                '-'
            }
        })
        .collect();
    format!("pawabase-{safe}")
}

pub fn start(name: &str) -> Result<Instance, String> {
    require_docker()?;
    let dir = dir_for(name);
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let env_path = dir.join(".env");
    if !env_path.exists() {
        write_env(&dir)?;
    }
    let env = read_env(&env_path)?;
    let image = image();
    ensure_image(&image)?;
    ensure_container(&container(name), &image, &env_path, env.port)?;
    wait_up(&container(name), &env.url)?;
    Ok(Instance {
        name: name.to_owned(),
        dir,
        url: env.url,
        secret_key: env.secret_key,
        admin_email: env.admin_email,
        admin_password: env.admin_password,
    })
}

/// Stops the container. The data stays in its volume.
pub fn stop(name: &str) -> Result<(), String> {
    require_docker()?;
    let container = container(name);
    if inspect(&container, "{{.Id}}").is_none() {
        return Err(format!("{name} has no local instance."));
    }
    docker(&["stop", &container]).map(|_| ())
}

pub fn status(name: &str) -> String {
    let env = read_env(&dir_for(name).join(".env")).ok();
    match env {
        Some(env) if health(&env.url) => format!("{} is up at {}", name, env.url),
        Some(env) => format!("{} is not answering at {}", name, env.url),
        None => format!("{name} has not been started yet"),
    }
}

struct Env {
    url: String,
    port: u16,
    admin_email: String,
    admin_password: String,
    secret_key: String,
}

/// The settings of a new project. The container reads this file, so no value is on a command line.
fn write_env(dir: &Path) -> Result<(), String> {
    let port = free_port(8000)?;
    let text = format!(
        "PORT={port}\nPUBLIC_URL=http://127.0.0.1:{port}\nPAWABASE_SECRET={}\n\
         PUBLISHABLE_KEY=pb_pk_{}\nSECRET_KEY=pb_sk_{}\n\
         ADMIN_EMAIL=admin@example.com\nADMIN_PASSWORD={}\n",
        word(48)?,
        word(32)?,
        word(32)?,
        word(16)?,
    );
    let mut options = fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    use std::io::Write;
    options
        .open(dir.join(".env"))
        .and_then(|mut file| file.write_all(text.as_bytes()))
        .map_err(|e| e.to_string())
}

fn read_env(path: &Path) -> Result<Env, String> {
    let text = fs::read_to_string(path).map_err(|_| "this instance has no .env yet".to_string())?;
    let get = |key: &str| {
        text.lines()
            .find_map(|line| line.strip_prefix(&format!("{key}=")).map(str::to_owned))
            .unwrap_or_default()
    };
    Ok(Env {
        url: get("PUBLIC_URL"),
        port: get("PORT").parse().unwrap_or(8000),
        admin_email: get("ADMIN_EMAIL"),
        admin_password: get("ADMIN_PASSWORD"),
        secret_key: get("SECRET_KEY"),
    })
}

/// Says which of the two is wrong: Docker is not there, or it is not running.
fn require_docker() -> Result<(), String> {
    let status = Command::new("docker")
        .args(["info"])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
    match status {
        Ok(status) if status.success() => Ok(()),
        Ok(_) => Err("Docker is installed but not running. Start it (Docker Desktop, or `colima start`), then try again.".into()),
        Err(_) => Err("Docker is needed to run Pawabase on this computer. Install it from https://docs.docker.com/get-docker/ and try again.".into()),
    }
}

/// Runs a Docker command, and gives back what Docker said when it fails.
fn docker(args: &[&str]) -> Result<String, String> {
    let output = Command::new("docker")
        .args(args)
        .output()
        .map_err(|e| format!("docker: {e}"))?;
    if output.status.success() {
        Ok(String::from_utf8_lossy(&output.stdout).trim().to_owned())
    } else {
        Err(format!(
            "docker {}: {}",
            args[0],
            String::from_utf8_lossy(&output.stderr).trim()
        ))
    }
}

fn inspect(container: &str, format: &str) -> Option<String> {
    docker(&["container", "inspect", "-f", format, container]).ok()
}

fn ensure_image(image: &str) -> Result<(), String> {
    if docker(&["image", "inspect", "-f", "{{.Id}}", image]).is_ok() {
        return Ok(());
    }
    output::say(format!("Downloading {image}. This happens once."));
    // Docker's own progress is shown; with --json it goes to stderr, so the answer stays clean.
    let status = Command::new("docker")
        .args(["pull", image])
        .stdout(std::io::stderr())
        .status()
        .map_err(|e| format!("docker: {e}"))?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("Docker could not download {image}."))
    }
}

/// Starts the project's container, making it first if there is none. One made from another image
/// is made again; the data is in the volume, not in the container.
fn ensure_container(name: &str, image: &str, env_path: &Path, port: u16) -> Result<(), String> {
    if let Some(found) = inspect(
        name,
        &format!("{{{{index .Config.Labels \"{LABEL}\"}}}} {{{{.Config.Image}}}}"),
    ) {
        let Some(was) = found.strip_prefix("1 ") else {
            return Err(format!("A container called {name} is already there and this command did not make it. If an older CLI made it, save its data, remove it with `docker rm {name}`, and start again."));
        };
        if was == image {
            return docker(&["start", name]).map(|_| ());
        }
        docker(&["rm", "-f", name])?;
    }
    let env_file = env_path.to_string_lossy();
    let publish = format!("127.0.0.1:{port}:8000");
    let volume = format!("{name}:/data");
    let label = format!("{LABEL}=1");
    docker(&[
        "run",
        "-d",
        "--name",
        name,
        "--label",
        &label,
        "--env-file",
        &env_file,
        "-p",
        &publish,
        "-v",
        &volume,
        image,
    ])
    .map(|_| ())
}

fn wait_up(container: &str, url: &str) -> Result<(), String> {
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(120) {
        if health(url) {
            return Ok(());
        }
        if inspect(container, "{{.State.Running}}").as_deref() != Some("true") {
            return Err(format!(
                "Pawabase stopped while starting. See: docker logs {container}"
            ));
        }
        thread::sleep(Duration::from_millis(500));
    }
    Err(format!(
        "Pawabase did not answer at {url}. See: docker logs {container}"
    ))
}

fn health(url: &str) -> bool {
    ureq::get(format!("{}/healthz", url.trim_end_matches('/')))
        .config()
        .timeout_global(Some(Duration::from_secs(2)))
        .build()
        .call()
        .map(|r| r.status().as_u16() == 200)
        .unwrap_or(false)
}

fn free_port(from: u16) -> Result<u16, String> {
    for port in from..from + 200 {
        if TcpListener::bind(("127.0.0.1", port)).is_ok() {
            return Ok(port);
        }
    }
    Err("no free port".into())
}

fn word(n: usize) -> Result<String, String> {
    let mut buf = vec![0u8; n.div_ceil(2)];
    getrandom::fill(&mut buf).map_err(|e| format!("no random numbers: {e}"))?;
    Ok(buf.iter().map(|b| format!("{b:02x}")).collect::<String>()[..n].to_owned())
}

pub fn scaffold(folder: &Path, name: &str, url: &str) -> Result<(), String> {
    fs::create_dir_all(folder.join("functions")).map_err(|e| e.to_string())?;
    config::write_project(
        folder,
        &config::Project {
            name: name.to_owned(),
            url: url.to_owned(),
        },
    );
    let hello = folder.join("functions").join("hello.ts");
    if !hello.exists() {
        fs::write(
            hello,
            "export default async (req: Request, ctx) => {\n  return { hello: \"world\", user: ctx.user?.id ?? null };\n};\n",
        )
        .map_err(|e| e.to_string())?;
    }
    let ignore = folder.join(".gitignore");
    if !ignore.exists() {
        fs::write(ignore, ".pawabase/\n").ok();
    }
    let _ = json!({});
    Ok(())
}

pub fn print_ready(instance: &Instance) {
    output::panel(
        "Ready",
        &[
            ("instance", instance.name.clone()),
            ("api", instance.url.clone()),
            ("studio", format!("{}/studio", instance.url)),
            ("admin", instance.admin_email.clone()),
            ("secrets", format!("{}/.env", instance.dir.display())),
            ("next", "pawabase tui".into()),
        ],
    );
    output::say("");
    output::ok("This machine is connected. Open the terminal UI with pawabase tui.");
}
