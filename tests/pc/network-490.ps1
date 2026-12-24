# Network hub and terminals (#488, #490), tests/recipes/network-490.md "Hub and terminals", dot-sourced by the
# maintainer's game driver in -Mode scenario on a flat world. Run once with AE2 and once without.

$evidence = Join-Path $PSScriptRoot '../evidence/network-490'
New-Item -ItemType Directory -Force $evidence | Out-Null
$checks = [ordered]@{}
$terminal = 'foundry_settlements:building_terminal'
$cable = 'foundry_settlements:infrastructure_cable'

function Try-Cmd([string] $c) { try { Cmd $c | Out-Null } catch { Note "setup: $_" } }
function Evidence-Shot([string] $label) { Shot $label; Copy-Item "$log.$label.png" "$evidence/$label.png" -Force }
function Wait-Until([scriptblock] $done, [int] $limit) {
    foreach ($poll in 1..$limit) {
        if (& $done) { return $true }
        Ctl wait 20 | Out-Null
    }
    $false
}
function Terminal-In([int] $x, [int] $z) {
    $read = Ctl blocks ($x - 12) 99 ($z - 12) ($x + 12) 108 ($z + 12) | ConvertFrom-Json
    $found = @($read.blocks | Where-Object { $_[3] -match "^$terminal(\[|$)" })
    if ($found.Count) { , @([int] $found[0][0], [int] $found[0][1], [int] $found[0][2]) } else { $null }
}
# Right-clicks a terminal and returns whether a screen opened.
function Open-Terminal($at, [string] $label) {
    Ctl close | Out-Null
    Cmd "tp @s $($at[0] + 0.5) $($at[1]) $($at[2] - 0.5) 0 30" | Out-Null
    Ctl wait 20 | Out-Null
    Ctl interact $at[0] $at[1] $at[2] north | Out-Null
    Ctl wait 20 | Out-Null
    Evidence-Shot $label
    $screen = (Ctl screen) -join ' '
    Note "$label screen: $screen"
    $screen -notmatch '\bplaying\b'
}
function Run-Cable($from, $to) {
    Cmd "setblock $($from[0]) $($from[1] - 1) $($from[2]) $cable" | Out-Null
    Cmd "fill $($from[0]) $($from[1] - 2) $($from[2]) $($to[0]) $($from[1] - 2) $($from[2]) $cable" | Out-Null
    Cmd "fill $($to[0]) $($from[1] - 2) $($from[2]) $($to[0]) $($from[1] - 2) $($to[2]) $cable" | Out-Null
}

foreach ($c in 'gamerule spawn_mobs false', 'time set 1000', 'gamerule advance_time false', 'weather clear', 'difficulty peaceful', 'effect give @s minecraft:instant_health 1 4', 'gamemode creative') { Try-Cmd $c }
$ae2 = $true
try { Cmd 'help ae2' | Out-Null } catch { $ae2 = $false }
if ($ae2) { Try-Cmd 'ae2 channelmode infinite' }
Cmd 'tp @s 0 101 -12' | Out-Null
Ctl wait 40 | Out-Null
Say 'foundry found NetTest' | Out-Null
Say 'foundry grant networked_colony' | Out-Null

if (-not $ae2) {
    # Step 9: without AE2 the hub is refused and a placed terminal only says why.
    $refused = try { Say 'foundry build medievaloak.networkhub1 0 100 0 0' } catch { "$_" }
    Note $refused
    $checks['9 hub needs AE2'] = $refused -match 'AE2'
    Cmd "setblock 0 100 -8 $terminal" | Out-Null
    Open-Terminal @(0, 100, -8) '90-no-ae2' | Out-Null
    $checks['9 terminal says it needs AE2'] = ((Ctl messages) -join ' ') -match 'needs AE2'
} else {
    $huts = [ordered]@{ networkhub1 = @(0, 0); build1 = @(-24, 0); cook1 = @(24, 0); lumber1 = @(0, 24) }
    foreach ($hut in $huts.GetEnumerator()) {
        Note (Say "foundry build medievaloak.$($hut.Key) $($hut.Value[0]) 100 $($hut.Value[1]) 0")
        Say 'foundry debug complete' | Out-Null
    }
    Cmd 'setblock 8 100 -8 minecraft:chest' | Out-Null
    Say 'foundry zone stockpile 7 100 -9 9 100 -7' | Out-Null
    Cmd "item replace block 8 100 -8 container.0 with $terminal 3" | Out-Null
    $joined = Say 'foundry recruit'
    if ($joined -notmatch '(\w+) joined') { throw "No recruit: $joined" }
    $name = $Matches[1]
    Say "foundry hire $name build" | Out-Null
    Say "foundry needs $name 100 100" | Out-Null

    # Step 4: the builder sets one terminal in each of the other huts.
    $checks['4 a terminal in every hut'] = Wait-Until { @($huts.Values | Where-Object { Terminal-In $_[0] $_[1] }).Count -eq 4 } 300
    $at = @{}
    foreach ($hut in $huts.GetEnumerator()) { $at[$hut.Key] = Terminal-In $hut.Value[0] $hut.Value[1] }
    foreach ($key in $at.Keys) { Note "$key terminal at $($at[$key] -join ' ')" }
    if (-not $checks['4 a terminal in every hut']) { throw 'Not every hut has a terminal' }
    $hub = $at['networkhub1']
    $others = 'build1', 'cook1', 'lumber1'

    # Steps 5 and 6: cable, power, a storage cell, and one item seen from every hut.
    foreach ($key in $others) { Run-Cable $at[$key] $hub }
    Cmd "setblock $($hub[0]) $($hub[1] - 1) $($hub[2]) $cable" | Out-Null
    Cmd "setblock $($hub[0] - 1) $($hub[1] - 1) $($hub[2]) ae2:creative_energy_cell" | Out-Null
    $drive = @((Ctl blocks -12 99 -12 12 108 12 | ConvertFrom-Json).blocks | Where-Object { $_[3] -match '^ae2:drive(\[|$)' })[0]
    Note (Ctl container $drive[0] $drive[1] $drive[2] ae2:item_storage_cell_1k 1)
    Ctl wait 100 | Out-Null
    Cmd 'item replace entity @s hotbar.0 with minecraft:cobblestone 7' | Out-Null
    $checks['6 build1 terminal opens'] = Open-Terminal $at['build1'] '60-build1'
    Ctl click-slot 0 shift | Out-Null
    Ctl wait 20 | Out-Null
    Evidence-Shot '61-build1-after-insert'
    $checks['6 the item went into the network'] = ((Cmd 'data get entity @s Inventory').chat -join ' ') -notmatch 'cobblestone'
    foreach ($key in 'cook1', 'lumber1') { $checks["6 $key terminal opens"] = Open-Terminal $at[$key] "62-$key" }

    # Step 7: a broken run takes one hut off, and only that one.
    $cut = @($at['cook1'][0], ($at['cook1'][1] - 1), $at['cook1'][2])
    Cmd "setblock $($cut -join ' ') minecraft:dirt" | Out-Null
    Ctl wait 60 | Out-Null
    $checks['7 cut terminal does not open'] = -not (Open-Terminal $at['cook1'] '70-cook1-cut')
    $checks['7 offline message'] = ((Ctl messages) -join ' ') -match 'colony network is offline'
    $checks['7 the others still open'] = Open-Terminal $at['build1'] '71-build1'
    Cmd "setblock $($cut -join ' ') $cable" | Out-Null
    Ctl wait 60 | Out-Null
    $checks['7 opens again'] = Open-Terminal $at['cook1'] '72-cook1-again'

    # Step 8: channels on changes nothing for the terminals.
    Try-Cmd 'ae2 channelmode default'
    Ctl wait 100 | Out-Null
    foreach ($key in $others) { $checks["8 $key opens with channels on"] = Open-Terminal $at[$key] "80-$key" }
    Try-Cmd 'ae2 channelmode infinite'
    Ctl close | Out-Null

    # Step 10: the guide page.
    Say 'foundry guide network' | Out-Null
    Ctl wait 20 | Out-Null
    Evidence-Shot '100-guide'
    Ctl close | Out-Null
    Note 'Judge by eye: the cobblestone in 62-cook1 and 62-lumber1; the guide page in 100-guide (repeat in de_de).'
}

$ok = $true
foreach ($check in $checks.GetEnumerator()) {
    Note "NETWORK490 $($check.Key) $(if ($check.Value) { 'PASS' } else { 'FAIL' })"
    if (-not $check.Value) { $ok = $false }
}
