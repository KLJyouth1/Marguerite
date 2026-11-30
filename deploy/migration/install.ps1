$ErrorActionPreference = 'Stop'
Set-Location -LiteralPath $PSScriptRoot
foreach ($line in Get-Content -Encoding UTF8 SHA256SUMS) {
    $digest, $file = $line -split '  ', 2
    if ((Get-FileHash -LiteralPath $file).Hash -ne $digest) { throw "SHA256: $file" }
}
if (Test-Path .venv) { throw '.venv exists' }
New-Item -ItemType Directory runtime | Out-Null
tar.exe -xzf vendor/python.tar.gz -C runtime
if ($LASTEXITCODE) { exit $LASTEXITCODE }
Expand-Archive vendor/caddy.zip runtime/proxy
& .\runtime\python\python.exe -m venv .venv
if ($LASTEXITCODE) { exit $LASTEXITCODE }
& .\.venv\Scripts\python.exe -m pip --isolated install --no-index --only-binary=:all: --require-hashes --find-links=wheels -r requirements.lock
exit $LASTEXITCODE
