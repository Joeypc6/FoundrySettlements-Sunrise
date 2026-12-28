# #42, the hunger stages the #362 runs did not cover. Dot-sourced by the maintainer's game driver in -Mode scenario.
# Fresh flat world, op player, a stone floor so nothing can be grazed. $env:HUNGER_PART = 1 (the animals by
# themselves: the player's own cows, far from the settlement, time sprinted) or 2 (the settlement's: the Herd page,
# feeding spot, hand-feed and breed jobs, and Jade when jade.smod is installed). `look-*` pictures must be looked at.

$part = [int] $env:HUNGER_PART
if ($part -notin 1, 2) { throw 'HUNGER_PART must be 1 or 2' }
$evidence = Join-Path $PSScriptRoot '../evidence/animals-hunger-42'
New-Item -ItemType Directory -Force $evidence | Out-Null
$checks = [ordered]@{}

function Try-Cmd([string] $c) { try { Cmd $c | Out-Null } catch { Note "setup: $_" } }
function Text([string] $c) { (Cmd $c).chat -join ' ' }
function Evidence-Shot([string] $label) { Shot $label; Copy-Item "$log.$label.png" "$evidence/$label.png" -Force }
# `data get` fails on a missing entity, so an absent animal never passes a "not tagged" check.
function Read-Of([string] $tag, [string] $path) { Text "data get entity @e[tag=$tag,limit=1] $path" }
function Tags-Of([string] $tag) { Read-Of $tag 'Tags' }
function Age-Of([string] $tag) {
    if ((Read-Of $tag 'Age') -notmatch 'data: (-?\d+)') { throw "No age of $tag" }
    [int] $Matches[1]
}
function Love-Of([string] $tag) {
    if ((Read-Of $tag 'InLove') -notmatch 'data: (-?\d+)') { throw "No InLove of $tag" }
    [int] $Matches[1]
}
function Beside-Tag([string] $tag) {
    Cmd "execute at @e[tag=$tag,limit=1] run tp @s ~ ~ ~-1.6 0 30" | Out-Null
    Ctl wait 8 | Out-Null
}
# The animal commands act on the nearest animal.
function Animal-On([string] $tag, [string] $command) {
    Cmd "execute at @e[tag=$tag,limit=1] run tp @s ~ ~ ~-0.6 0 40" | Out-Null
    Ctl wait 5 | Out-Null
    Say "foundry animal $command" | Out-Null
}
function Data-Of([string] $tag, [string] $field) {
    Cmd "execute at @e[tag=$tag,limit=1] run tp @s ~ ~ ~-0.6 0 40" | Out-Null
    Ctl wait 5 | Out-Null
    $answer = Say "foundry debug animal $tag"
    if ($answer -notmatch "`"$field`":([0-9.eE+-]+)") { throw "No $field of $tag in: $answer" }
    [double] $Matches[1]
}
function Rejoin {
    foreach ($try in 1..3) { try { Ctl pause | Out-Null; break } catch { if ($try -eq 3) { throw }; Ctl wait 20 | Out-Null } }
    Ctl click-button 'Save and Quit' | Out-Null
    Ctl wait-for screen title --timeout 120 | Out-Null
    Ctl open $world | Out-Null
    Ctl wait-for screen playing --timeout 120 | Out-Null
    Ctl wait-ready | Out-Null
    Ctl wait 100 | Out-Null
}
# After a sprint the client is minutes behind the server, so it rejoins before the picture; far enough back that
# the whole cow is in it.
function View-Tag([string] $tag) {
    Rejoin
    Cmd "execute at @e[tag=$tag,limit=1] run tp @s ~ ~1 ~-4 0 28" | Out-Null
    Ctl wait 60 | Out-Null
}
function Summon-Cow([string] $tag, [double] $x, [double] $z, [string] $extra = ',NoAI:1b') {
    Cmd "summon minecraft:cow $x 100 $z {Tags:[`"$tag`"],PersistenceRequired:1b$extra}" | Out-Null
    Ctl wait 10 | Out-Null
    Animal-On $tag 'tame'
    if (-not (Wait-Until { (Tags-Of $tag) -match 'foundry\.tamed' } 100 10)) { throw "$tag was not tamed" }
}
function Count-Of([string] $selector) {
    try { $answer = Text "execute if entity $selector" } catch { if ("$_" -match 'Test failed') { return 0 }; throw }
    if ($answer -notmatch 'count: (\d+)') { throw "No count in: $answer" }
    [int] $Matches[1]
}
function Game-Time { [long] (Cmd 'time query gametime').result }
function Sprint([int] $ticks) {
    $end = (Game-Time) + $ticks
    Cmd "tick sprint $ticks" | Out-Null
    while ((Game-Time) -lt $end) {
        if ((Seconds-Left) -lt 60) { Try-Cmd 'tick sprint stop'; throw "Out of time in a sprint of $ticks" }
        Ctl wait 40 | Out-Null
    }
}
function Run-Group([string] $name, [int] $need, [scriptblock] $body) {
    if ((Seconds-Left) -lt $need) { Note "group $name not run, $([int] (Seconds-Left)) s left"; return }
    try { & $body } catch { Note "group $name stopped: $_" }
    finally { try { Try-Cmd 'tick sprint stop'; Ctl close | Out-Null } catch { Note "group $name cleanup: $_" } }
}

foreach ($c in 'gamerule spawn_mobs false', 'gamerule advance_time false', 'time set 1000', 'weather clear', 'difficulty easy', 'effect give @s minecraft:resistance 600 4 true', 'gamemode creative') { Try-Cmd $c }
Cmd 'tp @s 0 101 0' | Out-Null
Ctl wait 40 | Out-Null
Try-Cmd 'fill -20 100 -20 20 103 20 minecraft:air'
Cmd 'fill -20 99 -20 20 99 20 minecraft:stone' | Out-Null
Go 0.5 100 0.5 0 0
Say 'foundry found HungerTest' | Out-Null
foreach ($rule in 'tame_revenge_percent 0', 'animal_death_down_percent 0', 'animal_low_health_down_percent 0', 'animal_bonding false') { Say "foundry config $rule" | Out-Null }

if ($part -eq 1) {
    foreach ($n in '42 a hungry cow is hand-fed and does not breed', '42 a fed cow breeds on the same food',
        '42 calves grow by their stage', '42 hunger percent 0 keeps the food', '42 animal_hunger off freezes malnutrition',
        '42 malnutrition rises and slows the walk', '42 it is downed from 0.8', '42 fed again it recovers and stands',
        '42 it dies at 1.0', '42 an unloaded animal gets hungry but not malnourished') { $checks[$n] = $false }
    # Far outside the claim: the player's animals, on their own stone.
    Cmd 'tp @s 90 101 0' | Out-Null
    Ctl wait 60 | Out-Null
    Cmd 'fill 80 99 -10 110 99 10 minecraft:stone' | Out-Null

    Run-Group 'hand-feed and breed' 420 {
        Summon-Cow 't_hungry' 84 0
        Summon-Cow 't_fed' 92 0
        Animal-On 't_hungry' 'food 200'
        Animal-On 't_fed' 'food 1000'
        Cmd 'item replace entity @s weapon.mainhand with minecraft:wheat 16' | Out-Null
        foreach ($tag in 't_hungry', 't_fed') {
            $before = Data-Of $tag 'food'
            Beside-Tag $tag
            $near = @((Ctl entities 4 'minecraft:cow' | ConvertFrom-Json).entities | Sort-Object distance)
            if (-not $near.Count) { throw "No cow within reach of $tag" }
            Ctl look-at entity $near[0].id | Out-Null
            Ctl interact-entity $near[0].id | Out-Null
            Ctl wait 10 | Out-Null
            $after = Data-Of $tag 'food'
            $love = Love-Of $tag
            Note "${tag}: food $before -> $after, InLove $love"
            if ($tag -eq 't_hungry') { $checks['42 a hungry cow is hand-fed and does not breed'] = $after -gt $before -and $love -eq 0 }
            else { $checks['42 a fed cow breeds on the same food'] = $love -gt 0 }
        }
        Cmd 'clear @s' | Out-Null
    }

    Run-Group 'growth' 360 {
        Say 'foundry config animal_hunger_percent 0' | Out-Null
        $stages = [ordered]@{ t_c_fed = 1000; t_c_hungry = 200; t_c_urgent = 100; t_c_starving = 0 }
        $z = -6
        foreach ($tag in $stages.Keys) {
            Summon-Cow $tag 100 $z ',NoAI:1b,Age:-24000'
            Animal-On $tag "food $($stages[$tag])"
            $z += 4
        }
        $age = @{}
        foreach ($tag in $stages.Keys) { $age[$tag] = Age-Of $tag }
        $food = Data-Of 't_c_hungry' 'food'
        Sprint 4000
        $grown = @{}
        foreach ($tag in $stages.Keys) { $grown[$tag] = (Age-Of $tag) - $age[$tag] }
        $foodAfter = Data-Of 't_c_hungry' 'food'
        $fed = [double] $grown['t_c_fed']
        Note "grown in about 4000 ticks: fed $fed, hungry $($grown['t_c_hungry']), urgent $($grown['t_c_urgent']), starving $($grown['t_c_starving']); hungry food $food -> $foodAfter"
        $checks['42 calves grow by their stage'] = $fed -ge 3500 -and
            $grown['t_c_hungry'] -ge 0.35 * $fed -and $grown['t_c_hungry'] -le 0.65 * $fed -and
            $grown['t_c_urgent'] -ge 0.12 * $fed -and $grown['t_c_urgent'] -le 0.38 * $fed -and
            $grown['t_c_starving'] -le 0.1 * $fed
        $checks['42 hunger percent 0 keeps the food'] = $food -gt 0 -and [Math]::Abs($foodAfter - $food) -lt 0.001
    }

    Run-Group 'malnutrition' 300 {
        foreach ($tag in 't_c_fed', 't_c_hungry', 't_c_urgent', 't_c_starving') { Try-Cmd "kill @e[tag=$tag]" }
        Say 'foundry config animal_hunger_percent 100' | Out-Null
        # No AI: with it the cow walked off the floor and fell to its death in the sprint.
        Summon-Cow 't_mal' 96 6
        $speed = { if ((Text 'attribute @e[tag=t_mal,limit=1] minecraft:movement_speed get') -notmatch '([\d.]+)\s*$') { throw 'No speed' }; [double] $Matches[1] }
        $walk = & $speed
        Animal-On 't_mal' 'food 0'
        Sprint 12000
        $m = Data-Of 't_mal' 'malnutrition'
        $slow = & $speed
        Note "after 12000 ticks without food: malnutrition $m, speed $walk -> $slow"
        $checks['42 malnutrition rises and slows the walk'] = $m -ge 0.19 -and $m -le 0.27 -and $slow -lt $walk * 0.95

        Say 'foundry config animal_hunger false' | Out-Null
        $held = Data-Of 't_mal' 'malnutrition'
        Sprint 4000
        $still = Data-Of 't_mal' 'malnutrition'
        Say 'foundry config animal_hunger true' | Out-Null
        Note "with animal_hunger off: malnutrition $held -> $still"
        $checks['42 animal_hunger off freezes malnutrition'] = $held -gt 0.1 -and [Math]::Abs($still - $held) -lt 0.001

        Animal-On 't_mal' 'food 0'
        $left = [int] ((0.83 - (Data-Of 't_mal' 'malnutrition')) * 24000 / 0.45)
        Sprint $left
        Ctl wait 20 | Out-Null
        $m = Data-Of 't_mal' 'malnutrition'
        $down = (Tags-Of 't_mal') -match 'foundry\.downed'
        Note "malnutrition $m, downed $down"
        View-Tag 't_mal'
        Evidence-Shot 'look-42-starved-down'
        $checks['42 it is downed from 0.8'] = $m -ge 0.8 -and $m -lt 1.0 -and $down

        Animal-On 't_mal' 'food 1000'
        Sprint 3000
        Ctl wait 40 | Out-Null
        $m2 = Data-Of 't_mal' 'malnutrition'
        $up = (Tags-Of 't_mal') -notmatch 'foundry\.downed|foundry\.corpse'
        Note "fed again: malnutrition $m2, up $up"
        $checks['42 fed again it recovers and stands'] = $down -and $m2 -lt 0.8 -and $up

        Animal-On 't_mal' 'food 0'
        Sprint ([int] ((1.05 - (Data-Of 't_mal' 'malnutrition')) * 24000 / 0.45))
        Ctl wait 40 | Out-Null
        $tags = Tags-Of 't_mal'
        Note "at the end: $tags"
        View-Tag 't_mal'
        Evidence-Shot 'look-42-starved-dead'
        $checks['42 it dies at 1.0'] = $tags -match 'foundry\.corpse'
    }

    Run-Group 'catch-up' 150 {
        Summon-Cow 't_away' 104 -6
        Animal-On 't_away' 'food 100'
        Cmd 'tp @s 2000 140 2000' | Out-Null
        Ctl wait 100 | Out-Null
        Sprint 20000
        $gone = try { Read-Of 't_away' 'Tags' | Out-Null; $false } catch { if ("$_" -notmatch 'No entity was found') { throw }; $true }
        Cmd 'tp @s 104 101 -8' | Out-Null
        # After a long sprint away no entity round the player ticks, untamed cows too, until the world is reopened.
        Rejoin
        # The hunger pass runs once in 200 ticks for each animal.
        Ctl wait 260 | Out-Null
        $food = Data-Of 't_away' 'food'
        $m = Data-Of 't_away' 'malnutrition'
        Note "unloaded $gone; back after 20000 ticks: food $food, malnutrition $m"
        $checks['42 an unloaded animal gets hungry but not malnourished'] = $gone -and $food -eq 0 -and $m -lt 0.02
    }
}

if ($part -eq 2) {
    foreach ($n in '42 the Herd page names every stage', '42 the handler drops feed on the feeding spot', '42 the dropped feed is eaten',
        '42 the handler hand-feeds a downed starving cow', '42 the handler hand-feeds a standing starving cow that reaches no food',
        '42 hungry cows get no breed job', '42 fed cows get a breed job', '42 a starving cow gets no gathering job') { $checks[$n] = $false }
    $chest = '-6 100 -6'
    Cmd "setblock $chest minecraft:chest" | Out-Null
    Say "foundry zone stockpile $chest $chest" | Out-Null
    foreach ($wall in '4 100 -5 12 100 -5', '4 100 5 12 100 5', '4 100 -4 4 100 4', '12 100 -4 12 100 4') { Cmd "fill $wall minecraft:oak_fence" | Out-Null }
    Cmd 'setblock 4 100 0 minecraft:oak_fence_gate[facing=east]' | Out-Null
    Say 'foundry zone pasture 5 100 -4 11 100 4' | Out-Null
    Say 'foundry config animal_hunger_percent 0' | Out-Null
    $at = [ordered]@{ t_a = '6 -2'; t_b = '8 -2'; t_c = '10 -2'; t_d = '8 2' }
    foreach ($tag in $at.Keys) { $x, $z = $at[$tag] -split ' '; Summon-Cow $tag $x $z }
    Animal-On 't_a' 'food 1000'
    Animal-On 't_b' 'food 200'
    Animal-On 't_c' 'food 100'
    Animal-On 't_d' 'food 0'
    Run-Group 'herd page' 400 {
        Cmd 'tp @s 0 101 0' | Out-Null
        Say 'foundry menu herd' | Out-Null
        Ctl wait 20 | Out-Null
        Evidence-Shot 'look-42-herd-stages'
        # The picture is the evidence; the check is that the four foods are the four stages.
        Ctl close | Out-Null
        Ctl wait 10 | Out-Null
        $food = @{}
        foreach ($tag in $at.Keys) { $food[$tag] = Data-Of $tag 'food' }
        Note "food: fed $($food['t_a']), hungry $($food['t_b']), urgent $($food['t_c']), starving $($food['t_d'])"
        $checks['42 the Herd page names every stage'] = $food['t_a'] -gt $food['t_b'] -and $food['t_b'] -gt $food['t_c'] -and $food['t_c'] -gt $food['t_d']
        Beside-Tag 't_d'
        $near = @((Ctl entities 4 'minecraft:cow' | ConvertFrom-Json).entities | Sort-Object distance)
        if ($near.Count) { Ctl look-at entity $near[0].id | Out-Null; Ctl wait 10 | Out-Null }
        Evidence-Shot 'look-42-starving-jade'
    }

    # Some backgrounds never do Handling: recruit until one does.
    $handler = $null
    foreach ($try in 1..5) {
        $crew = Say 'foundry recruit'
        if ($crew -notmatch '(\w+) joined') { throw "No recruit: $crew" }
        $name = $Matches[1]
        try { Say "foundry priority $name ranch 1" | Out-Null; $handler = $name; break }
        catch { if ("$_" -notmatch 'will never work') { throw }; Say "foundry priority $name haul 0" | Out-Null }
    }
    if (-not $handler) { throw 'No recruit can do Handling' }
    Say "foundry priority $handler haul 0" | Out-Null
    Say "foundry schedule $handler day" | Out-Null
    Say "foundry skill set $handler ranch 10" | Out-Null
    Say 'foundry config animal_downed_seconds 600' | Out-Null
    function Jobs-Said { (Cmd 'foundry jobs').chat -join ' | ' }

    Run-Group 'breed' 300 {
        foreach ($tag in $at.Keys) { Animal-On $tag 'food 200' }
        $pen = '@e[type=minecraft:cow,x=4,y=100,z=-5,dx=8,dy=1,dz=10]'
        $herd = Count-Of $pen
        Cmd "item replace block $chest container.0 with minecraft:wheat 64" | Out-Null
        Cmd 'tp @s 0 101 0' | Out-Null
        $seen = Wait-Until { (Jobs-Said) -match 'Breed' } 300 20
        Note "$herd hungry cows: breed job seen $seen | $(Jobs-Said)"
        $checks['42 hungry cows get no breed job'] = -not $seen
        foreach ($tag in $at.Keys) { Animal-On $tag 'food 1000' }
        Cmd 'tp @s 0 101 0' | Out-Null
        $seen = Wait-Until { (Jobs-Said) -match 'Breed' -or (Count-Of $pen) -gt $herd } 600 20
        Note "fed cows: breed job or calf $seen, cows $herd -> $(Count-Of $pen) | $(Jobs-Said)"
        $checks['42 fed cows get a breed job'] = $seen
        # "No job" only counts when the same herd gets one once fed.
        $checks['42 hungry cows get no breed job'] = $checks['42 hungry cows get no breed job'] -and $seen
    }

    Run-Group 'gathering' 200 {
        # No feed in the chest, so the handler cannot take them out of the stage under test.
        Cmd "item replace block $chest container.0 with minecraft:air" | Out-Null
        foreach ($tag in $at.Keys) { Animal-On $tag 'food 0' }
        Cmd 'tp @s 0 101 0' | Out-Null
        Ctl wait 300 | Out-Null
        $hungry = Jobs-Said
        foreach ($tag in $at.Keys) { Animal-On $tag 'food 1000' }
        Cmd 'tp @s 0 101 0' | Out-Null
        $fed = Wait-Until { (Jobs-Said) -match 'Gather' } 400 20
        Note "starving: $hungry || fed: $(Jobs-Said)"
        # "No job" only counts when the same herd gets one once fed.
        $checks['42 a starving cow gets no gathering job'] = $hungry -notmatch 'Gather' -and $fed
    }

    Run-Group 'feeding spot' 240 {
        Cmd 'setblock 6 100 3 foundry_settlements:feeding_spot' | Out-Null
        Cmd "item replace block $chest container.0 with minecraft:wheat 64" | Out-Null
        foreach ($tag in 't_a', 't_b') { Animal-On $tag 'food 1000' }
        Cmd 'tp @s 0 101 0' | Out-Null
        $drop = '@e[type=minecraft:item,x=6,y=100,z=3,distance=..8,nbt={Item:{id:"minecraft:wheat"}},sort=nearest,limit=1]'
        $dropped = Wait-Until { try { Cmd "execute if entity $drop" | Out-Null; $true } catch { if ("$_" -notmatch 'Test failed') { throw }; $false } } 1200 20
        # Where it comes to rest, after the throw.
        Ctl wait 60 | Out-Null
        $rest = ''; $age = ''
        if ($dropped) {
            $rest = Text "data get entity $drop Pos"
            $age = Text "data get entity $drop Age"
            Note "dropped: $age | $(Text "data get entity $drop Item") | $rest"
        }
        # On the spot's own block: 6 100 3.
        $checks['42 the handler drops feed on the feeding spot'] = $dropped -and $age -match 'data: -32' -and $rest -match '\[6\.\d+d, 100\.\d+d, 3\.\d+d\]'
        Cmd 'tp @s 6 101 1 0 40' | Out-Null
        Ctl wait 10 | Out-Null
        Evidence-Shot 'look-42-feeding-spot'
        Note "feed stacks on the spot after the picture: $(Count-Of $drop)"
        # Made hungry away from the spot (it eats what is in reach at once) and from the others (the command takes
        # the nearest animal), then set beside the spot.
        Cmd 'tp @e[tag=t_b] 10 100 -4' | Out-Null
        Animal-On 't_b' 'food 200'
        $before = Data-Of 't_b' 'food'
        if ($before -gt 1) { throw "food 200 did not reach t_b: $before" }
        $stack = { try { if ((Text "data get entity $drop Item") -notmatch 'count: (\d+)') { throw 'No count' }; [int] $Matches[1] } catch { if ("$_" -notmatch 'No entity was found') { throw }; 0 } }
        $had = & $stack
        Cmd 'tp @e[tag=t_b] 5 100 3' | Out-Null
        Cmd 'tp @s 2 101 1' | Out-Null
        # Read from where it stands: the creative player beside the cow would pick the feed up.
        $far = { if ((Say 'foundry debug animal t_b') -notmatch '"food":([0-9.eE+-]+)') { throw 'No food of t_b' }; [double] $Matches[1] }
        $ate = Wait-Until { (& $far) -gt $before } 800 20
        $left = & $stack
        $after = & $far
        Note "cow at the spot: food $before -> $after, feed $had -> $left"
        $checks['42 the dropped feed is eaten'] = $dropped -and $ate -and $left -lt $had
    }

    Run-Group 'hand-feed' 150 {
        Cmd 'setblock 6 100 3 minecraft:air' | Out-Null
        Try-Cmd 'kill @e[type=minecraft:item]'
        Cmd "item replace block $chest container.0 with minecraft:wheat 64" | Out-Null
        foreach ($tag in 't_a', 't_b') { Animal-On $tag 'food 1000' }
        Cmd 'tp @e[tag=t_d] 9 100 2' | Out-Null
        Animal-On 't_d' 'food 0'
        Animal-On 't_d' 'down'
        $down = (Tags-Of 't_d') -match 'foundry\.downed'
        Cmd 'tp @s 0 101 0' | Out-Null
        $fed = Wait-Until { (Data-Of 't_d' 'food') -gt 0 } 900 40
        Note "downed $down, fed $fed, food $(Data-Of 't_d' 'food') | $(Jobs-Said)"
        $checks['42 the handler hand-feeds a downed starving cow'] = $down -and $fed
        Animal-On 't_d' 'wake'
        Cmd 'tp @e[tag=t_c] 9 100 -2' | Out-Null
        Animal-On 't_c' 'food 0'
        $up = (Tags-Of 't_c') -notmatch 'foundry\.downed'
        Cmd 'tp @s 0 101 0' | Out-Null
        $fed = Wait-Until { (Data-Of 't_c' 'food') -gt 0 } 900 40
        Note "standing $up, fed $fed, food $(Data-Of 't_c' 'food') | $(Jobs-Said)"
        $checks['42 the handler hand-feeds a standing starving cow that reaches no food'] = $up -and $fed
    }
}

$bad = @(Select-String -LiteralPath "$($drv.home)\logs\latest.log" -Pattern 'renderer disabled', 'panicked')
foreach ($line in $bad) { Note "LOG $($line.Line)" }
foreach ($k in $checks.Keys) { Note ("HUNGER42 $k " + $(if ($checks[$k]) { 'PASS' } else { 'FAIL' })) }
$ok = -not ($checks.Values -contains $false) -and -not $bad.Count
