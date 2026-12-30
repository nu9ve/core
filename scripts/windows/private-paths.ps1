# Lo que se baja no nombra a quien lo compiló y abre en un Windows recién instalado. Los compiladores escriben en el
# binario las rutas que vieron, y Rust pide por omisión el runtime de Visual C++, que Windows no trae. Un script de app lo
# carga con «. private-paths.ps1» y tiene tres funciones:
#   Set-PrivatePaths <raíz del repo> <nombre>   antes de compilar: en Rust y C# el repo se lee como <nombre> y el resto de
#       la carpeta de la persona, como home. Lo de Rust, y el C y C++ que compilan sus crates, lleva dentro el runtime de
#       Visual C++ (crt-static). Cambia CARGO_ENCODED_RUSTFLAGS, que reemplaza los rustflags de cualquier
#       .cargo\config.toml: los que haga falta conservar van en -Flags. Vale para el proceso que lo llama.
#   Assert-NoPersonalPaths <archivos o carpetas>   después: se detiene si alguno nombra la carpeta de la persona. release.ps1
#       lo corre sobre el paquete antes de comprimir y sobre el Setup.
#   Assert-NoMissingRuntime <carpetas>   después: se detiene si un .exe o .dll pide una DLL de Visual C++ que no está a su
#       lado ni, para una .dll, en la raíz de la carpeta. package-msix.ps1 lo corre sobre el paquete, y release.ps1, otra
#       vez sobre él y sobre el Setup.
function Set-PrivatePaths([Parameter(Mandatory = $true)][string]$Repo, [Parameter(Mandatory = $true)][string]$Name, [string[]]$Flags = @()) {
    $root = (Resolve-Path $Repo).Path.TrimEnd('\')
    # The last prefix that matches wins in Rust; the first, in C#.
    $env:CARGO_ENCODED_RUSTFLAGS = (@('-Ctarget-feature=+crt-static') + @($Flags) + "--remap-path-prefix=$env:USERPROFILE=home" + "--remap-path-prefix=$root=$Name") -join [string][char]0x1f
    $env:PathMap = "$root=$Name,$env:USERPROFILE=home"
    # SourceLink writes the folder of the checkout in the .pdb, and PathMap does not reach it.
    $env:EnableSourceLink = 'false'
}

function Assert-NoPersonalPaths([Parameter(Mandatory = $true)][string[]]$Path) {
    $latin = [System.Text.Encoding]::GetEncoding(28591)
    # As it is, with the other slash, escaped as in JSON, and each of them in UTF-16.
    $needles = @($env:USERPROFILE, $env:USERPROFILE.Replace('\', '/'), $env:USERPROFILE.Replace('\', '\\'))
    $needles += @($needles | ForEach-Object { ($_.ToCharArray() -join [string][char]0) })
    $overlap = ($needles | ForEach-Object { $_.Length } | Measure-Object -Maximum).Maximum
    $buffer = New-Object byte[] 8MB
    $found = @(foreach ($file in Get-ChildItem -LiteralPath $Path -Recurse -File) {
        $stream = [System.IO.File]::OpenRead($file.FullName)
        try {
            $kept = 0
            while (($read = $stream.Read($buffer, $kept, $buffer.Length - $kept)) -gt 0) {
                $length = $kept + $read
                $text = $latin.GetString($buffer, 0, $length)
                if (@($needles | Where-Object { $text.IndexOf($_, [StringComparison]::OrdinalIgnoreCase) -ge 0 }).Count -gt 0) { $file.FullName; break }
                $kept = [Math]::Min($overlap, $length)
                [Array]::Copy($buffer, $length - $kept, $buffer, 0, $kept)
            }
        } finally { $stream.Dispose() }
    })
    if ($found.Count -gt 0) {
        throw "Nombran la carpeta de quien los compiló ($env:USERPROFILE), y así no se reparten: $($found -join ', '). Compila después de Set-PrivatePaths."
    }
}

# The DLLs a Windows program asks for when it opens, and the ones it leaves for later: its import tables. Nothing if the
# file is not a program.
function Get-ImportedLibraries([Parameter(Mandatory = $true)][string]$File) {
    $stream = [System.IO.File]::OpenRead($File)
    $reader = New-Object System.IO.BinaryReader $stream
    try {
        if ($stream.Length -lt 0x40 -or $reader.ReadUInt16() -ne 0x5A4D) { return }
        $stream.Position = 0x3C
        $header = [long]$reader.ReadUInt32()
        if ($header + 24 -gt $stream.Length) { return }
        $stream.Position = $header
        if ($reader.ReadUInt32() -ne 0x4550) { return }
        $stream.Position = $header + 6
        $count = $reader.ReadUInt16()
        $stream.Position = $header + 20
        $optional = $reader.ReadUInt16()
        $stream.Position = $header + 24
        $directories = $header + 24 + $(if ($reader.ReadUInt16() -eq 0x20B) { 112 } else { 96 })
        $sections = @(for ($i = 0; $i -lt $count; $i++) {
            $stream.Position = $header + 24 + $optional + 40 * $i + 8
            $size = $reader.ReadUInt32(); $start = $reader.ReadUInt32(); $raw = $reader.ReadUInt32(); $at = $reader.ReadUInt32()
            [pscustomobject]@{ Start = [long]$start; End = [long]$start + [Math]::Max($size, $raw); At = [long]$at }
        })
        # Directory 1 is the import table; 13, the delayed one. Each entry has its name at its own place.
        foreach ($table in @(@(1, 20, 12), @(13, 32, 4))) {
            $stream.Position = $directories + 8 * $table[0]
            $address = [long]$reader.ReadUInt32()
            if ($address -eq 0) { continue }
            $section = $sections | Where-Object { $address -ge $_.Start -and $address -lt $_.End } | Select-Object -First 1
            if (-not $section) { throw "No pude leer qué DLL pide ${File}." }
            for ($entry = $section.At + $address - $section.Start; ; $entry += $table[1]) {
                $stream.Position = $entry + $table[2]
                $name = [long]$reader.ReadUInt32()
                if ($name -eq 0) { break }
                $owner = $sections | Where-Object { $name -ge $_.Start -and $name -lt $_.End } | Select-Object -First 1
                if (-not $owner) { throw "No pude leer qué DLL pide ${File}." }
                $stream.Position = $owner.At + $name - $owner.Start
                $text = New-Object System.Text.StringBuilder
                while (($byte = $reader.ReadByte()) -ne 0) { [void]$text.Append([char]$byte) }
                $text.ToString()
            }
        }
    } finally { $reader.Dispose() }
}

function Assert-NoMissingRuntime([Parameter(Mandatory = $true)][string[]]$Path) {
    $missing = @(foreach ($root in $Path) {
        $top = (Resolve-Path -LiteralPath $root).Path
        foreach ($file in Get-ChildItem -LiteralPath $top -Recurse -File | Where-Object { $_.Extension -in '.exe', '.dll' }) {
            # Windows brings ucrtbase and api-ms-win-crt-*; not these, nor the debug ones.
            foreach ($library in Get-ImportedLibraries $file.FullName | Where-Object { $_ -match '^(vcruntime|msvcp|msvcr|concrt|vccorlib|vcomp|vcamp|mfc|mfcm)\d+\w*\.dll$|^ucrtbased\.dll$' }) {
                $folders = @($file.DirectoryName) + $(if ($file.Extension -eq '.dll') { $top })
                if (@($folders | Where-Object { Test-Path -LiteralPath (Join-Path $_ $library) }).Count -eq 0) { "$($file.FullName) ($library)" }
            }
        }
    })
    if ($missing.Count -gt 0) {
        throw "Piden una DLL de Visual C++ que Windows no trae, y en un PC recién instalado no abren: $($missing -join ', '). Lo de Rust se compila después de Set-PrivatePaths; lo demás lleva su DLL al lado."
    }
}
