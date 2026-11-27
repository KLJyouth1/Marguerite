param([int]$IntervalSeconds = 600)

$root = 'D:\Downloads\Marguerite'
$art = Join-Path $root 'artifacts\harness-watch'
$out = Join-Path $art 'loop.out'
New-Item -ItemType Directory -Force -Path $art | Out-Null
[IO.File]::WriteAllText((Join-Path $art 'watch.pid'), "$PID", (New-Object System.Text.UTF8Encoding($false)))
Add-Content -LiteralPath $out -Value "[$(Get-Date -Format o)] loop start pid=$PID interval=${IntervalSeconds}s" -Encoding UTF8

while ($true) {
  Add-Content -LiteralPath $out -Value "[$(Get-Date -Format o)] tick" -Encoding UTF8
  & node (Join-Path $root 'scripts\harness-watch-diff.cjs') *>> $out
  Start-Sleep -Seconds $IntervalSeconds
}
