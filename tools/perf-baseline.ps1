# Adds the results of one main run to a performance baseline and keeps only the newest runs (design doc 6.4).
#   pwsh tools/perf-baseline.ps1 -Baseline perf-large-baseline -Current perf-large -Id <run id> [-Keep 5]
# The baseline folder holds one subfolder per run (runs/<id>/<label>.json); perf-report.ps1 compares a new
# result with the median of them, so one slow or fast run on a hosted runner does not become the baseline.
# Results saved before this layout (<label>.json directly in the folder) are kept as the oldest run.
param(
  [Parameter(Mandatory)] [string]$Baseline,
  [Parameter(Mandatory)] [string]$Current,
  [Parameter(Mandatory)] [string]$Id,
  [int]$Keep = 5
)
$ErrorActionPreference = 'Stop'

$runs = Join-Path $Baseline 'runs'
New-Item -ItemType Directory -Force $runs | Out-Null
$legacy = @(Get-ChildItem $Baseline -Filter *.json -File)
if ($legacy.Count -gt 0) {
  $old = Join-Path $runs '0'
  New-Item -ItemType Directory -Force $old | Out-Null
  foreach ($file in $legacy) { Move-Item $file.FullName (Join-Path $old $file.Name) -Force }
}
$dest = Join-Path $runs $Id
New-Item -ItemType Directory -Force $dest | Out-Null
Copy-Item (Join-Path $Current '*.json') $dest -Force

# Run ids grow with time; sort them as numbers and drop the oldest.
$all = @(Get-ChildItem $runs -Directory | Sort-Object { [long]($_.Name -replace '\D', '') })
if ($all.Count -gt $Keep) {
  foreach ($dir in $all[0..($all.Count - $Keep - 1)]) { Remove-Item $dir.FullName -Recurse -Force }
}
$left = @(Get-ChildItem $runs -Directory | Sort-Object { [long]($_.Name -replace '\D', '') } | ForEach-Object { $_.Name })
Write-Output "baseline runs: $($left -join ', ')"
