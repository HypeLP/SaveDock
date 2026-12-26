<#
.SYNOPSIS
    Checks SaveDock and builds the portable program and the installer into target\package.
.PARAMETER SkipTests
    Skips the format check, clippy and the tests.
.PARAMETER NoInstaller
    Builds only the portable program. The installer needs Node.js (npx).
#>
param(
    [switch]$SkipTests,
    [switch]$NoInstaller
)

$ErrorActionPreference = 'Stop'

# Must match the minor version of the tauri crate in Cargo.lock.
$TauriCli = '2.13.1'

function Invoke-Step([string]$Program, [string[]]$Arguments) {
    Write-Host "> $Program $($Arguments -join ' ')"
    & $Program @Arguments
    if ($LASTEXITCODE -ne 0) {
        throw "$Program failed with exit code $LASTEXITCODE."
    }
}

$root = Split-Path -Parent $PSScriptRoot
$rustFlags = $env:CARGO_ENCODED_RUSTFLAGS
$clFlags = $env:CL
Push-Location $root
try {
    $json = cargo metadata --no-deps --locked --format-version 1
    if ($LASTEXITCODE -ne 0) { throw 'cargo metadata failed.' }
    $metadata = $json | ConvertFrom-Json
    $version = ($metadata.packages | Where-Object { $_.name -eq 'savedock' }).version
    $target = $metadata.target_directory

    if (-not $SkipTests) {
        Invoke-Step cargo @('fmt', '--check')
        Invoke-Step cargo @('clippy', '--workspace', '--all-targets', '--locked', '--', '-D', 'warnings')
        Invoke-Step cargo @('test', '--workspace', '--locked')
    }

    # Keeps local paths, and with them the user name, out of the binaries. Both release builds
    # below get the same flags, so nothing is compiled twice. The separator 0x1f allows spaces.
    $cargoHome = if ($env:CARGO_HOME) { $env:CARGO_HOME } else { Join-Path $env:USERPROFILE '.cargo' }
    $separator = [string][char]0x1f
    $flags = @(@(if ($rustFlags) { $rustFlags -split $separator } else { -split "$env:RUSTFLAGS" }) | Where-Object { $_ })
    $flags += "--remap-path-prefix=$($cargoHome.TrimEnd('\'))=cargo"
    $flags += "--remap-path-prefix=$($root.TrimEnd('\'))=savedock"
    $env:CARGO_ENCODED_RUSTFLAGS = $flags -join $separator
    # C code (aws-lc) keeps __FILE__ in its assertions. cl.exe takes more options from CL.
    # Its build may use short 8.3 paths such as CARGO~1, so trim that spelling too.
    $files8dot3 = New-Object -ComObject Scripting.FileSystemObject
    $trim = foreach ($folder in $cargoHome, $root) {
        $spellings = @($folder)
        if (Test-Path $folder) { $spellings += $files8dot3.GetFolder($folder).ShortPath }
        $spellings | Select-Object -Unique | ForEach-Object { "`"/d1trimfile:$($_.TrimEnd('\'))\\`"" }
    }
    $env:CL = (@($clFlags) + $trim | Where-Object { $_ }) -join ' '

    Invoke-Step cargo @('build', '--release', '-p', 'savedock', '--locked')

    $package = Join-Path $target 'package'
    if (Test-Path $package) { Remove-Item -Recurse -Force $package }
    New-Item -ItemType Directory -Force $package | Out-Null

    $portable = "SaveDock-$version-portable-x64.exe"
    Copy-Item (Join-Path $target 'release\savedock.exe') (Join-Path $package $portable)
    $files = @($portable)

    if (-not $NoInstaller) {
        $bundle = Join-Path $target 'release\bundle\nsis'
        if (Test-Path $bundle) { Remove-Item -Recurse -Force $bundle }
        Push-Location (Join-Path $root 'app')
        try {
            # The bundler builds again with the same settings and then packs the installer.
            # npx.cmd, because the PowerShell shim npx.ps1 swallows the '--'.
            Invoke-Step npx.cmd @('--yes', "@tauri-apps/cli@$TauriCli", 'build', '--bundles', 'nsis', '--', '--locked')
        }
        finally {
            Pop-Location
        }
        $built = @(Get-ChildItem $bundle -Filter '*-setup.exe')
        if ($built.Count -ne 1) { throw "Expected one installer in $bundle, found $($built.Count)." }
        $setup = "SaveDock-$version-setup-x64.exe"
        Copy-Item $built[0].FullName (Join-Path $package $setup)
        $files += $setup
    }

    $sums = foreach ($file in $files) {
        $hash = (Get-FileHash -Algorithm SHA256 (Join-Path $package $file)).Hash.ToLowerInvariant()
        "$hash  $file"
    }
    [IO.File]::WriteAllText((Join-Path $package 'SHA256SUMS.txt'), (($sums -join "`n") + "`n"))

    Write-Host "`nSaveDock $version in $package"
    Get-ChildItem $package | ForEach-Object { Write-Host ('  {0}  {1:N0} bytes' -f $_.Name, $_.Length) }
}
finally {
    # Assigning $null removes the variable again.
    $env:CARGO_ENCODED_RUSTFLAGS = $rustFlags
    $env:CL = $clFlags
    Pop-Location
}
