# Why the lamp stayed dark in one run of tutorial-667.ps1 (#667). The server's teleport in Go reached the client
# after the aim and turned the view back to 45 degrees: the solar panel's click landed one block short, diagonal
# to the cable. Row z=0 forces that order; row z=8 places the same panel with tutorial-667.ps1's Stand-Aim.
$ns = 'foundry_settlements'
function Screen-Name { "$((Ctl screen | ConvertFrom-Json).screen)" }
function Close-Screen { if ((Screen-Name) -ne 'playing') { Ctl close | Out-Null; Ctl wait 10 | Out-Null } }
function Window([string] $command) { Close-Screen; Say $command | Out-Null; Ctl wait 15 | Out-Null }
function Click([string] $button) { Ctl mouse $button click | Out-Null; Ctl wait 15 | Out-Null }
function Aim-Top([int] $x, [int] $y, [int] $z) { Ctl look-at block $x $y $z up | Out-Null; Ctl wait 15 | Out-Null }
function Chat-Lines { @((Ctl messages 100 | ConvertFrom-Json).chat) }
function Crosshair { (Ctl looking-at | ConvertFrom-Json).block.pos -join ' ' }
# The same two functions as tutorial-667.ps1 has, taken from it so that they cannot drift apart.
$script = Get-Content (Join-Path $PSScriptRoot 'tutorial-667.ps1') -Raw -Encoding UTF8
if ($script -notmatch '(?ms)^function Stand-Aim\(.*?^\}') { throw 'tutorial-667.ps1 has no Stand-Aim' }
Invoke-Expression $Matches[0]

Flat-Site
Go 0.5 100 -4.5 0 30
Say 'foundry found Probe' | Out-Null
foreach ($z in 0, 8) {
    $late = $z -eq 0
    Window 'foundry menu build_1'
    Say "foundry debug pick block__$ns`__solar_panel_ulv" | Out-Null
    Ctl wait 10 | Out-Null
    Close-Screen
    if ($late) {
        Go -13.5 100 ($z - 2.5) 0 45
        Aim-Top -14 99 $z
        Note "row z=$z aimed: crosshair on $(Crosshair)"
        Cmd "tp @s -13.5 100 $($z - 2.5) 0 45" | Out-Null
        Ctl wait 15 | Out-Null
    } else { Stand-Aim -13.5 100 ($z - 2.5) 45 -14 $z }
    Note "row z=$z at the click: crosshair on $(Crosshair)"
    Click left
    Click right
    try { Say 'foundry debug complete' | Out-Null } catch { Note "complete: $_" }
    Ctl wait 10 | Out-Null
    Cmd "give @s $ns`:electric_light 1" | Out-Null
    Cmd "give @s $ns`:copper_cable_1x 8" | Out-Null
    Go -10.5 100 ($z - 2.5) 0 40
    Ctl wait 10 | Out-Null
    Ctl place -11 100 $z --item "$ns`:electric_light" | Out-Null
    Ctl wait 45 | Out-Null
    Ctl place -13 100 $z --item "$ns`:copper_cable_1x" | Out-Null
    Ctl place -12 100 $z --item "$ns`:copper_cable_1x" | Out-Null
    Ctl wait 100 | Out-Null
    $panel = @(($z - 1), $z | Where-Object { (Block -14 100 $_).block -eq "$ns`:solar_panel_ulv" })
    $lamp = (Block -11 100 $z).state
    Note "row z=${z}: panel at z=$($panel -join ','), lamp $lamp"
    Shot "row$z"
    if ($late) { Check "a late teleport puts the panel one block short and leaves the lamp dark" ($panel -join ',' -eq "$($z - 1)" -and $lamp -notmatch 'lit=true') }
    else { Check "Stand-Aim puts the panel in the cable's row and the lamp lights" ($panel -join ',' -eq "$z" -and $lamp -match 'lit=true') }
    Cmd 'clear @s' | Out-Null
}
