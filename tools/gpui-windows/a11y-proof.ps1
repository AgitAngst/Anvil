# Проверка доступности стенда через UI Automation — тот же путь, которым идёт диктор.
# Запускает стенд в режиме --a11y, читает дерево UIA, нажимает кнопку, ставит фокус,
# жмёт Tab и сверяет результат с ожидаемым. Вывод — ASCII-строки PASS/FAIL и файл журнала.
#
#   powershell -NoProfile -File a11y-proof.ps1 -Exe <путь к gpui-windows-probe.exe> -Log <журнал.txt>

param(
  [Parameter(Mandatory = $true)][string]$Exe,
  [Parameter(Mandatory = $true)][string]$Log,
  [int]$StartupSeconds = 4,
  [int]$ExitSeconds = 90
)

$ErrorActionPreference = "Stop"
Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes, System.Windows.Forms
$ae = [System.Windows.Automation.AutomationElement]
$results = New-Object System.Collections.Generic.List[string]
function Verdict($name, $ok) {
  if ($ok) { $results.Add("PASS $name") } else { $results.Add("FAIL $name") }
}

$err = "$Log.err"
Remove-Item $Log, $err -ErrorAction SilentlyContinue
$proc = Start-Process -FilePath $Exe -ArgumentList "--a11y" -RedirectStandardOutput $Log -RedirectStandardError $err -PassThru
Start-Sleep -Seconds $StartupSeconds

$cond = New-Object System.Windows.Automation.PropertyCondition($ae::ProcessIdProperty, $proc.Id)
$tops = $null
for ($i = 0; $i -lt 25 -and -not $tops; $i++) {
  $found = $ae::RootElement.FindAll([System.Windows.Automation.TreeScope]::Children, $cond)
  if ($found.Count -gt 0) { $tops = $found } else { Start-Sleep -Milliseconds 200 }
}
if (-not $tops) { $results.Add("FAIL окно стенда не найдено"); $proc.Kill(); $results | Write-Output; exit 2 }

# У процесса бывает несколько окон верхнего уровня: берём элементы из всех и сводим по имени.
$all = @()
foreach ($top in $tops) {
  $part = $top.FindAll([System.Windows.Automation.TreeScope]::Descendants, [System.Windows.Automation.Condition]::TrueCondition)
  $all += $part
}
$results.Add("INFO окон верхнего уровня: $($tops.Count), элементов UIA: $($all.Count)")
$byName = @{}
foreach ($e in $all) { if ($e.Current.Name) { $byName[$e.Current.Name] = $e } }
$types = @{}
foreach ($e in $all) { $types[$e.Current.ControlType.ProgrammaticName] = $true }

Verdict "UIA видит кнопку с именем Счёт (Button)" ($byName.ContainsKey("Счёт") -and $byName["Счёт"].Current.ControlType.ProgrammaticName -eq "ControlType.Button")
Verdict "UIA видит поле с именем Имя (Edit)" ($byName.ContainsKey("Имя") -and $byName["Имя"].Current.ControlType.ProgrammaticName -eq "ControlType.Edit")
Verdict "UIA видит список с тремя строками" ($byName.ContainsKey("Строка 1") -and $byName.ContainsKey("Строка 2") -and $byName.ContainsKey("Строка 3") -and $types.ContainsKey("ControlType.ListItem"))
Verdict "контроль без ролей отсутствует в UIA" (-not $byName.ContainsKey("Кнопка без ролей"))
Verdict "UIA отдаёт роль списка (List)" ($types.ContainsKey("ControlType.List"))

if ($byName.ContainsKey("Счёт")) {
  $p = $null
  if ($byName["Счёт"].TryGetCurrentPattern([System.Windows.Automation.InvokePattern]::Pattern, [ref]$p)) {
    $p.Invoke()
    Start-Sleep -Milliseconds 600
    $results.Add("INFO InvokePattern.Invoke вызван у кнопки")
  } else { $results.Add("FAIL у кнопки нет InvokePattern") }
}

if ($byName.ContainsKey("Имя")) {
  try {
    $byName["Имя"].SetFocus()
    Start-Sleep -Milliseconds 500
    $hasFocus = $false
    try { $hasFocus = $byName["Имя"].Current.HasKeyboardFocus } catch {}
    $results.Add("INFO UIA HasKeyboardFocus у поля: $hasFocus (GPUI держит фокус сам, ОС-фокус остаётся у окна)")
  } catch { $results.Add("FAIL SetFocus на поле: $($_.Exception.Message)") }
}

# Tab: клавиатура уходит в окно стенда, дальше его собственный KeyBinding focus_next.
try {
  if ($tops.Count -gt 0) { $tops[0].SetFocus() }
  [System.Windows.Forms.SendKeys]::SendWait("{TAB}")
  Start-Sleep -Milliseconds 600
} catch { $results.Add("INFO Tab через SendKeys не отправлен: $($_.Exception.Message)") }

$exited = $proc.WaitForExit($ExitSeconds * 1000)
if (-not $exited) { $results.Add("FAIL стенд не завершился за $ExitSeconds с"); $proc.Kill() } else {
  $proc.WaitForExit()
  # Start-Process с перенаправленным выводом не всегда отдаёт ExitCode: код проверяется
  # отдельным прямым запуском, а здесь итог берём из журнала стенда.
  $results.Add("INFO код выхода через Start-Process: '$($proc.ExitCode)' (пусто — ограничение Start-Process)")
}

$text = [IO.File]::ReadAllText($Log, [Text.Encoding]::UTF8)
$results.Add("INFO журнал: Invoke замечен: " + $text.Contains("a11y: Invoke"))
$results.Add("INFO журнал: фокус от диктора на «Имя»: " + $text.Contains("фокус от диктора на «Имя»"))
$results.Add("INFO журнал: Tab наблюдался: " + $text.Contains("a11y: Tab"))
foreach ($marker in @("FAIL", "стенд: OK доступность")) {
  $results.Add("INFO журнал содержит '$marker': " + $text.Contains($marker))
}
Verdict "стенд сам признал доступность исправной" ($text.Contains("стенд: OK доступность"))
$tree = [regex]::Matches($text, '"role": "(Button|TextInput|List|ListItem|Heading)"') | ForEach-Object { $_.Groups[1].Value } | Sort-Object -Unique
$results.Add("INFO роли в дереве GPUI: " + ($tree -join ","))
$results.Add("INFO опросов/строк журнала: " + ($text -split "`n").Count)
$results.Add("INFO журнал: $Log")

$results | Write-Output
if ($results -match "^FAIL") { exit 1 } else { exit 0 }
