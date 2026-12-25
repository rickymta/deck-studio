# Draws waiting.bin: 640x240, 4 bits of brightness per pixel, high half first.
Add-Type -AssemblyName System.Drawing
$w = 640; $h = 240
$bitmap = New-Object System.Drawing.Bitmap $w, $h
$g = [System.Drawing.Graphics]::FromImage($bitmap)
$g.SmoothingMode = 'AntiAlias'
$g.TextRenderingHint = 'AntiAlias'
$g.Clear([System.Drawing.Color]::Black)
$pen = New-Object System.Drawing.Pen ([System.Drawing.Color]::White), 7
$pen.LineJoin = 'Round'
# A phone lying on its side, its lens in the middle.
$path = New-Object System.Drawing.Drawing2D.GraphicsPath
$x = 240; $y = 8; $rw = 160; $rh = 92; $d = 32
$path.AddArc($x, $y, $d, $d, 180, 90)
$path.AddArc($x + $rw - $d, $y, $d, $d, 270, 90)
$path.AddArc($x + $rw - $d, $y + $rh - $d, $d, $d, 0, 90)
$path.AddArc($x, $y + $rh - $d, $d, $d, 90, 90)
$path.CloseFigure()
$g.DrawPath($pen, $path)
$g.DrawEllipse($pen, 298, 32, 44, 44)
$center = New-Object System.Drawing.StringFormat
$center.Alignment = 'Center'
$title = New-Object System.Drawing.Font 'Segoe UI Semibold', 40, ([System.Drawing.GraphicsUnit]::Pixel)
$text = New-Object System.Drawing.Font 'Segoe UI', 27, ([System.Drawing.GraphicsUnit]::Pixel)
$white = [System.Drawing.Brushes]::White
$g.DrawString('DeckStudio Webcam', $title, $white, 320, 116, $center)
$g.DrawString('Waiting for a phone. Choose one in DeckStudio.', $text, $white, 320, 180, $center)
$bytes = New-Object byte[] ($w * $h / 2)
for ($i = 0; $i -lt $w * $h; $i += 2) {
    $px = $i % $w; $py = [int][Math]::Floor($i / $w)
    $high = $bitmap.GetPixel($px, $py).R -shr 4
    $low = $bitmap.GetPixel($px + 1, $py).R -shr 4
    $bytes[$i / 2] = ($high -shl 4) -bor $low
}
[System.IO.File]::WriteAllBytes((Join-Path $PSScriptRoot 'waiting.bin'), $bytes)
