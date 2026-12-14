<#
.SYNOPSIS
  Живая проверка витрины gpui-kit-gallery: дампы дерева (страницы «Компоненты»
  и «Движение»), шаги Tab и Shift+Tab ровно на одну остановку и Ctrl+K в поиск.

.DESCRIPTION
  Клавиши уходят только в собственное окно стенда: перед каждой отправкой
  проверяется, что foreground HWND принадлежит процессу витрины, а после
  прогона прежнее foreground-окно возвращается. Чужие окна не трогаются.

  Дамп пишет сама витрина в env ANVIL_GPUI_A11Y_DUMP при рендере; дерево GPUI
  появляется после подключения UIA-клиента, поэтому стенд сначала перечисляет
  элементы UIA, затем лёгким ресайзом своего окна просит новый кадр.

.EXAMPLE
  powershell -NoProfile -File check_a11y_live.ps1 -Exe .\gpui-kit-gallery.exe -OutDir .\shots
  powershell -NoProfile -File check_a11y_live.ps1 -Exe .\gpui-kit-gallery.exe -OutDir .\shots -Lang en
#>
param(
  [Parameter(Mandatory = $true)][string]$Exe,
  [Parameter(Mandatory = $true)][string]$OutDir,
  [ValidateSet("ru", "en")][string]$Lang = "ru"
)
$ErrorActionPreference = "Stop"
Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes
Add-Type @"
using System;
using System.Runtime.InteropServices;
public static class StandWin32 {
  [DllImport("user32.dll")] public static extern bool SetWindowPos(IntPtr h, IntPtr a, int x, int y, int cx, int cy, uint f);
  [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
  [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
  [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
  [DllImport("user32.dll")] public static extern bool IsWindow(IntPtr h);
  [DllImport("user32.dll", SetLastError = true)] public static extern uint SendInput(uint n, INPUT[] p, int cb);
  [DllImport("user32.dll")] public static extern uint MapVirtualKey(uint uCode, uint uMapType);
  [StructLayout(LayoutKind.Sequential)] public struct INPUT { public uint type; public InputUnion U; }
  [StructLayout(LayoutKind.Explicit)] public struct InputUnion { [FieldOffset(0)] public MOUSEINPUT mi; [FieldOffset(0)] public KEYBDINPUT ki; [FieldOffset(0)] public HARDWAREINPUT hi; }
  [StructLayout(LayoutKind.Sequential)] public struct MOUSEINPUT { public int dx, dy; public uint mouseData, dwFlags, time; public IntPtr dwExtraInfo; }
  [StructLayout(LayoutKind.Sequential)] public struct KEYBDINPUT { public ushort wVk, wScan; public uint dwFlags, time; public IntPtr dwExtraInfo; }
  [StructLayout(LayoutKind.Sequential)] public struct HARDWAREINPUT { public uint uMsg; public ushort wParamL, wParamH; }
  public static uint SendKeyStroke(ushort vk, bool down) {
    KEYBDINPUT ki = new KEYBDINPUT();
    ki.wVk = vk;
    ki.wScan = (ushort)MapVirtualKey(vk, 0);
    ki.dwFlags = down ? 0x0008u : (0x0008u | 0x0002u);
    INPUT inp = new INPUT();
    inp.type = 1;
    inp.U.ki = ki;
    return SendInput(1, new INPUT[] { inp }, Marshal.SizeOf(inp));
  }
}
"@

$names = if ($Lang -eq "ru") {
  @{ compTab = "Компоненты — вкладка в шапке"; motionTab = "Движение — вкладка в шапке"
    sideMotion = "Движение — строка в боковой панели"; search = "Поиск проектов"
    args = @("--ru", "--dark", "--reduced") }
} else {
  @{ compTab = "Components — header tab"; motionTab = "Motion — header tab"
    sideMotion = "Motion — side-panel row"; search = "Search projects"
    args = @("--en", "--light", "--reduced") }
}

$script:failures = 0
function Report([string]$id, [bool]$ok, [string]$detail) {
  if ($ok) { Write-Output "PASS $id $detail" } else { $script:failures++; Write-Output "FAIL $id $detail" }
}
function Send-Key([UInt16]$vk, [bool]$down) {
  # winit в GPUI распознаёт клавишу по скан-коду: VK без скан-кода фокус не двигает.
  # Сборка INPUT — в C# (`SendKeyStroke`): PowerShell вложенные структуры теряет.
  $sent = [StandWin32]::SendKeyStroke($vk, $down)
  if ($sent -ne 1) { throw "SendInput vk=$vk down=$down вернул $sent" }
}
function Send-Keys([UInt16[]]$vks) {
  foreach ($vk in $vks) { Send-Key $vk $true }
  for ($i = $vks.Length - 1; $i -ge 0; $i--) { Send-Key $vks[$i] $false }
}

New-Item -ItemType Directory -Force $OutDir | Out-Null
# Витрина переписывает дамп при каждом рендере, поэтому живая копия — отдельно,
# а снимки страниц копируются в свои файлы сразу после соответствующего кадра.
$dumpLive = Join-Path $OutDir "a11y-$Lang-live.json"
$dumpComponents = Join-Path $OutDir "a11y-$Lang-components.json"
$dumpMotion = Join-Path $OutDir "a11y-$Lang-motion.json"
Remove-Item $dumpLive, $dumpComponents, $dumpMotion -ErrorAction SilentlyContinue
$env:ANVIL_GPUI_A11Y_DUMP = $dumpLive

$prevForeground = [StandWin32]::GetForegroundWindow()
$p = Start-Process -FilePath $Exe -ArgumentList $names.args -PassThru
Write-Output "START pid=$($p.Id) lang=$Lang"
try {
  $ae = [System.Windows.Automation.AutomationElement]
  $top = $null
  for ($i = 0; $i -lt 80 -and -not $top; $i++) {
    Start-Sleep -Milliseconds 250
    $cond = New-Object System.Windows.Automation.PropertyCondition($ae::ProcessIdProperty, $p.Id)
    $found = $ae::RootElement.FindAll([System.Windows.Automation.TreeScope]::Children, $cond)
    if ($found.Count -gt 0) { $top = $found[0] }
  }
  if (-not $top) { throw "нет окна процесса $($p.Id)" }
  $hwnd = [IntPtr]$top.Current.NativeWindowHandle
  Write-Output "WINDOW hwnd=$hwnd name=$($top.Current.Name)"

  function Get-Elements {
    for ($i = 0; $i -lt 40; $i++) {
      $all = $top.FindAll([System.Windows.Automation.TreeScope]::Descendants, [System.Windows.Automation.Condition]::TrueCondition)
      if ($all.Count -gt 0) { return $all }
      Start-Sleep -Milliseconds 250
    }
    return $top.FindAll([System.Windows.Automation.TreeScope]::Descendants, [System.Windows.Automation.Condition]::TrueCondition)
  }
  function Force-Render {
    [void][StandWin32]::SetWindowPos($hwnd, [IntPtr]::Zero, 0, 0, 1801, 1126, 0x0004)
    Start-Sleep -Milliseconds 400
    [void][StandWin32]::SetWindowPos($hwnd, [IntPtr]::Zero, 0, 0, 1800, 1125, 0x0004)
    Start-Sleep -Milliseconds 400
  }
  function Find-ByName([string]$name) {
    foreach ($e in (Get-Elements)) { if ($e.Current.Name -eq $name) { return $e } }
    return $null
  }
  function Focused-Name {
    try { $f = $ae::FocusedElement; if ($f) { return $f.Current.Name } } catch { }
    return "<нет>"
  }
  function Assert-OwnForeground([string]$step) {
    # Окно процесса может ещё не уметь становиться foreground с первого вызова:
    # повторяем SetForegroundWindow, пока foreground не станет ровно наше окно.
    # Если не стало — падаем, клавиши в чужой foreground не уходят никогда.
    for ($i = 0; $i -lt 15; $i++) {
      $fg = [StandWin32]::GetForegroundWindow()
      $pid2 = [uint32]0
      [void][StandWin32]::GetWindowThreadProcessId($fg, [ref]$pid2)
      if ($fg -eq $hwnd -and $pid2 -eq $p.Id) { return }
      [void][StandWin32]::SetForegroundWindow($hwnd)
      Start-Sleep -Milliseconds 200
    }
    $fg = [StandWin32]::GetForegroundWindow()
    $pid2 = [uint32]0
    [void][StandWin32]::GetWindowThreadProcessId($fg, [ref]$pid2)
    throw "${step}: foreground не своё окно (hwnd=$fg pid=$pid2, ждали $hwnd/$($p.Id)), клавиши не отправлены"
  }
  function Send-ToOwnWindow([string]$step, [scriptblock]$keys) {
    Assert-OwnForeground $step
    & $keys
    Start-Sleep -Milliseconds 400
  }
  function Wait-Dump([string]$path) {
    for ($i = 0; $i -lt 40; $i++) {
      if (Test-Path $path) {
        $l1 = (Get-Item $path).Length
        Start-Sleep -Milliseconds 300
        if ($l1 -gt 0 -and $l1 -eq (Get-Item $path).Length) { return $true }
      }
      Start-Sleep -Milliseconds 250
    }
    return $false
  }

  $all = Get-Elements
  Report "uia-tree" ($all.Count -gt 0) "descendants=$($all.Count)"
  Force-Render
  $dumpOk = Wait-Dump $dumpLive
  if ($dumpOk) { Copy-Item $dumpLive $dumpComponents -Force }
  Report "dump-components" ($dumpOk -and (Test-Path $dumpComponents)) "path=$dumpComponents"

  $compTab = Find-ByName $names.compTab
  Report "find-comp-tab" ($null -ne $compTab) "name=$($names.compTab)"
  function Wait-Focused([string]$expected) {
    for ($i = 0; $i -lt 15; $i++) {
      if ((Focused-Name) -eq $expected) { return $true }
      Start-Sleep -Milliseconds 200
    }
    return (Focused-Name) -eq $expected
  }
  [void][StandWin32]::SetForegroundWindow($hwnd)
  Start-Sleep -Milliseconds 300
  Assert-OwnForeground "setfocus"
  $compTab.SetFocus()
  Report "setfocus-comp-tab" ((Wait-Focused $names.compTab)) "focused=$(Focused-Name)"

  Send-ToOwnWindow "tab" { Send-Keys ([UInt16[]]@(0x09)) }
  Report "tab-one-step" ((Wait-Focused $names.motionTab)) "focused=$(Focused-Name) expected=$($names.motionTab)"

  Send-ToOwnWindow "shift-tab" {
    Send-Key 0x10 $true; Send-Key 0x09 $true; Send-Key 0x09 $false; Send-Key 0x10 $false
  }
  Report "shift-tab-one-step-back" ((Wait-Focused $names.compTab)) "focused=$(Focused-Name) expected=$($names.compTab)"

  Send-ToOwnWindow "ctrl-k" {
    Send-Key 0x11 $true; Send-Key 0x4B $true; Send-Key 0x4B $false; Send-Key 0x11 $false
  }
  Report "ctrl-k-focus-search" ((Wait-Focused $names.search)) "focused=$(Focused-Name) expected=$($names.search)"

  $sideMotion = Find-ByName $names.sideMotion
  Report "find-side-motion" ($null -ne $sideMotion) "name=$($names.sideMotion)"
  $invoke = $null
  if ($sideMotion.TryGetCurrentPattern([System.Windows.Automation.InvokePattern]::Pattern, [ref]$invoke)) { $invoke.Invoke() }
  Start-Sleep -Milliseconds 500
  Force-Render
  if (Wait-Dump $dumpLive) { Copy-Item $dumpLive $dumpMotion -Force }
  Report "dump-motion" (Test-Path $dumpMotion) "path=$dumpMotion"
}
finally {
  if ($prevForeground -ne [IntPtr]::Zero -and [StandWin32]::IsWindow($prevForeground)) {
    [void][StandWin32]::SetForegroundWindow($prevForeground)
  }
  if (-not $p.HasExited) { Stop-Process -Id $p.Id -Force }
  Write-Output "STOP pid=$($p.Id)"
}
if ($script:failures -gt 0) { exit 1 }
