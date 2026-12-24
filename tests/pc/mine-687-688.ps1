# Mine building and quarry (#686, #687, #688), dot-sourced by the maintainer's game driver in -Mode scenario:
# from the colonists' question to a mine with two open levels, and the small quarry with two miners.

$evidence = Join-Path $PSScriptRoot '../evidence/mine-687-688'
New-Item -ItemType Directory -Force $evidence | Out-Null
$checks = [ordered]@{}
$wall = [Diagnostics.Stopwatch]::StartNew()

function Try-Cmd([string] $c) { try { Cmd $c | Out-Null } catch { Note "setup: $_" } }
function Evidence-Shot([string] $label) { Shot $label; Copy-Item "$log.$label.png" "$evidence/$label.png" -Force }
function Blocks-Of($from, $to, [string] $id) {
    $read = Ctl blocks $from[0] $from[1] $from[2] $to[0] $to[1] $to[2] | ConvertFrom-Json
    , @($read.blocks | Where-Object { $_[3] -match "^minecraft:$id(\[|$)" })
}
# Runs the game fast until `done` holds or the wall clock reaches `minutes`.
function Sprint-Until([scriptblock] $done, [double] $minutes) {
    Try-Cmd 'tick sprint 72000'
    $held = $false
    while (-not $held -and $wall.Elapsed.TotalMinutes -lt $minutes) {
        Ctl wait 100 | Out-Null
        $held = & $done
    }
    Try-Cmd 'tick sprint stop'
    $held
}
function Mine-Torch-Levels { @((Blocks-Of @(0, 82, -24) @(24, 97, 6) 'wall_torch') + (Blocks-Of @(0, 82, -24) @(24, 97, 6) 'torch') | ForEach-Object { $_[1] } | Sort-Object -Unique) }

foreach ($c in 'gamerule spawn_mobs false', 'time set 1000', 'gamerule advance_time false', 'gamerule advance_weather false', 'weather clear', 'difficulty peaceful', 'effect give @s minecraft:instant_health 1 4', 'gamemode creative') { Try-Cmd $c }
Cmd 'tp @s 0 101 0' | Out-Null
Ctl wait 40 | Out-Null
foreach ($band in @(70, 80), @(81, 89), @(90, 98)) { Cmd "fill -24 $($band[0]) -24 24 $($band[1]) 24 minecraft:stone" | Out-Null }
Cmd 'fill -24 99 -24 24 99 24 minecraft:grass_block' | Out-Null
foreach ($y in 100, 104) { Try-Cmd "fill -24 $y -24 24 $($y + 3) 24 minecraft:air" }
# A sheet of coal ore at each of the first two tunnel levels.
foreach ($y in 95, 89) { Try-Cmd "fill 0 $y -24 24 $y 4 minecraft:coal_ore" }

$stores = @(
    @(-2, 16, @('ladder 64', 'ladder 64', 'ladder 64', 'torch 64', 'torch 64', 'oak_planks 64', 'oak_planks 64', 'oak_planks 64', 'oak_planks 64', 'oak_planks 64', 'oak_planks 64', 'oak_log 64', 'cobblestone 64')),
    @(0, 16, @('iron_pickaxe', 'iron_pickaxe', 'iron_pickaxe', 'iron_pickaxe', 'iron_pickaxe', 'iron_pickaxe', 'iron_shovel', 'iron_shovel', 'iron_shovel', 'iron_shovel', 'bread 64', 'bread 64', 'oak_fence_gate 8', 'oak_fence 16', 'ladder 64', 'torch 64'))
)
foreach ($store in $stores) {
    Cmd "setblock $($store[0]) 100 $($store[1]) minecraft:chest" | Out-Null
    for ($slot = 0; $slot -lt $store[2].Count; $slot++) { Cmd "item replace block $($store[0]) 100 $($store[1]) container.$slot with minecraft:$($store[2][$slot])" | Out-Null }
}

Say 'foundry found MineTest' | Out-Null
Say 'foundry learn outpost' | Out-Null
$names = @()
foreach ($i in 1..4) {
    $joined = Say 'foundry recruit'
    if ($joined -notmatch '(\w+) joined') { throw "Recruit $i failed: $joined" }
    $names += $Matches[1]
}
Say 'foundry zone stockpile -2 100 16 0 100 16' | Out-Null
foreach ($n in $names) { Say "foundry needs $n 100 100" | Out-Null }

# #686: the question, Pick a place, and a finished mine with a worker.
Say 'foundry request fire foundry_settlements:mine' | Out-Null
Note (Say 'foundry debug answer foundry_settlements:mine spot')
Ctl wait 20 | Out-Null
Evidence-Shot '10-site-choice'
$checks['686 the site choice opened'] = ((Ctl screen) -join ' ') -notmatch '\bplaying\b'
Ctl close | Out-Null
Note (Say 'foundry build medievaloak.mine1 12 100 -6 0')
Say 'foundry debug complete' | Out-Null
Ctl wait 40 | Out-Null
$rows = (Cmd 'foundry workplaces').chat -join "`n"
Note $rows
$checks['686 the finished mine has a worker'] = $rows -match '#(\d+) .*tier 1 \(1/'
if (-not $checks['686 the finished mine has a worker']) { throw 'No miner at the mine' }
$mine = [int] ([regex]::Match($rows, '#(\d+) ').Groups[1].Value)

# #688: the small quarry with two miners. A hire takes the first mine-work hut with room, so the mine is filled first.
$roster = (Cmd 'foundry roster').chat
$free = @($names | Where-Object { $n = $_; -not ($roster -match "^$n \(lv \d+, Miner") })
Say "foundry hire $($free[0]) mine" | Out-Null
Note (Say 'foundry build medievaloak.quarry1 -16 100 -10 0')
Say 'foundry debug complete' | Out-Null
Ctl wait 40 | Out-Null
$roster = (Cmd 'foundry roster').chat
$free = @($names | Where-Object { $n = $_; -not ($roster -match "^$n \(lv \d+, Miner") })
if ($free.Count) { Say "foundry hire $($free[0]) mine" | Out-Null }
$rows = (Cmd 'foundry workplaces').chat -join "`n"
Note $rows
$checks['688 two miners at the quarry'] = [regex]::Matches($rows, '\(2/').Count -ge 2
Cmd 'gamemode spectator' | Out-Null
Go 0.5 116 8.5 180 70

$checks['687 the shaft goes down under ladders'] = Sprint-Until { (Blocks-Of @(0, 82, -24) @(24, 98, 6) 'ladder').Count -ge 6 } 3
$checks['687 level 1 tunnels are lit'] = Sprint-Until { @(Mine-Torch-Levels).Count -ge 1 } 5
Evidence-Shot '20-level-1'
Try-Cmd "foundry upgrade $mine"
Try-Cmd 'foundry debug complete'
$checks['687 two open levels'] = Sprint-Until { @(Mine-Torch-Levels).Count -ge 2 } 8
Evidence-Shot '30-level-2'
$chests = @((Cmd 'data get block -2 100 16').chat + (Cmd 'data get block 0 100 16').chat) -join ' '
$checks['687 ore reached the stock'] = $chests -match 'minecraft:coal"'
$pit = (Blocks-Of @(-24, 72, -24) @(-2, 98, 24) 'ladder')
Note "quarry ladder cells: $($pit.Count)"
$checks['688 the quarry goes down under a ladder'] = $pit.Count -ge 2
foreach ($n in $names) {
    $at = (Cmd "data get entity @e[type=foundry_settlements:colonist,name=$n,limit=1] Pos").chat -join ' '
    Note "$n $at"
}
Go -10.5 108 8.5 180 50
Evidence-Shot '40-quarry'
Say 'foundry roster' | Out-Null
Say 'foundry guide mine_building' | Out-Null
Evidence-Shot '50-guide'
Note 'Judge by eye: the choice lists Mine and three quarries; gates shut in 40-quarry and no miner stuck in the pit; the guide lines.'

$ok = $true
foreach ($check in $checks.GetEnumerator()) {
    Note "MINE687688 $($check.Key) $(if ($check.Value) { 'PASS' } else { 'FAIL' })"
    if (-not $check.Value) { $ok = $false }
}
