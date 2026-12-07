# Builds the Windows app as a self-contained folder and zip in dist/.
#   scripts/bundle.ps1 [-Arch x64|arm64]
# Needs the .NET SDK, Rust (rustup) and the Visual Studio C++ build tools.
param([ValidateSet("x64", "arm64")] [string]$Arch = "x64")
$ErrorActionPreference = "Stop"
$root = Split-Path -Parent $PSScriptRoot
$platform = if ($Arch -eq "arm64") { "ARM64" } else { "x64" }
$target = if ($Arch -eq "arm64") { "aarch64-pc-windows-msvc" } else { "x86_64-pc-windows-msvc" }
$out = Join-Path $root "dist\memmap-windows-$Arch"

# Native AOT finds the C++ linker through vswhere.
$installer = Join-Path ${env:ProgramFiles(x86)} "Microsoft Visual Studio\Installer"
if (Test-Path $installer) { $env:PATH = "$installer;$env:PATH" }

rustup target add $target | Out-Null
Remove-Item -Recurse -Force $out -ErrorAction SilentlyContinue
dotnet publish (Join-Path $root "windows\Memmap.Windows\Memmap.Windows.csproj") `
  -c Release -p:Platform=$platform -r "win-$Arch" -o $out
if ($LASTEXITCODE -ne 0) { throw "dotnet publish failed" }
if (-not (Test-Path (Join-Path $out "memmap_core.dll"))) { throw "memmap_core.dll is missing from $out" }

$zip = "$out.zip"
Remove-Item $zip -ErrorAction SilentlyContinue
Compress-Archive -Path $out -DestinationPath $zip
Write-Host "Built $zip"
