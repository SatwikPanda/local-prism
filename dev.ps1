param(
    [switch]$Release
)

$ErrorActionPreference = "Stop"

$Root = $PSScriptRoot
if ([string]::IsNullOrWhiteSpace($Root)) {
    $Root = (Get-Location).Path
}

$ProfileDir = if ($Release) { "release" } else { "debug" }
$BuiltExe = Join-Path $Root ("target\" + $ProfileDir + "\prism-local.exe")
$RunDir = Join-Path $Root "target\dev-run"
$WatchDirs = @(
    (Join-Path $Root "src"),
    (Join-Path $Root "assets")
)
$WatchFiles = @(
    (Join-Path $Root "Cargo.toml")
)

$env:CARGO_TERM_COLOR = "always"

function Get-SourceFingerprint {
    $entries = New-Object System.Collections.Generic.List[string]
    foreach ($dir in $WatchDirs) {
        if (Test-Path -LiteralPath $dir) {
            foreach ($filePath in [System.IO.Directory]::EnumerateFiles($dir, "*", [System.IO.SearchOption]::AllDirectories)) {
                try {
                    $info = [System.IO.FileInfo]::new($filePath)
                    $entries.Add("$($info.FullName)|$($info.LastWriteTimeUtc.Ticks)|$($info.Length)")
                } catch {
                }
            }
        }
    }
    foreach ($filePath in $WatchFiles) {
        if (Test-Path -LiteralPath $filePath) {
            try {
                $info = [System.IO.FileInfo]::new($filePath)
                $entries.Add("$($info.FullName)|$($info.LastWriteTimeUtc.Ticks)|$($info.Length)")
            } catch {
            }
        }
    }
    $entries.Sort([System.StringComparer]::Ordinal)
    return ($entries -join "`n")
}

function Stop-RunningPrism {
    param(
        [System.Diagnostics.Process]$Process
    )
    if ($null -eq $Process) {
        return
    }
    try {
        if (-not $Process.HasExited) {
            Stop-Process -Id $Process.Id -Force -ErrorAction SilentlyContinue
            try {
                $Process.WaitForExit(3000) | Out-Null
            } catch {
            }
        }
    } catch {
    }
}

function Clear-OldRunCopies {
    param(
        [string]$KeepPath
    )
    if (-not (Test-Path -LiteralPath $RunDir)) {
        return
    }
    Get-ChildItem -LiteralPath $RunDir -Filter "prism-local-*.exe" -File -ErrorAction SilentlyContinue | ForEach-Object {
        if ($_.FullName -ne $KeepPath) {
            Remove-Item -LiteralPath $_.FullName -Force -ErrorAction SilentlyContinue
        }
    }
}

function Invoke-BuildAndRestart {
    param(
        [ref]$ProcessRef
    )

    $timestamp = Get-Date -Format "HH:mm:ss"
    $modeLabel = if ($Release) { "release" } else { "debug" }
    Write-Host "[$timestamp] Building Prism ($modeLabel)..." -ForegroundColor Cyan

    Push-Location $Root
    try {
        if ($Release) {
            & cargo build --release
        } else {
            & cargo build
        }
        $exitCode = $LASTEXITCODE
    } finally {
        Pop-Location
    }

    if ($exitCode -ne 0) {
        Write-Host "[$(Get-Date -Format 'HH:mm:ss')] Build failed (exit code $exitCode). Keeping current window running; waiting for next save..." -ForegroundColor Red
        return
    }

    if (-not (Test-Path -LiteralPath $BuiltExe)) {
        Write-Host "[$(Get-Date -Format 'HH:mm:ss')] Expected binary not found at $BuiltExe" -ForegroundColor Red
        return
    }

    if (-not (Test-Path -LiteralPath $RunDir)) {
        New-Item -ItemType Directory -Path $RunDir -Force | Out-Null
    }

    $shadowExe = Join-Path $RunDir ("prism-local-" + [DateTime]::UtcNow.Ticks + ".exe")
    Copy-Item -LiteralPath $BuiltExe -Destination $shadowExe -Force

    Stop-RunningPrism -Process $ProcessRef.Value
    $ProcessRef.Value = $null
    Clear-OldRunCopies -KeepPath $shadowExe

    $proc = Start-Process -FilePath $shadowExe -WorkingDirectory $Root -PassThru
    $ProcessRef.Value = $proc
    Write-Host "[$(Get-Date -Format 'HH:mm:ss')] Prism running (PID $($proc.Id)). Watching src/, assets/, Cargo.toml... [r: rebuild, q: quit]" -ForegroundColor Green
}

$runningProc = $null
$lastFingerprint = Get-SourceFingerprint

Write-Host "Prism dev hot-reload started. Press 'r' to force rebuild, 'q' or Ctrl+C to stop." -ForegroundColor Yellow

try {
    Invoke-BuildAndRestart -ProcessRef ([ref]$runningProc)

    while ($true) {
        Start-Sleep -Milliseconds 200

        $manualRebuild = $false
        try {
            if ([Console]::KeyAvailable) {
                $key = [Console]::ReadKey($true)
                if ($key.Key -eq [ConsoleKey]::Q) {
                    Write-Host "Stopping dev watcher..." -ForegroundColor Yellow
                    break
                } elseif ($key.Key -eq [ConsoleKey]::R) {
                    $manualRebuild = $true
                }
            }
        } catch {
        }

        if ($manualRebuild) {
            $lastFingerprint = Get-SourceFingerprint
            Invoke-BuildAndRestart -ProcessRef ([ref]$runningProc)
            continue
        }

        $current = Get-SourceFingerprint
        if ($current -ne $lastFingerprint) {
            # Wait briefly so atomic multi-file / editor saves settle before compiling.
            Start-Sleep -Milliseconds 250
            $settled = Get-SourceFingerprint
            while ($settled -ne $current) {
                $current = $settled
                Start-Sleep -Milliseconds 200
                $settled = Get-SourceFingerprint
            }

            $lastFingerprint = $settled
            Invoke-BuildAndRestart -ProcessRef ([ref]$runningProc)
        }
    }
} finally {
    Stop-RunningPrism -Process $runningProc
    Clear-OldRunCopies -KeepPath ""
}
