# Memory and idle CPU benchmark for Clipwraith on Windows.
#
# Starts the release build with a fresh profile, drives it through the
# scenarios below and records, for the app process and every WebView2
# process it spawned: working set, private working set (what Task Manager
# shows as "Memory") and private bytes (commit). Writes results.json and
# results.md into -OutDir.
#
# Runs in Windows PowerShell 5.1 (STA, needed for the clipboard).

param(
    [Parameter(Mandatory = $true)][string]$Exe,
    [Parameter(Mandatory = $true)][string]$OutDir,
    [int]$Texts = 150,
    [int]$Images = 50,
    # Which runs to do (A: popup, B: settings, C: history fill, D: restart
    # with history, E: memory saver).
    [string]$Runs = 'ABCDE',
    # Fail when a scenario's total private working set (MB) is above its
    # limit. Keys are scenario prefixes.
    [hashtable]$Limits = @{ 'A1' = 45; 'C1' = 60; 'D1' = 50; 'E1' = 10 }
)

$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Windows.Forms
Add-Type -AssemblyName System.Drawing

Add-Type @'
using System;
using System.Collections.Generic;
using System.Runtime.InteropServices;
using System.Text;
public static class W {
    [DllImport("user32.dll")] public static extern void keybd_event(byte vk, byte scan, uint flags, UIntPtr extra);
    [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h);
    [DllImport("user32.dll")] public static extern bool PostMessage(IntPtr h, uint msg, IntPtr w, IntPtr l);
    [DllImport("user32.dll")] static extern int GetWindowText(IntPtr h, StringBuilder s, int n);
    [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
    delegate bool EnumProc(IntPtr h, IntPtr l);
    [DllImport("user32.dll")] static extern bool EnumWindows(EnumProc cb, IntPtr l);
    [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
    [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
    [DllImport("user32.dll")] public static extern void mouse_event(uint f, int x, int y, uint d, UIntPtr e);
    [StructLayout(LayoutKind.Sequential)] public struct RECT { public int Left, Top, Right, Bottom; }
    [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out RECT r);
    public static void Click(int x, int y) {
        SetCursorPos(x, y);
        mouse_event(0x0002, 0, 0, 0, UIntPtr.Zero);
        mouse_event(0x0004, 0, 0, 0, UIntPtr.Zero);
    }
    [DllImport("psapi.dll")] public static extern bool EmptyWorkingSet(IntPtr h);
    [DllImport("kernel32.dll")] public static extern IntPtr OpenProcess(uint access, bool inherit, int pid);
    [DllImport("kernel32.dll")] public static extern bool CloseHandle(IntPtr h);

    // Top-level windows of a process: "hwnd|visible|title".
    public static List<string> Windows(int pid) {
        var list = new List<string>();
        EnumWindows((h, l) => {
            uint p; GetWindowThreadProcessId(h, out p);
            if (p == pid) {
                var sb = new StringBuilder(256); GetWindowText(h, sb, 256);
                list.Add(h.ToInt64() + "|" + IsWindowVisible(h) + "|" + sb.ToString());
            }
            return true;
        }, IntPtr.Zero);
        return list;
    }

    public static void Trim(int pid) {
        IntPtr h = OpenProcess(0x0400 | 0x0100, false, pid); // QUERY_INFORMATION | SET_QUOTA
        if (h != IntPtr.Zero) { EmptyWorkingSet(h); CloseHandle(h); }
    }
}
'@

New-Item -ItemType Directory -Force -Path $OutDir | Out-Null
$results = New-Object System.Collections.ArrayList
$script:openTimes = @()
$script:failures = @()
$script:lastScenario = 'start'
$script:dbSizeMB = 0
$appId = 'io.github.slide789.clipwraith'
$cores = [Environment]::ProcessorCount

function Log($msg) { Write-Host "[$(Get-Date -Format HH:mm:ss)] $msg" }

# --- process tree and sampling ------------------------------------------------

function Get-Tree([int]$rootPid) {
    $all = Get-CimInstance Win32_Process | Select-Object ProcessId, ParentProcessId, Name, CommandLine
    $ids = @{ $rootPid = $true }
    $changed = $true
    while ($changed) {
        $changed = $false
        foreach ($p in $all) {
            if ($ids.ContainsKey([int]$p.ParentProcessId) -and -not $ids.ContainsKey([int]$p.ProcessId)) {
                $ids[[int]$p.ProcessId] = $true
                $changed = $true
            }
        }
    }
    $all | Where-Object { $ids.ContainsKey([int]$_.ProcessId) }
}

function Get-Role($proc) {
    if ($proc.Name -ieq 'clipwraith.exe') { return 'App (Rust)' }
    $cl = [string]$proc.CommandLine
    if ($cl -notmatch '--type=') { return 'WebView2 browser' }
    if ($cl -match '--type=renderer') { return 'WebView2 renderer' }
    if ($cl -match '--type=gpu-process') { return 'WebView2 GPU' }
    if ($cl -match '--utility-sub-type=([\w\.]+)') { return "WebView2 utility ($($Matches[1] -replace '\.mojom\.\w+$',''))" }
    if ($cl -match '--type=crashpad-handler') { return 'WebView2 crashpad' }
    if ($cl -match '--type=([\w-]+)') { return "WebView2 $($Matches[1])" }
    return $proc.Name
}

function Get-Snapshot([int]$rootPid) {
    $tree = @(Get-Tree $rootPid)
    $perf = @{}
    Get-CimInstance Win32_PerfRawData_PerfProc_Process |
        ForEach-Object { $perf[[int]$_.IDProcess] = $_ }
    $rows = foreach ($p in $tree) {
        $pid_ = [int]$p.ProcessId
        $gp = Get-Process -Id $pid_ -ErrorAction SilentlyContinue
        if (-not $gp) { continue }
        $pf = $perf[$pid_]
        [pscustomobject]@{
            Pid          = $pid_
            Role         = Get-Role $p
            WorkingSetMB = [math]::Round($gp.WorkingSet64 / 1MB, 1)
            PrivateWsMB  = if ($pf) { [math]::Round([double]$pf.WorkingSetPrivate / 1MB, 1) } else { $null }
            PrivateMB    = [math]::Round($gp.PrivateMemorySize64 / 1MB, 1)
            CpuSec       = $gp.TotalProcessorTime.TotalSeconds
        }
    }
    @($rows)
}

function Sum($rows, $field) {
    $s = 0.0
    foreach ($r in $rows) { if ($r.$field) { $s += $r.$field } }
    [math]::Round($s, 1)
}

# Waits, then takes 5 snapshots 2 s apart and keeps the one with the median
# total private working set. With -CpuWindow, also measures CPU over that many
# seconds before sampling.
function Measure-Scenario([string]$name, [int]$rootPid, [int]$settle = 15, [int]$cpuWindow = 0, [string]$note = '') {
    Log "measure: $name (settle $settle s)"
    Start-Sleep -Seconds $settle
    $cpu = $null
    if ($cpuWindow -gt 0) {
        $a = Get-Snapshot $rootPid
        $t0 = Get-Date
        Start-Sleep -Seconds $cpuWindow
        $b = Get-Snapshot $rootPid
        $elapsed = ((Get-Date) - $t0).TotalSeconds
        $used = (Sum $b 'CpuSec') - (Sum $a 'CpuSec')
        $cpu = [pscustomobject]@{
            WindowSec      = [math]::Round($elapsed, 0)
            CpuSec         = [math]::Round($used, 3)
            PercentOneCore = [math]::Round(100 * $used / $elapsed, 3)
            PercentAll     = [math]::Round(100 * $used / $elapsed / $cores, 3)
        }
    }
    $snaps = @()
    for ($i = 0; $i -lt 5; $i++) {
        $snaps += , (Get-Snapshot $rootPid)
        Start-Sleep -Seconds 2
    }
    $sorted = $snaps | Sort-Object { Sum $_ 'PrivateWsMB' }
    $rows = $sorted[2]
    $entry = [pscustomobject]@{
        Scenario     = $name
        Note         = $note
        Processes    = $rows.Count
        WorkingSetMB = Sum $rows 'WorkingSetMB'
        PrivateWsMB  = Sum $rows 'PrivateWsMB'
        PrivateMB    = Sum $rows 'PrivateMB'
        AppPrivateWsMB = Sum @($rows | Where-Object Role -eq 'App (Rust)') 'PrivateWsMB'
        AppPrivateMB   = Sum @($rows | Where-Object Role -eq 'App (Rust)') 'PrivateMB'
        Cpu          = $cpu
        Detail       = $rows
    }
    [void]$results.Add($entry)
    $script:lastScenario = $name
    Log ("  total: WS {0} MB, private WS {1} MB, private bytes {2} MB, {3} processes{4}" -f `
        $entry.WorkingSetMB, $entry.PrivateWsMB, $entry.PrivateMB, $entry.Processes,
        $(if ($cpu) { ", CPU $($cpu.PercentOneCore) % of one core" } else { '' }))
    $rows | Format-Table -AutoSize | Out-String | Write-Host
}

# --- app control --------------------------------------------------------------

function Reset-Profile {
    foreach ($dir in @("$env:APPDATA\$appId", "$env:LOCALAPPDATA\$appId")) {
        if (Test-Path $dir) { Remove-Item -Recurse -Force $dir }
    }
}

function Start-App {
    $p = Start-Process -FilePath $Exe -PassThru
    Log "started clipwraith pid $($p.Id)"
    $p.Id
}

function Stop-App([int]$rootPid) {
    $tree = @(Get-Tree $rootPid)
    foreach ($p in $tree) { Stop-Process -Id $p.ProcessId -Force -ErrorAction SilentlyContinue }
    Start-Sleep -Seconds 3
    Get-Process msedgewebview2 -ErrorAction SilentlyContinue |
        Where-Object { $_.Path -and (Get-CimInstance Win32_Process -Filter "ProcessId=$($_.Id)").CommandLine -match [regex]::Escape($appId) } |
        Stop-Process -Force -ErrorAction SilentlyContinue
    Log "stopped pid $rootPid"
}

function Get-PopupVisible([int]$rootPid) {
    foreach ($w in [W]::Windows($rootPid)) {
        $parts = $w.Split('|', 3)
        if ($parts[2] -eq 'Clipwraith' -and $parts[1] -eq 'True') { return $true }
    }
    $false
}

function Show-Windows([int]$rootPid) {
    [W]::Windows($rootPid) | Where-Object { $_ -match '\|.+$' -and $_ -notmatch '\|$' } | ForEach-Object { Log "  window: $_" }
}

# Opens the popup the way a user's second start does (single instance).
# Returns the milliseconds until the popup was visible (includes starting the
# second process, about the same every time).
function Open-Popup([int]$rootPid) {
    $sw = [Diagnostics.Stopwatch]::StartNew()
    Start-Process -FilePath $Exe | Out-Null
    $seen = ''
    while ($sw.ElapsedMilliseconds -lt 15000) {
        Start-Sleep -Milliseconds 20
        $now = ([W]::Windows($rootPid) | Where-Object { $_ -match '\|Clipwraith$' }) -join ', '
        if ($now -ne $seen) { Log "  $($sw.ElapsedMilliseconds) ms: popup windows [$now]"; $seen = $now }
        if (Get-PopupVisible $rootPid) {
            $ms = $sw.ElapsedMilliseconds
            Log "popup visible after $ms ms"
            $script:openTimes += , [pscustomobject]@{ Scenario = $script:lastScenario; Ms = $ms }
            return
        }
    }
    Log 'WARNING: popup did not become visible'
    $script:failures += "Popup did not open (after $($script:lastScenario))"
    Show-Windows $rootPid
}

function Send-Keys([byte[]]$keys) {
    foreach ($k in $keys) { [W]::keybd_event($k, 0, 0, [UIntPtr]::Zero) }
    [array]::Reverse($keys)
    foreach ($k in $keys) { [W]::keybd_event($k, 0, 2, [UIntPtr]::Zero) }
}

# Closes the popup with the global hotkey Ctrl+Shift+V (toggle).
function Close-Popup([int]$rootPid) {
    Send-Keys @(0x11, 0x10, 0x56)
    Start-Sleep -Seconds 1
    Log "popup visible after close: $(Get-PopupVisible $rootPid)"
}

function Find-Window([int]$rootPid, [string]$pattern) {
    foreach ($w in [W]::Windows($rootPid)) {
        $parts = $w.Split('|', 3)
        if ($parts[2] -like $pattern) { return [IntPtr][long]$parts[0] }
    }
    [IntPtr]::Zero
}

# Opens the settings the way a user does: the gear button at the bottom
# right of the popup (Ctrl+, needs keyboard focus, which the CI desktop does
# not reliably give).
function Open-Settings([int]$rootPid) {
    foreach ($dy in @(17, 14, 20, 24)) {
        if (-not (Get-PopupVisible $rootPid)) { Open-Popup $rootPid }
        $popup = Find-Window $rootPid 'Clipwraith'
        $r = New-Object W+RECT
        [void][W]::GetWindowRect($popup, [ref]$r)
        $x = $r.Right - 21; $y = $r.Bottom - $dy
        Log "popup rect $($r.Left),$($r.Top)-$($r.Right),$($r.Bottom); clicking gear at $x,$y"
        [W]::Click($x, $y)
        for ($i = 0; $i -lt 10; $i++) {
            Start-Sleep -Milliseconds 500
            if ((Find-Window $rootPid 'Clipwraith*Einstellungen') -ne [IntPtr]::Zero) { Log 'settings open'; return }
        }
    }
    Log 'WARNING: settings window did not open'
    Show-Windows $rootPid
}

function Close-Settings([int]$rootPid) {
    $h = Find-Window $rootPid 'Clipwraith*Einstellungen'
    if ($h -eq [IntPtr]::Zero) { Log 'WARNING: settings window not found'; Show-Windows $rootPid; return }
    [void][W]::PostMessage($h, 0x0010, [IntPtr]::Zero, [IntPtr]::Zero) # WM_CLOSE
    Start-Sleep -Seconds 2
    Log "settings window still there: $((Find-Window $rootPid 'Clipwraith*Einstellungen') -ne [IntPtr]::Zero)"
}

function Trim-All([int]$rootPid) {
    foreach ($p in @(Get-Tree $rootPid)) { [W]::Trim([int]$p.ProcessId) }
}

# --- history fill ---------------------------------------------------------------

function New-TestImage([int]$seed) {
    $w = 1920; $h = 1080
    $bmp = New-Object System.Drawing.Bitmap $w, $h, ([System.Drawing.Imaging.PixelFormat]::Format32bppArgb)
    $g = [System.Drawing.Graphics]::FromImage($bmp)
    $rnd = New-Object System.Random $seed
    $rect = New-Object System.Drawing.Rectangle 0, 0, $w, $h
    $c1 = [System.Drawing.Color]::FromArgb(255, $rnd.Next(256), $rnd.Next(256), $rnd.Next(256))
    $c2 = [System.Drawing.Color]::FromArgb(255, $rnd.Next(256), $rnd.Next(256), $rnd.Next(256))
    $brush = New-Object System.Drawing.Drawing2D.LinearGradientBrush $rect, $c1, $c2, 45.0
    $g.FillRectangle($brush, $rect)
    $font = New-Object System.Drawing.Font 'Segoe UI', 18
    for ($i = 0; $i -lt 40; $i++) {
        $b = New-Object System.Drawing.SolidBrush ([System.Drawing.Color]::FromArgb(255, $rnd.Next(256), $rnd.Next(256), $rnd.Next(256)))
        $g.FillRectangle($b, $rnd.Next($w), $rnd.Next($h), $rnd.Next(20, 400), $rnd.Next(20, 200))
        $g.DrawString("Screenshot $seed line $i - lorem ipsum dolor sit amet", $font, [System.Drawing.Brushes]::Black, $rnd.Next($w - 300), $rnd.Next($h - 30))
    }
    $g.Dispose()
    # A photo-like noisy area, so the PNG is about as large as a real screenshot.
    $nw = 500; $nh = 350
    $data = $bmp.LockBits((New-Object System.Drawing.Rectangle 100, 100, $nw, $nh),
        [System.Drawing.Imaging.ImageLockMode]::WriteOnly, $bmp.PixelFormat)
    $bytes = New-Object byte[] ($data.Stride * $nh)
    $rnd.NextBytes($bytes)
    for ($i = 3; $i -lt $bytes.Length; $i += 4) { $bytes[$i] = 255 }
    [System.Runtime.InteropServices.Marshal]::Copy($bytes, 0, $data.Scan0, $bytes.Length)
    $bmp.UnlockBits($data)
    $bmp
}

function Set-Clip($value) {
    for ($try = 0; $try -lt 10; $try++) {
        try {
            if ($value -is [string]) { [System.Windows.Forms.Clipboard]::SetText($value) }
            else { [System.Windows.Forms.Clipboard]::SetImage($value) }
            return
        } catch { Start-Sleep -Milliseconds 200 }
    }
    Log 'WARNING: clipboard write failed'
}

function Fill-History {
    Log "filling history: $Texts texts, $Images images"
    $words = 'Zwischenablage Projekt Meeting Rechnung Adresse Notiz Termin Bericht Entwurf Liste Idee Aufgabe Kunde Version Fehler'.Split(' ')
    $rnd = New-Object System.Random 42
    for ($i = 1; $i -le $Texts; $i++) {
        $n = $rnd.Next(5, 60)
        $sentence = (1..$n | ForEach-Object { $words[$rnd.Next($words.Length)] }) -join ' '
        Set-Clip "Eintrag $i : $sentence."
        Start-Sleep -Milliseconds 250
    }
    for ($i = 1; $i -le $Images; $i++) {
        $bmp = New-TestImage $i
        Set-Clip $bmp
        $bmp.Dispose()
        Start-Sleep -Milliseconds 900
    }
    Set-Clip 'fertig'
    Start-Sleep -Seconds 3
    $db = Join-Path "$env:LOCALAPPDATA\$appId" 'history.db'
    $size = 0
    Get-ChildItem "$env:LOCALAPPDATA\$appId" -Filter 'history.db*' -ErrorAction SilentlyContinue | ForEach-Object { $size += $_.Length }
    $script:dbSizeMB = [math]::Round($size / 1MB, 1)
    Log "history.db (+wal) size: $($script:dbSizeMB) MB"
}

# --- scenarios -------------------------------------------------------------------

$wv = Get-ItemProperty 'HKLM:\SOFTWARE\WOW6432Node\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}' -ErrorAction SilentlyContinue
$meta = [pscustomobject]@{
    Os            = (Get-CimInstance Win32_OperatingSystem).Caption
    Cores         = $cores
    RamGB         = [math]::Round((Get-CimInstance Win32_ComputerSystem).TotalPhysicalMemory / 1GB, 1)
    WebView2      = if ($wv) { $wv.pv } else { 'unknown' }
    ExeSizeMB     = [math]::Round((Get-Item $Exe).Length / 1MB, 1)
    Texts         = $Texts
    Images        = $Images
}
Log ($meta | Out-String)

# Run A: as users run it (no DevTools), empty history.
if ($Runs -match 'A') {
Reset-Profile
$app = Start-App
Measure-Scenario 'A1 Leerlauf nach Start (nur Tray)' $app -settle 20 -cpuWindow 60
Open-Popup $app
Measure-Scenario 'A2 Popup offen' $app -settle 5
Close-Popup $app
Measure-Scenario 'A3 Popup geschlossen (10 s)' $app -settle 10
Measure-Scenario 'A4 Popup geschlossen (2 min)' $app -settle 110 -cpuWindow 60
Trim-All $app
Measure-Scenario 'A5 Wie A4, Working Set getrimmt' $app -settle 5 -note 'EmptyWorkingSet auf alle Prozesse; zeigt, was Windows bei Speicherdruck ohnehin freigibt'
Stop-App $app

}

# Run B: settings window.
if ($Runs -match 'B') {
Reset-Profile
$app = Start-App
Measure-Scenario 'B1 Leerlauf nach Start (Wiederholung)' $app -settle 20
Open-Settings $app
Measure-Scenario 'B2 Einstellungen offen' $app -settle 8
Close-Settings $app
Measure-Scenario 'B3 Einstellungen geschlossen (10 s)' $app -settle 10
Measure-Scenario 'B4 Einstellungen geschlossen (1 min)' $app -settle 50
Stop-App $app

}

# Run C: larger history with images.
if ($Runs -match 'C') {
Reset-Profile
$app = Start-App
Start-Sleep -Seconds 15
Fill-History
Measure-Scenario "C1 Leerlauf, Historie $Texts Texte + $Images Bilder" $app -settle 20 -cpuWindow 30
Open-Popup $app
Measure-Scenario 'C2 Popup offen mit Historie' $app -settle 5
Close-Popup $app
Measure-Scenario 'C3 Popup geschlossen mit Historie (1 min)' $app -settle 60
Stop-App $app

}

# Run D: restart with that history on disk (loaded into RAM at start).
if ($Runs -match 'D') {
$app = Start-App
Measure-Scenario 'D1 Neustart, Historie aus Datenbank geladen' $app -settle 25 -cpuWindow 30
Open-Popup $app
Measure-Scenario 'D2 Popup offen nach Neustart' $app -settle 5
Stop-App $app

}

# Run E: memory saver on. The popup closes after 5 minutes hidden.
if ($Runs -match 'E') {
Reset-Profile
New-Item -ItemType Directory -Force -Path "$env:APPDATA\$appId" | Out-Null
'{"memorySaver": true}' | Set-Content -Encoding ASCII "$env:APPDATA\$appId\settings.json"
$app = Start-App
Measure-Scenario 'E0 Sparmodus an, direkt nach Start' $app -settle 20
Measure-Scenario 'E1 Sparmodus an, Popup nach 5 Min. geschlossen' $app -settle 300 -cpuWindow 30
Open-Popup $app
Measure-Scenario 'E2 Sparmodus an, Popup wieder offen' $app -settle 5
Close-Popup $app
Stop-App $app
}

# --- output ----------------------------------------------------------------------

$failures = @($script:failures)
foreach ($r in $results) {
    foreach ($key in $Limits.Keys) {
        if ($r.Scenario.StartsWith("$key ") -and $r.PrivateWsMB -gt $Limits[$key]) {
            $failures += "$($r.Scenario): $($r.PrivateWsMB) MB > $($Limits[$key]) MB"
        }
    }
}

$out = [pscustomobject]@{ Meta = $meta; DbSizeMB = $script:dbSizeMB; Results = $results; OpenTimes = $script:openTimes; Failures = $failures }
$out | ConvertTo-Json -Depth 6 | Set-Content -Encoding UTF8 (Join-Path $OutDir 'results.json')

$md = New-Object System.Text.StringBuilder
[void]$md.AppendLine('## Clipwraith memory benchmark')
[void]$md.AppendLine('')
[void]$md.AppendLine("Windows: $($meta.Os), $($meta.Cores) cores, $($meta.RamGB) GB RAM, WebView2 $($meta.WebView2), exe $($meta.ExeSizeMB) MB, history.db $($script:dbSizeMB) MB")
[void]$md.AppendLine('')
[void]$md.AppendLine('| Scenario | Processes | Private WS (MB) | Working set (MB) | Private bytes (MB) | App private WS (MB) | App private bytes (MB) | CPU (% of one core) |')
[void]$md.AppendLine('|---|---:|---:|---:|---:|---:|---:|---:|')
foreach ($r in $results) {
    $cpu = if ($r.Cpu) { "$($r.Cpu.PercentOneCore) ($($r.Cpu.WindowSec) s)" } else { '' }
    [void]$md.AppendLine("| $($r.Scenario) | $($r.Processes) | $($r.PrivateWsMB) | $($r.WorkingSetMB) | $($r.PrivateMB) | $($r.AppPrivateWsMB) | $($r.AppPrivateMB) | $cpu |")
}
[void]$md.AppendLine('')
[void]$md.AppendLine('**Popup opening time** (second start until the window is visible)')
[void]$md.AppendLine('')
foreach ($t in $script:openTimes) { [void]$md.AppendLine("- after $($t.Scenario): $($t.Ms) ms") }
[void]$md.AppendLine('')
$limitText = ($Limits.Keys | Sort-Object | ForEach-Object { "$_ <= $($Limits[$_]) MB" }) -join ', '
if ($failures.Count -gt 0) {
    [void]$md.AppendLine("**Limits exceeded** ($limitText):")
    foreach ($f in $failures) { [void]$md.AppendLine("- $f") }
} else {
    [void]$md.AppendLine("All limits met ($limitText, private working set).")
}
[void]$md.AppendLine('')
foreach ($r in $results) {
    [void]$md.AppendLine("<details><summary>$($r.Scenario)</summary>")
    [void]$md.AppendLine('')
    [void]$md.AppendLine('| Role | Private WS (MB) | Working set (MB) | Private bytes (MB) |')
    [void]$md.AppendLine('|---|---:|---:|---:|')
    foreach ($d in ($r.Detail | Sort-Object Role)) {
        [void]$md.AppendLine("| $($d.Role) | $($d.PrivateWsMB) | $($d.WorkingSetMB) | $($d.PrivateMB) |")
    }
    [void]$md.AppendLine('')
    [void]$md.AppendLine('</details>')
}
$md.ToString() | Set-Content -Encoding UTF8 (Join-Path $OutDir 'results.md')
Log 'done'
if ($failures.Count -gt 0) {
    Log "LIMITS EXCEEDED:`n$($failures -join "`n")"
    exit 1
}
exit 0
