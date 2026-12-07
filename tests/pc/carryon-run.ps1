# Runs the Carry On proof: cases a-f with Carry On, then case g (Foundry without it).
# The harness is the maintainer's game driver; it is not part of this repository.
param(
    [Parameter(Mandatory)] [int] $Round,
    [Parameter(Mandatory)] [string] $Harness,
    [Parameter(Mandatory)] [string] $Staging,
    [Parameter(Mandatory)] [string] $CarryOn
)

$ErrorActionPreference = 'Stop'
$smod = Join-Path $PSScriptRoot '../../target/sunrise-mod/foundry_settlements.smod'
foreach ($dir in 'next', 'carryon') {
    New-Item -ItemType Directory -Force "$Staging/$dir" | Out-Null
    Copy-Item $smod "$Staging/$dir/foundry_settlements.smod" -Force
    git -C $PSScriptRoot rev-parse HEAD | Set-Content "$Staging/$dir/SHA.txt"
}

& $Harness -Mode stage -Base main -ExtraSmods $CarryOn
& $Harness -Mode scenario -Base main -ExtraSmods $CarryOn -Scenario (Join-Path $PSScriptRoot 'carryon.ps1') -Round $Round
$withCarryOn = $LASTEXITCODE
& $Harness -Mode smoke -Base main -Stage carryon -Round $Round
$without = $LASTEXITCODE
Write-Host "with Carry On exit $withCarryOn; without Carry On exit $without"
exit [int]($withCarryOn -or $without)
