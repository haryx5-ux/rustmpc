# Regenerates rustmpc.ico + rustmpc.png next to this script.
# Design: dark rounded tile, amber loop arc, film-strip bar + rust-orange play triangle.
Add-Type -AssemblyName System.Drawing
$assets = $PSScriptRoot
function New-IconBitmap([int]$S) {
  $bmp = New-Object System.Drawing.Bitmap($S, $S, [System.Drawing.Imaging.PixelFormat]::Format32bppArgb)
  $g = [System.Drawing.Graphics]::FromImage($bmp)
  $g.SmoothingMode = [System.Drawing.Drawing2D.SmoothingMode]::AntiAlias
  $u = $S / 1024.0
  $path = New-Object System.Drawing.Drawing2D.GraphicsPath
  $r = 190 * $u; $d = $r * 2
  $path.AddArc(0, 0, $d, $d, 180, 90)
  $path.AddArc($S - $d, 0, $d, $d, 270, 90)
  $path.AddArc($S - $d, $S - $d, $d, $d, 0, 90)
  $path.AddArc(0, $S - $d, $d, $d, 90, 90)
  $path.CloseFigure()
  $rect = New-Object System.Drawing.RectangleF(0, 0, $S, $S)
  $brush = New-Object System.Drawing.Drawing2D.LinearGradientBrush($rect, [System.Drawing.Color]::FromArgb(255, 38, 44, 58), [System.Drawing.Color]::FromArgb(255, 10, 12, 18), 55.0)
  $g.FillPath($brush, $path)
  $pen = New-Object System.Drawing.Pen([System.Drawing.Color]::FromArgb(255, 245, 166, 35), [float](26 * $u))
  $pen.StartCap = [System.Drawing.Drawing2D.LineCap]::Round
  $pen.EndCap = [System.Drawing.Drawing2D.LineCap]::Round
  $g.DrawArc($pen, [float](205 * $u), [float](205 * $u), [float](614 * $u), [float](614 * $u), 115, 310)
  $orange = New-Object System.Drawing.SolidBrush([System.Drawing.Color]::FromArgb(255, 224, 92, 32))
  $g.FillRectangle($orange, [float](300 * $u), [float](300 * $u), [float](62 * $u), [float](424 * $u))
  $pts = @(
    (New-Object System.Drawing.PointF([float](392 * $u), [float](300 * $u))),
    (New-Object System.Drawing.PointF([float](392 * $u), [float](724 * $u))),
    (New-Object System.Drawing.PointF([float](748 * $u), [float](512 * $u)))
  )
  $g.FillPolygon($orange, $pts)
  $hole = New-Object System.Drawing.SolidBrush([System.Drawing.Color]::FromArgb(255, 16, 19, 26))
  for ($i = 0; $i -lt 9; $i++) {
    $y = (330 + $i * 42) * $u
    $g.FillRectangle($hole, [float](316 * $u), [float]$y, [float](30 * $u), [float](20 * $u))
    if ($i -lt 8) { $g.FillRectangle($hole, [float](408 * $u), [float]$y, [float](30 * $u), [float](20 * $u)) }
  }
  $g.Dispose()
  return $bmp
}
$b = New-IconBitmap 512
$b.Save((Join-Path $assets 'rustmpc.png'), [System.Drawing.Imaging.ImageFormat]::Png)
$b.Dispose()
$sizes = @(16, 24, 32, 48, 64, 128, 256)
$pngs = @()
foreach ($s in $sizes) {
  $bmp = New-IconBitmap $s
  $ms = New-Object System.IO.MemoryStream
  $bmp.Save($ms, [System.Drawing.Imaging.ImageFormat]::Png)
  $pngs += ,$ms.ToArray()
  $bmp.Dispose(); $ms.Dispose()
}
$fs = [System.IO.File]::Create((Join-Path $assets 'rustmpc.ico'))
$bw = New-Object System.IO.BinaryWriter($fs)
$bw.Write([uint16]0); $bw.Write([uint16]1); $bw.Write([uint16]$sizes.Count)
$offset = 6 + 16 * $sizes.Count
for ($i = 0; $i -lt $sizes.Count; $i++) {
  $s = $sizes[$i]
  $bw.Write([byte]($(if ($s -ge 256) { 0 } else { $s })))
  $bw.Write([byte]($(if ($s -ge 256) { 0 } else { $s })))
  $bw.Write([byte]0); $bw.Write([byte]0)
  $bw.Write([uint16]1); $bw.Write([uint16]32)
  $bw.Write([uint32]$pngs[$i].Length)
  $bw.Write([uint32]$offset)
  $offset += $pngs[$i].Length
}
foreach ($p in $pngs) { $bw.Write($p) }
$bw.Close(); $fs.Close()
Write-Output 'icon regenerated'
