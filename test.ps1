$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Windows.Forms, System.Drawing

function Assert-Equal($actual, $expected, $what) {
    if ($actual -ne $expected) { throw "${what}: expected '$expected', got '$actual'" }
    "ok  $what"
}

function Send-ToServer($url, $bytes, $method = 'Post') {
    (Invoke-WebRequest -Uri $url -Method $method -Body $bytes -SkipHttpErrorCheck).StatusCode
}

function Get-NewestReceived($extension) {
    Get-ChildItem (Join-Path $PSScriptRoot 'received') -Filter "*.$extension" |
        Where-Object LastWriteTime -ge $testStarted | Sort-Object LastWriteTime | Select-Object -Last 1
}

$testStarted = Get-Date
$savedClipboardText = Get-Clipboard -Raw
$app = Start-Process (Join-Path $PSScriptRoot 'clipferry.exe') -PassThru
try {
    Start-Sleep -Seconds 2
    $token = (Get-Content (Join-Path $PSScriptRoot 'token.txt')).Trim()
    $url = "http://127.0.0.1:8765/$token"

    foreach ($text in 'héllo from iphone 📱', 'BMW starts with the BMP magic bytes') {
        Assert-Equal (Send-ToServer $url ([Text.Encoding]::UTF8.GetBytes($text))) 200 "text accepted: $text"
        Assert-Equal (Get-Clipboard -Raw) $text "text on clipboard: $text"
        Assert-Equal (Get-Content (Get-NewestReceived 'txt') -Raw) $text "text saved to received: $text"
    }

    Assert-Equal (Send-ToServer 'http://127.0.0.1:8765/wrong-token' ([Text.Encoding]::UTF8.GetBytes('intruder'))) 403 'wrong token rejected'
    Assert-Equal (Send-ToServer $url $null 'Get') 403 'GET rejected'
    Assert-Equal (Send-ToServer $url ([byte[]]::new(0))) 500 'empty clipboard refused'
    Assert-Equal (Get-Clipboard -Raw) 'BMW starts with the BMP magic bytes' 'clipboard untouched by refused requests'

    $bitmap = [Drawing.Bitmap]::new(3, 2)
    $bitmap.SetPixel(2, 1, [Drawing.Color]::FromArgb(255, 10, 200, 30))
    $png = [IO.MemoryStream]::new()
    $bitmap.Save($png, [Drawing.Imaging.ImageFormat]::Png)
    Assert-Equal (Send-ToServer $url $png.ToArray()) 200 'png accepted'
    $pasted = [Windows.Forms.Clipboard]::GetImage()
    Assert-Equal "$($pasted.Width)x$($pasted.Height)" '3x2' 'image size on clipboard'
    $pixel = $pasted.GetPixel(2, 1)
    Assert-Equal "$($pixel.R),$($pixel.G),$($pixel.B)" '10,200,30' 'image pixel on clipboard'
    Assert-Equal (Get-NewestReceived 'png').Length $png.Length 'png saved to received'

    $landscape = [Drawing.Bitmap]::new(64, 32)
    $canvas = [Drawing.Graphics]::FromImage($landscape)
    $canvas.Clear([Drawing.Color]::Black)
    $canvas.FillRectangle([Drawing.Brushes]::White, 0, 0, 32, 32)
    $jpeg = [IO.MemoryStream]::new()
    $landscape.Save($jpeg, [Drawing.Imaging.ImageFormat]::Jpeg)
    $plainJpeg = $jpeg.ToArray()
    $rotate90Exif = [Convert]::FromHexString('FFE10022457869660000' + '4D4D002A00000008' + '0001' + '011200030000000100060000' + '00000000')
    $rotatedJpeg = [byte[]]($plainJpeg[0..1] + $rotate90Exif + $plainJpeg[2..($plainJpeg.Length - 1)])
    Assert-Equal (Send-ToServer $url $rotatedJpeg) 200 'rotated jpeg accepted'
    $pasted = [Windows.Forms.Clipboard]::GetImage()
    Assert-Equal "$($pasted.Width)x$($pasted.Height)" '32x64' 'rotated jpeg is upright on clipboard'
    Assert-Equal ($pasted.GetPixel(16, 10).R -gt 200) $true 'rotated jpeg top is the stored left side'
    Assert-Equal ($pasted.GetPixel(16, 54).R -lt 60) $true 'rotated jpeg bottom is the stored right side'
    Assert-Equal (Get-NewestReceived 'jpg').Length $rotatedJpeg.Length 'rotated jpeg saved untouched'

    $heic = [IO.File]::ReadAllBytes((Join-Path $PSScriptRoot 'test.heic'))
    Assert-Equal (Send-ToServer $url $heic) 200 'heic accepted'
    $pasted = [Windows.Forms.Clipboard]::GetImage()
    Assert-Equal "$($pasted.Width)x$($pasted.Height)" '96x64' 'heic image size on clipboard'
    Assert-Equal ($pasted.GetPixel(10, 32).R -lt 60) $true 'heic left half is dark'
    Assert-Equal ($pasted.GetPixel(85, 32).R -gt 200) $true 'heic right half is light'
    $savedJpeg = [Drawing.Image]::FromFile((Get-NewestReceived 'jpg').FullName)
    Assert-Equal "$($savedJpeg.Width)x$($savedJpeg.Height)" '96x64' 'heic saved to received as jpeg'
    $savedJpeg.Dispose()

    Assert-Equal $app.HasExited $false 'app still running'
}
finally {
    Stop-Process -Id $app.Id -ErrorAction Ignore
    Get-ChildItem (Join-Path $PSScriptRoot 'received') | Where-Object LastWriteTime -ge $testStarted | Remove-Item
    if ($savedClipboardText) { Set-Clipboard $savedClipboardText }
}
