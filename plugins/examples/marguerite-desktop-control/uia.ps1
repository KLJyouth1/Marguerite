param(
  [string]$Action = "windows",
  [string]$ArgsB64 = ""
)

$ErrorActionPreference = "Stop"
try {
  [Console]::OutputEncoding = [System.Text.Encoding]::UTF8
  $OutputEncoding = [System.Text.Encoding]::UTF8
} catch {}

Add-Type -AssemblyName UIAutomationClient
Add-Type -AssemblyName UIAutomationTypes
Add-Type -AssemblyName System.Windows.Forms
Add-Type -AssemblyName System.Drawing

Add-Type @"
using System;
using System.Runtime.InteropServices;
public class MdcMouse {
  [DllImport("user32.dll")] public static extern bool SetCursorPos(int X, int Y);
  [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr hWnd);
  [DllImport("user32.dll")] public static extern void mouse_event(uint dwFlags, uint dx, uint dy, uint dwData, int dwExtraInfo);
}
"@

$AE = [System.Windows.Automation.AutomationElement]
$TS = [System.Windows.Automation.TreeScope]
$Cond = [System.Windows.Automation.Condition]
$opts = @{}
if ($ArgsB64) {
  $json = [System.Text.Encoding]::UTF8.GetString([Convert]::FromBase64String($ArgsB64))
  $opts = $json | ConvertFrom-Json
}

function Write-Result($value) {
  $value | ConvertTo-Json -Depth 10 -Compress
  exit 0
}

function Write-Failure([string]$code, [string]$message) {
  @{ ok = $false; code = $code; error = $message } | ConvertTo-Json -Depth 4 -Compress
  exit 0
}

function Get-Prop($element, [string]$name) {
  try { return $element.Current.$name } catch { return $null }
}

function Get-WindowList {
  $root = $AE::RootElement
  $out = New-Object System.Collections.ArrayList
  $children = $root.FindAll($TS::Children, $Cond::TrueCondition)
  foreach ($w in $children) {
    try {
      $procId = $w.Current.ProcessId
      $proc = Get-Process -Id $procId -ErrorAction SilentlyContinue
      $rect = $w.Current.BoundingRectangle
      [void]$out.Add([pscustomobject]@{
        handle = $w.Current.NativeWindowHandle
        pid = $procId
        process = if ($proc) { $proc.ProcessName } else { "" }
        title = [string]$w.Current.Name
        className = [string]$w.Current.ClassName
        x = [int]$rect.X
        y = [int]$rect.Y
        width = [int]$rect.Width
        height = [int]$rect.Height
      })
    } catch {}
  }
  return $out
}

function Find-Window([string]$title) {
  $candidates = @()
  foreach ($w in Get-WindowList) {
    if ($w.width -le 0 -or $w.height -le 0) { continue }
    $score = 0
    if ($w.process -match "(?i)marguerite") { $score += 10 }
    if ($title -and $w.title -ieq $title) { $score += 30 }
    elseif ($title -and $w.title -match [regex]::Escape($title)) { $score += 5 }
    if ($title -and $title -match "(?i)marguerite" -and $w.title -match "(?i)marguerite") { $score += 5 }
    # 排除 Tauri 的单实例隐藏窗口（16x16，标题 com.marguerite.workbench-siw）
    # 和事件线程窗口；否则它们会与主窗口同分，树/截图会抓错对象。
    if ($w.width -lt 64 -or $w.height -lt 64) { $score -= 40 }
    if ($w.className -match '(?i)siw|Tao Thread') { $score -= 40 }
    if ($score -gt 0) { $candidates += [pscustomobject]@{ score = $score; handle = $w.handle; title = $w.title; pid = $w.pid } }
  }
  $candidates = @($candidates | Sort-Object -Property score -Descending)
  if ($candidates.Count -gt 0) {
    return $AE::FromHandle([IntPtr]$candidates[0].handle)
  }
  foreach ($name in @("marguerite-gui", "Marguerite")) {
    $proc = Get-Process -Name $name -ErrorAction SilentlyContinue | Select-Object -First 1
    if ($proc -and $proc.MainWindowHandle -ne 0) {
      return $AE::FromHandle([IntPtr]$proc.MainWindowHandle)
    }
  }
  return $null
}

function Get-Patterns($element) {
  $patterns = @()
  foreach ($p in @(
    [System.Windows.Automation.InvokePattern]::Pattern,
    [System.Windows.Automation.ValuePattern]::Pattern,
    [System.Windows.Automation.TogglePattern]::Pattern,
    [System.Windows.Automation.SelectionItemPattern]::Pattern,
    [System.Windows.Automation.ExpandCollapsePattern]::Pattern
  )) {
    $obj = $null
    try {
      if ($element.TryGetCurrentPattern($p, [ref]$obj)) {
        $patterns += ($p.ProgrammaticName -replace "^PatternIdentifiers\.", "" -replace "Pattern$", "")
      }
    } catch {}
  }
  return $patterns
}

function Get-Value($element) {
  $vp = $null
  try {
    if ($element.TryGetCurrentPattern([System.Windows.Automation.ValuePattern]::Pattern, [ref]$vp)) {
      return [string]$vp.Current.Value
    }
  } catch {}
  return $null
}

$script:items = New-Object System.Collections.ArrayList
$script:count = 0
$script:maxNodes = 1200
$script:maxDepth = 10
if ($opts.max_nodes) { $script:maxNodes = [int]$opts.max_nodes }
if ($opts.max_depth) { $script:maxDepth = [int]$opts.max_depth }

function Walk-Tree($element, [int]$depth, [string]$path) {
  if ($script:count -ge $script:maxNodes) { return }
  $script:count++
  try {
    $cur = $element.Current
    $rect = $cur.BoundingRectangle
    $ct = [string]$cur.ControlType.ProgrammaticName -replace "^ControlType\.", ""
    $value = Get-Value $element
    [void]$script:items.Add([pscustomobject]@{
      path = $path
      depth = $depth
      name = [string]$cur.Name
      automationId = [string]$cur.AutomationId
      controlType = $ct
      className = [string]$cur.ClassName
      enabled = [bool]$cur.IsEnabled
      offscreen = [bool]$cur.IsOffscreen
      value = $value
      patterns = @(Get-Patterns $element)
      x = [int]$rect.X
      y = [int]$rect.Y
      width = [int]$rect.Width
      height = [int]$rect.Height
    })
  } catch {}
  if ($depth -lt $script:maxDepth) {
    try {
      $children = $element.FindAll($TS::Children, $Cond::TrueCondition)
      for ($i = 0; $i -lt $children.Count; $i++) {
        Walk-Tree $children[$i] ($depth + 1) "$path.$i"
      }
    } catch {}
  }
}

function Resolve-Element($window, $spec) {
  if ($null -eq $window) { return $null }
  if ($spec.path) {
    $el = $window
    $parts = ([string]$spec.path).Split(".")
    # 树路径形如 "0.2.1"：首段 "0" 是窗口自身，必须只跳过根段一次；
    # 旧实现把每个 "0" 都跳过，导致 "0.0" 永远解析成窗口，fill/read 打错对象。
    $start = 0
    if ($parts.Length -gt 0 -and $parts[0] -eq "0") { $start = 1 }
    for ($i = $start; $i -lt $parts.Length; $i++) {
      $part = $parts[$i]
      if ($part -eq "") { continue }
      $index = [int]$part
      $children = $el.FindAll($TS::Children, $Cond::TrueCondition)
      if ($index -lt 0 -or $index -ge $children.Count) { return $null }
      $el = $children[$index]
    }
    return $el
  }
  $conditions = @()
  if ($spec.automation_id) {
    $conditions += New-Object System.Windows.Automation.PropertyCondition($AE::AutomationIdProperty, [string]$spec.automation_id)
  }
  if ($spec.name) {
    $conditions += New-Object System.Windows.Automation.PropertyCondition($AE::NameProperty, [string]$spec.name)
  }
  if ($spec.control_type) {
    try {
      $controlType = [System.Windows.Automation.ControlType]::$($spec.control_type)
      $conditions += New-Object System.Windows.Automation.PropertyCondition($AE::ControlTypeProperty, $controlType)
    } catch {}
  }
  if ($conditions.Count -eq 0) { return $null }
  if ($conditions.Count -eq 1) { $condition = $conditions[0] }
  else { $condition = New-Object System.Windows.Automation.AndCondition($conditions) }
  return $window.FindFirst($TS::Descendants, $condition)
}

function Click-Element($element) {
  $invoke = $null
  try {
    if ($element.TryGetCurrentPattern([System.Windows.Automation.InvokePattern]::Pattern, [ref]$invoke)) {
      $invoke.Invoke(); Start-Sleep -Milliseconds 120; return $true
    }
  } catch {}
  $select = $null
  try {
    if ($element.TryGetCurrentPattern([System.Windows.Automation.SelectionItemPattern]::Pattern, [ref]$select)) {
      $select.Select(); Start-Sleep -Milliseconds 120; return $true
    }
  } catch {}
  $toggle = $null
  try {
    if ($element.TryGetCurrentPattern([System.Windows.Automation.TogglePattern]::Pattern, [ref]$toggle)) {
      $toggle.Toggle(); Start-Sleep -Milliseconds 120; return $true
    }
  } catch {}
  $rect = $element.Current.BoundingRectangle
  if ($rect.Width -le 0 -or $rect.Height -le 0) { return $false }
  $x = [int]($rect.X + $rect.Width / 2)
  $y = [int]($rect.Y + $rect.Height / 2)
  [MdcMouse]::SetCursorPos($x, $y) | Out-Null
  Start-Sleep -Milliseconds 60
  [MdcMouse]::mouse_event(0x0002, 0, 0, 0, 0)
  [MdcMouse]::mouse_event(0x0004, 0, 0, 0, 0)
  Start-Sleep -Milliseconds 120
  return $true
}

function Escape-SendKeys([string]$text) {
  $special = @("+", "^", "%", "~", "(", ")", "{", "}", "[", "]")
  $out = $text
  foreach ($ch in $special) {
    $out = $out.Replace($ch, "{" + $ch + "}")
  }
  return $out
}

try {
  switch ($Action) {
    "windows" {
      Write-Result @{ ok = $true; windows = @(Get-WindowList) }
    }
    "tree" {
      $window = Find-Window ([string]$opts.window_title)
      if ($null -eq $window) { Write-Failure "WINDOW_NOT_FOUND" "没有找到 Marguerite 窗口" }
      $rect = $window.Current.BoundingRectangle
      Walk-Tree $window 0 "0"
      Write-Result @{
        ok = $true
        window = [pscustomobject]@{
          title = [string]$window.Current.Name
          pid = $window.Current.ProcessId
          x = [int]$rect.X
          y = [int]$rect.Y
          width = [int]$rect.Width
          height = [int]$rect.Height
        }
        elements = @($script:items)
        truncated = ($script:count -ge $script:maxNodes)
      }
    }
    "click" {
      $window = Find-Window ([string]$opts.window_title)
      if ($null -eq $window) { Write-Failure "WINDOW_NOT_FOUND" "没有找到 Marguerite 窗口" }
      $element = Resolve-Element $window $opts
      if ($null -eq $element) { Write-Failure "ELEMENT_NOT_FOUND" "没有找到目标控件" }
      $ok = Click-Element $element
      Write-Result @{ ok = $ok; method = "uia"; name = [string]$element.Current.Name }
    }
    "fill" {
      $window = Find-Window ([string]$opts.window_title)
      if ($null -eq $window) { Write-Failure "WINDOW_NOT_FOUND" "没有找到 Marguerite 窗口" }
      $element = Resolve-Element $window $opts
      if ($null -eq $element) { Write-Failure "ELEMENT_NOT_FOUND" "没有找到目标控件" }
      $want = [string]$opts.value
      $vp = $null
      $hasVp = $false
      # WebView2 的 ValuePattern 可能延迟可用：首次探测失败时稍等重试一次。
      for ($attempt = 0; $attempt -lt 2; $attempt++) {
        try {
          if ($element.TryGetCurrentPattern([System.Windows.Automation.ValuePattern]::Pattern, [ref]$vp)) {
            $hasVp = $true
            break
          }
        } catch {}
        Start-Sleep -Milliseconds 120
      }
      if ($hasVp) {
        try {
          $vp.SetValue($want)
          Start-Sleep -Milliseconds 120
          $observed = $null
          try { $observed = [string]$vp.Current.Value } catch {}
          if ($observed -eq $want) {
            Write-Result @{ ok = $true; method = "ValuePattern"; value = $want; observed = $observed }
          }
          # SetValue 未生效时继续走鼠标+键盘，不直接宣告成功。
        } catch {}
      }
      try { $element.SetFocus() } catch {}
      try { [void][MdcMouse]::SetForegroundWindow([IntPtr]$window.Current.NativeWindowHandle) } catch {}
      try {
        $rect = $element.Current.BoundingRectangle
        [MdcMouse]::SetCursorPos([int]($rect.X + $rect.Width / 2), [int]($rect.Y + $rect.Height / 2)) | Out-Null
        Start-Sleep -Milliseconds 80
        [MdcMouse]::mouse_event(0x0002, 0, 0, 0, 0)
        [MdcMouse]::mouse_event(0x0004, 0, 0, 0, 0)
      } catch {}
      Start-Sleep -Milliseconds 120
      [System.Windows.Forms.SendKeys]::SendWait("^a")
      [System.Windows.Forms.SendKeys]::SendWait((Escape-SendKeys $want))
      Start-Sleep -Milliseconds 220
      # 重新解析并读取，确认文字确实进入控件；读不到就如实失败。
      $confirm = Resolve-Element $window $opts
      $observed = $null
      if ($null -ne $confirm) { $observed = Get-Value $confirm }
      $ok = ($null -ne $observed -and [string]$observed -eq $want)
      Write-Result @{ ok = $ok; method = "SendKeys"; value = $want; observed = $observed; code = $(if ($ok) { $null } else { "FILL_NOT_CONFIRMED" }) }
    }
    "toggle" {
      $window = Find-Window ([string]$opts.window_title)
      if ($null -eq $window) { Write-Failure "WINDOW_NOT_FOUND" "没有找到 Marguerite 窗口" }
      $element = Resolve-Element $window $opts
      if ($null -eq $element) { Write-Failure "ELEMENT_NOT_FOUND" "没有找到目标控件" }
      $toggle = $null
      if ($element.TryGetCurrentPattern([System.Windows.Automation.TogglePattern]::Pattern, [ref]$toggle)) {
        $toggle.Toggle()
        Write-Result @{ ok = $true; method = "TogglePattern"; state = [string]$toggle.Current.ToggleState }
      }
      # 有些 WinForms/WebView2 控件把 checkbox 暴露成 Pane，没有 TogglePattern；
      # 退回鼠标点击中心点，仍返回真实执行结果，不伪造 TogglePattern 状态。
      if (Click-Element $element) {
        Write-Result @{ ok = $true; method = "mouse" }
      }
      Write-Failure "PATTERN_UNAVAILABLE" "控件不支持 TogglePattern，鼠标点击也未成功"
    }
    "read" {
      $window = Find-Window ([string]$opts.window_title)
      if ($null -eq $window) { Write-Failure "WINDOW_NOT_FOUND" "没有找到 Marguerite 窗口" }
      $element = Resolve-Element $window $opts
      if ($null -eq $element) { Write-Failure "ELEMENT_NOT_FOUND" "没有找到目标控件" }
      Write-Result @{
        ok = $true
        name = [string]$element.Current.Name
        automation_id = [string]$element.Current.AutomationId
        control_type = ([string]$element.Current.ControlType.ProgrammaticName -replace "^ControlType\.", "")
        value = (Get-Value $element)
        patterns = @(Get-Patterns $element)
      }
    }
    "press" {
      $window = Find-Window ([string]$opts.window_title)
      if ($null -eq $window) { Write-Failure "WINDOW_NOT_FOUND" "没有找到 Marguerite 窗口" }
      $element = Resolve-Element $window $opts
      if ($element) { $element.SetFocus(); Start-Sleep -Milliseconds 80 }
      try { [void][MdcMouse]::SetForegroundWindow([IntPtr]$window.Current.NativeWindowHandle) } catch {}
      $keys = [string]$opts.keys
      if (-not $keys) { $keys = "{ENTER}" }
      if ($keys -match "^[A-Za-z0-9]+$" -and $keys.Length -gt 1) { $keys = "{" + $keys + "}" }
      [System.Windows.Forms.SendKeys]::SendWait($keys)
      Write-Result @{ ok = $true; method = "SendKeys"; keys = $keys }
    }
    "drag" {
      $window = Find-Window ([string]$opts.window_title)
      if ($null -eq $window) { Write-Failure "WINDOW_NOT_FOUND" "没有找到 Marguerite 窗口" }
      $source = Resolve-Element $window $opts.source
      $target = Resolve-Element $window $opts.target
      if ($null -eq $source) { Write-Failure "ELEMENT_NOT_FOUND" "没有找到拖拽源" }
      if ($null -eq $target) { Write-Failure "ELEMENT_NOT_FOUND" "没有找到拖拽目标" }
      $a = $source.Current.BoundingRectangle
      $b = $target.Current.BoundingRectangle
      $sx = [int]($a.X + $a.Width / 2); $sy = [int]($a.Y + $a.Height / 2)
      $tx = [int]($b.X + $b.Width / 2); $ty = [int]($b.Y + $b.Height / 2)
      [MdcMouse]::SetCursorPos($sx, $sy) | Out-Null
      Start-Sleep -Milliseconds 100
      [MdcMouse]::mouse_event(0x0002, 0, 0, 0, 0)
      for ($i = 1; $i -le 15; $i++) {
        $x = [int]($sx + ($tx - $sx) * $i / 15)
        $y = [int]($sy + ($ty - $sy) * $i / 15)
        [MdcMouse]::SetCursorPos($x, $y) | Out-Null
        Start-Sleep -Milliseconds 25
      }
      [MdcMouse]::mouse_event(0x0004, 0, 0, 0, 0)
      Write-Result @{ ok = $true; from = @{ x = $sx; y = $sy }; to = @{ x = $tx; y = $ty } }
    }
    "screenshot" {
      $path = [string]$opts.path
      if (-not $path) { Write-Failure "INVALID_ARGUMENT" "缺少 path" }
      $bounds = $null
      if (-not $opts.screen) {
        $window = Find-Window ([string]$opts.window_title)
        if ($null -eq $window) { Write-Failure "WINDOW_NOT_FOUND" "没有找到 Marguerite 窗口" }
        $bounds = $window.Current.BoundingRectangle
      }
      if (-not $bounds) {
        $bounds = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds
      }
      $width = [int]$bounds.Width
      $height = [int]$bounds.Height
      if ($width -le 0 -or $height -le 0) { Write-Failure "INVALID_BOUNDS" "窗口尺寸为 0" }
      $bitmap = New-Object System.Drawing.Bitmap($width, $height)
      $graphics = [System.Drawing.Graphics]::FromImage($bitmap)
      $graphics.CopyFromScreen([int]$bounds.X, [int]$bounds.Y, 0, 0, $bitmap.Size)
      $bitmap.Save($path, [System.Drawing.Imaging.ImageFormat]::Png)
      $graphics.Dispose()
      $bitmap.Dispose()
      Write-Result @{ ok = $true; path = $path; width = $width; height = $height }
    }
    default {
      Write-Failure "UNKNOWN_ACTION" "未知动作：$Action"
    }
  }
} catch {
  Write-Failure "UIA_EXCEPTION" ($_.Exception.Message + " @ " + $_.InvocationInfo.PositionMessage)
}
