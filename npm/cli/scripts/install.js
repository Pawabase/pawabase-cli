"use strict";

const { spawnSync } = require("node:child_process");
const crypto = require("node:crypto");
const fs = require("node:fs");
const https = require("node:https");
const os = require("node:os");
const path = require("node:path");
const { binaryName, currentPlatform, nativePath, optionalBinary } = require("./platform");

const VERSION = require("../package.json").version;
const REPO = "Pawabase/pawabase-cli";

function download(url, dest) {
  return new Promise((resolve, reject) => {
    const file = fs.createWriteStream(dest);
    const get = (next) => {
      https
        .get(next, (response) => {
          if (response.statusCode >= 300 && response.statusCode < 400 && response.headers.location) {
            response.resume();
            get(response.headers.location);
            return;
          }
          if (response.statusCode !== 200) {
            reject(new Error(`download failed: ${next} (${response.statusCode})`));
            return;
          }
          response.pipe(file);
          file.on("finish", () => file.close(resolve));
        })
        .on("error", reject);
    };
    get(url);
  });
}

function sha256(file) {
  return crypto.createHash("sha256").update(fs.readFileSync(file)).digest("hex");
}

function extract(archive, dest, kind) {
  if (kind === "zip") {
    const result = spawnSync(
      "powershell",
      ["-NoProfile", "-Command", `Expand-Archive -Force -Path '${archive}' -DestinationPath '${dest}'`],
      { stdio: "inherit" }
    );
    if (result.status !== 0) {
      throw new Error("could not unpack the Windows archive");
    }
    return;
  }
  const result = spawnSync("tar", ["-xzf", archive, "-C", dest], { stdio: "inherit" });
  if (result.status !== 0) {
    throw new Error("could not unpack the release archive");
  }
}

async function main() {
  if (optionalBinary() || fs.existsSync(nativePath())) {
    return;
  }
  const platform = currentPlatform();
  const asset = `pawabase-${platform.target}.${platform.archive}`;
  const base = `https://github.com/${REPO}/releases/download/v${VERSION}`;
  const tmp = fs.mkdtempSync(path.join(os.tmpdir(), "pawabase-cli-"));
  try {
    const archive = path.join(tmp, asset);
    const sums = path.join(tmp, "SHA256SUMS");
    await download(`${base}/${asset}`, archive);
    await download(`${base}/SHA256SUMS`, sums);
    const line = fs
      .readFileSync(sums, "utf8")
      .split("\n")
      .find((entry) => entry.endsWith(` ${asset}`) || entry.endsWith(` *${asset}`));
    if (!line) {
      throw new Error(`${asset} is not listed in SHA256SUMS`);
    }
    const expected = line.split(/\s+/)[0];
    if (expected !== sha256(archive)) {
      throw new Error(`checksum mismatch for ${asset}`);
    }
    extract(archive, tmp, platform.archive);
    const extracted = path.join(tmp, binaryName());
    fs.mkdirSync(path.dirname(nativePath()), { recursive: true });
    fs.copyFileSync(extracted, nativePath());
    fs.chmodSync(nativePath(), 0o755);
  } finally {
    fs.rmSync(tmp, { recursive: true, force: true });
  }
}

main().catch((error) => {
  console.error(`pawabase install: ${error.message}`);
  process.exit(1);
});
