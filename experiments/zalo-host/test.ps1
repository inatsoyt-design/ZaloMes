# Chạy trên máy Windows của GitHub: cài Zalo PC chính thức rồi thử nhúng
$ErrorActionPreference = 'Stop'
curl.exe -sSL -o "$env:TEMP\ZaloSetup.exe" "https://zalo.me/download/zalo-pc"
Get-Item "$env:TEMP\ZaloSetup.exe" | Select-Object Length
Get-AuthenticodeSignature "$env:TEMP\ZaloSetup.exe" | Format-List Status, @{n='Signer';e={$_.SignerCertificate.Subject}}
if ((Get-AuthenticodeSignature "$env:TEMP\ZaloSetup.exe").Status -ne 'Valid') { throw 'Bo cai khong co chu ky hop le' }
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
