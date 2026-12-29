# Chạy trên máy Windows của GitHub: thử app Rust với Zalo PC thật và đo RAM
$ErrorActionPreference = 'Stop'
$h = @{ Authorization = "Bearer $env:GH_TOKEN"; 'User-Agent' = 'zalomes' }
$base = 'https://api.github.com/repos/microsoft/winget-pkgs/contents/manifests/v/VNGCorp/Zalo'
$ver = ((Invoke-RestMethod $base -Headers $h) | Where-Object { $_.type -eq 'dir' -and $_.name -match '^\d+(\.\d+)+$' } | Sort-Object { [version]$_.name } | Select-Object -Last 1).name
$file = Invoke-RestMethod "$base/$ver/VNGCorp.Zalo.installer.yaml" -Headers $h
$yaml = [Text.Encoding]::UTF8.GetString([Convert]::FromBase64String($file.content))
$url = [regex]::Match($yaml, 'InstallerUrl:\s*(\S+)').Groups[1].Value
$sha = [regex]::Match($yaml, 'InstallerSha256:\s*(\S+)').Groups[1].Value

Add-Type -AssemblyName System.Windows.Forms, System.Drawing
function Shot($tag) {
  $b = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds
  $img = New-Object System.Drawing.Bitmap $b.Width, $b.Height
  [System.Drawing.Graphics]::FromImage($img).CopyFromScreen(0, 0, 0, 0, $b.Size)
  $ms = New-Object System.IO.MemoryStream
  $img.Save($ms, [System.Drawing.Imaging.ImageFormat]::Jpeg)
  Write-Output ("SHOT-${tag}:" + [Convert]::ToBase64String($ms.ToArray()))
}
# Tổng RAM riêng của một tiến trình và toàn bộ tiến trình con
function TreeMB($root) {
  $all = Get-CimInstance Win32_Process
  $ids = @($root)
  for ($i = 0; $i -lt $ids.Count; $i++) { $ids += @($all | Where-Object { $_.ParentProcessId -eq $ids[$i] } | ForEach-Object ProcessId) }
  $sum = (Get-Process -Id $ids -ErrorAction SilentlyContinue | Measure-Object PrivateMemorySize64 -Sum).Sum
  '{0:N0} MB, {1} tien trinh' -f ($sum / 1MB), $ids.Count
}
function Clean { Remove-Item -Recurse -Force "$env:APPDATA\ZaloMesRust", "$env:LOCALAPPDATA\ZaloMesRust" -ErrorAction SilentlyContinue }

# 1) So RAM: cung 2 tai khoan web (Zalo Web + Messenger)
$env:ZALOMES_WEB = '1'
$p = Start-Process .\target\release\zalomes.exe -PassThru
Start-Sleep 45
Write-Output ("RAM Rust: " + (TreeMB $p.Id))
Shot 'web'
Stop-Process -Id $p.Id -Force; Get-Process msedgewebview2 -ErrorAction SilentlyContinue | Stop-Process -Force
Remove-Item Env:ZALOMES_WEB
$e = Start-Process ..\dist\win-unpacked\ZaloMes.exe -PassThru
Start-Sleep 45
Write-Output ("RAM Electron: " + (TreeMB $e.Id))
Get-Process ZaloMes -ErrorAction SilentlyContinue | Stop-Process -Force
Start-Sleep 3; Clean

# 2) Zalo PC that
curl.exe -sSfL -o "$env:TEMP\ZaloSetup.exe" $url
if ((Get-FileHash "$env:TEMP\ZaloSetup.exe" -Algorithm SHA256).Hash -ne $sha) { throw 'Sai ma SHA256' }
Start-Process "$env:TEMP\ZaloSetup.exe" -ArgumentList '/S'
$exe = "$env:LOCALAPPDATA\Programs\Zalo\Zalo.exe"
for ($i = 0; $i -lt 36 -and -not (Test-Path $exe); $i++) { Start-Sleep 5 }
Start-Sleep 20
$env:ZALOMES_LOG = "$env:TEMP\zalomes.json"
$p = Start-Process .\target\release\zalomes.exe -PassThru
Start-Sleep 50
Write-Output (Get-Content $env:ZALOMES_LOG)
Shot 'pc'
if (-not (Get-Content $env:ZALOMES_LOG | ConvertFrom-Json).zaloEmbedded) { throw 'Khong nhung duoc Zalo PC' }
if ($p.HasExited) { throw 'App da thoat' }
