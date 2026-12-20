# Arma los íconos de Windows de una app (nu9ve-icon-v1 §4 y §6) desde un PNG cuadrado grande, el icon-1024.png que
# genera brand/scripts/make-icons.py: un app.ico de varias resoluciones (entradas PNG, formato de Vista en adelante)
# y los logos del MSIX (Square44x44, Square150x150, Wide310x150, StoreLogo y SplashScreen, a escala 100 y 200).
# Determinista y sin arte binario guardado: lo generado va a una carpeta fuera de git.
#
# El generador de la suite corre en macOS (rsvg-convert, magick, iconutil). En el PC se copia su salida
# (build/icons/<app>/<variante>/icon-1024.png y app.ico) o se pasa otro PNG con -Source. Si en la carpeta del PNG
# ya hay un app.ico del generador, se usa tal cual (-KeepIco) en vez de rehacerlo.
#
# Uso:
#   powershell -NoProfile -File scripts\windows\make-icons.ps1 -Source build\icons\app\bender\icon-1024.png -Out build\icons\app\windows
#   ... -Background '#0B0F12'   (fondo de la loseta ancha y la pantalla de inicio; transparente por omisión)
param(
    [Parameter(Mandatory = $true)][string]$Source,
    [Parameter(Mandatory = $true)][string]$Out,
    [string]$Background = '',
    [switch]$KeepIco
)
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Drawing
if (-not (Test-Path $Source)) { throw "No existe $Source. Genera los íconos de la suite (brand/scripts/make-icons.py) o pasa otro PNG." }
New-Item -ItemType Directory -Force -Path $Out | Out-Null
$original = [System.Drawing.Image]::FromFile((Resolve-Path $Source).Path)
if ($original.Width -ne $original.Height) { $original.Dispose(); throw "$Source no es cuadrado ($($original.Width)×$($original.Height))." }

function New-Scaled([int]$Size) {
    $bmp = New-Object System.Drawing.Bitmap $Size, $Size, ([System.Drawing.Imaging.PixelFormat]::Format32bppArgb)
    $g = [System.Drawing.Graphics]::FromImage($bmp)
    $g.InterpolationMode = 'HighQualityBicubic'; $g.SmoothingMode = 'AntiAlias'; $g.PixelOffsetMode = 'HighQuality'
    $g.CompositingQuality = 'HighQuality'
    $g.Clear([System.Drawing.Color]::Transparent)
    $g.DrawImage($original, 0, 0, $Size, $Size)
    $g.Dispose()
    return $bmp
}

function Save-Png($bmp, [string]$Path) { $bmp.Save($Path, [System.Drawing.Imaging.ImageFormat]::Png); $bmp.Dispose() }

function Save-Wide([int]$W, [int]$H, [string]$Path) {
    $bmp = New-Object System.Drawing.Bitmap $W, $H, ([System.Drawing.Imaging.PixelFormat]::Format32bppArgb)
    $g = [System.Drawing.Graphics]::FromImage($bmp)
    $g.InterpolationMode = 'HighQualityBicubic'; $g.SmoothingMode = 'AntiAlias'
    if ($Background -ne '') { $g.Clear([System.Drawing.ColorTranslator]::FromHtml($Background)) }
    else { $g.Clear([System.Drawing.Color]::Transparent) }
    $side = [int]($H * 0.6)
    $g.DrawImage($original, [int](($W - $side) / 2), [int](($H - $side) / 2), $side, $side)
    $g.Dispose(); Save-Png $bmp $Path
}

try {
    # MSIX logos (scale-100 and scale-200 where Windows asks for them; the unplated ones for the taskbar).
    Save-Png (New-Scaled 44) (Join-Path $Out 'Square44x44Logo.png')
    Save-Png (New-Scaled 88) (Join-Path $Out 'Square44x44Logo.scale-200.png')
    Save-Png (New-Scaled 24) (Join-Path $Out 'Square44x44Logo.targetsize-24_altform-unplated.png')
    Save-Png (New-Scaled 48) (Join-Path $Out 'Square44x44Logo.targetsize-48_altform-unplated.png')
    Save-Png (New-Scaled 150) (Join-Path $Out 'Square150x150Logo.png')
    Save-Png (New-Scaled 300) (Join-Path $Out 'Square150x150Logo.scale-200.png')
    Save-Png (New-Scaled 50) (Join-Path $Out 'StoreLogo.png')
    Save-Wide 310 150 (Join-Path $Out 'Wide310x150Logo.png')
    Save-Wide 620 300 (Join-Path $Out 'Wide310x150Logo.scale-200.png')
    Save-Wide 620 300 (Join-Path $Out 'SplashScreen.png')

    $ico = Join-Path $Out 'app.ico'
    $beside = Join-Path (Split-Path -Parent (Resolve-Path $Source).Path) 'app.ico'
    if ($KeepIco -and (Test-Path $beside)) {
        Copy-Item $beside $ico -Force
    } else {
        # Multi-resolution .ico with PNG entries.
        $sizes = 16, 20, 24, 32, 40, 48, 64, 128, 256
        $images = foreach ($size in $sizes) {
            $bmp = New-Scaled $size; $ms = New-Object System.IO.MemoryStream
            $bmp.Save($ms, [System.Drawing.Imaging.ImageFormat]::Png); $bmp.Dispose(); , $ms.ToArray()
        }
        $stream = New-Object System.IO.MemoryStream; $w = New-Object System.IO.BinaryWriter $stream
        $w.Write([uint16]0); $w.Write([uint16]1); $w.Write([uint16]$sizes.Count)
        $offset = 6 + 16 * $sizes.Count
        for ($i = 0; $i -lt $sizes.Count; $i++) {
            $dim = if ($sizes[$i] -ge 256) { 0 } else { $sizes[$i] }
            $w.Write([byte]$dim); $w.Write([byte]$dim); $w.Write([byte]0); $w.Write([byte]0)
            $w.Write([uint16]1); $w.Write([uint16]32); $w.Write([uint32]$images[$i].Length); $w.Write([uint32]$offset)
            $offset += $images[$i].Length
        }
        foreach ($img in $images) { $w.Write($img) }
        $w.Flush(); [System.IO.File]::WriteAllBytes($ico, $stream.ToArray())
    }
}
finally { $original.Dispose() }
Write-Output "Íconos en $Out"
