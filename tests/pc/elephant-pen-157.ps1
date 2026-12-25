# Diagnosis for #157, dot-sourced by the maintainer's game driver in -Mode scenario with Elephant installed: does the
# gateway a led elephant gets decide whether it reaches its pen? First the gates as a colonist opens them, then the
# whole gateway taken out. Screenshots named `look-*` must be looked at.

$pen = 'x=-21,y=99,z=-7,dx=9,dy=3,dz=10'
function Text([string] $c) { (Cmd $c).chat -join ' ' }
function Count-Of([string] $selector) {
    try { $answer = Text "execute if entity $selector" } catch { if ("$_" -match 'Test failed') { return 0 }; throw }
    if ($answer -notmatch 'count: (\d+)') { throw "No count in: $answer" }
    [int] $Matches[1]
}
function Where-Is { (Text 'data get entity @e[tag=t_ele,limit=1] Pos') -replace '.*data: ' }
function Gates-Open {
    @(-3, -2, -1 | Where-Object { try { (Text "execute if block -11 100 $_ minecraft:oak_fence_gate[open=true]") -match 'passed' } catch { if ("$_" -notmatch 'Test failed') { throw }; $false } }) -join ','
}
function Lead-For([int] $ticks) {
    $script:open = @{}
    $script:polls = 0
    $arrived = Wait-Until {
        foreach ($z in (Gates-Open) -split ',') { if ($z) { $script:open[$z] = 1 } }
        if ($script:polls++ % 8 -eq 0) {
            Note "elephant at $(Where-Is), leashed $((Count-Of '@e[tag=t_ele,nbt={leash:{}}]') -eq 1), $handler at $((Text "data get entity @e[type=foundry_settlements:colonist,name=$handler,limit=1] Pos") -replace '.*data: '): $((Cmd 'foundry jobs').chat -join ' | ')"
        }
        (Count-Of "@e[tag=t_ele,$pen]") -eq 1
    } $ticks 20
    Note "arrived $arrived, elephant at $(Where-Is), gate blocks seen open: '$(($script:open.Keys | Sort-Object) -join ',')', $((Cmd 'foundry roster').chat -join ' | ')"
    $arrived
}

foreach ($c in 'gamerule spawn_mobs false', 'time set 1000', 'gamerule advance_time false', 'weather clear', 'difficulty easy', 'gamemode creative') { try { Cmd $c | Out-Null } catch { Note "setup: $_" } }
Cmd 'tp @s 0 101 0' | Out-Null
Ctl wait 40 | Out-Null
Cmd 'fill -24 99 -18 24 99 20 minecraft:grass_block' | Out-Null
Go 0.5 100 0.5 0 0
Say 'foundry found PenTest' | Out-Null
Say 'foundry learn outpost' | Out-Null
$joined = Say 'foundry recruit'
if ($joined -notmatch '(\w+) joined') { throw "No recruit: $joined" }
$handler = $Matches[1]
Say "foundry priority $handler ranch 1" | Out-Null
Say "foundry skill set $handler ranch 20" | Out-Null
Say "foundry needs $handler 100 100" | Out-Null
foreach ($wall in '-22 100 -8 -11 100 -8', '-22 100 4 -11 100 4', '-22 100 -7 -22 100 3', '-11 100 -7 -11 100 3') { Cmd "fill $wall minecraft:oak_fence" | Out-Null }
Cmd 'fill -11 100 -3 -11 100 -1 minecraft:oak_fence_gate[facing=east]' | Out-Null
Say 'foundry zone pasture -21 100 -7 -12 100 3' | Out-Null
if ((Text 'data get entity @s UUID') -notmatch '\[I;\s*([-\d,\s]+)\]') { throw 'No player UUID' }
$me = "[I;$($Matches[1] -replace '\s')]"

Cmd 'summon elephant:elephant -4 100 -1.5 {Tags:["t_ele"]}' | Out-Null
foreach ($try in 1..40) {
    Cmd "execute at @e[tag=t_ele,limit=1] run summon minecraft:item ~ ~ ~ {Item:{id:`"minecraft:sugar_cane`",count:1},Thrower:$me}" | Out-Null
    Ctl wait 10 | Out-Null
    if ((Count-Of '@e[tag=t_ele,tag=foundry.tamed]') -eq 1) { break }
}
if (-not (Wait-Until { (Count-Of '@e[tag=t_ele,tag=foundry.tamed]') -eq 1 } 300 20)) { throw 'The elephant was not tamed' }
# The open gateway first, from a clean state: three blocks of air where the gates stood.
Cmd 'fill -11 100 -3 -11 100 -1 minecraft:air' | Out-Null
Cmd 'tp @e[tag=t_ele] -4 100 -1.5' | Out-Null

# From straight above: the body's width against the three gateway blocks.
Cmd 'tp @s -9 110 -1.5 -90 90' | Out-Null
Cmd 'tp @e[tag=t_ele] -7 100 -1.5 90 0' | Out-Null
Ctl wait 5 | Out-Null
Shot 'look-elephant-width'
Cmd 'tp @e[tag=t_ele] -4 100 -1.5 90 0' | Out-Null
# The tamed elephant also walks after its owner: a spectator owner is nobody to walk after.
Cmd 'gamemode spectator' | Out-Null
Cmd 'tp @s 0 130 8' | Out-Null

$gap = Lead-For 1000
Cmd 'tp @s -7 104 3 135 30' | Out-Null
Ctl wait 10 | Out-Null
Shot 'look-elephant-gap'
Note "three blocks of open gateway: arrived $gap"
Note "ELEPHANTPEN157 led through an open gateway three wide $(if ($gap) { 'PASS' } else { 'FAIL' })"
$ok = $true

# Then the gates as built, opened by the colonist.
if ((Seconds-Left) -gt 150) {
    Cmd 'tp @e[tag=t_ele] -4 100 -1.5' | Out-Null
    Cmd 'fill -11 100 -3 -11 100 -1 minecraft:oak_fence_gate[facing=east]' | Out-Null
    Cmd 'tp @s 0 130 8' | Out-Null
    $closed = Lead-For 1000
    Cmd 'tp @s -7 104 3 135 30' | Out-Null
    Ctl wait 10 | Out-Null
    Shot 'look-elephant-gates'
    Note "ELEPHANTPEN157 led in through gates the colonist opens $(if ($closed) { 'PASS' } else { 'FAIL' })"
    $ok = $closed
} else { Note "ELEPHANTPEN157 gates not tried, $([int] (Seconds-Left)) s left"; $ok = $false }
