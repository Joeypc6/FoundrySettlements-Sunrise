# Zone overlay (#330), butcher table (#331), corpse loot (#348) and research search and queue (#568), dot-sourced by the
# maintainer's game driver in -Mode scenario. Fresh flat-enough world, op player, window of at least 854x480. At most 10
# minutes. PASS/FAIL lines cover what commands can read; the screenshots named `look-*` must be looked at.

$evidence = Join-Path $PSScriptRoot '../evidence/windows-330'
New-Item -ItemType Directory -Force $evidence | Out-Null
$checks = [ordered]@{}

function Try-Cmd([string] $c) { try { Cmd $c | Out-Null } catch { Note "setup: $_" } }
function Evidence-Shot([string] $label) { Shot $label; Copy-Item "$log.$label.png" "$evidence/$label.png" -Force }
function Press([string] $button) { $answer = Say "foundry debug press $button"; Note "press ${button}: $answer"; $answer -match 'Pressed' }
function Close-Screen { Ctl close | Out-Null; Ctl wait 10 | Out-Null }
function Inventory-Data { (Cmd 'data get entity @s Inventory').chat -join ' ' }
function Chest-Data { (Cmd 'data get block -6 100 -6').chat -join ' ' }
function Scale-Shots([string] $label) {
    foreach ($scale in 2, 3, 4) {
        Ctl options-set guiScale $scale | Out-Null
        Ctl wait 20 | Out-Null
        Note "$label scale ${scale}: $((Ctl ui | ConvertFrom-Json).gui_size -join 'x')"
        Evidence-Shot "look-$label-scale$scale"
    }
    Ctl options-set guiScale 2 | Out-Null
    Ctl wait 10 | Out-Null
}

foreach ($c in 'gamerule spawn_mobs false', 'gamerule advance_time false', 'time set 1000', 'weather clear', 'difficulty peaceful', 'effect give @s minecraft:instant_health 1 4', 'gamemode creative') { Try-Cmd $c }
Cmd 'tp @s 0 101 0' | Out-Null
Ctl wait 40 | Out-Null
foreach ($y in 100, 104, 108) { Try-Cmd "fill -20 $y -20 20 $($y + 3) 20 minecraft:air" }
Try-Cmd 'fill -20 99 -20 20 99 20 minecraft:stone'
Try-Cmd 'kill @e[type=minecraft:item]'
Cmd 'setblock -6 100 -6 minecraft:chest' | Out-Null
Cmd 'item replace block -6 100 -6 container.0 with minecraft:bread 32' | Out-Null
Cmd 'setblock 0 100 4 foundry_settlements:butcher_table' | Out-Null
Cmd 'setblock 12 100 12 foundry_settlements:butcher_table' | Out-Null

Go 0.5 100 0.5 0 0
Say 'foundry found WinTest' | Out-Null
Say 'foundry learn outpost' | Out-Null
$names = @()
foreach ($i in 1..3) {
    $joined = Say 'foundry recruit'
    if ($joined -notmatch '(\w+) joined') { throw "No recruit: $joined" }
    $names += $Matches[1]
}
Say 'foundry zone stockpile -6 100 -6 -4 100 -4' | Out-Null
Say 'foundry zone farm 4 99 -6 8 99 -4' | Out-Null
Say 'foundry zone pasture -10 100 4 -6 100 8' | Out-Null
$zones = Say 'foundry zones'
Note $zones
$farm = if ($zones -match '#(\d+) Farm') { $Matches[1] } else { '' }
# The camp must have scanned the claim before it knows the tables.
Ctl wait 300 | Out-Null

# #330: rename by command, then the overlay with the tool open, the Build window open and the Build key held.
$answer = Say "foundry debug rename $farm Barley"
Note $answer
$checks['330 a zone can be renamed'] = $answer -match 'renamed'
Say 'foundry menu zones' | Out-Null
Ctl wait 20 | Out-Null
Evidence-Shot 'look-330-zone-list-shows-Barley'
Close-Screen
Cmd 'setblock 0 107 -14 minecraft:glass' | Out-Null
Go 0.5 108 -13.5 0 35
Ctl wait 40 | Out-Null
Evidence-Shot 'look-330-overlay-off'
Say 'foundry menu build_3' | Out-Null
Ctl wait 20 | Out-Null
Evidence-Shot 'look-330-build-window-storage'
$checks['330 rename tool starts from the Build window'] = Press 'ZoneRename'
Close-Screen
Ctl wait 20 | Out-Null
Evidence-Shot 'look-330-overlay-layers-and-names'
# Selecting a zone by clicking it: aim at the stockpile floor and left-click.
Go -4.5 101 -8 0 30
Ctl wait 20 | Out-Null
Ctl look-at -5 99 -5 | Out-Null
Ctl mouse left click | Out-Null
Ctl wait 20 | Out-Null
$ui = Ctl ui | ConvertFrom-Json
Note "screen after the zone click: $($ui.screen)"
$checks['330 clicking a shown zone opens its name field'] = "$($ui.screen)" -match 'mod'
Evidence-Shot 'look-330-rename-field'
if ($checks['330 clicking a shown zone opens its name field']) {
    Ctl type Stores | Out-Null
    Ctl key enter tap | Out-Null
    Ctl wait 20 | Out-Null
}
Close-Screen
Ctl mouse right click | Out-Null
Ctl wait 10 | Out-Null
Go 0.5 108 -13.5 0 35
Ctl key b down | Out-Null
Ctl wait 20 | Out-Null
Close-Screen
Evidence-Shot 'look-330-overlay-build-key'
Ctl key b up | Out-Null
Close-Screen

# #331: right-click opens the window, the server takes its clicks, and it fits at every scale.
Go 0.5 100 1.5 0 30
Try-Cmd 'clear @s'
foreach ($n in $names) { Say "foundry priority $n cook 0" | Out-Null }
Ctl interact 0 100 4 | Out-Null
Ctl wait 20 | Out-Null
Evidence-Shot 'look-331-idle-hint'
$checks['331 right-click opens the table window and it takes a bill click'] = Press 'ButcherBill'
Press 'ButcherBill' | Out-Null
$checks['331 a stock bill can be changed'] = Press 'ButcherStockBill'
Close-Screen

Say 'foundry config animal_death_down_percent 0' | Out-Null
Say 'foundry config animal_low_health_down_percent 0' | Out-Null
Cmd 'summon minecraft:cow 2 100 4 {NoAI:1b}' | Out-Null
Cmd 'summon minecraft:cow 12 100 10 {NoAI:1b}' | Out-Null
Ctl wait 20 | Out-Null
Try-Cmd 'damage @e[type=minecraft:cow,limit=1,x=2,y=100,z=4,sort=nearest] 100 minecraft:mob_attack'
Try-Cmd 'damage @e[type=minecraft:cow,limit=1,x=12,y=100,z=10,sort=nearest] 100 minecraft:mob_attack'
Ctl wait 300 | Out-Null
Ctl interact 0 100 4 | Out-Null
Ctl wait 20 | Out-Null
Scale-Shots '331-near-table-one-corpse'
Close-Screen
Go 12.5 100 9.5 0 30
Ctl interact 12 100 12 | Out-Null
Ctl wait 20 | Out-Null
Evidence-Shot 'look-331-second-table-own-corpse'
Close-Screen
Say "foundry priority $($names[0]) cook 1" | Out-Null
foreach ($poll in 1..60) {
    if ((Chest-Data).Contains('"minecraft:beef"')) { break }
    Ctl wait 40 | Out-Null
}
$checks['331 colonists butcher and store the meat'] = (Chest-Data).Contains('"minecraft:beef"')

# #348: a dead colonist's body lists its things; Take all moves them once.
$victim = $names[2]
Cmd "item replace entity @e[type=foundry_settlements:colonist,name=$victim,limit=1] weapon.mainhand with minecraft:iron_sword" | Out-Null
Cmd "tp @e[type=foundry_settlements:colonist,name=$victim,limit=1] 4 100 4" | Out-Null
Cmd "kill @e[type=foundry_settlements:colonist,name=$victim,limit=1]" | Out-Null
Ctl wait 100 | Out-Null
$listed = Say 'foundry corpses'
Note $listed
if ($listed -notmatch "$victim \([^)]*\) at (-?\d+) (-?\d+) (-?\d+)") { throw "No body for ${victim}: $listed" }
$body = @([int] $Matches[1], [int] $Matches[2], [int] $Matches[3])
Try-Cmd 'clear @s'
Go ($body[0] + 0.5) $body[1] ($body[2] - 1.5) 0 45
Ctl interact $body[0] $body[1] $body[2] | Out-Null
Ctl wait 20 | Out-Null
Scale-Shots '348-loot'
$checks['348 the loot window takes all'] = Press 'CorpseTakeAll'
Ctl wait 20 | Out-Null
$checks['348 the sword moved to the player'] = (Inventory-Data).Contains('"minecraft:iron_sword"')
Evidence-Shot 'look-348-after-take-all'
Press 'CorpseTakeAll' | Out-Null
Ctl wait 20 | Out-Null
$held = Inventory-Data
Note $held
$checks['348 it moved once'] = ([regex]::Matches($held, '"minecraft:iron_sword"')).Count -eq 1
Close-Screen

# #568: search, queue strip and the window at every scale.
Go 0.5 100 0.5 0 0
Say 'foundry menu research' | Out-Null
Ctl wait 20 | Out-Null
Scale-Shots '568-research'
Close-Screen
Note (Say 'foundry debug queue metallurgy')
Ctl wait 100 | Out-Null
$status = Say 'foundry research'
Note $status
$checks['568 queuing a topic queues the one it needs first'] = $status -match '(?s)In the queue: Masonry.*In the queue: Metallurgy'
Say 'foundry menu research' | Out-Null
Ctl wait 20 | Out-Null
Scale-Shots '568-queue-strip'
Ctl type mason | Out-Null
Ctl wait 20 | Out-Null
Evidence-Shot 'look-568-search-fades-others'
Ctl key enter tap | Out-Null
Ctl wait 20 | Out-Null
Evidence-Shot 'look-568-search-enter-jumps'
Close-Screen

foreach ($k in $checks.Keys) { Note ("WINDOWS $k " + $(if ($checks[$k]) { 'PASS' } else { 'FAIL' })) }
$ok = -not ($checks.Values -contains $false)
