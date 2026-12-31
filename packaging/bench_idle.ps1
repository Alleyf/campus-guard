# 桌面端空载资源基准（CPU / 工作集 / 唤醒相关句柄）
# 用法：pwsh packaging/bench_idle.ps1 -Seconds 60 -Binary .\target\release\campus_guard.exe
param(
    [int]$Seconds = 60,
    [string]$Binary = ".\target\release\campus_guard.exe"
)

$ErrorActionPreference = "Stop"
if (-not (Test-Path -LiteralPath $Binary)) {
    throw "找不到可执行文件：$Binary（请先 cargo build --release）"
}
$p = Start-Process -FilePath $Binary -PassThru
Start-Sleep -Seconds 5
try {
    $proc = Get-Process -Id $p.Id -ErrorAction Stop
    $cpu0 = $proc.TotalProcessorTime.TotalMilliseconds
    $ws0 = $proc.WorkingSet64
    Start-Sleep -Seconds $Seconds
    $proc.Refresh()
    $cpu1 = $proc.TotalProcessorTime.TotalMilliseconds
    $ws1 = $proc.WorkingSet64
    $cores = [Environment]::ProcessorCount
    $cpuPct = [math]::Round(($cpu1 - $cpu0) / ($Seconds * 1000.0 * $cores) * 100.0, 3)
    "idle_seconds=$Seconds"
    "cpu_usage_pct=$cpuPct"
    "working_set_mb_start=$([math]::Round($ws0 / 1MB, 1))"
    "working_set_mb_end=$([math]::Round($ws1 / 1MB, 1))"
    "handles=$($proc.HandleCount)"
    "threads=$($proc.Threads.Count)"
} finally {
    if (-not $p.HasExited) { try { $p.Kill() } catch {} }
}
