# CampusGuard 24h 稳定性 soak（不访问真实校园网）
# 用法：pwsh packaging/soak.ps1 -Hours 24 -Binary .\target\release\campus_guard.exe
param(
    [int]$Hours = 24,
    [int]$IntervalSec = 60,
    [string]$Binary = ".\target\release\campus_guard.exe"
)

$ErrorActionPreference = "Stop"
if (-not (Test-Path -LiteralPath $Binary)) {
    throw "找不到可执行文件：$Binary（请先 cargo build --release）"
}
$deadline = (Get-Date).AddHours($Hours)
$iterations = 0
$failures = 0
$log = Join-Path $env:TEMP "campusguard-soak-$(Get-Date -Format yyyyMMdd-HHmmss).csv"
"timestamp,iteration,exit_code,elapsed_ms,working_set_mb,private_mb" | Out-File -FilePath $log -Encoding utf8

Write-Host "soak start: $Hours h, interval ${IntervalSec}s, log=$log"
while ((Get-Date) -lt $deadline) {
    $iterations++
    $sw = [System.Diagnostics.Stopwatch]::StartNew()
    $p = Start-Process -FilePath $Binary -ArgumentList "--school-test" -PassThru -WindowStyle Hidden
    $p.WaitForExit(30000) | Out-Null
    $sw.Stop()
    if (-not $p.HasExited) { try { $p.Kill() } catch {} }
    $code = if ($p.HasExited) { $p.ExitCode } else { -1 }
    if ($code -ne 0) { $failures++ }
    try {
        $proc = Get-Process -Id $p.Id -ErrorAction SilentlyContinue
        $ws = if ($proc) { [math]::Round($proc.WorkingSet64 / 1MB, 1) } else { 0 }
        $priv = if ($proc) { [math]::Round($proc.PrivateMemorySize64 / 1MB, 1) } else { 0 }
    } catch { $ws = 0; $priv = 0 }
    "{0},{1},{2},{3},{4},{5}" -f (Get-Date -Format o), $iterations, $code, $sw.ElapsedMilliseconds, $ws, $priv |
        Out-File -FilePath $log -Append -Encoding utf8
    Start-Sleep -Seconds $IntervalSec
}
Write-Host "soak done: iterations=$iterations failures=$failures log=$log"
if ($failures -gt 0) { exit 1 }
