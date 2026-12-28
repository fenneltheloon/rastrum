# The Rastrum installer for Windows: builds and installs `rastrum`, installs
# the Typst package and the fonts you choose, and sets up your editors. It asks before changing anything.
#
#   .\install.ps1                interactive
#   .\install.ps1 --yes          no questions: build, Typst package, every editor found
#   .\install.ps1 --help         every option
$ErrorActionPreference = 'Stop'
Set-Location $PSScriptRoot
if (-not (Get-Command cargo -ErrorAction SilentlyContinue)) {
    Write-Host "Rastrum is built with Rust's cargo, which was not found."
    Write-Host "Install Rust from https://rustup.rs, open a new terminal, and run .\install.ps1 again."
    exit 1
}
Write-Host "Building the installer..."
cargo run --quiet --locked -p rastrum-install -- @args
exit $LASTEXITCODE
