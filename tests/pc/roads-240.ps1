# Roads (#240), checks a-h of tests/recipes/roads-240.md, dot-sourced by the maintainer's game driver in -Mode
# scenario. The driver supplies $instance; the newest world in it gets the test data pack.

$evidence = Join-Path $PSScriptRoot '../evidence/roads-240'
New-Item -ItemType Directory -Force $evidence | Out-Null
$checks = [ordered]@{}

function Try-Cmd([string] $c) { try { Cmd $c | Out-Null } catch { Note "setup: $_" } }
function Evidence-Shot([string] $label) { Shot $label; Copy-Item "$log.$label.png" "$evidence/$label.png" -Force }
function Road-Bonus([string] $selector) {
    try { $text = (Cmd "attribute $selector minecraft:movement_speed modifier value get foundry_settlements:road").chat -join ' ' }
    catch { return 0.0 }
    if ($text -match 'is (-?[\d.]+)\s*$') { [double] $Matches[1] } else { 0.0 }
}
function Has-Bonus([string] $selector, [double] $want) {
    foreach ($poll in 1..20) {
        if ([math]::Abs((Road-Bonus $selector) - $want) -lt 0.001) { return $true }
        Ctl wait 3 | Out-Null
    }
    Note "$selector bonus $(Road-Bonus $selector), wanted $want"
    $false
}
function Pos-Of([string] $selector) {
    $text = (Cmd "data get entity $selector Pos").chat -join ' '
    if ($text -notmatch '\[(-?[\d.E-]+)d, (-?[\d.E-]+)d, (-?[\d.E-]+)d\]') { throw "No position: $text" }
    , @([double] $Matches[1], [double] $Matches[2], [double] $Matches[3])
}
# Walks the colonist 20 blocks east and returns how far north it strayed from the straight line.
function Walk-Stray([string] $name) {
    Cmd "tp $script:one -10 100 0" | Out-Null
    Ctl wait 10 | Out-Null
    Say "foundry move $name 10 100 0" | Out-Null
    $stray = 0.0
    foreach ($poll in 1..120) {
        Ctl wait 3 | Out-Null
        $at = Pos-Of $script:one
        if ([math]::Abs($at[0]) -lt 5) { $stray = [math]::Max($stray, [math]::Abs($at[2] - 0.5)) }
        if ($at[0] -gt 9) { return $stray }
    }
    throw "The colonist did not finish the walk, at $($at -join ' ')"
}

foreach ($c in 'gamerule spawn_mobs false', 'time set 1000', 'gamerule advance_time false', 'weather clear', 'difficulty peaceful', 'effect give @s minecraft:instant_health 1 4', 'gamemode creative') { Try-Cmd $c }
$world = Get-ChildItem (Join-Path $instance 'saves') -Directory | Sort-Object LastWriteTime -Descending | Select-Object -First 1
$pack = Join-Path $world.FullName 'datapacks/road-test'
foreach ($dir in 'tags/block', 'data_maps/block') { New-Item -ItemType Directory -Force (Join-Path $pack "data/foundry_settlements/$dir") | Out-Null }
Set-Content -Encoding ascii (Join-Path $pack 'pack.mcmeta') '{"pack":{"description":"road test","min_format":121,"max_format":121}}'
Set-Content -Encoding ascii (Join-Path $pack 'data/foundry_settlements/tags/block/road.json') '{"replace":false,"values":["minecraft:blue_wool"]}'
Set-Content -Encoding ascii (Join-Path $pack 'data/foundry_settlements/data_maps/block/road.json') '{"values":{"minecraft:blue_wool":{"speed_percent":200}}}'
Cmd 'reload' | Out-Null
Ctl wait 60 | Out-Null

Cmd 'tp @s 0 101 -8' | Out-Null
Ctl wait 40 | Out-Null
Try-Cmd 'fill -14 100 -14 14 105 14 minecraft:air'
Try-Cmd 'fill -14 99 -14 14 99 14 minecraft:grass_block'
Say 'foundry found RoadTest' | Out-Null
$joined = Say 'foundry recruit'
if ($joined -notmatch '(\w+) joined') { throw "No recruit: $joined" }
$name = $Matches[1]
$one = '@e[type=foundry_settlements:colonist,limit=1]'
Cmd "data merge entity $one {NoAI:1b}" | Out-Null

# a, b: the bonus on a path and on the data pack's block, and none off it.
Cmd 'setblock 0 99 0 minecraft:dirt_path' | Out-Null
Cmd "tp $one 0 100 0" | Out-Null
$checks['a on a dirt path'] = Has-Bonus $one 0.5
Cmd "tp $one 3 100 0" | Out-Null
$checks['a off the path'] = Has-Bonus $one 0
Cmd 'setblock 0 99 0 minecraft:blue_wool' | Out-Null
Cmd "tp $one 0 100 0" | Out-Null
$checks['b on the data pack block'] = Has-Bonus $one 1.0

# c: the speed rule.
Cmd 'setblock 0 99 0 minecraft:dirt_path' | Out-Null
Say 'foundry config road_speed_percent 300' | Out-Null
$checks['c rule 300 percent'] = Has-Bonus $one 2.0
Say 'foundry config road_speed_percent 150' | Out-Null

# d, e: a lane three blocks beside the straight way is taken, until road preference is off.
Cmd "data merge entity $one {NoAI:0b}" | Out-Null
Say "foundry needs $name 100 100" | Out-Null
Cmd 'setblock 0 99 0 minecraft:grass_block' | Out-Null
Cmd 'fill -9 99 -3 9 99 -3 minecraft:dirt_path' | Out-Null
$stray = Walk-Stray $name
Note "strayed $stray with preference on"
$checks['d takes the lane'] = $stray -gt 2
Say 'foundry config road_preference off' | Out-Null
$stray = Walk-Stray $name
Note "strayed $stray with preference off"
$checks['e straight without preference'] = $stray -lt 2
Say 'foundry config road_preference on' | Out-Null
Evidence-Shot '10-lane'

# f: a herd animal and a ridden horse.
Try-Cmd 'fill -14 99 -14 14 99 14 minecraft:dirt_path'
Cmd 'tp @s 6 100 6' | Out-Null
Cmd 'summon minecraft:cow 6 100 7 {NoAI:1b}' | Out-Null
Say 'foundry animal tame' | Out-Null
$checks['f herd cow'] = Has-Bonus '@e[type=minecraft:cow,limit=1]' 0.5
Try-Cmd 'kill @e[type=minecraft:cow]'
Cmd 'summon minecraft:horse 6 100 7 {NoAI:1b,equipment:{saddle:{id:"minecraft:saddle",count:1}}}' | Out-Null
Say 'foundry animal tame' | Out-Null
Try-Cmd 'ride @s mount @e[type=minecraft:horse,limit=1]'
$checks['f ridden horse'] = Has-Bonus '@e[type=minecraft:horse,limit=1]' 0.5
Evidence-Shot '20-horse'
Try-Cmd 'ride @s dismount'
Try-Cmd 'kill @e[type=minecraft:horse]'

# g: a caravan's pack animal.
Note (Say 'foundry caravan')
$pack = $null
foreach ($poll in 1..60) {
    Ctl wait 20 | Out-Null
    foreach ($kind in 'llama', 'trader_llama', 'camel') {
        try { Cmd "data get entity @e[type=minecraft:$kind,limit=1] Pos" | Out-Null; $pack = "@e[type=minecraft:$kind,limit=1]"; break } catch { }
    }
    if ($pack) { break }
}
if ($pack) {
    Cmd "tp $pack 0 100 0" | Out-Null
    $checks['g caravan pack animal'] = Has-Bonus $pack 0.5
} else {
    Note 'no caravan pack animal appeared'
    $checks['g caravan pack animal'] = $false
}

# h: players only by rule.
Cmd 'tp @s 2 100 2' | Out-Null
$checks['h player by default'] = Has-Bonus '@s' 0
Say 'foundry config road_speed_players on' | Out-Null
$checks['h player with the rule'] = Has-Bonus '@s' 0.5
Say 'foundry config road_speed_players off' | Out-Null
Evidence-Shot '30-end'

$ok = $true
foreach ($check in $checks.GetEnumerator()) {
    Note "ROADS240 $($check.Key) $(if ($check.Value) { 'PASS' } else { 'FAIL' })"
    if (-not $check.Value) { $ok = $false }
}
