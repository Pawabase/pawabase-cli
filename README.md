# Pawabase CLI

The command line and terminal UI for Pawabase 2. Start a local instance, connect with an access token or Cloud, and manage the project from a branded terminal.

```
◆  PAWABASE
   the backend, from the terminal
```

The compiled program is a single binary named `pawabase`. Install that binary, or install the npm package that ships the same binary.

## Install

### Binary

macOS and Linux:

```bash
curl -fsSL https://raw.githubusercontent.com/Pawabase/pawabase-cli/main/install.sh | sh
```

Windows:

```powershell
irm https://raw.githubusercontent.com/Pawabase/pawabase-cli/main/install.ps1 | iex
```

The installer downloads the release archive for your system, checks it against `SHA256SUMS`, and puts `pawabase` on your PATH.

### npm

```bash
npm install -g @pawabase/cli
```

`@pawabase/cli` installs the matching native binary. You can also run it once:

```bash
npx @pawabase/cli --help
```

### From source

```bash
cargo install --locked --git https://github.com/Pawabase/pawabase-cli
```

Running Pawabase on your computer needs Docker. Nothing else has to be installed.

## Start

```bash
pawabase init my-app
cd my-app
pawabase tui
```

`init` checks that Docker is running, downloads `pawabase/pawabase` if it is not there yet, and starts one container for the project, with its database inside. The data stays in a Docker volume named `pawabase-<project>`; `stop` and `start` keep it. Secrets stay in `~/.pawabase/instances/<name>/.env`. Set `PAWABASE_IMAGE` to run another version.

## Connect

Self-hosted Pawabase takes an access token:

```bash
pawabase connect http://127.0.0.1:8000
```

Pass `--token`, set `PAWABASE_KEY`, or type the token when asked.

Pawabase Cloud opens a browser:

```bash
pawabase connect --cloud
```

## Terminal UI

```bash
pawabase
pawabase tui
```

| key | action |
| --- | --- |
| `tab` `←` `→` | change view |
| `j` `k` | move |
| `r` | refresh |
| `/` | filter |
| `enter` | run SQL |
| `q` | quit |

Views: overview, tables, SQL, logs, functions, users, keys, jobs, files, policies, webhooks, realtime, mail, settings.

## Commands

`--json` prints the raw answer. `--help` on any command lists its flags.

| command | what it does |
| --- | --- |
| `init [folder]` | Start a local instance and write a project |
| `start` / `stop` / `status` | Run the local instance for this folder |
| `tui` | Open the terminal UI |
| `connect [url]` | Connect with an access token |
| `connect --cloud` | Connect to Pawabase Cloud in the browser |
| `logout` | Forget the saved login |
| `doctor` | Check the running project |
| `open` | Open Studio |
| `overview` | The project at a glance |
| `tables` | List tables. `show`, `create`, `drop` |
| `policies` | List policies. `create`, `try`, `drop` |
| `rows` | `list`, `get`, `insert`, `delete` |
| `sql <query>` | Run SQL. `--write` allows changes |
| `logs` | Request logs |
| `audit` | The audit trail |
| `functions` | List functions. `show`, `deploy`, `invoke`, `check`, `logs`, `drop` |
| `users` | List people. `show`, `create` |
| `keys` | List API keys. `create`, `drop` |
| `jobs` | List jobs. `show`, `replay` |
| `buckets` | List buckets. `create`, `objects`, `drop` |
| `webhooks` | Incoming, outgoing, received, deliveries |
| `realtime` | Realtime channels |
| `mail` | Mail log and insights |
| `settings` | Project settings |
| `completions <shell>` | Shell completions |

```bash
pawabase doctor
pawabase tables create posts --column title:text
pawabase rows insert posts '{"title":"hello"}'
pawabase sql "select * from posts"
pawabase functions deploy functions/hello.ts
pawabase functions deploy functions/signup     # a folder: index.ts, and what it imports
pawabase logs
pawabase open
```

## Releases

A tag such as `v0.3.0` builds these archives and attaches them, with `SHA256SUMS`, to the GitHub release:

- `pawabase-x86_64-unknown-linux-musl.tar.gz`
- `pawabase-aarch64-unknown-linux-musl.tar.gz`
- `pawabase-x86_64-apple-darwin.tar.gz`
- `pawabase-aarch64-apple-darwin.tar.gz`
- `pawabase-x86_64-pc-windows-msvc.zip`
- `pawabase-aarch64-pc-windows-msvc.zip`

The same workflow packs `@pawabase/cli` and one npm package per platform. CI also compiles those binaries on every push and pull request, so a build can be downloaded as an artifact before a release.

## Layout

| path | what |
| --- | --- |
| `src/commands` | the command tree |
| `src/tui.rs` | the terminal UI |
| `src/local.rs` | a local instance |
| `src/connect.rs` | token and Cloud login |
| `npm/` | the npm wrapper around the binary |
| `~/.config/pawabase/cli.json` | saved logins |
| `~/.pawabase/instances` | local data |
