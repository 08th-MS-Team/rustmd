# Turns perf-probe results into a Markdown table, compared with a baseline from main when present.
#   pwsh tools/perf-report.ps1 -Current perf -Baseline perf-baseline [-WarnPercent 10] [-EditableMs 3000]
# Memory growth above -WarnPercent emits a GitHub warning annotation; times are informational only
# (hosted runners are too noisy to gate on them), except that a document taking longer than -EditableMs
# to become editable (design doc 6.4: 3 s for 10 MB) is also reported as a warning.
# Results with a memory timeline (perf-probe -TimelineSec) or restored tabs (-Tabs) get a second table.
param(
  [Parameter(Mandatory)] [string]$Current,
  [string]$Baseline = '',
  [int]$WarnPercent = 10,
  [int]$EditableMs = 3000
)
$ErrorActionPreference = 'Stop'

function Format-Delta($now, $base) {
  if ($null -eq $base -or $null -eq $now -or [double]$base -eq 0) { return "$now" }
  $pct = [math]::Round((([double]$now - [double]$base) / [double]$base) * 100, 1)
  $sign = if ($pct -gt 0) { '+' } else { '' }
  return "$now ($sign$pct%)"
}

$rows = @('| 文書 | 文書 KB | 起動 ms | 初回描画 ms | 編集可能 ms | 最長停止 ms | Private MB | 最小化時 Private MB | Working Set MB | プロセス数 |',
          '|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|')
$timelineRows = @('| 文書 | タブ | アクティブ描画 ms | ピーク Private MB | 15 秒 Private MB | 35 秒 Private MB | 最後 Private MB |',
                  '|---|---:|---:|---:|---:|---:|---:|')
$hasTimeline = $false
$warnings = @()
foreach ($file in Get-ChildItem $Current -Filter *.json | Sort-Object Name) {
  $now = Get-Content $file.FullName -Raw | ConvertFrom-Json
  $base = $null
  if ($Baseline) {
    $basePath = Join-Path $Baseline $file.Name
    if (Test-Path $basePath) { $base = Get-Content $basePath -Raw | ConvertFrom-Json }
  }
  $rows += "| $($now.label) | $($now.docKB) | $(Format-Delta $now.appReadyMs $base.appReadyMs) | " +
           "$(Format-Delta $now.firstRenderMs $base.firstRenderMs) | $(Format-Delta $now.editableMs $base.editableMs) | " +
           "$(Format-Delta $now.maxStallMs $base.maxStallMs) | $(Format-Delta $now.privateMB $base.privateMB) | " +
           "$(Format-Delta $now.minimizedPrivateMB $base.minimizedPrivateMB) | " +
           "$(Format-Delta $now.workingSetMB $base.workingSetMB) | $($now.processes) |"
  if ($null -ne $now.peakPrivateMB -or [int]$now.tabs -gt 1) {
    $hasTimeline = $true
    $timelineRows += "| $($now.label) | $($now.tabs) | $(Format-Delta $now.activeRenderMs $base.activeRenderMs) | " +
                     "$(Format-Delta $now.peakPrivateMB $base.peakPrivateMB) | $(Format-Delta $now.privateAt15sMB $base.privateAt15sMB) | " +
                     "$(Format-Delta $now.privateAt35sMB $base.privateAt35sMB) | $(Format-Delta $now.lastPrivateMB $base.lastPrivateMB) |"
  }
  if ($null -ne $now.editableMs -and [double]$now.editableMs -gt $EditableMs) {
    $warnings += "$($now.label): 編集可能になるまで $($now.editableMs) ms（目標 $EditableMs ms 以内）"
  }
  if ($base -and [double]$base.privateMB -gt 0) {
    $growth = ([double]$now.privateMB - [double]$base.privateMB) / [double]$base.privateMB * 100
    if ($growth -gt $WarnPercent) {
      $warnings += "$($now.label): Private メモリが main より $([math]::Round($growth, 1))% 増えた（$($base.privateMB) MB -> $($now.privateMB) MB）"
    }
  }
}
$exe = (Get-ChildItem $Current -Filter *.json | Select-Object -First 1 | ForEach-Object { Get-Content $_.FullName -Raw | ConvertFrom-Json }).exeMB
$header = "### 性能（rustmd.exe $exe MB）"
if (-not $Baseline -or -not (Test-Path $Baseline)) { $header += "`n`nmain の基準値がまだ無いため、比較なし。" }
$lines = @($header, '') + $rows
if ($hasTimeline) {
  $lines += @('', 'メモリの推移（描画の完了から。アクティブ描画は複数タブの復元で、表示中のタブの最初の描画）', '') + $timelineRows
}
$md = $lines -join "`n"
Write-Output $md
foreach ($w in $warnings) { Write-Output "::warning::$w" }
