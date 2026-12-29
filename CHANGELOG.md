# Changelog

## Unreleased

- `init`, `start` and `stop` run one Docker container for each project, from `pawabase/pawabase`, with Postgres inside. A separate `pawabase-server` and `PAWABASE_BIN` are no longer used.
- Says whether Docker is missing or only not running, and downloads the image the first time.
- A project started by an earlier version keeps its data where it was; it is not moved over.

## 0.3.0

- Terminal UI for the whole project: overview, tables, SQL, logs, functions, users, keys, jobs, files, policies, webhooks, realtime, mail, settings.
- Branded command output, `doctor`, `open`, audit, rows, webhooks, and shell completions.
- Self-hosted connect uses an access token. Cloud connect opens the browser.
- Local start finds `pawabase-server` and serves Studio when the files are present.
- Install from a GitHub release binary or from `@pawabase/cli`. CI compiles every release target.

## 0.2.0

- First Pawabase 2 CLI: init, connect, tables, policies, query, logs, functions.
