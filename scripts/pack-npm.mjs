#!/usr/bin/env node
// Pack @pawabase/cli and the platform packages that hold the compiled binary.
//
//   node scripts/pack-npm.mjs --bin target/release/pawabase
//   node scripts/pack-npm.mjs --from .
//
// --from expects the GitHub release archives in that folder.

import { spawnSync } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { fileURLToPath } from "node:url";

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const version = fs
  .readFileSync(path.join(root, "Cargo.toml"), "utf8")
  .match(/^version = "([^"]+)"/m)[1];

const platforms = [
  {
    dir: "darwin-arm64",
    target: "aarch64-apple-darwin",
    archive: "tar.gz",
    binary: "pawabase",
  },
  {
    dir: "darwin-x64",
    target: "x86_64-apple-darwin",
    archive: "tar.gz",
    binary: "pawabase",
  },
  {
    dir: "linux-arm64",
    target: "aarch64-unknown-linux-musl",
    archive: "tar.gz",
    binary: "pawabase",
  },
  {
    dir: "linux-x64",
    target: "x86_64-unknown-linux-musl",
    archive: "tar.gz",
    binary: "pawabase",
  },
  {
    dir: "win32-arm64",
    target: "aarch64-pc-windows-msvc",
    archive: "zip",
    binary: "pawabase.exe",
  },
  {
    dir: "win32-x64",
    target: "x86_64-pc-windows-msvc",
    archive: "zip",
    binary: "pawabase.exe",
  },
];

function arg(name) {
  const index = process.argv.indexOf(name);
  return index >= 0 ? process.argv[index + 1] : null;
}

function writeVersion(file) {
  const json = JSON.parse(fs.readFileSync(file, "utf8"));
  json.version = version;
  if (json.optionalDependencies) {
    for (const name of Object.keys(json.optionalDependencies)) {
      json.optionalDependencies[name] = version;
    }
  }
  fs.writeFileSync(file, `${JSON.stringify(json, null, 2)}\n`);
}

function extract(archive, dest, kind) {
  fs.mkdirSync(dest, { recursive: true });
  if (kind === "zip") {
    const result = spawnSync("unzip", ["-o", archive, "-d", dest], { stdio: "inherit" });
    if (result.status !== 0) {
      throw new Error(`could not unpack ${archive}`);
    }
    return;
  }
  const result = spawnSync("tar", ["-xzf", archive, "-C", dest], { stdio: "inherit" });
  if (result.status !== 0) {
    throw new Error(`could not unpack ${archive}`);
  }
}

function pack(dir) {
  const dist = path.join(root, "npm", "dist");
  fs.mkdirSync(dist, { recursive: true });
  const result = spawnSync("npm", ["pack", "--pack-destination", dist], {
    cwd: dir,
    stdio: "inherit",
  });
  if (result.status !== 0) {
    throw new Error(`npm pack failed in ${dir}`);
  }
}

function copyLicense(dir) {
  fs.copyFileSync(path.join(root, "LICENSE"), path.join(dir, "LICENSE"));
}

const from = arg("--from");
const bin = arg("--bin");
const packed = [];

writeVersion(path.join(root, "npm", "cli", "package.json"));
copyLicense(path.join(root, "npm", "cli"));

if (from) {
  for (const platform of platforms) {
    const archive = path.join(from, `pawabase-${platform.target}.${platform.archive}`);
    if (!fs.existsSync(archive)) {
      continue;
    }
    const tmp = fs.mkdtempSync(path.join(os.tmpdir(), "pawabase-pack-"));
    extract(archive, tmp, platform.archive);
    const destDir = path.join(root, "npm", "platforms", platform.dir);
    writeVersion(path.join(destDir, "package.json"));
    fs.copyFileSync(path.join(tmp, platform.binary), path.join(destDir, platform.binary));
    fs.chmodSync(path.join(destDir, platform.binary), 0o755);
    pack(destDir);
    packed.push(platform.dir);
    fs.rmSync(tmp, { recursive: true, force: true });
  }
} else if (bin) {
  const host = `${process.platform}-${process.arch === "x64" ? "x64" : process.arch}`;
  const platform = platforms.find((entry) => entry.dir === host);
  if (!platform) {
    throw new Error(`no npm platform package for ${host}`);
  }
  const destDir = path.join(root, "npm", "platforms", platform.dir);
  writeVersion(path.join(destDir, "package.json"));
  fs.copyFileSync(path.resolve(bin), path.join(destDir, platform.binary));
  fs.chmodSync(path.join(destDir, platform.binary), 0o755);
  pack(destDir);
  packed.push(platform.dir);
} else {
  throw new Error("pass --bin <path> or --from <release-dir>");
}

pack(path.join(root, "npm", "cli"));
console.log(`packed @pawabase/cli ${version} with ${packed.join(", ") || "no platform binary"}`);
