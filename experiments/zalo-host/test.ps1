# Chạy trên máy Windows của GitHub: cài Zalo PC chính thức rồi thử nhúng
$ErrorActionPreference = 'Stop'
# Lấy link chính thức + SHA256 từ kho winget của Microsoft
$h = @{ Authorization = "Bearer $env:GH_TOKEN"; 'User-Agent' = 'zalomes' }
$base = 'https://api.github.com/repos/microsoft/winget-pkgs/contents/manifests/v/VNGCorp/Zalo'
$ver = ((Invoke-RestMethod $base -Headers $h) | Where-Object { $_.type -eq 'dir' -and $_.name -match '^\d+(\.\d+)+$' } | Sort-Object { [version]$_.name } | Select-Object -Last 1).name
$file = Invoke-RestMethod "$base/$ver/VNGCorp.Zalo.installer.yaml" -Headers $h
$yaml = [Text.Encoding]::UTF8.GetString([Convert]::FromBase64String($file.content))
$url = [regex]::Match($yaml, 'InstallerUrl:\s*(\S+)').Groups[1].Value
$sha = [regex]::Match($yaml, 'InstallerSha256:\s*(\S+)').Groups[1].Value
Write-Output "Zalo $ver $url"
curl.exe -sSfL -o "$env:TEMP\ZaloSetup.exe" $url
if ((Get-FileHash "$env:TEMP\ZaloSetup.exe" -Algorithm SHA256).Hash -ne $sha) { throw 'Sai ma SHA256' }
Start-Process "$env:TEMP\ZaloSetup.exe" -ArgumentList '/S'
for ($i = 0; $i -lt 36; $i++) {
  Start-Sleep 5
  $exe = Get-ChildItem "$env:LOCALAPPDATA\Programs\Zalo" -Filter Zalo.exe -ErrorAction SilentlyContinue | Select-Object -First 1
  if ($exe) { break }
}
if (-not $exe) { throw 'Khong tim thay Zalo.exe sau khi cai' }
Start-Sleep 20
if (-not (Get-Process Zalo -ErrorAction SilentlyContinue)) { Start-Process $exe.FullName }
Start-Sleep 30
Get-Process Zalo* | Format-Table Id, ProcessName, MainWindowTitle
$p = Start-Process .\target\release\zalo-host.exe -ArgumentList '--test' -PassThru -NoNewWindow
Start-Sleep 12
# Chụp màn hình, in ra log dạng base64 để xem lại
Add-Type -AssemblyName System.Windows.Forms, System.Drawing
$b = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds
$img = New-Object System.Drawing.Bitmap $b.Width, $b.Height
[System.Drawing.Graphics]::FromImage($img).CopyFromScreen(0, 0, 0, 0, $b.Size)
$small = New-Object System.Drawing.Bitmap $img, 640, ([int](640 * $b.Height / $b.Width))
$ms = New-Object System.IO.MemoryStream
$small.Save($ms, [System.Drawing.Imaging.ImageFormat]::Jpeg)
Write-Output ('SHOT:' + [Convert]::ToBase64String($ms.ToArray()))
$p.WaitForExit()
