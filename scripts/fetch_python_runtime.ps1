# ============================================================================
# 把可移植 CPython 3.12 + pyengine 运行期依赖落到 gui/src-tauri/resources/python
#
# 为什么需要：安装包要让一台没有 Python 的新机器也能跑 pyengine 侧车。
# `gui/src-tauri/resources/` 在 .gitignore 里（体量大），所以这里提供一个幂等的
# 物化脚本；打包前跑一次即可，产物会被 Tauri 的 resources 一起打进安装包。
#
# 依赖：uv（https://docs.astral.sh/uv/）—— 用它拿到 python-build-standalone 版
#       CPython（可整目录搬走，不写注册表）。
# ============================================================================
param(
    [string]$PythonVersion = "3.12",
    [switch]$SelfTest
)

$ErrorActionPreference = "Stop"

$repo = Split-Path -Parent $PSScriptRoot
$dest = Join-Path $repo "gui\src-tauri\resources\python"
$reqs = Join-Path $PSScriptRoot "pyengine-runtime-requirements.txt"
$py = Join-Path $dest "python.exe"

function Test-Ready {
    param(
        [string]$PythonPath = $py,
        [string]$RequiredVersion = $PythonVersion
    )
    if (-not (Test-Path $PythonPath)) { return $false }
    # PowerShell 5 can turn an expected native stderr probe into NativeCommandError
    # under the script-wide Stop preference. Capture and check the real exit code.
    $oldErrorPreference = $ErrorActionPreference
    $ErrorActionPreference = "Continue"
    try {
        $probe = & $PythonPath -c "import starlette, pydantic, sqlmodel, uvicorn, sqlalchemy, httpx, reportlab, lark_oapi; import sys; print(f'{sys.version_info.major}.{sys.version_info.minor}')" 2>$null
        $probeExit = $LASTEXITCODE
    } finally {
        $ErrorActionPreference = $oldErrorPreference
    }
    if ($probeExit -ne 0) { return $false }
    return (($probe | Select-Object -Last 1).Trim() -eq $RequiredVersion)
}

function Invoke-SelfTest {
    $python = (Get-Command python -ErrorAction Stop).Source
    $actualVersion = (& $python -c "import sys; print(f'{sys.version_info.major}.{sys.version_info.minor}')").Trim()
    $fixture = Join-Path ([IO.Path]::GetTempPath()) ("runtime-ready-selftest-" + [guid]::NewGuid().ToString("N"))
    New-Item -ItemType Directory -Path $fixture | Out-Null
    $oldPythonPath = $env:PYTHONPATH
    try {
        [IO.File]::WriteAllText(
            (Join-Path $fixture "reportlab.py"),
            'raise ImportError("blocked for self-test")',
            [Text.Encoding]::ASCII
        )
        $env:PYTHONPATH = $fixture
        $missingAccepted = Test-Ready -PythonPath $python -RequiredVersion $actualVersion
        Write-Host "SELFTEST_MISSING_DEPENDENCY_READY=$missingAccepted expected=False"

        $env:PYTHONPATH = $oldPythonPath
        $wrongVersionAccepted = Test-Ready -PythonPath $python -RequiredVersion "0.0"
        Write-Host "SELFTEST_WRONG_VERSION_READY=$wrongVersionAccepted expected=False"

        $positiveReady = Test-Ready -PythonPath $python -RequiredVersion $actualVersion
        Write-Host "SELFTEST_POSITIVE_READY=$positiveReady expected=True"
        if ($missingAccepted -or $wrongVersionAccepted -or (-not $positiveReady)) {
            Write-Host "[SELFTEST FAIL] runtime readiness accepted missing dependencies or a wrong version"
            return 1
        }
        Write-Host "[SELFTEST OK] readiness requires all imports and the requested Python version"
        return 0
    } finally {
        $env:PYTHONPATH = $oldPythonPath
        if (Test-Path $fixture) { Remove-Item -LiteralPath $fixture -Recurse -Force }
    }
}

if ($SelfTest) {
    $rc = Invoke-SelfTest
    exit $rc
}

if (Test-Ready) {
    Write-Host "[python] 已就绪：$py"
    & $py -c "import sys; print(sys.version)"
    exit 0
}

if (-not (Get-Command uv -ErrorAction SilentlyContinue)) {
    throw "需要 uv 来获取可移植 CPython：https://docs.astral.sh/uv/"
}

Write-Host "[python] 准备 CPython $PythonVersion ..."
& uv python install $PythonVersion
if ($LASTEXITCODE -ne 0) { throw "uv python install 失败（$LASTEXITCODE）" }

$foundOutput = & uv python find $PythonVersion
if ($LASTEXITCODE -ne 0) { throw "uv python find 失败（$LASTEXITCODE）" }
$found = ($foundOutput | Select-Object -Last 1).Trim()
if (-not $found -or -not (Test-Path $found)) { throw "uv python find 返回了不存在的路径：$found" }
$baseDir = Split-Path -Parent $found

Write-Host "[python] 复制 $baseDir -> $dest"
New-Item -ItemType Directory -Force -Path $dest | Out-Null
& robocopy $baseDir $dest /E /NFL /NDL /NJH /NJS /NP | Out-Null
# robocopy 0-7 都是成功；>=8 才是失败
if ($LASTEXITCODE -ge 8) { throw "robocopy 失败（$LASTEXITCODE）" }

Write-Host "[python] 安装 pyengine 运行期依赖 ..."
& uv pip install --python $py --system --break-system-packages -r $reqs
if ($LASTEXITCODE -ne 0) { throw "uv pip install 失败（$LASTEXITCODE）" }

& $py -c "import starlette, pydantic, sqlmodel, uvicorn, sqlalchemy, httpx, reportlab, lark_oapi; print('[python] imports OK')"
if ($LASTEXITCODE -ne 0) { throw "内置运行时自检失败" }

$sizeMb = [math]::Round((Get-ChildItem $dest -Recurse -File | Measure-Object Length -Sum).Sum / 1MB, 1)
Write-Host "[python] 完成：$dest（$sizeMb MB）"
