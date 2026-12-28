//! Starting a Pawabase on this computer: Postgres, then the server.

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

pub fn start(name: &str) -> Result<Instance, String> {
    let dir = dir_for(name);
    fs::create_dir_all(dir.join("data")).map_err(|e| e.to_string())?;
    let env_path = dir.join(".env");
    if !env_path.exists() {
        write_env(&dir, name)?;
    }
    let env = read_env(&env_path)?;
    start_postgres(&dir, &env)?;
    start_server(&dir, &env)?;
    wait_up(&env.url)?;
    Ok(Instance {
        name: name.to_owned(),
        dir,
        url: env.url,
        secret_key: env.secret_key,
        admin_email: env.admin_email,
        admin_password: env.admin_password,
    })
}

pub fn stop(name: &str) -> Result<(), String> {
    let dir = dir_for(name);
    stop_pid(&dir.join("pawabase.pid"));
    if dir.join("pg").exists() {
        if let Some(pg_ctl) = find_bin(&["pg_ctl"]) {
            let _ = Command::new(pg_ctl)
                .args(["-D", dir.join("pg").to_str().unwrap(), "stop", "-m", "fast"])
                .status();
        }
    }
    let container = format!("pawabase-{name}");
    let _ = Command::new("docker")
        .args(["stop", &container])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
    Ok(())
}

pub fn status(name: &str) -> String {
    let dir = dir_for(name);
    let env = read_env(&dir.join(".env")).ok();
    match env {
        Some(env) if health(&env.url) => format!("{} is up at {}", name, env.url),
        Some(env) => format!("{} is not answering at {}", name, env.url),
        None => format!("{name} has not been started yet"),
    }
}

struct Env {
    url: String,
    port: u16,
    pg_port: u16,
    secret: String,
    password: String,
    admin_email: String,
    admin_password: String,
    publishable: String,
    secret_key: String,
}

fn write_env(dir: &Path, name: &str) -> Result<(), String> {
    let port = free_port(8000)?;
    let pg_port = free_port(5432)?;
    let text = format!(
        "NAME={name}\nPORT={port}\nPG_PORT={pg_port}\nPUBLIC_URL=http://127.0.0.1:{port}\n\
         POSTGRES_PASSWORD={}\nPAWABASE_SECRET={}\nPUBLISHABLE_KEY=pb_pk_{}\nSECRET_KEY=pb_sk_{}\n\
         ADMIN_EMAIL=admin@example.com\nADMIN_PASSWORD={}\n",
        word(32),
        word(48),
        word(32),
        word(32),
        word(16),
    );
    fs::write(dir.join(".env"), text).map_err(|e| e.to_string())?;
    Ok(())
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
        pg_port: get("PG_PORT").parse().unwrap_or(5432),
        secret: get("PAWABASE_SECRET"),
        password: get("POSTGRES_PASSWORD"),
        admin_email: get("ADMIN_EMAIL"),
        admin_password: get("ADMIN_PASSWORD"),
        publishable: get("PUBLISHABLE_KEY"),
        secret_key: get("SECRET_KEY"),
    })
}

fn start_postgres(dir: &Path, env: &Env) -> Result<(), String> {
    if postgres_up(env.pg_port) {
        return Ok(());
    }
    if docker_ok() {
        return start_postgres_docker(dir, env);
    }
    start_postgres_local(dir, env)
}

fn start_postgres_docker(dir: &Path, env: &Env) -> Result<(), String> {
    let name = format!(
        "pawabase-{}",
        dir.file_name().and_then(|s| s.to_str()).unwrap_or("local")
    );
    if postgres_up(env.pg_port) {
        return Ok(());
    }
    let exists = Command::new("docker")
        .args(["ps", "-aq", "-f", &format!("name=^{name}$")])
        .output()
        .ok()
        .is_some_and(|o| !o.stdout.is_empty());
    if exists {
        let _ = Command::new("docker").args(["start", &name]).status();
        if wait_pg(env.pg_port).is_ok() {
            return Ok(());
        }
        let _ = Command::new("docker").args(["rm", "-f", &name]).status();
    }
    let status = Command::new("docker")
        .args([
            "run",
            "-d",
            "--name",
            &name,
            "-e",
            &format!("POSTGRES_PASSWORD={}", env.password),
            "-e",
            "POSTGRES_DB=pawabase",
            "-p",
            &format!("127.0.0.1:{}:5432", env.pg_port),
            "pgvector/pgvector:pg16",
        ])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map_err(|e| format!("docker: {e}"))?;
    if !status.success() {
        return Err("Docker could not start Postgres.".into());
    }
    wait_pg(env.pg_port)
}

fn start_postgres_local(dir: &Path, env: &Env) -> Result<(), String> {
    let initdb = find_bin(&["initdb"])
        .ok_or("Install Postgres, or start Docker, so a local instance can keep its data.")?;
    let pg_ctl = find_bin(&["pg_ctl"]).ok_or("pg_ctl was not found.")?;
    let data = dir.join("pg");
    if !data.join("PG_VERSION").exists() {
        let status = Command::new(&initdb)
            .args([
                "-D",
                data.to_str().unwrap(),
                "-U",
                "postgres",
                "--auth=trust",
                "--no-instructions",
            ])
            .status()
            .map_err(|e| e.to_string())?;
        if !status.success() {
            return Err("initdb failed.".into());
        }
    }
    let log = dir.join("postgres.log");
    let status = Command::new(pg_ctl)
        .args([
            "-D",
            data.to_str().unwrap(),
            "-l",
            log.to_str().unwrap(),
            "-o",
            &format!("-p {} -k {}", env.pg_port, dir.display()),
            "start",
        ])
        .status()
        .map_err(|e| e.to_string())?;
    if !status.success() && !postgres_up(env.pg_port) {
        return Err(format!("Postgres did not start. See {}.", log.display()));
    }
    wait_pg(env.pg_port)?;
    let createdb = find_bin(&["createdb"]);
    if let Some(createdb) = createdb {
        let _ = Command::new(createdb)
            .args([
                "-h",
                "127.0.0.1",
                "-p",
                &env.pg_port.to_string(),
                "-U",
                "postgres",
                "pawabase",
            ])
            .status();
    }
    Ok(())
}

fn start_server(dir: &Path, env: &Env) -> Result<(), String> {
    if health(&env.url) {
        return Ok(());
    }
    let bin = find_server()?;
    let db = format!(
        "postgres://postgres:{}@127.0.0.1:{}/pawabase",
        env.password, env.pg_port
    );
    // Local trust auth: the password in the URL is unused, and that is fine.
    let db = if docker_ok() {
        db
    } else {
        format!("postgres://postgres@127.0.0.1:{}/pawabase", env.pg_port)
    };
    let log = fs::File::create(dir.join("pawabase.log")).map_err(|e| e.to_string())?;
    let err = log.try_clone().map_err(|e| e.to_string())?;
    let mut command = Command::new(&bin);
    command
        .current_dir(dir)
        .env("DATABASE_URL", db)
        .env("PAWABASE_SECRET", &env.secret)
        .env("PUBLIC_URL", &env.url)
        .env("LISTEN", format!("127.0.0.1:{}", env.port))
        .env("DATA", dir.join("data"))
        .env("PUBLISHABLE_KEY", &env.publishable)
        .env("SECRET_KEY", &env.secret_key)
        .env("ADMIN_EMAIL", &env.admin_email)
        .env("ADMIN_PASSWORD", &env.admin_password)
        .env("STUDIO", studio_dir(&bin))
        .stdout(Stdio::from(log))
        .stderr(Stdio::from(err));
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        command.process_group(0);
    }
    let child = command
        .spawn()
        .map_err(|e| format!("could not start {}: {e}", bin.display()))?;
    fs::write(dir.join("pawabase.pid"), child.id().to_string()).map_err(|e| e.to_string())?;
    Ok(())
}

fn find_server() -> Result<PathBuf, String> {
    if let Ok(path) = env::var("PAWABASE_BIN") {
        let path = PathBuf::from(path);
        if path.exists() {
            return Ok(path);
        }
        return Err(format!("PAWABASE_BIN={} is not there.", path.display()));
    }
    if let Some(path) = find_bin(&["pawabase-server"]) {
        return Ok(path);
    }
    if let Ok(cli) = env::current_exe() {
        if let Some(dir) = cli.parent() {
            let beside = dir.join("pawabase-server");
            if beside.is_file() {
                return Ok(beside);
            }
        }
    }
    for path in server_candidates() {
        if looks_like_server(&path) {
            return Ok(path);
        }
    }
    Err("No Pawabase server found. Install the pawabase program as pawabase-server, or set PAWABASE_BIN to it.".into())
}

fn server_candidates() -> Vec<PathBuf> {
    let mut out = Vec::new();
    if let Some(path) = find_bin(&["pawabase"]) {
        out.push(path);
    }
    if let Ok(cli) = env::current_exe() {
        out.push(cli);
    }
    if let Ok(dir) = env::current_dir() {
        out.push(dir.join("pawabase/target/debug/pawabase"));
        out.push(dir.join("pawabase/target/release/pawabase"));
        out.push(dir.join("../pawabase/target/debug/pawabase"));
        out.push(dir.join("../pawabase/target/release/pawabase"));
        out.push(dir.join("target/debug/pawabase"));
        out.push(dir.join("target/release/pawabase"));
    }
    out
}

fn looks_like_server(path: &Path) -> bool {
    if !path.is_file() {
        return false;
    }
    if let Ok(cli) = env::current_exe() {
        if same_file(path, &cli) {
            return false;
        }
    }
    Command::new(path)
        .arg("version")
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .output()
        .ok()
        .filter(|o| o.status.success())
        .and_then(|o| String::from_utf8(o.stdout).ok())
        .is_some_and(|text| text.trim().starts_with('2'))
}

fn same_file(a: &Path, b: &Path) -> bool {
    match (a.canonicalize(), b.canonicalize()) {
        (Ok(a), Ok(b)) => a == b,
        _ => a == b,
    }
}

fn studio_dir(bin: &Path) -> PathBuf {
    if let Ok(dir) = env::var("STUDIO") {
        let dir = PathBuf::from(dir);
        if dir.join("_shell.html").exists() {
            return dir;
        }
    }
    let mut candidates = Vec::new();
    if let Some(parent) = bin.parent() {
        candidates.push(parent.join("studio"));
        candidates.push(parent.join("../studio/dist/client"));
        candidates.push(parent.join("../../pawabase/studio/dist/client"));
    }
    if let Ok(mut dir) = env::current_dir() {
        loop {
            candidates.push(dir.join("studio/dist/client"));
            candidates.push(dir.join("pawabase/studio/dist/client"));
            if !dir.pop() {
                break;
            }
        }
    }
    for candidate in candidates {
        if candidate.join("_shell.html").exists() {
            return candidate;
        }
    }
    PathBuf::from("studio/dist/client")
}

fn wait_up(url: &str) -> Result<(), String> {
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(90) {
        if health(url) {
            return Ok(());
        }
        thread::sleep(Duration::from_millis(250));
    }
    Err(format!("Pawabase did not answer at {url}."))
}

fn wait_pg(port: u16) -> Result<(), String> {
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(30) {
        if postgres_up(port) {
            return Ok(());
        }
        thread::sleep(Duration::from_millis(250));
    }
    Err("Postgres did not start.".into())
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

fn postgres_up(port: u16) -> bool {
    std::net::TcpStream::connect(("127.0.0.1", port)).is_ok()
}

fn docker_ok() -> bool {
    Command::new("docker")
        .args(["info"])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

fn find_bin(names: &[&str]) -> Option<PathBuf> {
    let path = env::var_os("PATH").unwrap_or_default();
    for dir in env::split_paths(&path) {
        for name in names {
            let candidate = dir.join(name);
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }
    for prefix in [
        "/opt/local/bin",
        "/opt/homebrew/bin",
        "/usr/local/bin",
        "/usr/lib/postgresql/16/bin",
    ] {
        for name in names {
            let candidate = PathBuf::from(prefix).join(name);
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }
    None
}

fn free_port(from: u16) -> Result<u16, String> {
    for port in from..from + 200 {
        if TcpListener::bind(("127.0.0.1", port)).is_ok() {
            return Ok(port);
        }
    }
    Err("no free port".into())
}

fn stop_pid(path: &Path) {
    if let Ok(text) = fs::read_to_string(path) {
        if let Ok(pid) = text.trim().parse::<i32>() {
            let _ = Command::new("kill").arg(pid.to_string()).status();
        }
        let _ = fs::remove_file(path);
    }
}

fn word(n: usize) -> String {
    let mut buf = vec![0u8; n];
    if let Ok(mut file) = fs::File::open("/dev/urandom") {
        use std::io::Read;
        let _ = file.read_exact(&mut buf);
    }
    buf.iter()
        .map(|b| format!("{b:02x}"))
        .collect::<String>()
        .chars()
        .take(n)
        .collect()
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
