# Regenerates the PNG icons from the logo geometry (same as frontend/public/logo.svg).
# Windows only (System.Drawing). The generated PNG files are committed, so this
# script only needs to run again if the logo changes.
#   powershell -ExecutionPolicy Bypass -File scripts\make-icons.ps1
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Drawing
$root = Split-Path -Parent $PSScriptRoot

function Color([string]$hex, [int]$alpha = 255) {
    $c = [System.Drawing.ColorTranslator]::FromHtml($hex)
    return [System.Drawing.Color]::FromArgb($alpha, $c.R, $c.G, $c.B)
}

# $fill: share of the image used by the logo, on a white background (home screen icons).
function Save-Logo([int]$size, [string[]]$outs, [double]$fill = 0) {
    $bmp = New-Object System.Drawing.Bitmap $size, $size, ([System.Drawing.Imaging.PixelFormat]::Format32bppArgb)
    $g = [System.Drawing.Graphics]::FromImage($bmp)
    $g.SmoothingMode = 'AntiAlias'
    $g.PixelOffsetMode = 'HighQuality'
    $g.Clear([System.Drawing.Color]::Transparent)
    $s = $size / 256.0
    if ($fill -gt 0) {
        $g.Clear([System.Drawing.Color]::White)
        $m = [single]($size * (1 - $fill) / 2)
        $g.TranslateTransform($m, $m)
        $s = $s * $fill
    }
    $g.ScaleTransform($s, $s)

    $teal = New-Object System.Drawing.Pen (Color '#008080'), 18
    $teal.StartCap = 'Round'; $teal.EndCap = 'Round'
    foreach ($i in 0..7) { $g.DrawArc($teal, 32, 32, 192, 192, ($i * 45 - 11), 22) }
    $g.FillEllipse((New-Object System.Drawing.SolidBrush (Color '#008080')), 60, 60, 136, 136)

    # "NAS", drawn as strokes so that it does not depend on an installed font.
    $pen = New-Object System.Drawing.Pen (Color '#ffffff'), 10
    $pen.StartCap = 'Round'; $pen.EndCap = 'Round'; $pen.LineJoin = 'Round'
    function Points([single[]]$v) { $r = @(); for ($k = 0; $k -lt $v.Length; $k += 2) { $r += [System.Drawing.PointF]::new($v[$k], $v[$k + 1]) }; return , [System.Drawing.PointF[]]$r }
    $g.DrawLines($pen, (Points 78, 147, 78, 109, 103, 147, 103, 109))
    $g.DrawLines($pen, (Points 114, 147, 128, 109, 142, 147))
    $g.DrawLine($pen, 119, 135, 137, 135)
    $g.DrawBeziers($pen, (Points 177, 115, 174, 111, 170, 109, 165, 109, 158, 109, 153, 113, 153, 118.5, 153, 131, 178, 124.5, 178, 137, 178, 143, 172.5, 147, 165, 147, 159, 147, 154.5, 145, 152, 141))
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
foreach ($n in 180, 192, 512) { Save-Logo $n @("frontend/public/app-icon-$n.png") 0.82 }
# DSM 7 package icon is 64x64, DSM 6.2 uses 72x72 (build-spk.sh picks the right one).
Save-Logo 72 @('packaging/synology/PACKAGE_ICON_72.PNG')
Save-Logo 64 @('packaging/synology/PACKAGE_ICON_64.PNG')
foreach ($n in 16, 24, 32, 48, 64, 72, 128, 256) {
    Save-Logo $n @("packaging/synology/ui/images/icon_$n.png")
}
