<#
.SYNOPSIS
    Tự động tính, tăng và đồng bộ phiên bản cho Cargo.toml, Cargo.lock và assets/app.manifest.
.EXAMPLE
    .\scripts\bump-version.ps1 -Bump auto -DryRun
    .\scripts\bump-version.ps1 -Bump minor
    .\scripts\bump-version.ps1 -Version 0.3.0
#>
param(
    [ValidateSet("auto", "patch", "minor", "major")]
    [string]$Bump = "auto",
    [string]$Version = "",
    [switch]$DryRun
)

$ErrorActionPreference = "Stop"
$Root = Split-Path -Parent $PSScriptRoot

$CargoTomlPath = Join-Path $Root "Cargo.toml"
$CargoLockPath = Join-Path $Root "Cargo.lock"
$ManifestPath = Join-Path $Root "assets\app.manifest"

$cargoText = [System.IO.File]::ReadAllText($CargoTomlPath)
$verMatch = [regex]::Match($cargoText, '(?m)^version\s*=\s*"(\d+)\.(\d+)\.(\d+)"')
if (-not $verMatch.Success) {
    throw "Không tìm thấy dòng version = `"X.Y.Z`" trong Cargo.toml"
}

$maj = [int]$verMatch.Groups[1].Value
$min = [int]$verMatch.Groups[2].Value
$pat = [int]$verMatch.Groups[3].Value
$current = "$maj.$min.$pat"

$next = $current
$bumped = $false
$prevTag = ""

$prevEap = $ErrorActionPreference
$ErrorActionPreference = "Continue"
try {
    $null = & git -C $Root rev-parse --verify HEAD 2>$null
    $hasHead = ($LASTEXITCODE -eq 0)

    if ($hasHead) {
        $descOut = & git -C $Root describe --tags --abbrev=0 --match "v*" 2>$null
        if ($LASTEXITCODE -eq 0 -and $descOut) {
            $prevTag = ($descOut | Select-Object -First 1).ToString().Trim()
        }
    }

    if (-not [string]::IsNullOrWhiteSpace($Version)) {
        $clean = $Version.Trim().TrimStart('v', 'V')
        if ($clean -notmatch '^\d+\.\d+\.\d+$') {
            throw "Phiên bản không hợp lệ '$Version'. Cần định dạng X.Y.Z (ví dụ 0.3.0)."
        }
        $next = $clean
        $bumped = ($next -ne $current)
    } elseif ($Bump -eq "auto") {
        if ($hasHead) {
            $curTagName = "v$current"
            $curTagFound = & git -C $Root tag --list $curTagName 2>$null
            $curTagExists = ($LASTEXITCODE -eq 0 -and -not [string]::IsNullOrWhiteSpace(($curTagFound -join "")))

            # Nếu tag v<current> đã tồn tại -> kiểm tra commit mới kể từ v<current> để tự tăng version.
            # Nếu chưa có tag v<current> -> giữ nguyên <current> (phát hành đầu tiên hoặc bản đã tăng tay trong PR).
            if ($curTagExists) {
                $logLines = & git -C $Root log "$curTagName..HEAD" --invert-grep --grep="^chore(release):" --format="%s%n%b" 2>$null
                $logText = ($logLines -join "`n")
                if (-not [string]::IsNullOrWhiteSpace($logText)) {
                    if ($logText -match '(?m)^[a-z]+(\([^)]+\))?!:' -or $logText -match '(?m)^BREAKING CHANGE:') {
                        $next = "$($maj + 1).0.0"
                        $bumped = $true
                    } elseif ($logText -match '(?m)^feat(\([^)]+\))?:') {
                        $next = "$maj.$($min + 1).0"
                        $bumped = $true
                    } else {
                        $next = "$maj.$min.$($pat + 1)"
                        $bumped = $true
                    }
                }
            }
        }
    } else {
        switch ($Bump) {
            "major" { $next = "$($maj + 1).0.0" }
            "minor" { $next = "$maj.$($min + 1).0" }
            "patch" { $next = "$maj.$min.$($pat + 1)" }
        }
        $bumped = ($next -ne $current)
    }
} finally {
    $ErrorActionPreference = $prevEap
}

$utf8NoBom = [System.Text.UTF8Encoding]::new($false)
$filesChanged = $false

# Luôn kiểm tra và đồng bộ cả 3 file (Cargo.toml, app.manifest, Cargo.lock) với $next
$cargoRx = [regex]::new('(?m)^version\s*=\s*"\d+\.\d+\.\d+"')
$newCargoText = $cargoRx.Replace($cargoText, "version = `"$next`"", 1)
if ($newCargoText -cne $cargoText) {
    $filesChanged = $true
    if (-not $DryRun) {
        [System.IO.File]::WriteAllText($CargoTomlPath, $newCargoText, $utf8NoBom)
    }
}

if (Test-Path $ManifestPath) {
    $manText = [System.IO.File]::ReadAllText($ManifestPath)
    $manRx = [regex]::new('(<assemblyIdentity[^>]*\bversion=")\d+\.\d+\.\d+\.\d+(")')
    $newManText = $manRx.Replace($manText, "`${1}$next.0`${2}", 1)
    if ($newManText -cne $manText) {
        $filesChanged = $true
        if (-not $DryRun) {
            [System.IO.File]::WriteAllText($ManifestPath, $newManText, $utf8NoBom)
        }
    }
}

if (Test-Path $CargoLockPath) {
    $lockText = [System.IO.File]::ReadAllText($CargoLockPath)
    $lockRx = [regex]::new('(?s)(name\s*=\s*"unikey-rs"\r?\nversion\s*=\s*")[^"]+(")')
    $newLockText = $lockRx.Replace($lockText, "`${1}$next`${2}", 1)
    if ($newLockText -cne $lockText) {
        $filesChanged = $true
        if (-not $DryRun) {
            [System.IO.File]::WriteAllText($CargoLockPath, $newLockText, $utf8NoBom)
        }
    }
}

$tag = "v$next"
if ($prevTag -eq $tag) {
    $prevTag = ""
}
Write-Host "Phiên bản hiện tại: $current -> Phát hành: $next (tag=$tag, prev_tag=$prevTag, bumped=$bumped, filesChanged=$filesChanged, dryRun=$DryRun)"

if ($env:GITHUB_OUTPUT) {
    Add-Content -Path $env:GITHUB_OUTPUT -Value "version=$next"
    Add-Content -Path $env:GITHUB_OUTPUT -Value "tag=$tag"
    Add-Content -Path $env:GITHUB_OUTPUT -Value "prev_tag=$prevTag"
    Add-Content -Path $env:GITHUB_OUTPUT -Value "files_changed=$($filesChanged.ToString().ToLowerInvariant())"
}
