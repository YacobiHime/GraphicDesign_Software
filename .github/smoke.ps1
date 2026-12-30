# 作ったソフトを本物のWindowsで試す。起動、何もしていない時のCPU、インストール、関連付け、取り除きまで。
$ErrorActionPreference = 'Stop'
New-Item -ItemType Directory -Force out | Out-Null
$exe = "$PWD\out\GraphicSoft.exe"
$setup = "$PWD\out\GraphicSoft-Setup.exe"
Copy-Item target/release/gd-app.exe $exe
Add-Type -AssemblyName System.Windows.Forms, System.Drawing

function Save-Screen($name) {
    $r = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds
    $b = New-Object System.Drawing.Bitmap $r.Width, $r.Height
    [System.Drawing.Graphics]::FromImage($b).CopyFromScreen($r.Location, [System.Drawing.Point]::Empty, $r.Size)
    $b.Save("$PWD/out/$name.png")
}
function Get-App { @(Get-Process GraphicSoft -ErrorAction SilentlyContinue) }
# 窓の名前が変わるまで待つ
function Wait-Title($want) {
    foreach ($i in 1..40) {
        $p = Get-App
        if ($p.Count -eq 1 -and $p[0].MainWindowTitle -like "$want*") { return $p[0] }
        Start-Sleep 1
    }
    Save-Screen 'failed'
    throw "「$want」を開けませんでした（窓 $($p.Count)、名前 $($p.MainWindowTitle)）"
}
function Close-App {
    Get-App | ForEach-Object { $_.CloseMainWindow() | Out-Null }
    foreach ($i in 1..10) { if (-not (Get-App)) { return }; Start-Sleep 1 }
    throw '閉じても終わりません'
}
function Invoke-Setup($file, [int]$want) {
    $p = Start-Process $file -ArgumentList '/S' -PassThru -Wait
    if ($p.ExitCode -ne $want) { throw "$file の結果が $($p.ExitCode) です（$want のはず）" }
}

# ---- そのまま起動
# 検査に使うPCには入っているが、使う人のPCにはないことがある
$text = [System.Text.Encoding]::ASCII.GetString([System.IO.File]::ReadAllBytes($exe))
if ($text -match '(?i)vcruntime\d+(_\d+)?\.dll') { throw "$($Matches[0]) がないPCでは起動できません" }
Start-Process $exe -ArgumentList (Resolve-Path docs/images/editor.jpg)
$p = Wait-Title 'editor'
Start-Sleep 12
$p.Refresh()
$a = $p.TotalProcessorTime.TotalSeconds
Start-Sleep 6
$p.Refresh()
$cpu = ($p.TotalProcessorTime.TotalSeconds - $a) / 6 * 100
'窓の名前: {0}  メモリ: {1:N0}MB  待っている時のCPU: {2:N1}%' -f $p.MainWindowTitle, ($p.WorkingSet64 / 1MB), $cpu
Save-Screen 'screen'
Close-App
if ($cpu -gt 20) { throw '何もしていないのに、CPUを使い続けています' }

# ---- インストーラー
$nsis = "${env:ProgramFiles(x86)}\NSIS\makensis.exe"
if (-not (Test-Path $nsis)) { choco install nsis -y --no-progress | Out-Null }
$version = (Select-String -Path Cargo.toml -Pattern '^version = "(.+)"').Matches[0].Groups[1].Value
& $nsis /V2 /INPUTCHARSET UTF8 "/DVERSION=$version" "/DEXE=$exe" "/DOUT=$setup" installer\setup.nsi
if ($LASTEXITCODE -ne 0) { throw 'インストーラーを作れませんでした' }
$g = Start-Process $setup -PassThru
Start-Sleep 4
Save-Screen 'setup'
Stop-Process -Id $g.Id
Start-Sleep 1

Invoke-Setup $setup 0
$dir = "$env:LOCALAPPDATA\Programs\GraphicSoft"
if ((Get-Item "$dir\GraphicSoft.exe").VersionInfo.FileVersion -notlike "$version*") { throw '版の番号が違います' }
$link = "$([Environment]::GetFolderPath('Programs'))\グラフィックソフト（仮）.lnk"
if (-not (Test-Path $link)) { throw 'スタートメニューにありません' }

# 作品をダブルクリックした時と同じ開き方。2つ目も、同じ窓で開く
Copy-Item .github/sample.gda "$env:TEMP\作品 一.gda"
Copy-Item .github/sample.gda "$env:TEMP\二.gda"
Invoke-Item "$env:TEMP\作品 一.gda"
$p = Wait-Title '作品 一'
if ($p.Path -ne "$dir\GraphicSoft.exe") { throw "別の場所の物が動いています: $($p.Path)" }
Invoke-Item "$env:TEMP\二.gda"
Wait-Title '二' | Out-Null
Start-Sleep 2
Save-Screen 'works'
# 動いている間は置き換えない
Invoke-Setup $setup 2
Close-App
Invoke-Setup $setup 0

Invoke-Setup "$dir\uninstall.exe" 0
foreach ($i in 1..15) { if (-not (Test-Path $dir)) { break }; Start-Sleep 1 }
foreach ($x in $dir, $link, 'HKCU:\Software\Classes\GraphicSoft.Work', 'HKCU:\Software\Classes\.gda') {
    if (Test-Path $x) { throw "取り除いた後に残っています: $x" }
}

$log = "$env:APPDATA/GraphicDesignSoftware/crash.txt"
if (Test-Path $log) { Get-Content $log; throw '途中で止まっています' }
'インストール、関連付け、取り除きまで確かめました'
