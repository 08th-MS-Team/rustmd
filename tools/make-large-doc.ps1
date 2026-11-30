# Writes a large Markdown document for performance runs (not committed; CLAUDE.md "大容量文書").
#   pwsh tools/make-large-doc.ps1 -Out perf-docs/large.md -TargetKB 1024
param(
  [Parameter(Mandatory)] [string]$Out,
  [int]$TargetKB = 1024
)
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot
$parts = @('basic.md', 'math.md') | ForEach-Object { Get-Content (Join-Path $root "tests/fixtures/$_") -Raw -Encoding utf8 }
$sb = [System.Text.StringBuilder]::new()
$utf8 = [Text.UTF8Encoding]::new($false)
$partBytes = ($parts | ForEach-Object { $utf8.GetByteCount($_) } | Measure-Object -Sum).Sum
$i = 0
$bytes = 0
while ($bytes -lt $TargetKB * 1024) {
  $i++
  [void]$sb.AppendLine("# Section $i").AppendLine()
  foreach ($p in $parts) { [void]$sb.AppendLine($p) }
  $bytes += $partBytes
}
New-Item -ItemType Directory -Force (Split-Path $Out) | Out-Null
# Resolves relative and absolute -Out alike; works in Windows PowerShell 5.1 (no .NET Core overloads).
$fullOut = $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($Out)
[IO.File]::WriteAllText($fullOut, $sb.ToString(), $utf8)
Write-Output "${Out}: $([math]::Round((Get-Item $Out).Length / 1KB)) KB, $i sections"
