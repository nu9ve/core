# QA visual de una app de la suite en Windows (windows-app-v1 §10): captura cada skin por pantalla con una raíz de QA
# aislada en %TEMP%, sin tocar las preferencias de la persona. Es el par de `--qa-skins` de la Mac. Las capturas son
# para revisar a mano junto a las de la Mac; no reemplazan la revisión con Narrador, alto contraste y escala 150 %.
#
# La app tiene que aceptar, con su variable de QA puesta, `--skin <id>` y la pantalla con -ScreenArgument (`--page <id>`
# por omisión). Una pantalla `ajustes:<sección>` o similar pasa tal cual: la app la interpreta. Con -WindowTitle de la
# forma `pantalla=Título` se captura sólo la ventana con ese título (Ajustes y Acerca de son ventanas propias).
#
# Uso:
#   powershell -NoProfile -File scripts\windows\qa-skins.ps1 -Exe ruta\App.exe -QaVariable APP_QA_ROOT `
#     -Skins original,classicMac,win9x,terminal -Screens tracks,scene,settings `
#     [-WindowTitle 'settings=Ajustes','about=Acerca de'] [-Extra '--demo'] [-Width 1440 -Height 920] [-Out carpeta]
# Deja <skin>-<pantalla>.png en -Out (por omisión, una carpeta nueva bajo %TEMP%\nu9ve-qa) y, si la app dejó un
# last-start-error.txt o last-ui-error.txt en la raíz de QA, lo copia junto a la captura.
param(
    [Parameter(Mandatory = $true)][string]$Exe,
    [Parameter(Mandatory = $true)][string]$QaVariable,
    [Parameter(Mandatory = $true)][string[]]$Skins,
    [Parameter(Mandatory = $true)][string[]]$Screens,
    [string]$ScreenArgument = '--page',
    [string]$SkinArgument = '--skin',
    [string[]]$WindowTitle = @(),
    [string[]]$Extra = @(),
    [int]$Width = 0, [int]$Height = 0,
    [int]$WaitMs = 3500,
    [string]$Out = (Join-Path $env:TEMP ('nu9ve-qa\shots-' + (Get-Date -Format 'yyyyMMdd-HHmmss')))
)
$ErrorActionPreference = 'Stop'
if (-not (Test-Path $Exe)) { throw "No existe ${Exe}: compila la app primero." }
$Exe = (Resolve-Path $Exe).Path
New-Item -ItemType Directory -Force -Path $Out | Out-Null
$capture = Join-Path $PSScriptRoot 'capture-window.ps1'
$titles = @{}
foreach ($pair in $WindowTitle) {
    $screen, $title = $pair -split '=', 2
    if ($title) { $titles[$screen] = $title }
}

$failed = @()
foreach ($skin in $Skins) {
    foreach ($screen in $Screens) {
        $root = Join-Path $env:TEMP ('nu9ve-qa\root-' + [guid]::NewGuid().ToString('N').Substring(0, 8))
        New-Item -ItemType Directory -Force -Path $root | Out-Null
        Set-Item -Path "Env:\$QaVariable" -Value $root
        $page = ($screen -split ':', 2)[0]
        $arguments = @($SkinArgument, $skin, $ScreenArgument, $screen) + $Extra
        $process = Start-Process -FilePath $Exe -ArgumentList $arguments -PassThru
        $name = $screen.Replace(':', '-')
        try {
            Start-Sleep -Milliseconds $WaitMs
            $file = Join-Path $Out "$skin-$name.png"
            if ($titles.ContainsKey($page)) { & $capture -ProcessId $process.Id -Out $file -Title $titles[$page] | Out-Null }
            elseif ($Width -gt 0) { & $capture -ProcessId $process.Id -Out $file -Width $Width -Height $Height | Out-Null }
            else { & $capture -ProcessId $process.Id -Out $file | Out-Null }
            Write-Output $file
        }
        catch {
            $failed += "$skin $screen`: $($_.Exception.Message)"
            Write-Warning "$skin $screen`: $($_.Exception.Message)"
        }
        finally {
            if (-not $process.HasExited) { Stop-Process -Id $process.Id -Force }
            # A failure before the first window leaves its reason under the QA root: keep it next to the shots.
            Get-ChildItem $root -Recurse -Filter 'last-*-error.txt' -ErrorAction SilentlyContinue |
                ForEach-Object { Copy-Item $_.FullName (Join-Path $Out "$skin-$name-$($_.Name)") }
            Remove-Item -Path "Env:\$QaVariable" -ErrorAction SilentlyContinue
            Remove-Item -Recurse -Force $root -ErrorAction SilentlyContinue
        }
    }
}
Write-Output ''
Write-Output "Capturas en $Out"
if ($failed.Count -gt 0) {
    Write-Output "Sin captura ($($failed.Count)):"
    $failed | ForEach-Object { Write-Output "  $_" }
    exit 1
}
