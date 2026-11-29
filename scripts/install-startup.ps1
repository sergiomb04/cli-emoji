param(
    [switch]$Uninstall
)

$ErrorActionPreference = "Stop"

$repoRoot = Split-Path -Parent $PSScriptRoot
$exePath = Join-Path $repoRoot "target\release\cli-emoji.exe"
$startupDir = [Environment]::GetFolderPath("Startup")
$shortcutPath = Join-Path $startupDir "cli-emoji.lnk"

if ($Uninstall) {
    if (Test-Path $shortcutPath) {
        Remove-Item $shortcutPath -Force
        Write-Host "Acceso directo eliminado: $shortcutPath"
    } else {
        Write-Host "No existe ningun acceso directo en el inicio de Windows."
    }
    exit 0
}

if (-not (Test-Path $exePath)) {
    Write-Error "No se encontro $exePath. Compila primero con: cargo build --release"
    exit 1
}

$wsh = New-Object -ComObject WScript.Shell
$lnk = $wsh.CreateShortcut($shortcutPath)
$lnk.TargetPath = $exePath
$lnk.Arguments = ""
$lnk.WorkingDirectory = $repoRoot
$lnk.Description = "cli-emoji (Rust + GPUI) - Buscador e insertador de emojis"
$lnk.Save()

Write-Host "Inicio automatico configurado correctamente:"
Write-Host "  Acceso directo: $shortcutPath"
Write-Host "  Ejecutable:     $exePath"
Write-Host "  Directorio:     $repoRoot"
