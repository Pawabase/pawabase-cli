# Install the pawabase command on Windows from GitHub.
#
#   irm https://raw.githubusercontent.com/Pawabase/pawabase-cli/main/install.ps1 | iex
#
# Downloads the release binary from https://github.com/Pawabase/pawabase-cli/releases, checks it against the
# release's SHA256SUMS, puts it in $env:PAWABASE_INSTALL_DIR (default %LOCALAPPDATA%\pawabase\bin) and adds that
# folder to your user PATH. Set $env:PAWABASE_VERSION = "v0.1.3" to install that release instead of the latest.
$ErrorActionPreference = "Stop"

$repo = "Pawabase/pawabase-cli"
$dir = if ($env:PAWABASE_INSTALL_DIR) { $env:PAWABASE_INSTALL_DIR } else { Join-Path $env:LOCALAPPDATA "pawabase\bin" }
$version = if ($env:PAWABASE_VERSION) { $env:PAWABASE_VERSION } else { "latest" }

$arch = if ($env:PROCESSOR_ARCHITECTURE -eq "ARM64" -or $env:PROCESSOR_ARCHITEW6432 -eq "ARM64") { "aarch64" } else { "x86_64" }
$asset = "pawabase-$arch-pc-windows-msvc.zip"
$base = if ($version -eq "latest") { "https://github.com/$repo/releases/latest/download" } else { "https://github.com/$repo/releases/download/$version" }

$tmp = Join-Path ([System.IO.Path]::GetTempPath()) ("pawabase-" + [guid]::NewGuid())
New-Item -ItemType Directory -Path $tmp | Out-Null
try {
    Invoke-WebRequest -UseBasicParsing "$base/$asset" -OutFile (Join-Path $tmp $asset)
    Invoke-WebRequest -UseBasicParsing "$base/SHA256SUMS" -OutFile (Join-Path $tmp "SHA256SUMS")

    $line = Get-Content (Join-Path $tmp "SHA256SUMS") | Where-Object { $_ -match "\s$([regex]::Escape($asset))$" } | Select-Object -First 1
    if (-not $line) { throw "$asset is not listed in SHA256SUMS" }
    $expected = ($line -split "\s+")[0].ToLower()
    $actual = (Get-FileHash -Algorithm SHA256 (Join-Path $tmp $asset)).Hash.ToLower()
    if ($expected -ne $actual) { throw "checksum mismatch for $asset" }

    Expand-Archive -Path (Join-Path $tmp $asset) -DestinationPath $tmp -Force
    New-Item -ItemType Directory -Force -Path $dir | Out-Null
    Copy-Item (Join-Path $tmp "pawabase.exe") (Join-Path $dir "pawabase.exe") -Force
} finally {
    Remove-Item -Recurse -Force $tmp -ErrorAction SilentlyContinue
}

$userPath = [Environment]::GetEnvironmentVariable("Path", "User")
if (-not (($userPath -split ";") -contains $dir)) {
    [Environment]::SetEnvironmentVariable("Path", (($userPath, $dir) | Where-Object { $_ }) -join ";", "User")
    $env:Path = "$env:Path;$dir"
    Write-Host "Added $dir to your PATH (open a new terminal to use it everywhere)."
}
& (Join-Path $dir "pawabase.exe") --version
