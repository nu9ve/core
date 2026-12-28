# Lo que se baja no nombra a quien lo compiló. Los compiladores escriben en el binario las rutas que vieron; un script de
# app lo carga con «. private-paths.ps1» y tiene dos funciones:
#   Set-PrivatePaths <raíz del repo> <nombre>   antes de compilar: en Rust y C# el repo se lee como <nombre> y el resto de
#       la carpeta de la persona, como home. Cambia CARGO_ENCODED_RUSTFLAGS, que reemplaza los rustflags de cualquier
#       .cargo\config.toml: los que haga falta conservar van en -Flags. Vale para el proceso que lo llama.
#   Assert-NoPersonalPaths <archivos o carpetas>   después: se detiene si alguno nombra la carpeta de la persona. release.ps1
#       lo corre sobre el paquete antes de comprimir y sobre el Setup.
function Set-PrivatePaths([Parameter(Mandatory = $true)][string]$Repo, [Parameter(Mandatory = $true)][string]$Name, [string[]]$Flags = @()) {
    $root = (Resolve-Path $Repo).Path.TrimEnd('\')
    # The last prefix that matches wins in Rust; the first, in C#.
    $env:CARGO_ENCODED_RUSTFLAGS = (@($Flags) + "--remap-path-prefix=$env:USERPROFILE=home" + "--remap-path-prefix=$root=$Name") -join [string][char]0x1f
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
