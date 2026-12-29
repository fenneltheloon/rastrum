# The Rastrum installer for Windows: installs `rastrum`, the Typst package and
# the fonts you choose, and sets up your editors. It asks before changing
# anything, and first of all whether to download the latest release, where
# everything is finished, this installer included, or to compile this checkout.
#
#   .\install.ps1                interactive
#   .\install.ps1 --yes          no questions: rastrum, Typst package, every editor found
#   .\install.ps1 --compile      compile this checkout, without asking (needs Rust)
#   .\install.ps1 --help         every option
$ErrorActionPreference = 'Stop'
# Windows PowerShell draws its progress bar so often that downloads crawl.
$ProgressPreference = 'SilentlyContinue'
Set-Location $PSScriptRoot
$env:RASTRUM_REPO = $PSScriptRoot
$releases = if ($env:RASTRUM_RELEASES) { $env:RASTRUM_RELEASES } else { 'https://github.com/fenneltheloon/rastrum/releases' }

function Test-Cargo {
    if (Get-Command cargo -ErrorAction SilentlyContinue) { return $true }
    Write-Host "Compiling Rastrum needs Rust's cargo, which was not found."
    Write-Host "Install Rust from https://rustup.rs, open a new terminal, and run .\install.ps1 --compile again."
    return $false
}

# Puts the latest release's installer in $work and returns its path.
function Get-Installer($work) {
    [Net.ServicePointManager]::SecurityProtocol = [Net.ServicePointManager]::SecurityProtocol -bor [Net.SecurityProtocolType]::Tls12
    # The names of scripts/system-name.sh. The registry has the computer's own
    # processor: $env:PROCESSOR_ARCHITECTURE says AMD64 in a PowerShell that
    # ARM emulates.
    $processor = (Get-ItemProperty 'HKLM:\SYSTEM\CurrentControlSet\Control\Session Manager\Environment').PROCESSOR_ARCHITECTURE
    $system = switch ($processor) {
        'AMD64' { 'windows-x64' }
        'ARM64' { 'windows-arm64' }
        default { throw "Releases have no finished programs for this processor ($processor)." }
    }
    $sums = Join-Path $work 'sums'
    Invoke-WebRequest -UseBasicParsing "$releases/latest/download/SHA256SUMS.txt" -OutFile $sums
    $pattern = "^([0-9a-f]{64}) [ *](rastrum-install-([0-9][0-9A-Za-z.+-]*)-$system)\.zip$"
    $line = Get-Content $sums | Where-Object { $_ -match $pattern } | Select-Object -First 1
    if (-not $line) { throw 'The latest release has no finished installer for this system.' }
    $null = $line -match $pattern
    $hash, $folder, $version = $Matches[1], $Matches[2], $Matches[3]
    $zip = Join-Path $work "$folder.zip"
    Invoke-WebRequest -UseBasicParsing "$releases/download/v$version/$folder.zip" -OutFile $zip
    if ((Get-FileHash $zip -Algorithm SHA256).Hash -ne $hash) {
        throw "The download of $folder.zip is damaged (its checksum is wrong): try again."
    }
    Expand-Archive $zip -DestinationPath $work
    return Join-Path (Join-Path $work $folder) 'rastrum-install.exe'
}

$options = $args
# Only the interactive installer asks: these options run without it.
$ask = -not ([Console]::IsInputRedirected -or [Console]::IsOutputRedirected -or
    ($options -match '^(--compile|-y|--yes|--dry-run|--list-.*|-h|--help|-V|--version)$'))
if ($ask) {
    Write-Host 'How do you want to install Rastrum?'
    Write-Host '  1) Download the latest release (nothing to compile)'
    if (Get-Command cargo -ErrorAction SilentlyContinue) {
        Write-Host '  2) Compile this checkout (takes a few minutes the first time)'
    } else {
        Write-Host '  2) Compile this checkout (needs Rust, which was not found: https://rustup.rs)'
    }
    do { $answer = (Read-Host 'Choose 1 or 2 [1]').Trim() } until ($answer -in '', '1', '2')
    if ($answer -eq '2') { $options = @('--compile') + $options }
}
if ($options -notcontains '--compile') {
    $work = Join-Path ([IO.Path]::GetTempPath()) "rastrum-install-$([Guid]::NewGuid())"
    $null = New-Item -ItemType Directory $work
    try {
        Write-Host 'Downloading the installer...'
        $installer = $null
        try { $installer = Get-Installer $work } catch { Write-Host "$_" }
        if ($installer) {
            & $installer @options
            exit $LASTEXITCODE
        }
    } finally {
        Remove-Item -Recurse -Force $work -ErrorAction SilentlyContinue
    }
    Write-Host ''
    if (-not $ask) {
        Write-Host 'To compile Rastrum from this checkout instead, add --compile (needs Rust).'
        exit 1
    }
    $answer = Read-Host 'Compile Rastrum from this checkout instead? It needs Rust and takes a few minutes. [y/N]'
    if ($answer -notmatch '^[yY]') { exit 1 }
    $options = @('--compile') + $options
}
if (-not (Test-Cargo)) { exit 1 }
Write-Host 'Building the installer...'
cargo run --quiet --locked -p rastrum-install -- @options
exit $LASTEXITCODE
