$ErrorActionPreference = 'Stop'
$REPO_ROOT = (Resolve-Path (Join-Path $PSScriptRoot '..\..')).Path
$zip = Join-Path (Join-Path $REPO_ROOT 'deliverables') 'Marguerite_工作台升级总览.pptx'
Add-Type -AssemblyName System.IO.Compression.FileSystem
$z = [System.IO.Compression.ZipFile]::OpenRead($zip)
$slides = @($z.Entries | Where-Object { $_.FullName -match '^ppt/slides/slide[0-9]+\.xml$' })
$size = (Get-Item $zip).Length
Write-Output ("Slide XML count: {0}" -f $slides.Count)
Write-Output ("File size bytes: {0}" -f $size)
$z.Dispose()
if ($size -le 0 -or $slides.Count -eq 0) {
    Write-Error "PPTX 验证失败：文件为空或没有幻灯片 XML"
    exit 1
}
Write-Output "PPTX verification: OK"