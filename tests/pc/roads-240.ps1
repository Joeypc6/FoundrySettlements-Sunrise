# Roads (#240), checks a-h of ../recipes/roads-240.md, on a flat world.

$evidence = Join-Path $PSScriptRoot '../evidence/roads-240'
New-Item -ItemType Directory -Force $evidence | Out-Null
$checks = [ordered]@{}

function Expect([string[]] $names) { foreach ($n in $names) { $checks[$n] = $false } }
function Try-Cmd([string] $c) { try { Cmd $c | Out-Null } catch { Note "setup: $_" } }
function Evidence-Shot([string] $label) { Shot $label; Copy-Item "$log.$label.png" "$evidence/$label.png" -Force }
function Passes([string] $c) { ((Ctl command $c | ConvertFrom-Json).chat -join ' ') -match 'Test passed' }
# The road modifier's amount; 0 only on the game's own "has no modifier" reply. Anything else is a read error.
function Road-Bonus([string] $selector) {
    $reply = Ctl command "attribute $selector minecraft:movement_speed modifier value get foundry_settlements:road" | ConvertFrom-Json
    $text = $reply.chat -join ' '
    if ($reply.success -ne $false -and $text -match 'is (-?[\d.]+(E-?\d+)?)\s*$') { return [double] $Matches[1] }
    if ($text -match 'has no modifier') { return 0.0 }
    throw "No road modifier reading for ${selector}: $text"
}
function Has-Bonus([string] $selector, [double] $want) {
    foreach ($poll in 1..20) {
        if ([math]::Abs((Road-Bonus $selector) - $want) -lt 0.001) { return $true }
        Ctl wait 3 | Out-Null
    }
    Note "$selector bonus $(Road-Bonus $selector), wanted $want"
    $false
}
# "No bonus" is read only after the speed pass has had time to run.
function Has-None([string] $selector) { Ctl wait 40 | Out-Null; Has-Bonus $selector 0 }
function Pos-Of([string] $selector) {
    $text = (Cmd "data get entity $selector Pos").chat -join ' '
    if ($text -notmatch '\[(-?[\d.E-]+)d, (-?[\d.E-]+)d, (-?[\d.E-]+)d\]') { throw "No position: $text" }
    , @([double] $Matches[1], [double] $Matches[2], [double] $Matches[3])
}
# Walks the colonist from x -10 to x 10 along z 0; its sampled positions between x -5 and 5, then where it stopped.
function Walk([string] $name) {
    Cmd "tp $one -10 100 0" | Out-Null
    Ctl wait 10 | Out-Null
    Say "foundry move $name 10 100 0" | Out-Null
    $middle = @()
    foreach ($poll in 1..120) {
        Ctl wait 3 | Out-Null
        $at = Pos-Of $one
        if ([math]::Abs($at[0]) -lt 5) { $middle += , $at }
        if ($at[0] -gt 9) { return [pscustomobject] @{ middle = $middle; end = $at } }
    }
    throw "The colonist did not finish the walk, at $($at -join ' ')"
}
# The lane is the row of blocks z -3.
function On-Lane($walk) { @($walk.middle | Where-Object { [math]::Floor($_[2]) -eq -3 }).Count }
function Road-Log([string] $name) {
    $text = @(Get-Content -LiteralPath "$env:APPDATA\sunrise\logs\latest.log")
    $bad = @($text | Where-Object { $_ -cmatch 'panicked|/(ERROR|WARN)\].*road' })
    $bad | Select-Object -First 10 | ForEach-Object { Note "log: $_" }
    $checks[$name] = @($text | Where-Object { $_ -match 'foundry' }).Count -gt 0 -and $bad.Count -eq 0
}

foreach ($c in 'gamerule spawn_mobs false', 'time set 1000', 'gamerule advance_time false', 'weather clear', 'difficulty peaceful', 'effect give @s minecraft:instant_health 1 4', 'gamemode creative') { Try-Cmd $c }
$save = Join-Path (Join-Path $instance 'saves') $world
if (-not (Test-Path -LiteralPath $save)) { throw "No world folder $save" }
$packDir = Join-Path $save 'datapacks/road-test'
foreach ($dir in 'tags/block', 'data_maps/block') { New-Item -ItemType Directory -Force (Join-Path $packDir "data/foundry_settlements/$dir") | Out-Null }
Set-Content -Encoding ascii (Join-Path $packDir 'pack.mcmeta') '{"pack":{"description":"road test","min_format":121,"max_format":121}}'
Set-Content -Encoding ascii (Join-Path $packDir 'data/foundry_settlements/tags/block/road.json') '{"replace":false,"values":["minecraft:blue_wool"]}'
Set-Content -Encoding ascii (Join-Path $packDir 'data/foundry_settlements/data_maps/block/road.json') '{"values":{"minecraft:blue_wool":{"speed_percent":200}}}'
Try-Cmd 'reload'
Ctl wait 60 | Out-Null

# The floor comes first: a player sent into empty air falls and founds the colony far below.
Try-Cmd 'fill -14 100 -14 14 105 14 minecraft:air'
Cmd 'fill -14 99 -14 14 99 14 minecraft:grass_block' | Out-Null
Cmd 'tp @s 0 100 -8' | Out-Null
Ctl wait 40 | Out-Null
Say 'foundry found RoadTest' | Out-Null
$joined = Say 'foundry recruit'
if ($joined -notmatch '(\w+) joined') { throw "No recruit: $joined" }
$name = $Matches[1]
$one = '@e[type=foundry_settlements:colonist,limit=1]'
Cmd "data merge entity $one {NoAI:1b}" | Out-Null

# a, b: the bonus on a path and on the data pack's block, and none off it.
Expect 'a on a dirt path', 'a gone off the path', 'b on the block the data pack tags'
try {
    Cmd 'setblock 0 99 0 minecraft:dirt_path' | Out-Null
    Cmd "tp $one 0 100 0" | Out-Null
    $checks['a on a dirt path'] = Has-Bonus $one 0.5
    Cmd "tp $one 3 100 0" | Out-Null
    $checks['a gone off the path'] = $checks['a on a dirt path'] -and (Has-None $one)
    Cmd 'setblock 0 99 0 minecraft:blue_wool' | Out-Null
    Cmd "tp $one 0 100 0" | Out-Null
    $checks['b on the block the data pack tags'] = Has-Bonus $one 1.0
} catch { Note "group a stopped: $_" }

# c: the speed rule.
Expect 'c the rule at 300 percent'
try {
    Cmd 'setblock 0 99 0 minecraft:dirt_path' | Out-Null
    Cmd "tp $one 0 100 0" | Out-Null
    Say 'foundry config road_speed_percent 300' | Out-Null
    $checks['c the rule at 300 percent'] = Has-Bonus $one 2.0
} catch { Note "group c stopped: $_" }
Try-Cmd 'foundry config road_speed_percent 150'

# d, e: a lane three blocks beside the straight way is taken, until road preference is off.
Expect 'd walks the lane and leaves it at the target', 'e walks straight without the preference'
try {
    Cmd "data merge entity $one {NoAI:0b}" | Out-Null
    Say "foundry needs $name 100 100" | Out-Null
    Cmd 'setblock 0 99 0 minecraft:grass_block' | Out-Null
    Cmd 'fill -9 99 -3 9 99 -3 minecraft:dirt_path' | Out-Null
    $walk = Walk $name
    Note "preference on: $(On-Lane $walk) of $($walk.middle.Count) middle samples on the lane, stopped at $($walk.end -join ' ')"
    $checks['d walks the lane and leaves it at the target'] = $walk.middle.Count -ge 5 -and (On-Lane $walk) * 2 -ge $walk.middle.Count -and [math]::Floor($walk.end[2]) -ne -3
    # The colonist on the lane, seen from the side of the straight way.
    Cmd "data merge entity $one {NoAI:1b}" | Out-Null
    Cmd "tp $one 0 100 -3" | Out-Null
    Go 0.5 100 -7.5 0 25
    Ctl wait 20 | Out-Null
    Evidence-Shot '10-lane'
    Cmd "data merge entity $one {NoAI:0b}" | Out-Null
    Say 'foundry config road_preference off' | Out-Null
    $walk = Walk $name
    $straight = @($walk.middle | Where-Object { [math]::Abs($_[2] - 0.5) -lt 1.5 }).Count
    Note "preference off: $(On-Lane $walk) on the lane, $straight of $($walk.middle.Count) straight"
    $checks['e walks straight without the preference'] = $checks['d walks the lane and leaves it at the target'] -and $walk.middle.Count -ge 5 -and $straight -eq $walk.middle.Count
} catch { Note "group d stopped: $_" }
Try-Cmd 'foundry config road_preference on'

# f: a herd animal and a ridden colony horse; a wild cow is the control.
Expect 'f a herd cow', 'f a wild cow gets none', 'f a ridden colony horse'
try {
    Cmd 'fill -14 99 -14 14 99 14 minecraft:dirt_path' | Out-Null
    Cmd 'tp @s 6 100 6' | Out-Null
    Cmd 'summon minecraft:cow 6 100 7 {NoAI:1b,Tags:["road_cow"]}' | Out-Null
    Say 'foundry animal tame' | Out-Null
    $checks['f a herd cow'] = Has-Bonus '@e[tag=road_cow,limit=1]' 0.5
    Cmd 'summon minecraft:cow 10 100 10 {NoAI:1b,Tags:["road_wild"]}' | Out-Null
    $checks['f a wild cow gets none'] = $checks['f a herd cow'] -and (Has-None '@e[tag=road_wild,limit=1]')
} catch { Note "group f cow stopped: $_" }
Try-Cmd 'kill @e[type=minecraft:cow]'
# A dying cow is still the nearest animal for a second, and `animal tame` would take it for the horse.
Ctl wait 40 | Out-Null
try {
    Cmd 'summon minecraft:horse 6 100 7 {NoAI:1b,Tags:["road_horse"],equipment:{saddle:{id:"minecraft:saddle",count:1}}}' | Out-Null
    Say 'foundry animal tame' | Out-Null
    Cmd 'ride @s mount @e[tag=road_horse,limit=1]' | Out-Null
    Ctl wait 10 | Out-Null
    $mounted = Passes 'execute on vehicle if entity @s[tag=road_horse]'
    $checks['f a ridden colony horse'] = $mounted -and (Has-Bonus '@e[tag=road_horse,limit=1]' 0.5)
    Evidence-Shot '20-horse'
} catch { Note "group f horse stopped: $_" }
Try-Cmd 'ride @s dismount'
Try-Cmd 'kill @e[type=minecraft:horse]'

# g: a caravan's pack animal: a llama that was not there before, leashed to someone; a wild llama is the control.
Expect 'g a caravan pack animal', 'g a wild llama gets none'
try {
    foreach ($kind in 'llama', 'trader_llama', 'camel') { Try-Cmd "kill @e[type=minecraft:$kind]" }
    Ctl wait 40 | Out-Null
    foreach ($kind in 'llama', 'trader_llama', 'camel') { if (-not (Passes "execute unless entity @e[type=minecraft:$kind]")) { throw "A $kind was there before the caravan" } }
    # The caravan walks in from 34 blocks out and needs ground there.
    Cmd 'fill -40 99 -40 40 99 40 minecraft:grass_block keep' | Out-Null
    Say 'foundry caravan' | Out-Null
    $pack = $null
    foreach ($poll in 1..60) {
        Ctl wait 20 | Out-Null
        foreach ($kind in 'llama', 'camel') { if (Passes "execute if entity @e[type=minecraft:$kind]") { $pack = "@e[type=minecraft:$kind,limit=1]"; break } }
        if ($pack) { break }
    }
    if (-not $pack) { throw 'No caravan pack animal appeared' }
    $leashed = Passes "execute as $pack on leasher if entity @s[type=!minecraft:player]"
    if (-not $leashed) { Note "$pack is not leashed to a trader" }
    Cmd "tp $pack 0 100 0" | Out-Null
    $checks['g a caravan pack animal'] = $leashed -and (Has-Bonus $pack 0.5)
    Cmd 'summon minecraft:llama -6 100 6 {NoAI:1b,Tags:["road_llama"]}' | Out-Null
    $checks['g a wild llama gets none'] = $checks['g a caravan pack animal'] -and (Has-None '@e[tag=road_llama,limit=1]')
} catch { Note "group g stopped: $_" }

# h: players only by rule.
Expect 'h a player gets none by default', 'h a player with the rule on'
try {
    if (Passes 'execute on vehicle if entity @s') { throw 'The player is still mounted' }
    Cmd 'tp @s 2 100 2' | Out-Null
    $none = Has-None '@s'
    Say 'foundry config road_speed_players on' | Out-Null
    $checks['h a player with the rule on'] = Has-Bonus '@s' 0.5
    $checks['h a player gets none by default'] = $none -and $checks['h a player with the rule on']
} catch { Note "group h stopped: $_" }
Try-Cmd 'foundry config road_speed_players off'
try { Go 0.5 100 -4.5 0 35; Evidence-Shot '30-end' } catch { Note "shot: $_" }

Expect 'no panic and no road warning in the full log'
try { Road-Log 'no panic and no road warning in the full log' } catch { Note "log: $_" }

foreach ($k in $checks.Keys) { Note ("ROADS240 $k " + $(if ($checks[$k]) { 'PASS' } else { 'FAIL' })) }
$ok = -not ($checks.Values -contains $false)
