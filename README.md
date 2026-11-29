# pawabase

The command line tool for Pawabase apps written in `.pwa`. Pull an environment's code into a folder, see what a change would do,
deploy it, install an app into an empty environment, and roll back. It talks only to your Pawabase API with a key you give it.

## Install

macOS and Linux:

```bash
curl -fsSL https://raw.githubusercontent.com/Pawabase/pawabase-cli/main/install.sh | sh
```

Windows (PowerShell):

```powershell
irm https://raw.githubusercontent.com/Pawabase/pawabase-cli/main/install.ps1 | iex
```

Releases have binaries for macOS (Intel and Apple Silicon), Linux (x86_64 and arm64, static, any distribution) and Windows
(x64 and Arm). On Windows the binary goes in `%LOCALAPPDATA%\pawabase\bin`, which is added to your PATH, and the login is
saved in `%APPDATA%\pawabase\credentials.json`.

The script downloads the binary for your system from this repository's
[releases](https://github.com/Pawabase/pawabase-cli/releases), checks it against `SHA256SUMS`, and puts it in `~/.local/bin`.
Set `PAWABASE_INSTALL_DIR` to put it elsewhere, or `PAWABASE_VERSION=v0.1.3` to pin a release.

With Rust installed you can build it yourself instead:

```bash
cargo install --locked --git https://github.com/Pawabase/pawabase-cli
```

## Log in

You need a **secret key** with both **Code: read** and **Code: write**. Create one in Studio under **Settings → API keys**. That permission is full control of the environment, so keep the key out of your repository.

```bash
pawabase login
```

It asks for the API address, the environment and the key, typed hidden. It checks them against the server and saves them in
`~/.config/pawabase/credentials.json`, which only you can read. Use `--profile NAME` to keep several logins.

On CI, set environment variables instead:

| Variable | Meaning |
| --- | --- |
| `PAWABASE_URL` | The API address, such as `https://api.pawabase.com` |
| `PAWABASE_ENV` | The environment |
| `PAWABASE_KEY` | The secret key |
| `PAWABASE_VAR_<NAME>` | A value for the app's `variable NAME` |

Flags win over environment variables, which win over the folder's `.pawabase.json`, which wins over the saved login.

## Work on an app

```bash
pawabase pull ./app            # the environment's code, as .pwa files
pawabase plan ./app            # what deploying would change; changes nothing
pawabase deploy ./app          # make the environment match the files
```

`pull` and `deploy` keep the environment and the revision in `./app/.pawabase.json`, never the key, so the folder is safe to
commit. If someone changed the environment since your last pull, `deploy` stops and tells you to pull first.

A deploy that deletes things or loses data lists those changes and asks first. Pass `--yes` to confirm without asking, as you
would on CI.

### Start a new app

```bash
pawabase init ./app --name "Storefront"
pawabase install ./app --env storefront-dev
```

`install` puts an app with its `seed` rows into an environment that is still empty. The server rehearses it in a scratch
environment first, so a failure leaves yours untouched.

### Variables

Give values for the app's `variable` declarations with `--var NAME=value` or `PAWABASE_VAR_NAME`. Use the environment variable
for secrets, to keep them out of your shell history.

```bash
export PAWABASE_VAR_PAYSTACK_SECRET_KEY=…
pawabase deploy ./app --var SITE_URL=https://shop.example
```

### History and rollback

```bash
pawabase history
pawabase rollback 01M8MEXWQS1ZWF78S8DRZF02WG
```

## Commands

| Command | What it does |
| --- | --- |
| `login` / `logout` | Save or forget the API address, environment and key |
| `status` | Show which API, environment and key a folder would use (the key masked) |
| `init` | Write a starter `project.pwa` and `tables.pwa` |
| `pull [--data]` | Write the environment's code into the folder; `--data` adds up to 200 rows of each table as seeds |
| `plan` | List the changes a deploy would make; exits 1 when the files have problems |
| `deploy [--yes] [--note]` | Make the environment match the folder |
| `install` | Install the app into an empty environment |
| `history` | Recent deploys |
| `rollback ID [--yes]` | Put the code back as it was before a deploy |

`NO_COLOR=1` turns colour off. Language and API docs: https://docs.pawabase.com/code/overview/

## Licence

MIT
