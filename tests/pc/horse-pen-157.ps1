# #157, dot-sourced by the maintainer's game driver in -Mode scenario: a horse is wider than one gate, so it is led
# through the middle of a two-gate opening. Its centre must end a whole half-width past the gates, both shut.
# Screenshots named `look-*` must be looked at.

function Text([string] $c) { (Cmd $c).chat -join ' ' }
function Count-Of([string] $selector) {
    try { $answer = Text "execute if entity $selector" } catch { if ("$_" -match 'Test failed') { return 0 }; throw }
    if ($answer -notmatch 'count: (\d+)') { throw "No count in: $answer" }
    [int] $Matches[1]
}
function Where-Is { (Text 'data get entity @e[tag=t_hor,limit=1] Pos') -replace '.*data: ' }
function Gates-Open {
    @(-2, -1 | Where-Object { try { (Text "execute if block -11 100 $_ minecraft:oak_fence_gate[open=true]") -match 'passed' } catch { if ("$_" -notmatch 'Test failed') { throw }; $false } }) -join ','
}
# The gates fill x -11 to -10; a horse is 1.4 wide.
function Clear-Inside {
    if ((Where-Is) -notmatch '\[(-?[\d.]+)d, -?[\d.]+d, (-?[\d.]+)d\]') { return $false }
    $x = [double] $Matches[1]; $z = [double] $Matches[2]
    $x -ge -21 -and $x -le -11.7 -and $z -ge -7 -and $z -lt 4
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
Cmd 'fill -11 100 -2 -11 100 -1 minecraft:oak_fence_gate[facing=east]' | Out-Null
Say 'foundry zone pasture -21 100 -7 -12 100 3' | Out-Null
$checks = [ordered]@{ 'a horse is led through two gates into the pasture' = $false; 'both gates are shut and the job is done' = $false }
Cmd 'gamemode creative' | Out-Null
Cmd 'summon minecraft:horse -4 100 0.5 {Tags:["t_hor"]}' | Out-Null
Cmd 'execute at @e[tag=t_hor,limit=1] run tp @s ~ ~ ~1' | Out-Null
Say 'foundry animal tame' | Out-Null
Cmd 'gamemode spectator' | Out-Null
Cmd 'tp @s 0 130 8' | Out-Null
$seen = @{}
$polls = @{ n = 0 }
$in = Wait-Until {
    foreach ($z in (Gates-Open) -split ',') { if ($z) { $seen[$z] = 1 } }
    Note "poll $($polls.n++): horse at $(Where-Is), $handler at $((Text "data get entity @e[type=foundry_settlements:colonist,name=$handler,limit=1] Pos") -replace '.*data: '), gates '$(Gates-Open)'"
    Clear-Inside
} 1000 20
$checks['a horse is led through two gates into the pasture'] = $in -and $seen.Count -eq 2
$shut = $in -and (Wait-Until { (Gates-Open) -eq '' -and ((Cmd 'foundry jobs').chat -join ' | ') -notmatch 'to its pen' } 600 20)
$roster = (Cmd 'foundry roster').chat -join ' | '
Note "after it: horse at $(Where-Is), gates open: '$(Gates-Open)', $roster | $((Cmd 'foundry jobs').chat -join ' | ')"
$checks['both gates are shut and the job is done'] = $shut -and (Clear-Inside) -and $roster -notmatch 'No Path'
Cmd 'tp @s -7 104 3 135 30' | Out-Null
Ctl wait 10 | Out-Null
Shot 'look-horse-in'

foreach ($k in $checks.Keys) { Note ("HORSEPEN157 $k " + $(if ($checks[$k]) { 'PASS' } else { 'FAIL' })) }
$ok = -not ($checks.Values -contains $false)
