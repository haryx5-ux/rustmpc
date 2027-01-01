# Regenerates rustmpc.ico, rustmpc.png, rustmpc-256.png and logo-256.bgra
# from logo-source.jpg next to this script: dark rounded tile, light play
# triangle with a film-strip curve. The white margins are cropped to the
# tile and the corners are made transparent.
Add-Type -AssemblyName System.Drawing
$assets = $PSScriptRoot
$src = [System.Drawing.Bitmap]::FromFile((Join-Path $assets 'logo-source.jpg'))

# Bounding box of the dark tile (dark pixels; excludes the white
# background, the light play triangle and the soft shadow).
$minX = $src.Width; $minY = $src.Height; $maxX = 0; $maxY = 0
for ($y = 0; $y -lt $src.Height; $y += 4) {
  for ($x = 0; $x -lt $src.Width; $x += 4) {
    $c = $src.GetPixel($x, $y)
    if (($c.R + $c.G + $c.B) -lt 620) {
      if ($x -lt $minX) { $minX = $x }
      if ($y -lt $minY) { $minY = $y }
      if ($x -gt $maxX) { $maxX = $x }
      if ($y -gt $maxY) { $maxY = $y }
    }
  }
}
# The tile is square; dark pixels below it are its drop shadow, so the
# side comes from the width and the crop starts at the top edge.
$side = $maxX - $minX
# Slight inset so no white fringe survives on the straight edges.
$inset = $side * 0.004
$crop = New-Object System.Drawing.RectangleF([float]($minX + $inset), [float]($minY + $inset), [float]($side - 2 * $inset), [float]($side - 2 * $inset))
Write-Output ('tile bbox x=' + $minX + '..' + $maxX + ' y=' + $minY + '..' + $maxY)

function New-IconBitmap([int]$S) {
  $bmp = New-Object System.Drawing.Bitmap($S, $S, [System.Drawing.Imaging.PixelFormat]::Format32bppArgb)
  $g = [System.Drawing.Graphics]::FromImage($bmp)
  $g.SmoothingMode = [System.Drawing.Drawing2D.SmoothingMode]::AntiAlias
  $g.InterpolationMode = [System.Drawing.Drawing2D.InterpolationMode]::HighQualityBicubic
  $g.PixelOffsetMode = [System.Drawing.Drawing2D.PixelOffsetMode]::Half
  $r = [float]($S * 0.185); $d = $r * 2
  $path = New-Object System.Drawing.Drawing2D.GraphicsPath
  $path.AddArc(0, 0, $d, $d, 180, 90)
  $path.AddArc($S - $d, 0, $d, $d, 270, 90)
  $path.AddArc($S - $d, $S - $d, $d, $d, 0, 90)
  $path.AddArc(0, $S - $d, $d, $d, 90, 90)
  $path.CloseFigure()
  $g.SetClip($path)
  $dest = New-Object System.Drawing.RectangleF(0, 0, $S, $S)
  $g.DrawImage($src, $dest, $crop, [System.Drawing.GraphicsUnit]::Pixel)
  $g.Dispose()
  return $bmp
}

$b = New-IconBitmap 512
$b.Save((Join-Path $assets 'rustmpc.png'), [System.Drawing.Imaging.ImageFormat]::Png)
$b.Dispose()
$b = New-IconBitmap 256
$b.Save((Join-Path $assets 'rustmpc-256.png'), [System.Drawing.Imaging.ImageFormat]::Png)

# Premultiplied BGRA for the in-app logo (include_bytes in ui.rs).
$pargb = New-Object System.Drawing.Bitmap(256, 256, [System.Drawing.Imaging.PixelFormat]::Format32bppPArgb)
$g = [System.Drawing.Graphics]::FromImage($pargb)
$g.DrawImage($b, 0, 0, 256, 256)
$g.Dispose()
$rect = New-Object System.Drawing.Rectangle(0, 0, 256, 256)
$data = $pargb.LockBits($rect, [System.Drawing.Imaging.ImageLockMode]::ReadOnly, [System.Drawing.Imaging.PixelFormat]::Format32bppPArgb)
$bytes = New-Object byte[] (256 * 256 * 4)
for ($y = 0; $y -lt 256; $y++) {
  $row = [IntPtr]::Add($data.Scan0, $y * $data.Stride)
  [System.Runtime.InteropServices.Marshal]::Copy($row, $bytes, $y * 256 * 4, 256 * 4)
}
$pargb.UnlockBits($data)
[System.IO.File]::WriteAllBytes((Join-Path $assets 'logo-256.bgra'), $bytes)
$pargb.Dispose()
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
$src.Dispose()
Write-Output 'icon regenerated'
