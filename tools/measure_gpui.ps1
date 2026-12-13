<#
.SYNOPSIS
    Reproducible alternating GPUI/egui (eframe) pilot benchmark for Windows PowerShell 5.1+.

.DESCRIPTION
    For each round this script launches the GPUI demo and the egui demo
    back-to-back, measuring the time from process start until a visible main
    window of the launched PID with the expected title appears, waiting a
    stabilization pause, then sampling idle CPU time and memory, and finally
    closing only the process it started.

    Window detection is strict. A window counts only when all of these hold:
      - it is a top-level window (EnumWindows) whose owner PID is exactly the
        PID returned by Start-Process;
      - IsWindowVisible reports it as visible;
      - its window class is not a console host class
        (ConsoleWindowClass, PseudoConsoleWindow, CASCADIA_HOSTING_WINDOW_CLASS);
      - its caption starts, case-sensitively and ordinally, with the expected
        title for that app (-GpuiWindowTitle / -EguiWindowTitle).
    There is no fallback to Process.MainWindowHandle and no "assume true"
    path: if the Win32 helper cannot be built at startup, or if any Win32 call
    used by the check fails (EnumWindows, GetWindowTextW, GetClassNameW), the
    script fails with a non-zero exit code instead of reporting a window.

    To remove the bias of always starting the same app first, the order
    alternates per round: odd rounds are AB (GPUI, then egui) and even rounds
    are BA (egui, then GPUI). Each app still gets exactly RunsPerApp launches.
    Every run record carries its Round, RoundOrder (AB/BA) and Position (1 or
    2 within the round), plus the PID, window handle, window class and the
    observed window title that satisfied the check. Medians are grouped by app
    over all its successful runs regardless of position.

    Units in the output:
      - time to visible main window     ms (from just before Start-Process to
                                          the first poll that sees the window;
                                          NOT a first-frame time)
      - idle CPU, one logical core      %  (process CPU seconds / wall seconds * 100)
      - idle CPU, all cores             %  (one-core value / logical processor count)
      - working set / private bytes     MiB (bytes / 1048576), median of samples

    The reported values are medians across successful runs (successful runs
    only). The JSON report keeps every run and the per-app summary carries
    min/max, so the dispersion can be inspected; no outlier is discarded.

    Focus state: the pilot stands do not start in the same widget state (the
    GPUI stand puts keyboard focus in the search field, the eframe stand does
    not). After the window is found the script tries to move the foreground to
    its own console window, then measures whether the pilot window is the
    foreground window at the start of idle sampling. The attempt result and the
    observed foreground state are recorded per run, so the numbers can be read
    with the actual focus state in mind; the script never synthesizes input
    into the window.

    Comparability: both executables should come from one compiler and one
    build target for the numbers to mean anything; these measurements describe
    the given exes on this Windows machine only and are not a promise for any
    other program (Anvil included).

    Measurement error and CPU semantics:
      - Time to visible window is sampled by polling every PollIntervalMs
        (default 50 ms). The polling interval bounds only the sampling
        granularity: the value already includes the time Start-Process takes
        to return, process creation and thread start-up, and any scheduler
        delay of this script, so the real error can exceed one poll interval.
        Treat the value as a conservative upper estimate with PollIntervalMs
        granularity; it is not a guaranteed bound and not a frame time.
      - Idle CPU is the launched process's total processor time (user +
        kernel, all threads of that process only; child processes are
        excluded) at the last idle sample minus the value at the first idle
        sample, divided by the wall-clock seconds between those two samples.
        It is a mean over the idle window: a burst inside the window is
        averaged in, not filtered out and not reported as a spike.
      - Working set and private bytes are taken from every idle sample; the
        per-run value is the median of those samples, the summary is the
        median across runs.

.PARAMETER GpuiExe
    Full or relative path to the GPUI pilot executable.

.PARAMETER EguiExe
    Full or relative path to the egui/eframe pilot executable.

.PARAMETER GpuiWindowTitle
    Expected caption of the GPUI main window; matched as a case-sensitive
    ordinal prefix. Default "GPUI Pilot" (the pilot stand uses
    "GPUI Pilot - GPUI 0.3.0").

.PARAMETER EguiWindowTitle
    Expected caption of the egui main window; matched as a case-sensitive
    ordinal prefix. Default "eframe Pilot" (the pilot stand uses
    "eframe Pilot - eframe 0.36.2").

.PARAMETER RunsPerApp
    Rounds to run. Each round launches GPUI once and egui once, so each app
    is launched RunsPerApp times. Default 6 (three AB rounds, three BA).

.PARAMETER TimeoutSeconds
    Maximum time to wait for the expected visible main window per run.
    Default 30.

.PARAMETER StabilizationSeconds
    Pause after the window becomes visible, before idle sampling. Default 15:
    the pilot stand's background task reports its event about 4 s after the
    window appears, which leaves about 10 s of settling before idle sampling.

.PARAMETER IdleSeconds
    Duration of the idle sampling phase per run. Default 5.

.PARAMETER IdleSampleIntervalMs
    Interval between idle samples, in milliseconds. Default 250.

.PARAMETER PollIntervalMs
    Interval for polling window visibility, in milliseconds. Default 50.
    It sets the sampling granularity only (see the error notes above).

.PARAMETER ExitTimeoutSeconds
    Graceful-close wait per run before the started process is killed. Default 5.

.PARAMETER JsonPath
    Optional path for a JSON report (parameters, exe SHA-256 hashes, expected
    titles, every run with its PID/HWND/title, and the medians summary).

.PARAMETER ShowOrderOnly
    Print the planned AB/BA launch sequence for RunsPerApp rounds and exit
    without starting anything. In this mode the exe paths are not checked,
    so placeholder paths may be passed to preview the order.

.EXAMPLE
    .\measure_gpui.ps1 -GpuiExe .\gpui-pilot.exe -EguiExe .\eframe-pilot.exe

.EXAMPLE
    .\measure_gpui.ps1 -GpuiExe .\gpui-pilot.exe -EguiExe .\eframe-pilot.exe `
        -RunsPerApp 6 -StabilizationSeconds 15 -IdleSeconds 10 `
        -JsonPath .\pilot.json

.NOTES
    - Only the process started by this script is closed/killed (by its PID,
      after a start-time check). Child processes spawned by a demo are not
      tracked or killed.
    - A run that times out, exits early, or errors is recorded as failed with
      the visible windows of its PID in the error text, its process is cleaned
      up, the remaining runs continue, and the script exits with code 1 if any
      run failed.
    - Close every other app and use the same machine/power plan for both
      demos; results are not comparable across different machines.
    - Windows only (window detection is User32), one machine, one session: the
      numbers describe these exes on this hardware and are not a promise for
      any other program, Anvil included. Build both exes with one compiler into
      one target before comparing them.
#>
[CmdletBinding()]
param(
    [Parameter(Mandatory = $true)]
    [string]$GpuiExe,

    [Parameter(Mandatory = $true)]
    [string]$EguiExe,

    [string]$GpuiWindowTitle = 'GPUI Pilot',

    [string]$EguiWindowTitle = 'eframe Pilot',

    [ValidateRange(1, 50)]
    [int]$RunsPerApp = 6,

    [ValidateRange(1, 3600)]
    [int]$TimeoutSeconds = 30,

    [ValidateRange(0, 3600)]
    [int]$StabilizationSeconds = 15,

    [ValidateRange(1, 3600)]
    [int]$IdleSeconds = 5,

    [ValidateRange(10, 10000)]
    [int]$IdleSampleIntervalMs = 250,

    [ValidateRange(1, 1000)]
    [int]$PollIntervalMs = 50,

    [ValidateRange(0, 120)]
    [int]$ExitTimeoutSeconds = 5,

    [string]$JsonPath,

    [switch]$ShowOrderOnly
)

$ErrorActionPreference = 'Stop'
$script:ActiveProcess = $null

$TimeoutMs = $TimeoutSeconds * 1000
$StabilizationMs = $StabilizationSeconds * 1000
$IdleMs = $IdleSeconds * 1000
$ExitTimeoutMs = $ExitTimeoutSeconds * 1000
$ProcessorCount = [Environment]::ProcessorCount
$ConsoleWindowClasses = @('ConsoleWindowClass', 'PseudoConsoleWindow', 'CASCADIA_HOSTING_WINDOW_CLASS')

# The Win32 helper is mandatory: without it there is no trustworthy window
# check, so the script stops here instead of degrading to a weaker signal.
if (-not ('MeasureWindowHelper' -as [type])) {
    try {
        Add-Type -ErrorAction Stop -TypeDefinition @'
using System;
using System.Collections.Generic;
using System.Runtime.InteropServices;
using System.Text;

public sealed class MeasureWindowInfo
{
    public long Handle;
    public bool Visible;
    public string ClassName;
    public string Title;
}

public static class MeasureWindowHelper
{
    private delegate bool EnumWindowsProc(IntPtr hWnd, IntPtr lParam);

    [DllImport("user32.dll", SetLastError = true)]
    private static extern bool EnumWindows(EnumWindowsProc lpEnumFunc, IntPtr lParam);

    [DllImport("user32.dll", SetLastError = true)]
    private static extern uint GetWindowThreadProcessId(IntPtr hWnd, out uint lpdwProcessId);

    [DllImport("user32.dll")]
    private static extern bool IsWindowVisible(IntPtr hWnd);

    [DllImport("user32.dll", CharSet = CharSet.Unicode, SetLastError = true)]
    private static extern int GetWindowTextLengthW(IntPtr hWnd);

    [DllImport("user32.dll", CharSet = CharSet.Unicode, SetLastError = true)]
    private static extern int GetWindowTextW(IntPtr hWnd, StringBuilder lpString, int nMaxCount);

    [DllImport("user32.dll", CharSet = CharSet.Unicode, SetLastError = true)]
    private static extern int GetClassNameW(IntPtr hWnd, StringBuilder lpClassName, int nMaxCount);

    [DllImport("user32.dll")]
    public static extern IntPtr GetForegroundWindow();

    [DllImport("user32.dll", SetLastError = true)]
    public static extern bool SetForegroundWindow(IntPtr hWnd);

    [DllImport("kernel32.dll")]
    public static extern IntPtr GetConsoleWindow();

    [DllImport("user32.dll")]
    public static extern IntPtr GetShellWindow();

    // Returns one entry per top-level window of the target PID.
    // Throws on any Win32 failure instead of returning a partial answer.
    public static MeasureWindowInfo[] Snapshot(uint targetPid)
    {
        List<MeasureWindowInfo> rows = new List<MeasureWindowInfo>();
        List<string> errors = new List<string>();

        EnumWindowsProc callback = delegate(IntPtr hWnd, IntPtr lParam)
        {
            uint pid;
            GetWindowThreadProcessId(hWnd, out pid);
            if (pid != targetPid) { return true; }

            bool visible = IsWindowVisible(hWnd);

            int length = GetWindowTextLengthW(hWnd);
            string title = string.Empty;
            if (length > 0)
            {
                StringBuilder titleBuffer = new StringBuilder(length + 1);
                int copied = GetWindowTextW(hWnd, titleBuffer, titleBuffer.Capacity);
                if (copied == 0)
                {
                    errors.Add("GetWindowTextW failed for HWND " + hWnd.ToInt64() + ", Win32 error " + Marshal.GetLastWin32Error());
                }
                title = titleBuffer.ToString();
            }

            StringBuilder classBuffer = new StringBuilder(256);
            string className;
            if (GetClassNameW(hWnd, classBuffer, classBuffer.Capacity) == 0)
            {
                errors.Add("GetClassNameW failed for HWND " + hWnd.ToInt64() + ", Win32 error " + Marshal.GetLastWin32Error());
                className = string.Empty;
            }
            else
            {
                className = classBuffer.ToString();
            }

            MeasureWindowInfo info = new MeasureWindowInfo();
            info.Handle = hWnd.ToInt64();
            info.Visible = visible;
            info.ClassName = className;
            info.Title = title;
            rows.Add(info);
            return true;
        };

        if (!EnumWindows(callback, IntPtr.Zero))
        {
            throw new Exception("EnumWindows failed, Win32 error " + Marshal.GetLastWin32Error());
        }
        if (errors.Count > 0)
        {
            throw new Exception(string.Join("; ", errors.ToArray()));
        }
        return rows.ToArray();
    }
}
'@
    }
    catch {
        throw "Cannot build the Win32 window helper; refusing to measure without it. $($_.Exception.Message)"
    }
}

function Resolve-ExePath {
    param([string]$Path, [string]$Label)
    if ([string]::IsNullOrWhiteSpace($Path)) {
        throw "$Label path is empty."
    }
    $full = [System.IO.Path]::GetFullPath($Path)
    if (-not (Test-Path -LiteralPath $full -PathType Leaf)) {
        throw "$Label executable not found: $full"
    }
    return $full
}

function Get-Median {
    param([double[]]$Values)
    if ($null -eq $Values -or $Values.Count -eq 0) { return $null }
    $sorted = @($Values | Sort-Object)
    $mid = [int]($sorted.Count / 2)
    if ($sorted.Count % 2 -eq 1) { return [double]$sorted[$mid] }
    return [double](($sorted[$mid - 1] + $sorted[$mid]) / 2.0)
}

function Get-RoundSequence {
    param([int]$Rounds)
    $sequence = New-Object System.Collections.Generic.List[object]
    for ($r = 1; $r -le $Rounds; $r++) {
        if ($r % 2 -eq 1) {
            $order = @('GPUI', 'egui')
            $label = 'AB (GPUI first)'
        }
        else {
            $order = @('egui', 'GPUI')
            $label = 'BA (egui first)'
        }
        for ($p = 1; $p -le 2; $p++) {
            $sequence.Add([pscustomobject]@{
                Round      = $r
                RoundOrder = $label
                Position   = $p
                App        = $order[$p - 1]
            })
        }
    }
    return $sequence
}

function Get-ProcessWindows {
    param([int]$TargetPid)
    $rows = @([MeasureWindowHelper]::Snapshot([uint32]$TargetPid))
    $windows = New-Object System.Collections.Generic.List[object]
    foreach ($row in $rows) {
        if ($null -eq $row) { continue }
        $windows.Add([pscustomobject]@{
            Handle    = [long]$row.Handle
            HandleHex = ('0x{0:X}' -f [long]$row.Handle)
            Visible   = [bool]$row.Visible
            Class     = [string]$row.ClassName
            Title     = [string]$row.Title
        })
    }
    return $windows
}

function Find-MainWindow {
    param([int]$TargetPid, [string]$ExpectedTitle)
    foreach ($window in (Get-ProcessWindows -TargetPid $TargetPid)) {
        if (-not $window.Visible) { continue }
        if ($ConsoleWindowClasses -contains $window.Class) { continue }
        if ([string]::IsNullOrEmpty($window.Title)) { continue }
        if (-not $window.Title.StartsWith($ExpectedTitle, [System.StringComparison]::Ordinal)) { continue }
        return $window
    }
    return $null
}

function Get-WindowDiagnostics {
    param([int]$TargetPid)
    $described = New-Object System.Collections.Generic.List[string]
    foreach ($window in (Get-ProcessWindows -TargetPid $TargetPid)) {
        if (-not $window.Visible) { continue }
        if ([string]::IsNullOrEmpty($window.Title)) { continue }
        $described.Add(("{0} [{1}] '{2}'" -f $window.HandleHex, $window.Class, $window.Title))
    }
    if ($described.Count -eq 0) { return 'no visible titled windows' }
    return ($described -join '; ')
}

function Set-IdleFocusToConsole {
    param([long]$WindowHandle)
    $target = [MeasureWindowHelper]::GetConsoleWindow()
    $targetName = 'console-focused'
    if ($target -eq [IntPtr]::Zero) {
        $target = [MeasureWindowHelper]::GetShellWindow()
        $targetName = 'shell-focused'
    }
    if ($target -eq [IntPtr]::Zero) { return 'no-focus-target' }
    try { [void][MeasureWindowHelper]::SetForegroundWindow($target) } catch { }
    Start-Sleep -Milliseconds 250
    $foreground = [MeasureWindowHelper]::GetForegroundWindow()
    if ([long]$foreground -eq [long]$target) { return $targetName }
    if ([long]$foreground -eq $WindowHandle) { return 'refused-pilot-still-foreground' }
    return 'other-window-foreground'
}

function Stop-OwnProcess {
    param(
        [System.Diagnostics.Process]$Process,
        [int]$GracefulTimeoutMs,
        [object]$ExpectedStartTime
    )
    if ($null -eq $Process) { return }
    try {
        if ($Process.HasExited) { return }
    }
    catch { return }

    try { [void]$Process.CloseMainWindow() } catch { }

    $exited = $false
    try { $exited = $Process.WaitForExit($GracefulTimeoutMs) } catch { $exited = $false }
    if ($exited) { return }

    # Kill only the PID we started, and only if it is still that same process
    # (guards against PID reuse).
    try {
        if ($null -ne $ExpectedStartTime) {
            $current = Get-Process -Id $Process.Id -ErrorAction SilentlyContinue
            if ($null -eq $current -or $current.StartTime -ne $ExpectedStartTime) { return }
        }
        $Process.Kill()
    }
    catch { }
    try { [void]$Process.WaitForExit(5000) } catch { }
}

function Invoke-MeasuredRun {
    param(
        [string]$App,
        [string]$ExePath,
        [string]$ExpectedTitle,
        [string]$ExeHash,
        [int]$Round,
        [string]$RoundOrder,
        [int]$Position
    )
    $proc = $null
    $expectedStart = $null
    $stopwatch = [System.Diagnostics.Stopwatch]::New()
    try {
        $stopwatch.Start()
        $proc = Start-Process -FilePath $ExePath -PassThru -ErrorAction Stop
        $script:ActiveProcess = $proc
        $pidOfRun = $proc.Id
        try {
            $proc.Refresh()
            $expectedStart = $proc.StartTime
        }
        catch { $expectedStart = $null }

        $window = $null
        while ($stopwatch.Elapsed.TotalMilliseconds -lt $TimeoutMs) {
            $proc.Refresh()
            if ($proc.HasExited) {
                throw "$App (PID $pidOfRun) exited before its window appeared (exit code $($proc.ExitCode))."
            }
            $window = Find-MainWindow -TargetPid $pidOfRun -ExpectedTitle $ExpectedTitle
            if ($null -ne $window) { break }
            Start-Sleep -Milliseconds $PollIntervalMs
        }
        if ($null -eq $window) {
            $diagnostics = Get-WindowDiagnostics -TargetPid $pidOfRun
            throw "$App (PID $pidOfRun) produced no visible window whose title starts with '$ExpectedTitle' within $TimeoutMs ms. Visible windows of that PID: $diagnostics"
        }
        $timeToVisibleMs = [math]::Round($stopwatch.Elapsed.TotalMilliseconds, 1)
        $windowHandle = $window.HandleHex
        $windowClass = $window.Class
        $windowTitle = $window.Title

        # Move the foreground off the pilot window before settling, so both apps
        # reach idle sampling in the same "window not foreground" state if Windows
        # allows it; the outcome is recorded rather than assumed.
        $focusAttempt = Set-IdleFocusToConsole -WindowHandle $window.Handle

        if ($StabilizationMs -gt 0) {
            Start-Sleep -Milliseconds $StabilizationMs
        }
        $proc.Refresh()
        if ($proc.HasExited) {
            throw "$App (PID $pidOfRun) exited during the stabilization pause (exit code $($proc.ExitCode))."
        }
        $windowIsForeground = ([long][MeasureWindowHelper]::GetForegroundWindow() -eq [long]$window.Handle)

        $cpuTimes = New-Object System.Collections.Generic.List[double]
        $stamps = New-Object System.Collections.Generic.List[double]
        $workingSetBytes = New-Object System.Collections.Generic.List[double]
        $privateBytes = New-Object System.Collections.Generic.List[double]

        $idleWatch = [System.Diagnostics.Stopwatch]::StartNew()
        while ($true) {
            $proc.Refresh()
            if ($proc.HasExited) {
                throw "$App (PID $pidOfRun) exited during idle sampling (exit code $($proc.ExitCode))."
            }
            $stamps.Add($idleWatch.Elapsed.TotalSeconds)
            $cpuTimes.Add($proc.TotalProcessorTime.TotalSeconds)
            $workingSetBytes.Add([double]$proc.WorkingSet64)
            $privateBytes.Add([double]$proc.PrivateMemorySize64)

            $remainingMs = $IdleMs - $idleWatch.Elapsed.TotalMilliseconds
            if ($remainingMs -le 0) { break }
            $sleepMs = [math]::Min([double]$IdleSampleIntervalMs, $remainingMs)
            Start-Sleep -Milliseconds ([int]$sleepMs)
        }

        if ($stamps.Count -lt 2) {
            throw "${App}: fewer than two idle samples were collected."
        }
        $wallSeconds = $stamps[$stamps.Count - 1] - $stamps[0]
        if ($wallSeconds -le 0) {
            throw "${App}: idle sampling produced no elapsed wall time."
        }
        $cpuSeconds = $cpuTimes[$cpuTimes.Count - 1] - $cpuTimes[0]
        if ($cpuSeconds -lt 0) { $cpuSeconds = 0 }
        $idleCpuOneCore = ($cpuSeconds / $wallSeconds) * 100.0

        return [pscustomobject]@{
            App                        = $App
            Round                      = $Round
            RoundOrder                 = $RoundOrder
            Position                   = $Position
            Success                    = $true
            Error                      = $null
            ProcessId                  = $pidOfRun
            WindowHandle               = $windowHandle
            WindowClass                = $windowClass
            WindowTitle                = $windowTitle
            ExpectedTitle              = $ExpectedTitle
            FocusAttempt               = $focusAttempt
            WindowForegroundAtIdle     = $windowIsForeground
            ExeSha256                  = $ExeHash
            TimeToVisibleWindowMs      = $timeToVisibleMs
            IdleCpuPercentOneCore      = [math]::Round($idleCpuOneCore, 3)
            IdleCpuPercentAllCores     = [math]::Round($idleCpuOneCore / $ProcessorCount, 3)
            WorkingSetMiB              = [math]::Round((Get-Median $workingSetBytes.ToArray()) / 1048576.0, 3)
            PrivateBytesMiB            = [math]::Round((Get-Median $privateBytes.ToArray()) / 1048576.0, 3)
            IdleSamples                = $stamps.Count
            IdleSampleWindowSeconds    = [math]::Round($wallSeconds, 3)
        }
    }
    finally {
        if ($null -ne $proc) {
            Stop-OwnProcess -Process $proc -GracefulTimeoutMs $ExitTimeoutMs -ExpectedStartTime $expectedStart
            if ($null -ne $script:ActiveProcess -and $script:ActiveProcess.Id -eq $proc.Id) {
                $script:ActiveProcess = $null
            }
        }
    }
}

if ($ShowOrderOnly) {
    $sequence = @(Get-RoundSequence -Rounds $RunsPerApp)
    Write-Host "Planned launch order for $RunsPerApp round(s) (AB = GPUI first, BA = egui first; nothing is started):"
    $sequence | Format-Table Round, RoundOrder, Position, App -AutoSize | Out-String | Write-Host
    $sequence | Group-Object App | ForEach-Object { Write-Host ("{0}: {1} launch(es)" -f $_.Name, $_.Count) }
    exit 0
}

$gpuiPath = Resolve-ExePath -Path $GpuiExe -Label 'GPUI'
$eguiPath = Resolve-ExePath -Path $EguiExe -Label 'egui'

$gpuiHash = (Get-FileHash -LiteralPath $gpuiPath -Algorithm SHA256).Hash
$eguiHash = (Get-FileHash -LiteralPath $eguiPath -Algorithm SHA256).Hash

$apps = @(
    @{ Name = 'GPUI'; Path = $gpuiPath; Title = $GpuiWindowTitle; Hash = $gpuiHash },
    @{ Name = 'egui'; Path = $eguiPath; Title = $EguiWindowTitle; Hash = $eguiHash }
)

Write-Host "GPUI exe : $gpuiPath"
Write-Host "GPUI SHA : $gpuiHash"
Write-Host "GPUI title (prefix): '$GpuiWindowTitle'"
Write-Host "egui exe : $eguiPath"
Write-Host "egui SHA : $eguiHash"
Write-Host "egui title (prefix): '$EguiWindowTitle'"
Write-Host "Rounds per app: $RunsPerApp (order AB/BA alternating per round) | timeout ${TimeoutMs} ms | stabilization ${StabilizationMs} ms | idle ${IdleMs} ms every ${IdleSampleIntervalMs} ms | poll ${PollIntervalMs} ms | logical processors: $ProcessorCount"

$results = New-Object System.Collections.Generic.List[object]

try {
    $sequence = @(Get-RoundSequence -Rounds $RunsPerApp)
    for ($round = 1; $round -le $RunsPerApp; $round++) {
        $roundSteps = @($sequence | Where-Object { $_.Round -eq $round })
        foreach ($step in $roundSteps) {
            $app = $apps | Where-Object { $_.Name -eq $step.App } | Select-Object -First 1
            Write-Host ("[{0}] round {1}/{2} {3}, position {4}: {5}" -f ([DateTime]::Now.ToString('HH:mm:ss')), $round, $RunsPerApp, $step.RoundOrder, $step.Position, $step.App)
            try {
                $run = Invoke-MeasuredRun -App $step.App -ExePath $app.Path -ExpectedTitle $app.Title -ExeHash $app.Hash -Round $round -RoundOrder $step.RoundOrder -Position $step.Position
                $results.Add($run)
                Write-Host ("    PID {0}, window {1} [{2}] '{3}', visible after {4} ms, idle CPU {5}% of one core, WS {6} MiB, private {7} MiB, focus: {8}, pilot foreground at idle: {9}" -f $run.ProcessId, $run.WindowHandle, $run.WindowClass, $run.WindowTitle, $run.TimeToVisibleWindowMs, $run.IdleCpuPercentOneCore, $run.WorkingSetMiB, $run.PrivateBytesMiB, $run.FocusAttempt, $run.WindowForegroundAtIdle)
            }
            catch {
                $results.Add([pscustomobject]@{
                    App                     = $step.App
                    Round                   = $round
                    RoundOrder              = $step.RoundOrder
                    Position                = $step.Position
                    Success                 = $false
                    Error                   = $_.Exception.Message
                    ProcessId               = $null
                    WindowHandle            = $null
                    WindowClass             = $null
                    WindowTitle             = $null
                    ExpectedTitle           = $app.Title
                    FocusAttempt            = $null
                    WindowForegroundAtIdle  = $null
                    ExeSha256               = $app.Hash
                    TimeToVisibleWindowMs   = $null
                    IdleCpuPercentOneCore   = $null
                    IdleCpuPercentAllCores  = $null
                    WorkingSetMiB           = $null
                    PrivateBytesMiB         = $null
                    IdleSamples             = $null
                    IdleSampleWindowSeconds = $null
                })
                Write-Warning ("{0} round {1} failed: {2}" -f $step.App, $round, $_.Exception.Message)
            }
        }
    }
}
finally {
    if ($null -ne $script:ActiveProcess) {
        Stop-OwnProcess -Process $script:ActiveProcess -GracefulTimeoutMs $ExitTimeoutMs -ExpectedStartTime $null
        $script:ActiveProcess = $null
    }
}

$summary = foreach ($app in $apps) {
    $all = @($results | Where-Object { $_.App -eq $app.Name })
    $ok = @($all | Where-Object { $_.Success })
    $times = @($ok | ForEach-Object { [double]$_.TimeToVisibleWindowMs })
    $cpuOne = @($ok | ForEach-Object { [double]$_.IdleCpuPercentOneCore })
    [pscustomobject]@{
        App                            = $app.Name
        SuccessfulRuns                 = $ok.Count
        TotalRuns                      = $all.Count
        FailedRuns                     = $all.Count - $ok.Count
        MedianTimeToVisibleWindowMs    = $(if ($ok.Count) { [math]::Round((Get-Median $times), 1) } else { $null })
        MinTimeToVisibleWindowMs       = $(if ($ok.Count) { ($times | Measure-Object -Minimum).Minimum } else { $null })
        MaxTimeToVisibleWindowMs       = $(if ($ok.Count) { ($times | Measure-Object -Maximum).Maximum } else { $null })
        MedianIdleCpuPercentOneCore    = $(if ($ok.Count) { [math]::Round((Get-Median $cpuOne), 3) } else { $null })
        MinIdleCpuPercentOneCore       = $(if ($ok.Count) { ($cpuOne | Measure-Object -Minimum).Minimum } else { $null })
        MaxIdleCpuPercentOneCore       = $(if ($ok.Count) { ($cpuOne | Measure-Object -Maximum).Maximum } else { $null })
        MedianIdleCpuPercentAllCores   = $(if ($ok.Count) { [math]::Round((Get-Median @($ok | ForEach-Object { [double]$_.IdleCpuPercentAllCores })), 3) } else { $null })
        MedianWorkingSetMiB            = $(if ($ok.Count) { [math]::Round((Get-Median @($ok | ForEach-Object { [double]$_.WorkingSetMiB })), 3) } else { $null })
        MedianPrivateBytesMiB          = $(if ($ok.Count) { [math]::Round((Get-Median @($ok | ForEach-Object { [double]$_.PrivateBytesMiB })), 3) } else { $null })
    }
}

Write-Host ''
Write-Host 'Runs (TimeToVisibleWindowMs = launch to first poll seeing the expected visible window of that PID; not a frame time):'
$results | Format-Table App, Round, RoundOrder, Position, Success, ProcessId, WindowHandle, WindowTitle, TimeToVisibleWindowMs, IdleCpuPercentOneCore, IdleCpuPercentAllCores, WorkingSetMiB, PrivateBytesMiB -AutoSize | Out-String | Write-Host

$positionSummary = foreach ($app in $apps) {
    foreach ($position in @(1, 2)) {
        $ok = @($results | Where-Object { $_.App -eq $app.Name -and $_.Position -eq $position -and $_.Success })
        $times = @($ok | ForEach-Object { [double]$_.TimeToVisibleWindowMs })
        $cpuOne = @($ok | ForEach-Object { [double]$_.IdleCpuPercentOneCore })
        [pscustomobject]@{
            App                          = $app.Name
            Position                     = $position
            RoundOrderForPosition        = $(if ($position -eq 1) { 'AB rounds: first; BA rounds: second' } else { 'AB rounds: second; BA rounds: first' })
            SuccessfulRuns               = $ok.Count
            MedianTimeToVisibleWindowMs  = $(if ($ok.Count) { [math]::Round((Get-Median $times), 1) } else { $null })
            MinTimeToVisibleWindowMs     = $(if ($ok.Count) { ($times | Measure-Object -Minimum).Minimum } else { $null })
            MaxTimeToVisibleWindowMs     = $(if ($ok.Count) { ($times | Measure-Object -Maximum).Maximum } else { $null })
            MedianIdleCpuPercentOneCore  = $(if ($ok.Count) { [math]::Round((Get-Median $cpuOne), 3) } else { $null })
            MedianWorkingSetMiB          = $(if ($ok.Count) { [math]::Round((Get-Median @($ok | ForEach-Object { [double]$_.WorkingSetMiB })), 3) } else { $null })
            MedianPrivateBytesMiB        = $(if ($ok.Count) { [math]::Round((Get-Median @($ok | ForEach-Object { [double]$_.PrivateBytesMiB })), 3) } else { $null })
        }
    }
}

Write-Host 'By position within the round (position 1 runs first, position 2 second; labels differ between AB and BA rounds):'
$positionSummary | Format-Table App, Position, SuccessfulRuns, MedianTimeToVisibleWindowMs, MinTimeToVisibleWindowMs, MaxTimeToVisibleWindowMs, MedianIdleCpuPercentOneCore, MedianWorkingSetMiB, MedianPrivateBytesMiB -AutoSize | Out-String | Write-Host

Write-Host 'Medians across successful runs (CPU % of one logical core / % of all cores; memory in MiB = bytes/1048576):'
$summary | Format-Table App, SuccessfulRuns, TotalRuns, FailedRuns, MedianTimeToVisibleWindowMs, MinTimeToVisibleWindowMs, MaxTimeToVisibleWindowMs, MedianIdleCpuPercentOneCore, MinIdleCpuPercentOneCore, MaxIdleCpuPercentOneCore, MedianWorkingSetMiB, MedianPrivateBytesMiB -AutoSize | Out-String | Write-Host

if (-not [string]::IsNullOrWhiteSpace($JsonPath)) {
    $report = @{
        GeneratedUtc    = [DateTime]::UtcNow.ToString('o')
        ProcessorCount  = $ProcessorCount
        OsVersion       = [Environment]::OSVersion.VersionString
        Parameters      = @{
            RunsPerApp            = $RunsPerApp
            TimeoutSeconds        = $TimeoutSeconds
            StabilizationSeconds  = $StabilizationSeconds
            IdleSeconds           = $IdleSeconds
            IdleSampleIntervalMs  = $IdleSampleIntervalMs
            PollIntervalMs        = $PollIntervalMs
            ExitTimeoutSeconds    = $ExitTimeoutSeconds
            GpuiWindowTitle       = $GpuiWindowTitle
            EguiWindowTitle       = $EguiWindowTitle
        }
        Exes            = @{
            GPUI = @{ Path = $gpuiPath; Sha256 = $gpuiHash; ExpectedTitle = $GpuiWindowTitle }
            egui = @{ Path = $eguiPath; Sha256 = $eguiHash; ExpectedTitle = $EguiWindowTitle }
        }
        Units           = @{
            TimeToVisibleWindowMs  = 'ms from just before Start-Process to the first poll that sees a visible top-level window of the launched PID whose caption starts with the expected title (not frame time); polling interval sets granularity only, the value is a conservative upper estimate and the error is not bounded by one poll interval'
            IdleCpuPercentOneCore  = 'percent of one logical core (launched process user+kernel CPU seconds between first and last idle sample / wall seconds * 100; child processes excluded; mean over the idle window)'
            IdleCpuPercentAllCores = 'percent of all logical cores (one-core value / ProcessorCount)'
            WorkingSetMiB          = 'MiB, median of idle samples (bytes / 1048576)'
            PrivateBytesMiB        = 'MiB, median of idle samples (bytes / 1048576)'
            FocusAttempt           = 'result of moving the foreground to the script console before settling (console-focused / refused-pilot-still-foreground / other-window-foreground / no-console)'
            WindowForegroundAtIdle = 'true when the pilot window was the foreground window at the start of idle sampling'
        }
        # PowerShell 5.1: @($list) on a generic List throws "Argument types do not
        # match" inside a hashtable literal, so materialize with ToArray().
        Results         = @($results.ToArray())
        Summary         = @($summary)
        PositionSummary = @($positionSummary)
    }
    $jsonFull = [System.IO.Path]::GetFullPath($JsonPath)
    $jsonDir = [System.IO.Path]::GetDirectoryName($jsonFull)
    if (-not [string]::IsNullOrEmpty($jsonDir) -and -not (Test-Path -LiteralPath $jsonDir)) {
        New-Item -ItemType Directory -Path $jsonDir -Force | Out-Null
    }
    $report | ConvertTo-Json -Depth 6 | Set-Content -LiteralPath $jsonFull -Encoding UTF8
    Write-Host "JSON report: $jsonFull"
}

$failed = @($results | Where-Object { -not $_.Success })
if ($failed.Count -gt 0) {
    Write-Host ("FAILED runs: {0} of {1}. See warnings above." -f $failed.Count, $results.Count)
    exit 1
}
exit 0
