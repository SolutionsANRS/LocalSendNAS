# Regenerates the PNG icons from the logo geometry (same as frontend/public/logo.svg).
# Windows only (System.Drawing). The generated PNG files are committed, so this
# script only needs to run again if the logo changes.
#   powershell -ExecutionPolicy Bypass -File scripts\make-icons.ps1
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Drawing
$root = Split-Path -Parent $PSScriptRoot

function New-RoundRect([single]$x, [single]$y, [single]$w, [single]$h, [single]$r) {
    $p = New-Object System.Drawing.Drawing2D.GraphicsPath
    $d = 2 * $r
    $p.AddArc($x, $y, $d, $d, 180, 90)
    $p.AddArc($x + $w - $d, $y, $d, $d, 270, 90)
    $p.AddArc($x + $w - $d, $y + $h - $d, $d, $d, 0, 90)
    $p.AddArc($x, $y + $h - $d, $d, $d, 90, 90)
    $p.CloseFigure()
    return $p
}

function Color([string]$hex, [int]$alpha = 255) {
    $c = [System.Drawing.ColorTranslator]::FromHtml($hex)
    return [System.Drawing.Color]::FromArgb($alpha, $c.R, $c.G, $c.B)
}

function Save-Logo([int]$size, [string[]]$outs) {
    $bmp = New-Object System.Drawing.Bitmap $size, $size, ([System.Drawing.Imaging.PixelFormat]::Format32bppArgb)
    $g = [System.Drawing.Graphics]::FromImage($bmp)
    $g.SmoothingMode = 'AntiAlias'
    $g.PixelOffsetMode = 'HighQuality'
    $g.Clear([System.Drawing.Color]::Transparent)
    $s = $size / 256.0
    $g.ScaleTransform($s, $s)

    $bg = New-RoundRect 8 8 240 240 56
    $grad = New-Object System.Drawing.Drawing2D.LinearGradientBrush ([System.Drawing.PointF]::new(8, 8)), ([System.Drawing.PointF]::new(248, 248)), (Color '#14b8a6'), (Color '#0e5fa8')
    $g.FillPath($grad, $bg)

    $white = New-Object System.Drawing.SolidBrush (Color '#ffffff')
    $g.FillPath($white, (New-RoundRect 62 104 132 104 18))
    $g.FillPath((New-Object System.Drawing.SolidBrush (Color '#0e5fa8' 217)), (New-RoundRect 80 126 96 14 7))
    $g.FillPath((New-Object System.Drawing.SolidBrush (Color '#0e5fa8' 140)), (New-RoundRect 80 152 96 14 7))
    $g.FillEllipse((New-Object System.Drawing.SolidBrush (Color '#14b8a6')), 84, 180, 12, 12)
    $g.FillEllipse((New-Object System.Drawing.SolidBrush (Color '#14b8a6' 153)), 104, 180, 12, 12)

    # Waves centred on (128, 100), from 230 to 310 degrees (same as logo.svg).
    $g.FillEllipse($white, 119, 83, 18, 18)
    $pen = New-Object System.Drawing.Pen (Color '#ffffff'), 11
    $pen.StartCap = 'Round'; $pen.EndCap = 'Round'
    $g.DrawArc($pen, 98, 70, 60, 60, 230, 80)
    $pen2 = New-Object System.Drawing.Pen (Color '#ffffff' 204), 11
    $pen2.StartCap = 'Round'; $pen2.EndCap = 'Round'
    $g.DrawArc($pen2, 74, 46, 108, 108, 230, 80)
    $g.Dispose()
    foreach ($o in $outs) {
        $full = Join-Path $root $o
        New-Item -ItemType Directory -Force (Split-Path -Parent $full) | Out-Null
        $bmp.Save($full, [System.Drawing.Imaging.ImageFormat]::Png)
        Write-Host "  $o ($size px)"
    }
    $bmp.Dispose()
}

Save-Logo 256 @('frontend/public/logo-256.png', 'assets/logo-256.png', 'packaging/synology/PACKAGE_ICON_256.PNG')
Save-Logo 192 @('frontend/public/logo-192.png')
# DSM 7 package icon is 64x64, DSM 6.2 uses 72x72 (build-spk.sh picks the right one).
Save-Logo 72 @('packaging/synology/PACKAGE_ICON_72.PNG')
Save-Logo 64 @('packaging/synology/PACKAGE_ICON_64.PNG')
foreach ($n in 16, 24, 32, 48, 64, 72, 128, 256) {
    Save-Logo $n @("packaging/synology/ui/images/icon_$n.png")
}
