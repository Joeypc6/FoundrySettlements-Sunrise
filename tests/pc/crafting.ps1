# Modded crafting proof (#713), dot-sourced by the maintainer's game driver in -Mode scenario. Needs AE2.
# Setup and pass criteria: ../recipes/crafting-713.md. At most 10 minutes of game time.

$evidence = Join-Path $PSScriptRoot '../evidence/crafting'
New-Item -ItemType Directory -Force $evidence | Out-Null
$checks = [ordered]@{}
$chest = '2 100 0'
$inscriber = '-4 100 0'
$charger = '-4 100 3'

function Try-Cmd([string] $c) { try { Cmd $c | Out-Null } catch { Note "setup: $_" } }
function Block-Data([string] $pos) { (Cmd "data get block $pos").chat -join ' ' }
function Stored([string] $item) { (Block-Data $chest).Contains("`"$item`"") }
function Evidence-Shot([string] $label) { Shot $label; Copy-Item "$log.$label.png" "$evidence/$label.png" -Force }

foreach ($c in 'gamerule spawn_mobs false', 'time set 1000', 'gamerule advance_time false', 'weather clear', 'difficulty peaceful', 'effect give @s minecraft:instant_health 1 4', 'gamemode creative') { Try-Cmd $c }
Cmd 'tp @s 0 101 0' | Out-Null
Ctl wait 40 | Out-Null
Try-Cmd 'fill -12 100 -12 12 108 12 minecraft:air'
Try-Cmd 'fill -12 99 -12 12 99 12 minecraft:stone'
Try-Cmd 'kill @e[type=minecraft:item]'
Cmd "setblock $chest minecraft:chest" | Out-Null
Cmd 'setblock 4 100 0 minecraft:crafting_table' | Out-Null
Cmd 'setblock -2 100 0 minecraft:furnace' | Out-Null
Cmd "setblock $inscriber ae2:inscriber" | Out-Null
Cmd 'setblock -5 100 0 ae2:creative_energy_cell' | Out-Null
Cmd "setblock $charger ae2:charger" | Out-Null
Cmd 'setblock -5 100 3 ae2:creative_energy_cell' | Out-Null
$raw = 'ae2:silicon_press', 'ae2:logic_processor_press', 'ae2:certus_quartz_dust', 'minecraft:coal 4', 'minecraft:gold_ingot', 'minecraft:redstone', 'ae2:certus_quartz_crystal'
for ($slot = 0; $slot -lt $raw.Count; $slot++) { Cmd "item replace block $chest container.$slot with $($raw[$slot])" | Out-Null }

Say 'foundry found CraftTest' | Out-Null
$names = @()
foreach ($i in 1..2) {
    $joined = Say 'foundry recruit'
    if ($joined -notmatch '(\w+) joined') { throw "No recruit: $joined" }
    $names += $Matches[1]
}
Say "foundry zone stockpile $chest $chest" | Out-Null
foreach ($n in $names) { foreach ($work in 'operate', 'craft') { Say "foundry priority $n $work 1" | Out-Null } }
# The camp must have scanned its stores and the server must have captured its recipes.
Ctl wait 200 | Out-Null
Note (Say 'foundry recipes stats')
Evidence-Shot '00-setup'

# Part 1: plan, gather, smelt, three inscriber steps with a press swap, deliver.
$answer = Say 'foundry craft make ae2:logic_processor 1'
Note $answer
$checks['order accepted'] = $answer -match 'will craft'
$seen = New-Object System.Collections.Generic.List[string]
foreach ($poll in 1..500) {
    $inside = Block-Data $inscriber
    foreach ($press in 'ae2:silicon_press', 'ae2:logic_processor_press') {
        if ($inside.Contains("`"$press`"") -and -not ($seen.Count -and $seen[$seen.Count - 1] -eq $press)) {
            $seen.Add($press)
            Note "inscriber now holds $press (poll $poll)"
        }
    }
    if ((Stored 'ae2:logic_processor') -and (Stored 'ae2:silicon_press') -and (Stored 'ae2:logic_processor_press')) { break }
    Ctl wait 10 | Out-Null
}
Note "press order: $($seen -join ', ')"
$checks['silicon press used'] = $seen.Contains('ae2:silicon_press')
$checks['logic press used'] = $seen.Contains('ae2:logic_processor_press')
$checks['processor in storage'] = Stored 'ae2:logic_processor'
$checks['both presses back in storage'] = (Stored 'ae2:silicon_press') -and (Stored 'ae2:logic_processor_press')
Note (Block-Data $chest)
Note (Block-Data $inscriber)
Note (Say 'foundry roster')
Evidence-Shot '10-processor'

# Part 2: one charger batch.
$answer = Say 'foundry machine run ae2:charger/charged_certus_quartz_crystal 1'
Note $answer
$checks['charger batch queued'] = $answer -match 'queued'
foreach ($poll in 1..100) {
    if (Stored 'ae2:charged_certus_quartz_crystal') { break }
    Ctl wait 20 | Out-Null
}
$checks['charged crystal in storage'] = Stored 'ae2:charged_certus_quartz_crystal'
Note (Block-Data $chest)
Note (Block-Data $charger)
Note (Say 'foundry roster')
Evidence-Shot '20-charger'

foreach ($k in $checks.Keys) { Note ("CRAFT $k " + $(if ($checks[$k]) { 'PASS' } else { 'FAIL' })) }
$ok = -not ($checks.Values -contains $false)
