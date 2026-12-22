# Installs 0.2.1, creates history + settings + autostart, updates to the new
# build and checks what survived.
param([string]$Mode)
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Windows.Forms, System.Drawing
New-Item -ItemType Directory -Force result | Out-Null
$id = 'io.github.slide789.clipwraith'
$cfg = "$env:APPDATA\$id\settings.json"; $data = "$env:LOCALAPPDATA\$id"
$run = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run'
$script:bad = @()
function Check($name, $ok) { Write-Host ("{0}  {1}" -f $(if ($ok) {'PASS'} else {'FAIL'}), $name); if (-not $ok) { $script:bad += $name } }
function Exec($f, $a) { $p = Start-Process $f -ArgumentList $a -Wait -PassThru; Write-Host "$f $a -> $($p.ExitCode)"; if ($p.ExitCode -notin 0,3010) { throw 'installer failed' } }
function Find-Exe {
  @("$env:LOCALAPPDATA\Clipwraith\clipwraith.exe", "$env:ProgramFiles\Clipwraith\clipwraith.exe") | Where-Object { Test-Path $_ } | Select-Object -First 1
}
function Stop-App {
  Get-Process clipwraith -EA SilentlyContinue | Stop-Process -Force
  Start-Sleep 2
}
function Shot($name) {
  $b = [Windows.Forms.SystemInformation]::VirtualScreen
  $bmp = New-Object Drawing.Bitmap $b.Width, $b.Height
  $g = [Drawing.Graphics]::FromImage($bmp); $g.CopyFromScreen($b.Location, [Drawing.Point]::Empty, $b.Size)
  $bmp.Save("$pwd\result\$name.png")
}
function Set-Clip($v) {
  for ($i = 0; $i -lt 10; $i++) {
    try { if ($v -is [string]) { [Windows.Forms.Clipboard]::SetText($v) } else { [Windows.Forms.Clipboard]::SetImage($v) }; return }
    catch { Start-Sleep -Milliseconds 200 }
  }
  throw 'clipboard busy'
}
function Rows { python -I -c "import sqlite3,sys; c=sqlite3.connect(sys.argv[1]); print(c.execute('select count(*), coalesce(sum(png is not null),0) from entries').fetchone())" "$data\history.db" }
function Install($dir) {
  if ($Mode -eq 'msi') { $m = (Get-ChildItem $dir -Recurse -Filter *.msi)[0].FullName; Exec msiexec.exe "/i `"$m`" /qn /norestart" }
  else { Exec (Get-ChildItem $dir -Recurse -Filter *setup.exe)[0].FullName '/S' }
}

Install old
$exe = Find-Exe; Write-Host "old: $exe $((Get-Item $exe).VersionInfo.ProductVersion)"
New-Item -ItemType Directory -Force (Split-Path $cfg) | Out-Null
'{"autostart":true,"popupPosition":"center","retentionDays":30,"maxEntries":321,"excludedApps":["KeePassXC.exe"],"secretTimeout":"5m"}' | Set-Content -Encoding ASCII $cfg
# What the settings switch writes.
if (-not (Test-Path $run)) { New-Item -Force $run | Out-Null }
Set-ItemProperty $run -Name Clipwraith -Value "$exe "
Start-Process $exe; Start-Sleep 15
foreach ($t in 'Upgrade Alpha','Upgrade Beta','Upgrade Gamma') { Set-Clip ($t); Start-Sleep 1 }
$bmp = New-Object Drawing.Bitmap 320, 200; [Drawing.Graphics]::FromImage($bmp).Clear([Drawing.Color]::OrangeRed)
Set-Clip ($bmp); Start-Sleep 3
Stop-App
$before = Rows; Write-Host "rows before (all, images): $before"
$keyBefore = (Get-FileHash "$data\history.key").Hash
Check 'old version stored 3 texts + 1 image' ($before -eq '(4, 1)')

if ($Mode -eq 'nsis-uninstall-first') {
  # Default choice of the setup wizard: run the old uninstaller, keep app data.
  $dir = Split-Path $exe
  Exec "$dir\uninstall.exe" "/P _?=$dir"
  Write-Host "Run entry after uninstall: $((Get-ItemProperty $run).Clipwraith)"
}
Install new
$exe = Find-Exe; $v = (Get-Item $exe).VersionInfo.ProductVersion; Write-Host "new: $exe $v"
Check 'version 1.0.0 installed' ($v -like '1.0.0*')
Write-Host "signature: $((Get-AuthenticodeSignature $exe).Status)"
Write-Host "Run entry before first start: $((Get-ItemProperty $run).Clipwraith)"
Start-Process $exe -RedirectStandardError result\stderr.txt; Start-Sleep 15
Start-Process $exe; Start-Sleep 5   # second start opens the popup
Shot popup
Check 'app still running' ([bool](Get-Process clipwraith -EA SilentlyContinue))
Set-Clip ('Upgrade Delta'); Start-Sleep 3
Stop-App
$after = Rows; Write-Host "rows after: $after"
Check 'history kept and new entry added' ($after -eq '(5, 1)')
Check 'key unchanged' ((Get-FileHash "$data\history.key").Hash -eq $keyBefore)
Check 'no unreadable database moved aside' (-not (Get-ChildItem $data -Filter 'history-unreadable*'))
$err = Get-Content result\stderr.txt -Raw; Write-Host "stderr: $err"
Check 'no read errors' ("$err" -notmatch 'could not|unavailable|cannot')
$s = Get-Content $cfg -Raw | ConvertFrom-Json
Check 'settings kept' ($s.popupPosition -eq 'center' -and $s.retentionDays -eq 30 -and $s.maxEntries -eq 321 -and $s.excludedApps -contains 'KeePassXC.exe' -and $s.secretTimeout -eq '5m')
$r = (Get-ItemProperty $run).Clipwraith; Write-Host "Run entry: $r"
Check 'autostart kept' ("$r".Trim() -eq $exe)

# Turned off in the Task Manager: must stay off.
$ap = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run'
if (-not (Test-Path $ap)) { New-Item -Force $ap | Out-Null }
$off = [byte[]](3,0,0,0,1,2,3,4,5,6,7,8)
Set-ItemProperty $ap -Name Clipwraith -Value $off -Type Binary
Start-Process $exe; Start-Sleep 8; Stop-App
Check 'Task Manager choice respected' ((Get-ItemProperty $ap).Clipwraith[0] -eq 3)
if ($script:bad.Count) { Write-Host "FAILED: $($script:bad -join '; ')"; exit 1 }
