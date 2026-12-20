# Turns perf-probe results into a Markdown table, compared with a baseline from main when present.
#   pwsh tools/perf-report.ps1 -Current perf -Baseline perf-baseline [-WarnPercent 10] [-EditableMs 3000]
# The baseline holds the recent main runs (perf-baseline.ps1: runs/<id>/<label>.json); each value is compared
# with their median, so one noisy run does not move the baseline. A single <label>.json is used as it is.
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

function Get-Median([double[]]$values) {
  $sorted = @($values | Sort-Object)
  $mid = [math]::Floor($sorted.Count / 2)
  if ($sorted.Count % 2 -eq 1) { return $sorted[$mid] }
  return [math]::Round(($sorted[$mid - 1] + $sorted[$mid]) / 2, 1)
}

# The baseline for one result file: the median of each number over the saved runs (other values from the newest).
function Get-Baseline([string]$name) {
  if (-not $Baseline -or -not (Test-Path $Baseline)) { return $null }
  $files = @(Get-ChildItem $Baseline -Recurse -Filter $name -File | Sort-Object { [long]($_.Directory.Name -replace '\D', '') })
  if ($files.Count -eq 0) { return $null }
  $runs = @($files | ForEach-Object { Get-Content $_.FullName -Raw | ConvertFrom-Json })
  $script:baselineRuns = [math]::Max($script:baselineRuns, $runs.Count)
  if ($runs.Count -eq 1) { return $runs[0] }
  $result = [ordered]@{}
  foreach ($prop in $runs[-1].PSObject.Properties) {
    $values = @($runs | ForEach-Object { $_.($prop.Name) } | Where-Object { $_ -is [int] -or $_ -is [long] -or $_ -is [double] -or $_ -is [decimal] })
    $result[$prop.Name] = if ($values.Count -gt 0 -and ($prop.Value -is [ValueType])) { Get-Median $values } else { $prop.Value }
  }
  return [pscustomobject]$result
}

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
$script:baselineRuns = 0
foreach ($file in Get-ChildItem $Current -Filter *.json | Sort-Object Name) {
  $now = Get-Content $file.FullName -Raw | ConvertFrom-Json
  $base = Get-Baseline $file.Name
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
if ($script:baselineRuns -eq 0) { $header += "`n`nmain の基準値がまだ無いため、比較なし。" }
elseif ($script:baselineRuns -gt 1) { $header += "`n`n括弧内は main の直近 $($script:baselineRuns) 回の中央値との差。" }
$lines = @($header, '') + $rows
if ($hasTimeline) {
  $lines += @('', 'メモリの推移（描画の完了から。アクティブ描画は複数タブの復元で、表示中のタブの最初の描画）', '') + $timelineRows
}
$md = $lines -join "`n"
Write-Output $md
foreach ($w in $warnings) { Write-Output "::warning::$w" }
