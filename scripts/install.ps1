$ErrorActionPreference = "Stop"

$FcbykHome = if ($env:FCBYK_HOME) { $env:FCBYK_HOME.Trim() } else { "" }
if (-not $FcbykHome) {
    $FcbykHome = Join-Path $env:USERPROFILE ".fcbyk"
} elseif ($FcbykHome -eq "~") {
    $FcbykHome = $env:USERPROFILE
} elseif ($FcbykHome.StartsWith("~/") -or $FcbykHome.StartsWith("~\")) {
    $FcbykHome = Join-Path $env:USERPROFILE $FcbykHome.Substring(2)
}
if (-not [System.IO.Path]::IsPathRooted($FcbykHome)) {
    [Console]::Error.WriteLine("FCBYK_HOME must be an absolute path: $FcbykHome")
    exit 1
}
if (Test-Path -LiteralPath $FcbykHome -PathType Leaf) {
    [Console]::Error.WriteLine("FCBYK_HOME is not a directory: $FcbykHome")
    exit 1
}

$InstallDir = Join-Path $FcbykHome "bin"
$Url = "https://github.com/fcbyk/byk/releases/latest/download/byk-windows-x64.zip"
$TempDir = Join-Path $env:TEMP "byk-install"

Write-Host "Installing byk..."
Write-Host "Downloading from $Url..."

Remove-Item -Recurse -Force $TempDir -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force $TempDir | Out-Null
Invoke-WebRequest -Uri $Url -OutFile "$TempDir\byk.zip"

Write-Host "Extracting..."
Expand-Archive -Path "$TempDir\byk.zip" -DestinationPath $TempDir -Force

Write-Host "Installing to $InstallDir\byk.exe..."
New-Item -ItemType Directory -Force $InstallDir | Out-Null
Copy-Item -Path "$TempDir\byk.exe" -Destination "$InstallDir\byk.exe" -Force

# Add to user PATH if not already present
$UserPath = [Environment]::GetEnvironmentVariable("Path", "User")
if ($null -eq $UserPath) { $UserPath = "" }
$entries = @($UserPath -split ';' | Where-Object { $_ -ne "" })
if ($entries -notcontains $InstallDir) {
    $newPath = if ($UserPath) { "$UserPath;$InstallDir" } else { $InstallDir }
    [Environment]::SetEnvironmentVariable("Path", $newPath, "User")
    Write-Host "Added $InstallDir to user PATH"
}

Write-Host ""
Write-Host "byk installed successfully!"
Write-Host "Restart your terminal, then run: byk --version"

Remove-Item -Recurse -Force $TempDir -ErrorAction SilentlyContinue
