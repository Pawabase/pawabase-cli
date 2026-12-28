"use strict";

const fs = require("node:fs");
const path = require("node:path");

const PLATFORMS = {
  "darwin arm64": {
    package: "@pawabase/cli-darwin-arm64",
    target: "aarch64-apple-darwin",
    archive: "tar.gz",
  },
  "darwin x64": {
    package: "@pawabase/cli-darwin-x64",
    target: "x86_64-apple-darwin",
    archive: "tar.gz",
  },
  "linux arm64": {
    package: "@pawabase/cli-linux-arm64",
    target: "aarch64-unknown-linux-musl",
    archive: "tar.gz",
  },
  "linux x64": {
    package: "@pawabase/cli-linux-x64",
    target: "x86_64-unknown-linux-musl",
    archive: "tar.gz",
  },
  "win32 arm64": {
    package: "@pawabase/cli-win32-arm64",
    target: "aarch64-pc-windows-msvc",
    archive: "zip",
  },
  "win32 x64": {
    package: "@pawabase/cli-win32-x64",
    target: "x86_64-pc-windows-msvc",
    archive: "zip",
  },
};

function binaryName() {
  return process.platform === "win32" ? "pawabase.exe" : "pawabase";
}

function currentPlatform() {
  const key = `${process.platform} ${process.arch}`;
  const platform = PLATFORMS[key];
  if (!platform) {
    throw new Error(`No Pawabase CLI binary for ${process.platform} ${process.arch}.`);
  }
  return platform;
}

function nativePath() {
  return path.join(__dirname, "..", "native", binaryName());
}

function optionalBinary() {
  try {
    return require.resolve(`${currentPlatform().package}/${binaryName()}`);
  } catch {
    return null;
  }
}

function binaryPath() {
  const local = nativePath();
  if (fs.existsSync(local)) {
    return local;
  }
  const packed = optionalBinary();
  if (packed) {
    return packed;
  }
  throw new Error(
    "The pawabase binary is missing. Reinstall with npm install -g @pawabase/cli, or install from https://github.com/Pawabase/pawabase-cli/releases."
  );
}

module.exports = {
  PLATFORMS,
  binaryName,
  binaryPath,
  currentPlatform,
  nativePath,
  optionalBinary,
};
