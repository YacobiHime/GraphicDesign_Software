# 作ったexeを本物のWindowsで起動し、画面の写しと、何もしていない時のCPUの使用量を残す。
$ErrorActionPreference = 'Stop'
New-Item -ItemType Directory -Force out | Out-Null
Copy-Item target/release/gd-app.exe out/
# 検査に使うPCには入っているが、使う人のPCにはないことがある
$text = [System.Text.Encoding]::ASCII.GetString([System.IO.File]::ReadAllBytes("$PWD/out/gd-app.exe"))
if ($text -match '(?i)vcruntime\d+(_\d+)?\.dll') { throw "$($Matches[0]) がないPCでは起動できません" }
Start-Process out/gd-app.exe -ArgumentList (Resolve-Path docs/images/editor.jpg)
Start-Sleep 25
$p = Get-Process gd-app -ErrorAction SilentlyContinue
if (-not $p) { throw '起動できませんでした' }
$a = $p.TotalProcessorTime.TotalSeconds
Start-Sleep 6
$p.Refresh()
$cpu = ($p.TotalProcessorTime.TotalSeconds - $a) / 6 * 100
'窓の名前: {0}  メモリ: {1:N0}MB  待っている時のCPU: {2:N1}%' -f $p.MainWindowTitle, ($p.WorkingSet64 / 1MB), $cpu

Add-Type -AssemblyName System.Windows.Forms, System.Drawing
$r = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds
$b = New-Object System.Drawing.Bitmap $r.Width, $r.Height
[System.Drawing.Graphics]::FromImage($b).CopyFromScreen($r.Location, [System.Drawing.Point]::Empty, $r.Size)
$b.Save("$PWD/out/screen.png")
$p.CloseMainWindow() | Out-Null
Start-Sleep 3
if (Get-Process gd-app -ErrorAction SilentlyContinue) { throw '閉じても終わりません' }
$log = "$env:APPDATA/GraphicDesignSoftware/crash.txt"
if (Test-Path $log) { Get-Content $log; throw '途中で止まっています' }
if ($cpu -gt 20) { throw '何もしていないのに、CPUを使い続けています' }
