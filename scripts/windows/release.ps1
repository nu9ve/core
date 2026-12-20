# Arma el release de Windows de una app de la suite tal como lo bajaría alguien (windows-app-v1 §9): una carpeta y su
# .zip con
#   Setup\<App>Setup.exe     el Setup con identidad y su runtime (instala con doble clic el paquete de la carpeta de arriba)
#   <nombre>-<versión>-x64.msix  el paquete firmado con el certificado de desarrollo de la suite
#   nu9ve-dev.cer            la parte pública de ese certificado: el Setup ofrece confiar en él si Windows no lo conoce
#   LEEME.txt                qué es cada cosa y cómo instalar
#   SHA256SUMS.txt           para comprobar que nada cambió en el camino
# No publica nada: deja todo en <Dist>\release. Subirlo es otro paso, a mano. Lo usa el script propio de cada app
# después de package-msix.ps1 -Sign con su Setup.
#
# Uso: powershell -NoProfile -File <core>\scripts\windows\release.ps1 -Name app -Title "App" -DataFolder '%LOCALAPPDATA%\App' [-Dist dist\windows]
param(
    [Parameter(Mandatory = $true)][string]$Name,
    [Parameter(Mandatory = $true)][string]$Title,
    [string]$DataFolder = '',
    [string]$Dist = (Join-Path (Get-Location) 'dist\windows')
)
$ErrorActionPreference = 'Stop'
$msix = Get-ChildItem $Dist -Filter "$Name-*-x64.msix" | Sort-Object LastWriteTimeUtc -Descending | Select-Object -First 1
if (-not $msix) { throw "No hay ningún $Name-*-x64.msix en ${Dist}: empaqueta primero con package-msix.ps1 -Sign." }
$certificate = Join-Path $Dist 'nu9ve-dev.cer'
if (-not (Test-Path $certificate)) { throw "Falta ${certificate}: el paquete no se firmó (package-msix.ps1 -Sign)." }
$version = $msix.BaseName -replace "^$([regex]::Escape($Name))-", '' -replace '-x64$', ''
$folderName = "$Name-$version-windows-x64"
$release = Join-Path $Dist "release\$folderName"
if (Test-Path $release) { Remove-Item -Recurse -Force $release }
New-Item -ItemType Directory -Force -Path $release | Out-Null

# The Setup with its runtime in its own folder (WinUI does not publish it as one file); it finds the package one
# folder up, so the top of the release shows only what a person needs.
$setupFolder = Join-Path $Dist 'setup'
$setupExe = Get-ChildItem $setupFolder -Filter '*Setup.exe' -ErrorAction SilentlyContinue | Select-Object -First 1
if (-not $setupExe) { throw "Falta el Setup en ${setupFolder}: empaqueta con su -SetupProject." }
Copy-Item -Recurse $setupFolder (Join-Path $release 'Setup')
Get-ChildItem (Join-Path $release 'Setup') -Recurse -Filter '*.pdb' | Remove-Item
$setupNote = "Setup\$($setupExe.Name)"
Copy-Item $msix.FullName $release
Copy-Item $certificate $release
$dataLine = if ($DataFolder -ne '') { "  $DataFolder. Desinstalar no borra tus datos ni tus preferencias." } else { '  Desinstalar no borra tus datos.' }

$readme = @"
$Title $version para Windows (x64)

Cómo instalar
  1. Abre $setupNote (doble clic). Encuentra solo el paquete que está en esta carpeta.
  2. Instalar. Si Windows todavía no conoce el certificado de nu9ve, el instalador te lo dice y ofrece confiar
     en él: Windows pide permiso de administrador una sola vez.
  3. Abrir $Title. Queda en el menú Inicio y se desinstala desde Configuración → Aplicaciones.

Qué hay aquí
  $setupNote   el instalador
  $($msix.Name)   el paquete de la app (también se instala con doble clic, si ya confías en el certificado)
  nu9ve-dev.cer   la parte pública del certificado con que nu9ve firma este paquete
  SHA256SUMS.txt   las sumas para comprobar los archivos (Get-FileHash -Algorithm SHA256)

Tus datos
$dataLine

Es una versión de prueba: el certificado es de desarrollo, no de una autoridad pública, y SmartScreen puede avisar
al abrir el instalador («Más información» → «Ejecutar de todas formas»).

---

$Title $version for Windows (x64)

Open $setupNote and choose Install; if Windows does not know nu9ve's certificate yet, the installer offers to trust it
(one administrator prompt). Uninstall from Settings → Apps; your data stays.
This is a test build signed with a development certificate; SmartScreen may warn when the installer opens.
"@
[System.IO.File]::WriteAllText((Join-Path $release 'LEEME.txt'), $readme, (New-Object System.Text.UTF8Encoding $true))

$sums = Get-ChildItem $release -Recurse -File | Where-Object { $_.Name -ne 'SHA256SUMS.txt' } | ForEach-Object {
    $relative = $_.FullName.Substring($release.Length + 1)
    '{0}  {1}' -f (Get-FileHash $_.FullName -Algorithm SHA256).Hash.ToLowerInvariant(), $relative
}
[System.IO.File]::WriteAllLines((Join-Path $release 'SHA256SUMS.txt'), [string[]]$sums, (New-Object System.Text.UTF8Encoding $false))

$zip = Join-Path $Dist "release\$folderName.zip"
if (Test-Path $zip) { Remove-Item -Force $zip }
Compress-Archive -Path (Join-Path $release '*') -DestinationPath $zip
$zipHash = (Get-FileHash $zip -Algorithm SHA256).Hash.ToLowerInvariant()
Set-Content -Path "$zip.sha256" -Value "$zipHash  $folderName.zip" -Encoding ascii

Write-Output "Release: $release"
Write-Output "Zip:     $zip ($([math]::Round((Get-Item $zip).Length / 1MB, 1)) MiB, SHA-256 $zipHash)"
