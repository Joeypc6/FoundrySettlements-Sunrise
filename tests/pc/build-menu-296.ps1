# Build menu end to end (#296, ../recipes/build-menu.md), dot-sourced by the maintainer's game driver in -Mode scenario.
# Fresh world, op player, English client. At most 10 minutes. Screenshots named `look-*` must be looked at.

$evidence = Join-Path $PSScriptRoot '../evidence/build-menu'
New-Item -ItemType Directory -Force $evidence | Out-Null
$checks = [ordered]@{}
$chest = '3 100 0'

function Try-Cmd([string] $c) { try { Cmd $c | Out-Null } catch { Note "setup: $_" } }
function Evidence-Shot([string] $label) { Shot $label; Copy-Item "$log.$label.png" "$evidence/$label.png" -Force }
function Close-Screen { Ctl close | Out-Null; Ctl wait 10 | Out-Null }
function Screen-Name { "$((Ctl ui | ConvertFrom-Json).screen)" }
function Open-Page([int] $page) { Say "foundry menu build_$page" | Out-Null; Ctl wait 20 | Out-Null }
# The first entry of the list the open page offers starts its placement.
function Pick([int] $page, [string[]] $entries) {
    foreach ($entry in $entries) {
        Open-Page $page
        $answer = Say "foundry debug pick $entry"
        Note "pick ${entry}: $answer"
        if ($answer -match 'Pressed') { Close-Screen; return $true }
        Close-Screen
    }
    $false
}
function Aim-Click([int] $x, [int] $y, [int] $z, [string] $button) {
    Ctl look-at $x $y $z | Out-Null
    Ctl wait 10 | Out-Null
    Ctl mouse $button click | Out-Null
    Ctl wait 20 | Out-Null
}
function Orders { Say 'foundry orders' }
function Order-Ids { @([regex]::Matches((Orders), '#(\d+) ') | ForEach-Object { [int] $_.Groups[1].Value }) }

foreach ($c in 'gamerule spawn_mobs false', 'gamerule advance_time false', 'time set 1000', 'weather clear', 'difficulty peaceful', 'effect give @s minecraft:instant_health 1 4', 'gamemode creative') { Try-Cmd $c }
Cmd 'tp @s 0 101 0' | Out-Null
Ctl wait 40 | Out-Null
foreach ($y in 100, 104) { Try-Cmd "fill -16 $y -16 16 $($y + 3) 16 minecraft:air" }
Try-Cmd 'fill -16 99 -16 16 99 16 minecraft:stone'
Try-Cmd 'kill @e[type=minecraft:item]'
Cmd "setblock $chest minecraft:chest" | Out-Null
$stock = 'oak_planks 64', 'oak_log 16', 'stick 32', 'white_wool 16', 'cobblestone 32', 'iron_ingot 16', 'bread 32'
for ($slot = 0; $slot -lt $stock.Count; $slot++) { Cmd "item replace block $chest container.$slot with minecraft:$($stock[$slot])" | Out-Null }

Go 0.5 100 0.5 0 30
Say 'foundry found BuildMenu' | Out-Null
$names = @()
foreach ($i in 1..2) {
    $joined = Say 'foundry recruit'
    if ($joined -notmatch '(\w+) joined') { throw "No recruit: $joined" }
    $names += $Matches[1]
}
foreach ($n in $names) { Say "foundry priority $n build 0" | Out-Null }
Say 'foundry config ghost_contribute true' | Out-Null
Ctl wait 100 | Out-Null

# 1. The B key opens the window; every page at three scales.
Ctl key b tap | Out-Null
Ctl wait 20 | Out-Null
$checks['296 the B key opens the Build window'] = (Screen-Name) -ne ''
Evidence-Shot 'look-01-window-key'
Close-Screen
foreach ($page in 0..6) {
    Open-Page $page
    Evidence-Shot "look-01-page$page"
    Close-Screen
}
Open-Page 3
foreach ($scale in 2, 3, 4) {
    Ctl options-set guiScale $scale | Out-Null
    Ctl wait 20 | Out-Null
    Note "scale ${scale}: $((Ctl ui | ConvertFrom-Json).gui_size -join 'x')"
    Evidence-Shot "look-01-scale$scale"
}
Ctl options-set guiScale 2 | Out-Null
Close-Screen

# 2. The stockpile tool: two clicks on the floor beside the chest.
Go 2.5 101 -4 0 35
$checks['296 the stockpile tool starts from the window'] = Pick 3 'zone__stockpile'
Aim-Click 2 99 1 left
Evidence-Shot 'look-02-stockpile-outline'
Aim-Click 3 99 0 left
$zones = Say 'foundry zones'
Note $zones
$checks['296 two clicks draw a stockpile'] = $zones -match 'Stockpile'
if (-not $checks['296 two clicks draw a stockpile']) { Say "foundry zone stockpile $chest $chest" | Out-Null }
Ctl mouse right click | Out-Null

# 3. A bed, rotated, placed by click.
Go -4.5 100 -2 0 35
$checks['296 a bed starts placement'] = Pick 2 'block__foundry_settlements__single_bed'
Ctl look-at -5 99 2 | Out-Null
Ctl wait 20 | Out-Null
Evidence-Shot 'look-03-bed-ghost'
Ctl key r tap | Out-Null
Ctl wait 20 | Out-Null
Evidence-Shot 'look-03-bed-ghost-rotated'
$before = @(Order-Ids)
Aim-Click -5 99 2 left
$after = @(Order-Ids)
$checks['296 the click places a bed order'] = $after.Count -gt $before.Count
Ctl mouse right click | Out-Null
Ctl wait 10 | Out-Null

# 4. A station with its work spot.
Go 0.5 100 4 0 35
$checks['296 a station starts placement'] = Pick 1 @('block__minecraft__crafting_table', 'block__foundry_settlements__butcher_table', 'block__minecraft__furnace')
Ctl look-at 0 99 8 | Out-Null
Ctl wait 20 | Out-Null
Evidence-Shot 'look-04-work-spot'
$before = @(Order-Ids)
Aim-Click 0 99 8 left
$after = @(Order-Ids)
$checks['296 the click places a station order'] = $after.Count -gt $before.Count
Ctl mouse right click | Out-Null
Ctl wait 10 | Out-Null
$open = @(Order-Ids)
Note (Orders)

# 5. By hand: one item into one ghost, survival mode.
Cmd 'clear @s' | Out-Null
Cmd 'give @s minecraft:oak_planks 16' | Out-Null
Cmd 'give @s minecraft:oak_log 4' | Out-Null
Cmd 'give @s minecraft:white_wool 8' | Out-Null
Cmd 'give @s minecraft:cobblestone 8' | Out-Null
Cmd 'gamemode survival' | Out-Null
$held = (Cmd 'data get entity @s Inventory').chat -join ' '
Go -4.5 100 0 0 45
Aim-Click -5 99 2 right
Evidence-Shot 'look-05-contribution'
$checks['296 a right click on a ghost uses one item'] = ((Cmd 'data get entity @s Inventory').chat -join ' ') -ne $held
Cmd 'gamemode creative' | Out-Null

# 7. Cancel one order from the window's list before the builders start.
Open-Page 7
Evidence-Shot 'look-07-placed'
Close-Screen
if ($open.Count) {
    $answer = Say "foundry order $($open[$open.Count - 1]) cancel"
    Note $answer
    $checks['296 an order can be cancelled'] = $answer -match 'cancelled'
    Ctl wait 20 | Out-Null
    Evidence-Shot 'look-07-ghost-gone'
}

# 6. Colonists build the rest.
foreach ($n in $names) { Say "foundry priority $n build 1" | Out-Null }
Say "foundry priority $($names[0]) haul 1" | Out-Null
foreach ($poll in 1..60) {
    if (-not @(Order-Ids).Count) { break }
    Ctl wait 40 | Out-Null
}
Note (Orders)
$checks['296 colonists finish the orders'] = @(Order-Ids).Count -eq 0
Go 0.5 104 -6 0 35
Evidence-Shot 'look-06-built'

# 8. Deconstruct the bed.
Open-Page 3
$answer = Say 'foundry debug press BuildDeconstruct'
Note $answer
Close-Screen
Go -4.5 100 0 0 45
$before = @(Order-Ids)
Aim-Click -5 100 2 left
$checks['296 deconstruct orders the bed down'] = @(Order-Ids).Count -gt $before.Count
Evidence-Shot 'look-08-deconstruct'
Ctl key esc tap | Out-Null
Close-Screen

# 9. The guide pages.
Say 'foundry guide building' | Out-Null
Ctl wait 20 | Out-Null
Evidence-Shot 'look-09-guide-building'
Close-Screen
Say 'foundry guide build_orders' | Out-Null
Ctl wait 20 | Out-Null
Evidence-Shot 'look-09-guide-managing'
Close-Screen

foreach ($k in $checks.Keys) { Note ("BUILDMENU $k " + $(if ($checks[$k]) { 'PASS' } else { 'FAIL' })) }
$ok = -not ($checks.Values -contains $false)
