# Opt-in release build tuning for an RX 6900 XT (RDNA 2) host. Not the default profile: the settings are set for this
# cargo invocation only and restored afterwards; Cargo.toml is not changed.
#
#   .\tools\build-rdna2.ps1                      # launcher: fat LTO, one codegen unit, -C target-cpu=znver3, one job
#   .\tools\build-rdna2.ps1 -Workspace native    # the game's program (native/Cargo.toml, package suspect-pc)
#   .\tools\build-rdna2.ps1 -Lto off -CodegenUnits 256 -TargetCpu "" -Jobs 4
#
# target-cpu=znver3 is the Ryzen 5000 (Zen 3) host used for the RX 6900 XT runs; use -TargetCpu x86-64-v3 for a wider
# x86-64 baseline, or "" for the compiler's default. Profile-guided optimisation is not automated here: it needs a
# training run of the game, which this script does not start.
param(
    [ValidateSet("fat", "thin", "off")][string]$Lto = "fat",
    [ValidateRange(1, 256)][int]$CodegenUnits = 1,
    [ValidateSet("znver3", "x86-64-v3", "native", "")][string]$TargetCpu = "znver3",
    [ValidateRange(1, 64)][int]$Jobs = 1,
    [ValidateSet("root", "native")][string]$Workspace = "root",
    [string]$TargetDir = "",
    [switch]$Check
)

$ErrorActionPreference = "Stop"
$repo = Split-Path -Parent $PSScriptRoot
$saved = @{}
foreach ($name in @("CARGO_PROFILE_RELEASE_LTO", "CARGO_PROFILE_RELEASE_CODEGEN_UNITS", "RUSTFLAGS", "CARGO_TARGET_DIR", "CARGO_BUILD_JOBS")) {
    $saved[$name] = [Environment]::GetEnvironmentVariable($name, "Process")
}

try {
    $env:CARGO_PROFILE_RELEASE_LTO = $Lto
    $env:CARGO_PROFILE_RELEASE_CODEGEN_UNITS = "$CodegenUnits"
    $env:CARGO_BUILD_JOBS = "$Jobs"
    if ($TargetCpu) {
        $flag = "-C target-cpu=$TargetCpu"
        $env:RUSTFLAGS = if ($env:RUSTFLAGS) { "$($env:RUSTFLAGS) $flag" } else { $flag }
    }
    if ($TargetDir) {
        $env:CARGO_TARGET_DIR = $TargetDir
    }

    $cargoArgs = @()
    if ($Workspace -eq "native") {
        $cargoArgs += @("--manifest-path", (Join-Path $repo "native\Cargo.toml"), "-p", "suspect-pc")
    } else {
        $cargoArgs += @("-p", "suspect-native")
    }
    $cargoArgs += @("--release", "-j", "$Jobs")
    if ($Check) {
        $cargoArgs = @("check") + $cargoArgs
    } else {
        $cargoArgs = @("build") + $cargoArgs
    }

    Write-Host ("cargo {0}  (LTO={1}, codegen-units={2}, target-cpu={3}, workspace={4})" -f ($cargoArgs -join " "), $Lto, $CodegenUnits, ($(if ($TargetCpu) { $TargetCpu } else { "default" })), $Workspace)
    Push-Location $repo
    try {
        & cargo @cargoArgs
        $code = $LASTEXITCODE
    } finally {
        Pop-Location
    }
    if ($code -ne 0) {
        exit $code
    }
} finally {
    foreach ($name in $saved.Keys) {
        [Environment]::SetEnvironmentVariable($name, $saved[$name], "Process")
    }
}
