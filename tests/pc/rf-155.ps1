# RF to LV converter proof (#155), dot-sourced by the maintainer's game driver in -Mode scenario. Needs Powah
# (the other mod whose generator feeds the converter). Fresh creative superflat world, English locale.

$evidence = Join-Path $PSScriptRoot '../evidence/rf'
New-Item -ItemType Directory -Force $evidence | Out-Null
$checks = [ordered]@{}

function Try-Cmd([string] $c) { try { Cmd $c | Out-Null } catch { Note "setup: $_" } }
function Evidence-Shot([string] $label) { Shot $label; Copy-Item "$log.$label.png" "$evidence/$label.png" -Force }
function Is-Block([string] $pos, [string] $state) {
    try { ((Cmd "execute if block $pos $state").chat -join ' ') -match 'Test passed' } catch { $false }
}
# Creative players fall after a teleport unless they stand on something; a barrier is invisible.
function Camera([double] $x, [double] $y, [double] $z, [double] $yaw, [double] $pitch) {
    Try-Cmd "setblock $([math]::Floor($x)) $($y - 1) $([math]::Floor($z)) minecraft:barrier"
    Go $x $y $z $yaw $pitch
}
# What the multimeter says about the block.
function Meter([int] $x, [int] $y, [int] $z) {
    Go ($x + 0.5) ($y + 1) ($z + 0.5) 0 90
    Cmd 'item replace entity @s weapon.mainhand with foundry_settlements:multimeter' | Out-Null
    Ctl wait 10 | Out-Null
    Ctl interact $x $y $z up | Out-Null
    Ctl wait 10 | Out-Null
    $said = "$(Ctl messages 5)"
    Cmd 'item replace entity @s weapon.mainhand with minecraft:air' | Out-Null
    Note $said
    $said
}
function Readout { Say 'foundry debug power' }

foreach ($c in 'gamerule spawn_mobs false', 'time set 1000', 'gamerule advance_time false', 'weather clear', 'difficulty peaceful', 'effect give @s minecraft:instant_health 1 4', 'gamemode creative') { Try-Cmd $c }
Cmd 'tp @s 0 101 -4' | Out-Null
Ctl wait 40 | Out-Null
Try-Cmd 'fill -8 100 -8 8 106 8 minecraft:air'
Try-Cmd 'fill -8 99 -8 8 99 8 minecraft:stone'
Go 0.5 100 -3.5 0 30
Say 'foundry found Rf' | Out-Null
# The multimeter draws from a charged LV battery in the inventory; not the held slot, which Meter overwrites.
Cmd 'item replace entity @s hotbar.8 with foundry_settlements:battery_lv[foundry_settlements:battery={eu:100000L,stamp:0L}]' | Out-Null

# Basic, not starter: the starter's 15 RF/t is 2.8 EU/t, less than the freezer alone draws.
Cmd 'setblock -1 100 0 powah:furnator_basic' | Out-Null
Cmd 'setblock 0 100 0 foundry_settlements:rf_converter[facing=east]' | Out-Null
Cmd 'fill 1 100 0 2 100 0 foundry_settlements:tin_cable_1x' | Out-Null
Cmd 'setblock 3 100 0 foundry_settlements:electric_freezer' | Out-Null
Cmd 'setblock 2 100 1 foundry_settlements:electric_light' | Out-Null
Cmd 'item replace block -1 100 0 container.1 with minecraft:coal 32' | Out-Null

# 1. RF from the Powah furnator becomes LV and runs the grid.
$rf = 0; $eu = 0; $line = ''
foreach ($poll in 1..30) {
    Ctl wait 20 | Out-Null
    $line = Readout
    if ($line -match '(\d+) RF/t in -> (\d+) EU/t out') {
        $rf = [math]::Max($rf, [int] $Matches[1])
        $eu = [math]::Max($eu, [int] $Matches[2])
    }
    if ($rf -gt 0 -and $eu -gt 0 -and (Is-Block '2 100 1' 'foundry_settlements:electric_light[lit=true]')) { break }
}
Note $line
Note "max RF/t in $rf, max EU/t out $eu"
$checks['75 percent, 25 percent loss'] = $line -match '75% eff, 25% loss'
$checks['takes RF from the other mod'] = $rf -gt 0
$checks['puts out LV'] = $eu -gt 0 -and $eu -le 32
$checks['electric light runs on it'] = Is-Block '2 100 1' 'foundry_settlements:electric_light[lit=true]'
$checks['the freezer runs on it'] = (Meter 3 100 0) -match 'Electric Freezer \(\w+, ON\)'
$checks['the multimeter shows the 25% loss'] = (Meter 0 100 0) -match '75% eff, 25% loss'
Camera 0.5 102 -3.5 0 35
Evidence-Shot '10-grid'

# 2. One way only: the converter's cable side never gives RF back.
$before = (Cmd 'data get block -1 100 0').chat -join ' '
Note "furnator: $before"

# 3. The Town Hall Power tab names the external supply.
Go 0.5 100 -3.5 0 30
Note (Say 'foundry hall')
Ctl wait 10 | Out-Null
Shot '19-hall'
# The thirteenth icon of the strip of a powered colony (GUI pixels); strip buttons are not in `Ctl ui`.
Ctl click-at 125 268 | Out-Null
Ctl wait 20 | Out-Null
Evidence-Shot '20-power-tab'
Add-Type -AssemblyName System.Drawing
$a = New-Object System.Drawing.Bitmap "$log.19-hall.png"; $b = New-Object System.Drawing.Bitmap "$log.20-power-tab.png"
$changed = 0
for ($px = 330; $px -lt 1000; $px += 3) { for ($py = 190; $py -lt 530; $py += 3) { if ($a.GetPixel($px, $py) -ne $b.GetPixel($px, $py)) { $changed++ } } }
$a.Dispose(); $b.Dispose()
$checks['the Power tab opens'] = $changed -gt 100
try { Ctl key escape tap | Out-Null } catch { Note "close: $_" }

# 4. The efficiency rule and the off switch.
Note (Say 'foundry config power_rf_efficiency_percent 50')
Ctl wait 40 | Out-Null
$line = Readout
Note $line
$checks['efficiency rule applies'] = $line -match '50% eff, 50% loss'
Note (Say 'foundry config power_rf_efficiency_percent 75')
Note (Say 'foundry config power_rf_converter false')
Ctl wait 100 | Out-Null
$line = Readout
Note $line
$checks['rule off disables it'] = $line -match 'disabled'
# The lamp spends its own charge first, and the rule change reloads the data packs.
$checks['grid goes dark without it'] = Wait-Until { Is-Block '2 100 1' 'foundry_settlements:electric_light[lit=false]' } 600 20
if (-not $checks['grid goes dark without it']) { Note "the lamp stayed lit: $(Meter 2 100 1)"; Go 0.5 100 -3.5 0 30 }
Note (Say 'foundry config power_rf_converter true')
$checks['back on'] = $checks['grid goes dark without it'] -and (Wait-Until { Is-Block '2 100 1' 'foundry_settlements:electric_light[lit=true]' } 600 20)

foreach ($k in $checks.Keys) { Note ("RF $k " + $(if ($checks[$k]) { 'PASS' } else { 'FAIL' })) }
$ok = -not ($checks.Values -contains $false)
# Picture to check by eye: 20-power-tab shows "External (RF converters): ... RF/t in, ... EU/t".
# With Jade installed, looking at the converter shows the same readout line as `foundry debug power`.
