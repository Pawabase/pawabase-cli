#!/bin/sh
# Install the pawabase command from GitHub.
#
#   curl -fsSL https://raw.githubusercontent.com/Pawabase/pawabase-cli/main/install.sh | sh
#
# Downloads the release binary for your system from https://github.com/Pawabase/pawabase-cli/releases,
# checks it against the release's SHA256SUMS, and puts it in $PAWABASE_INSTALL_DIR (default ~/.local/bin).
# When there is no binary for your system it builds one with `cargo install --git` instead.
#
#   PAWABASE_VERSION=v0.1.3   install that release instead of the latest
set -eu

REPO="Pawabase/pawabase-cli"
DIR="${PAWABASE_INSTALL_DIR:-$HOME/.local/bin}"
VERSION="${PAWABASE_VERSION:-latest}"

say() { printf '%s\n' "$*" >&2; }
fail() { say "pawabase install: $*"; exit 1; }

case "$(uname -s)" in
  Darwin) os=apple-darwin ;;
  Linux) os=unknown-linux-musl ;;
  *) os="" ;;
esac
case "$(uname -m)" in
  x86_64 | amd64) arch=x86_64 ;;
  arm64 | aarch64) arch=aarch64 ;;
  *) arch="" ;;
esac
target="$arch-$os"

from_source() {
  command -v cargo >/dev/null 2>&1 || fail "no release binary for $target, and cargo is not installed to build one (https://rustup.rs)"
  say "Building pawabase from source with cargo…"
  if [ "$VERSION" = latest ]; then
    cargo install --locked --git "https://github.com/$REPO" pawabase-cli
  else
    cargo install --locked --git "https://github.com/$REPO" --tag "$VERSION" pawabase-cli
  fi
  exit 0
}

[ -n "$os" ] && [ -n "$arch" ] || from_source
command -v curl >/dev/null 2>&1 || fail "curl is needed"

if [ "$VERSION" = latest ]; then
  base="https://github.com/$REPO/releases/latest/download"
else
  base="https://github.com/$REPO/releases/download/$VERSION"
fi
asset="pawabase-$target.tar.gz"
tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT

curl -fsSL "$base/$asset" -o "$tmp/$asset" 2>/dev/null || from_source
curl -fsSL "$base/SHA256SUMS" -o "$tmp/SHA256SUMS" || fail "the release has no SHA256SUMS; not installing an unchecked binary"

expected="$(grep " $asset\$" "$tmp/SHA256SUMS" | cut -d' ' -f1)"
[ -n "$expected" ] || fail "$asset is not listed in SHA256SUMS"
if command -v sha256sum >/dev/null 2>&1; then
  actual="$(sha256sum "$tmp/$asset" | cut -d' ' -f1)"
else
  actual="$(shasum -a 256 "$tmp/$asset" | cut -d' ' -f1)"
fi
[ "$expected" = "$actual" ] || fail "checksum mismatch for $asset"

tar -xzf "$tmp/$asset" -C "$tmp"
mkdir -p "$DIR"
install -m 0755 "$tmp/pawabase" "$DIR/pawabase"
say "Installed $("$DIR/pawabase" --version) to $DIR/pawabase"
case ":$PATH:" in
  *":$DIR:"*) ;;
  *) say "Add $DIR to your PATH:  export PATH=\"$DIR:\$PATH\"" ;;
esac
