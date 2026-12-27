# #157, dot-sourced by the maintainer's game driver in -Mode scenario with Elephant installed: the elephant is 4 blocks
# wide. A gateway of five gates must get all it needs opened and shut again; one of three must be named too narrow.
# Screenshots named `look-*` must be looked at.

function Text([string] $c) { (Cmd $c).chat -join ' ' }
function Count-Of([string] $selector) {
    try { $answer = Text "execute if entity $selector" } catch { if ("$_" -match 'Test failed') { return 0 }; throw }
    if ($answer -notmatch 'count: (\d+)') { throw "No count in: $answer" }
    [int] $Matches[1]
}
function Where-Is { (Text 'data get entity @e[tag=t_ele,limit=1] Pos') -replace '.*data: ' }
# A selector's box also catches a body that only overlaps the pen: the animal is in when its whole width is past the gates.
function In-Pen([string] $tag, [double] $half = 2.0) {
    if ((Text "data get entity @e[tag=$tag,limit=1] Pos") -notmatch '\[(-?[\d.]+)d, -?[\d.]+d, (-?[\d.]+)d\]') { return $false }
    $x = [double] $Matches[1]; $z = [double] $Matches[2]
    # A shut gate's near face is at x -10.625: a body flush against it is in.
    $x -ge -21 -and $x -le (-10.625 - $half) -and $z -ge -7 -and $z -lt 4
}
function Gates-Open {
    @(-4, -3, -2, -1, 0 | Where-Object { try { (Text "execute if block -11 100 $_ minecraft:oak_fence_gate[open=true]") -match 'passed' } catch { if ("$_" -notmatch 'Test failed') { throw }; $false } }) -join ','
}
function Lead-For([int] $ticks) {
    $script:open = @{}
    $script:polls = 0
    $arrived = Wait-Until {
        foreach ($z in (Gates-Open) -split ',') { if ($z) { $script:open[$z] = 1 } }
        if ($script:polls++ % 8 -eq 0) {
            Note "elephant at $(Where-Is), leashed $((Count-Of '@e[tag=t_ele,nbt={leash:{}}]') -eq 1), $handler at $((Text "data get entity @e[type=foundry_settlements:colonist,name=$handler,limit=1] Pos") -replace '.*data: '): $((Cmd 'foundry jobs').chat -join ' | ')"
        }
        In-Pen 't_ele'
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
$checks = [ordered]@{ 'a five-gate gateway is opened as wide as needed and the elephant led in' = $false; 'every gate is shut after it' = $false; 'a three-gate gateway is named too narrow' = $false }
# A spectator owner is nobody for the tamed elephant to walk after.
Cmd 'gamemode spectator' | Out-Null
Cmd 'tp @s 0 130 8' | Out-Null

Cmd 'fill -11 100 -4 -11 100 0 minecraft:oak_fence_gate[facing=east]' | Out-Null
Cmd 'tp @e[tag=t_ele] -4 100 -1.5 90 0' | Out-Null
$in = Lead-For 1000
$checks['a five-gate gateway is opened as wide as needed and the elephant led in'] = $in -and $script:open.Count -ge 4
$shut = $in -and (Wait-Until { (Gates-Open) -eq '' } 400 20)
Note "after it: elephant at $(Where-Is), gates open: '$(Gates-Open)', $((Cmd 'foundry roster').chat -join ' | ') | $((Cmd 'foundry jobs').chat -join ' | ')"
$checks['every gate is shut after it'] = $shut -and (In-Pen 't_ele')
# Back far enough for the whole gate side, with the chat hidden.
Cmd 'tp @s -3 104 4 127 26' | Out-Null
Ctl key f1 tap | Out-Null; Ctl wait 10 | Out-Null
Shot 'look-elephant-in'
Ctl key f1 tap | Out-Null

# Three gates, and the elephant outside again.
Cmd 'tp @s 0 130 8' | Out-Null
Cmd 'fill -11 100 -4 -11 100 -4 minecraft:oak_fence' | Out-Null
Cmd 'fill -11 100 0 -11 100 0 minecraft:oak_fence' | Out-Null
Cmd 'tp @e[tag=t_ele] -4 100 -1.5 90 0' | Out-Null
$told = Wait-Until { ((Cmd 'foundry roster').chat + (Cmd 'foundry jobs').chat) -join ' | ' -match 'gate is too narrow' } 1200 10
$checks['a three-gate gateway is named too narrow'] = $told -and (Gates-Open) -eq ''
Note "$((Cmd 'foundry roster').chat -join ' | ') | $((Cmd 'foundry jobs').chat -join ' | ')"
# Back far enough for the whole gate side, with the chat hidden.
Cmd 'tp @s -3 104 4 127 26' | Out-Null
Ctl key f1 tap | Out-Null; Ctl wait 10 | Out-Null
Shot 'look-elephant-too-narrow'
Ctl key f1 tap | Out-Null

foreach ($k in $checks.Keys) { Note ("ELEPHANTPEN157 $k " + $(if ($checks[$k]) { 'PASS' } else { 'FAIL' })) }
$ok = -not ($checks.Values -contains $false)
