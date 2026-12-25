# The stone target (#334), dot-sourced by the maintainer's game driver: with "Mine ores: no" and "Cobblestone to
# keep: 16", two quarry miners stop once the stockpile holds that much and start again when it drops below.

$evidence = Join-Path $PSScriptRoot '../evidence/mine-keep-334'
New-Item -ItemType Directory -Force $evidence | Out-Null
$checks = [ordered]@{
    '334 the stockpile reached the target' = $false
    '334 the miners stop at the target' = $false
    '334 the miners start again below the target' = $false
}
$wall = [Diagnostics.Stopwatch]::StartNew()
function Try-Cmd([string] $c) { try { Cmd $c | Out-Null } catch { Note "setup: $_" } }
function Evidence-Shot([string] $label) { Shot $label; Copy-Item "$log.$label.png" "$evidence/$label.png" -Force }
function Close-Screen { if (((Ctl screen) -join ' ') -notmatch '\bplaying\b') { Ctl close | Out-Null; Ctl wait 10 | Out-Null } }
# After a long tick sprint this engine's client stops showing block changes until it rejoins.
function Rejoin {
    foreach ($try in 1..3) { try { Close-Screen; Ctl pause | Out-Null; break } catch { if ($try -eq 3) { throw }; Ctl wait 20 | Out-Null } }
    Ctl click-button 'Save and Quit' | Out-Null
    Ctl wait-for screen title --timeout 120 | Out-Null
    Ctl open $world | Out-Null
    Ctl wait-for screen playing --timeout 120 | Out-Null
    Ctl wait-ready | Out-Null
    Ctl wait 40 | Out-Null
}
function Stocked {
    $text = (Cmd 'foundry stock').chat -join ' | '
    if ($text -match '(?:^| \| )(\d+) cobblestone(?: \||$)') { return [int] $Matches[1] }
    0
}
# Stone left under the quarry; it only falls when somebody digs.
function Stone-Left {
    $read = Ctl blocks -24 80 -28 -9 98 -13 | ConvertFrom-Json
    $n = [int] $read.counts.'minecraft:stone'
    if (-not $n) { throw 'No stone read under the quarry' }
    $n
}
function Workplaces {
    foreach ($line in (Cmd 'foundry workplaces').chat) {
        if ($line -match '#(\d+) .*?tier (\d+) \((\d+)/(\d+) workers: ([^)]*)\)') {
            [pscustomobject] @{ id = [int] $Matches[1]; staff = [int] $Matches[3]; names = @($Matches[5] -split ', ' | Where-Object { $_ }) }
        }
    }
}
function Press([string] $button) { Say 'foundry menu zones' | Out-Null; Ctl wait 10 | Out-Null; Say "foundry debug press $button" | Out-Null; Ctl wait 10 | Out-Null }
function Target-Shot([string] $label) {
    Say 'foundry menu zones' | Out-Null
    Ctl wait 10 | Out-Null
    Ctl scroll-at 320 200 -6 | Out-Null
    Ctl wait 10 | Out-Null
    Evidence-Shot $label
    Close-Screen
}

foreach ($c in 'gamerule spawn_mobs false', 'time set 1000', 'gamerule advance_time false', 'gamerule advance_weather false', 'weather clear', 'difficulty peaceful', 'gamemode creative') { Try-Cmd $c }
foreach ($band in @(70, 78), @(79, 87), @(88, 96), @(97, 98)) { Cmd "fill -30 $($band[0]) -30 30 $($band[1]) 24 minecraft:stone" | Out-Null }
Cmd 'fill -30 99 -30 30 99 24 minecraft:grass_block' | Out-Null
foreach ($y in 100, 104) { Try-Cmd "fill -30 $y -30 30 $($y + 3) 24 minecraft:air" }
Try-Cmd 'kill @e[type=minecraft:item]'
Cmd 'tp @s 0 101 0' | Out-Null
Ctl wait 40 | Out-Null

$stores = @{
    -2 = @('ladder 64', 'ladder 64', 'ladder 64', 'torch 64', 'torch 64', 'oak_planks 64', 'oak_planks 64', 'oak_planks 64', 'oak_log 64')
    0 = @('iron_pickaxe', 'iron_pickaxe', 'iron_pickaxe', 'iron_pickaxe', 'iron_shovel', 'iron_shovel', 'bread 64', 'bread 64', 'oak_fence_gate 8', 'oak_fence 16', 'ladder 64', 'torch 64')
}
# Writes every slot of both chests: what the miners brought is gone with it.
function Fill-Stores {
    foreach ($x in $stores.Keys) {
        for ($slot = 0; $slot -lt 27; $slot++) {
            $item = if ($slot -lt $stores[$x].Count) { $stores[$x][$slot] } else { 'air' }
            Cmd "item replace block $x 100 16 container.$slot with minecraft:$item" | Out-Null
        }
    }
}
foreach ($x in $stores.Keys) { Cmd "setblock $x 100 16 minecraft:chest" | Out-Null }
Fill-Stores

Say 'foundry found KeepTest' | Out-Null
Say 'foundry learn outpost' | Out-Null
$names = @()
foreach ($i in 1..4) {
    $joined = Say 'foundry recruit'
    if ($joined -notmatch '(\w+) joined') { throw "Recruit $i failed: $joined" }
    $names += $Matches[1]
}
Say 'foundry zone stockpile -2 100 16 0 100 16' | Out-Null
foreach ($n in $names) { Say "foundry needs $n 100 100" | Out-Null }

try {
    $built = Say 'foundry build medievaloak.quarry1 -16 100 -10 0'
    if ($built -notmatch 'Order #(\d+)') { throw "No quarry order: $built" }
    Say "foundry debug complete $($Matches[1])" | Out-Null
    Ctl wait 40 | Out-Null
    foreach ($n in $names) {
        $quarry = @(Workplaces)[-1]
        if ($quarry.staff -ge 2) { break }
        if ($quarry.names -notcontains $n) { Say "foundry hire $n mine" | Out-Null }
    }
    if (@(Workplaces)[-1].staff -ne 2) { throw 'The quarry does not have two miners' }

    # The target first, so no cobblestone is dug before it holds.
    Press 'MiningOres'
    Press 'MiningKeep'
    Close-Screen
    Target-Shot '10-target-window'

    Go -16.5 116 -2 180 55
    Cmd 'gamemode spectator' | Out-Null
    Go -16.5 116 -2 180 55
    $start = Stocked
    $reached = $false
    while (-not $reached -and $wall.Elapsed.TotalMinutes -lt 4.5) {
        Try-Cmd 'tick sprint 2000'
        foreach ($i in 1..20) { Ctl wait 100 | Out-Null; if ((Stocked) -ge 16) { break } }
        Try-Cmd 'tick sprint stop'
        $reached = (Stocked) -ge 16
    }
    Note "stock of cobblestone: $start at the start, $(Stocked) after digging"
    $checks['334 the stockpile reached the target'] = $start -lt 16 -and $reached
    if (-not $reached) { throw 'The stockpile never reached 16 cobblestone' }

    Rejoin
    # Jobs already taken are finished first.
    Ctl wait 800 | Out-Null
    $before = Stone-Left
    Ctl wait 1600 | Out-Null
    $after = Stone-Left
    Note "target met ($(Stocked) in stock): stone under the quarry $before then $after after 1600 ticks"
    $checks['334 the miners stop at the target'] = $before -eq $after -and (Stocked) -ge 16
    Evidence-Shot '20-stopped'

    Fill-Stores
    $emptied = Stocked
    Ctl wait 1600 | Out-Null
    $again = Stone-Left
    Note "emptied to $emptied cobblestone: stone under the quarry $after then $again after 1600 ticks, stock now $(Stocked)"
    $checks['334 the miners start again below the target'] = $emptied -lt 16 -and $again -lt $after
    Evidence-Shot '30-digging-again'

    # Not a check: the rule as written. With ores wanted the target alone stops nobody.
    if ((Stocked) -ge 16) {
        Press 'MiningOres'
        Close-Screen
        $on = Stone-Left
        Ctl wait 1200 | Out-Null
        Note "ores wanted again with $(Stocked) in stock: stone under the quarry $on then $(Stone-Left)"
        Target-Shot '40-ores-on'
    }
} catch { Note "MINEKEEP334 group FAIL: $_" }

foreach ($check in $checks.GetEnumerator()) { Note "MINEKEEP334 $($check.Key) $(if ($check.Value) { 'PASS' } else { 'FAIL' })" }
$ok = -not ($checks.Values -contains $false)
