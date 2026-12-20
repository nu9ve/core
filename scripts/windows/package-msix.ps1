# Arma el MSIX por usuario de una app de la suite (windows-app-v1 §9) y, si se pide, su Setup con identidad. Lo usa
# el script propio de cada app, que sólo pasa sus rutas y su nombre; aquí no hay nombre de ninguna app.
#
# Qué hace, en orden:
#   1. Versión: <Version de -VersionFile (x.y.z)>.<revisión>, o -Version x.y.z. La revisión sólo sube: la última queda
#      en <Dist>\last-revision.txt y un -Revision menor o igual se rechaza (Windows no instala encima la misma versión
#      ni una menor).
#   2. dotnet publish de -Project (Release, win-x64, autocontenido como lo declara la app) en <Dist>\stage.
#   3. Lo que va junto al ejecutable: -Include «origen=destino» (el motor, una DLL), -Assets (logos del MSIX que deja
#      make-icons.ps1) en Assets\ y -Icons (<variante>\app.ico de nu9ve-icon-v1 §6) en Assets\icons\<variante>\. Lo que
#      falta se avisa; el paquete sale igual.
#   4. Manifiesto: -Manifest con {{VERSION}} y {{PUBLISHER}} llenos; <Executable>.pri pasa a resources.pri.
#   5. makeappx. Con -Sign firma con el certificado de desarrollo de la suite (`CN=nu9ve dev (local)`): lo crea en
#      CurrentUser\My si no existe y exporta su parte pública a <Dist>\nu9ve-dev.cer.
#   6. Con -SetupProject publica el Setup en <Dist>\setup.
# Confiar en el certificado es otro paso, como administrador y una sola vez por equipo: trust-dev-cert.ps1.
#
# Uso (desde la raíz de la app, normalmente a través de su propio script):
#   powershell -NoProfile -File <core>\scripts\windows\package-msix.ps1 -Name app -Executable App `
#     -Project apps\windows\App\App.csproj -Manifest apps\windows\Package\AppxManifest.template.xml `
#     -VersionFile apps\windows\Directory.Build.props (-NoSign | -Sign) [-Revision N] [-SkipBuild] `
#     [-Include 'engine\target\release\x.dll=x.dll'] [-Assets build\icons\app\windows] [-Icons build\icons\app] `
#     [-SetupProject apps\windows\App.Setup\App.Setup.csproj] [-Publish '-p:Algo=1']
param(
    [Parameter(Mandatory = $true)][string]$Name,
    [Parameter(Mandatory = $true)][string]$Executable,
    [Parameter(Mandatory = $true)][string]$Project,
    [Parameter(Mandatory = $true)][string]$Manifest,
    [string]$VersionFile = '',
    [string]$Version = '',
    [int]$Revision = 0,
    [switch]$SkipBuild,
    [switch]$NoSign,
    [switch]$Sign,
    [string[]]$Include = @(),
    [string]$Assets = '',
    [string]$Icons = '',
    [string]$SetupProject = '',
    [string[]]$Publish = @(),
    [string]$Dist = (Join-Path (Get-Location) 'dist\windows'),
    [string]$Subject = 'CN=nu9ve dev (local)'
)
$ErrorActionPreference = 'Stop'
if (-not $NoSign -and -not $Sign) { throw 'Elige -NoSign (sólo empaquetar y validar el manifiesto) o -Sign (firmar con el certificado de desarrollo).' }
if ($NoSign -and $Sign) { throw '-NoSign y -Sign juntos no tienen sentido: elige uno.' }
$stage = Join-Path $Dist 'stage'
New-Item -ItemType Directory -Force -Path $Dist | Out-Null

# The newest Windows SDK that has makeappx (its version folder changes with each SDK).
$kits = 'C:\Program Files (x86)\Windows Kits\10\bin'
$kit = Get-ChildItem $kits -Directory -Filter '10.*' -ErrorAction SilentlyContinue |
    Sort-Object { [version]$_.Name } -Descending |
    ForEach-Object { Join-Path $_.FullName 'x64' } |
    Where-Object { Test-Path (Join-Path $_ 'makeappx.exe') } | Select-Object -First 1
if (-not $kit) { throw "No encuentro makeappx.exe en $kits\10.*\x64. Instala el Windows SDK (10.0.22000 o más nuevo)." }

# 1. Monotonic version.
if ($Version -eq '') {
    if ($VersionFile -eq '' -or -not (Test-Path $VersionFile)) { throw 'Pasa -Version x.y.z o -VersionFile con un <Version>x.y.z</Version>.' }
    [xml]$props = Get-Content $VersionFile -Encoding UTF8
    $Version = @($props.Project.PropertyGroup | Where-Object { $_.Version } | Select-Object -First 1)[0].Version
}
if ($Version -notmatch '^\d+\.\d+\.\d+$') { throw "La versión base («$Version») debe tener tres números (x.y.z)." }
$counter = Join-Path $Dist 'last-revision.txt'
$last = if (Test-Path $counter) { [int](Get-Content $counter | Select-Object -First 1) } else { 0 }
if ($Revision -le 0) { $Revision = $last + 1 }
elseif ($Revision -le $last) { throw "La revisión $Revision no sube: la última fue $last. Windows no instala encima la misma versión ni una menor." }
if ($Revision -gt 65535) { throw "La revisión $Revision pasa de 65535, el máximo de una parte de la versión del paquete." }
$full = "$Version.$Revision"
Write-Output "$Name $full"

# 2. Client.
if (-not $SkipBuild) {
    if (Test-Path $stage) { Remove-Item -Recurse -Force $stage }
    $arguments = @('publish', $Project, '-c', 'Release', '-r', 'win-x64', '-o', $stage, "-p:FileVersion=$full", "-p:InformationalVersion=$full") + $Publish
    & dotnet @arguments
    if ($LASTEXITCODE -ne 0) { throw 'dotnet publish falló' }
}
if (-not (Test-Path (Join-Path $stage "$Executable.exe"))) { throw "No hay $Executable.exe en ${stage}: corre sin -SkipBuild." }

# 3. What goes beside the executable.
foreach ($pair in $Include) {
    $from, $to = $pair -split '=', 2
    if (-not $to) { throw "-Include espera «origen=destino» («$pair»)." }
    $target = Join-Path $stage $to
    if (Test-Path $from) {
        New-Item -ItemType Directory -Force -Path (Split-Path -Parent $target) | Out-Null
        Copy-Item $from $target -Force
    } else {
        Write-Warning "Falta ${from}: el paquete sale sin $to."
    }
}
if ($Assets -ne '') {
    if (Test-Path $Assets) {
        New-Item -ItemType Directory -Force -Path (Join-Path $stage 'Assets') | Out-Null
        Get-ChildItem $Assets -Filter '*.png' | Copy-Item -Destination (Join-Path $stage 'Assets') -Force
    } else { Write-Warning "Falta ${Assets}: el MSIX no tendrá sus logos (make-icons.ps1)." }
}
if ($Icons -ne '') {
    foreach ($variant in 'bender', 'original') {
        $ico = Join-Path $Icons "$variant\app.ico"
        if (Test-Path $ico) {
            $folder = Join-Path $stage "Assets\icons\$variant"
            New-Item -ItemType Directory -Force -Path $folder | Out-Null
            Copy-Item $ico (Join-Path $folder 'app.ico') -Force
        } else {
            Write-Warning "Falta ${ico}: la ventana usa el ícono del ejecutable con la variante $variant (nu9ve-icon-v1 §6)."
        }
    }
}

# 4. Manifest and resources.
$text = (Get-Content $Manifest -Raw -Encoding UTF8).Replace('{{VERSION}}', $full).Replace('{{PUBLISHER}}', $Subject)
if ($text -match '\{\{') { throw 'El manifiesto todavía tiene marcadores {{…}} sin llenar.' }
[System.IO.File]::WriteAllText((Join-Path $stage 'AppxManifest.xml'), $text, (New-Object System.Text.UTF8Encoding $false))
$pri = Join-Path $stage "$Executable.pri"
if (Test-Path $pri) { Copy-Item $pri (Join-Path $stage 'resources.pri') -Force }
else { throw "No hay $Executable.pri en ${stage}: el publish de WinUI lo genera; sin él la ventana no encuentra sus recursos." }

# 5. Pack (and sign).
$msix = Join-Path $Dist "$Name-$full-x64.msix"
& (Join-Path $kit 'makeappx.exe') pack /o /d $stage /p $msix /nv | Select-Object -Last 2
if ($LASTEXITCODE -ne 0) { throw 'makeappx falló' }
Set-Content -Path $counter -Value $Revision

if ($Sign) {
    $cert = Get-ChildItem Cert:\CurrentUser\My | Where-Object { $_.Subject -eq $Subject -and $_.NotAfter -gt (Get-Date) } |
        Sort-Object NotAfter -Descending | Select-Object -First 1
    if (-not $cert) {
        $cert = New-SelfSignedCertificate -Type Custom -Subject $Subject -KeyUsage DigitalSignature `
            -FriendlyName 'nu9ve development package signing' -CertStoreLocation Cert:\CurrentUser\My `
            -NotAfter (Get-Date).AddYears(2) -TextExtension @('2.5.29.37={text}1.3.6.1.5.5.7.3.3', '2.5.29.19={text}')
        Write-Output "Certificado de desarrollo creado: $($cert.Thumbprint)"
    }
    Export-Certificate -Cert $cert -FilePath (Join-Path $Dist 'nu9ve-dev.cer') | Out-Null
    & (Join-Path $kit 'signtool.exe') sign /fd SHA256 /sha1 $cert.Thumbprint /s My $msix | Select-Object -Last 1
    if ($LASTEXITCODE -ne 0) { throw 'signtool falló' }
}
Write-Output $msix

# 6. The Setup that installs it (optional: the MSIX also installs with a double click once the certificate is trusted).
if ($SetupProject -ne '') {
    & dotnet publish $SetupProject -c Release -r win-x64 -o (Join-Path $Dist 'setup') "-p:FileVersion=$full" "-p:InformationalVersion=$full"
    if ($LASTEXITCODE -ne 0) { throw 'dotnet publish del Setup falló' }
    if ($Sign) {
        $setupExe = Get-ChildItem (Join-Path $Dist 'setup') -Filter '*Setup.exe' | Select-Object -First 1
        if ($setupExe) {
            & (Join-Path $kit 'signtool.exe') sign /fd SHA256 /sha1 $cert.Thumbprint /s My $setupExe.FullName | Select-Object -Last 1
            if ($LASTEXITCODE -ne 0) { throw 'signtool falló con el Setup' }
        }
    }
}
if ($Sign) { Write-Output 'Si Windows aún no confía en el certificado (una vez por equipo, como administrador): trust-dev-cert.ps1' }
else { Write-Output 'Sin firma: sirve para validar el manifiesto. Para instalar, vuelve a empaquetar con -Sign.' }
