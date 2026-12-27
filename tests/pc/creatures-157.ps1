# Sunrise Creatures (#157), dot-sourced by the maintainer's game driver in -Mode scenario with Elephant, Vulture,
# Scorpions and Butterflies installed. Fresh flat world, op player, one run within 10 minutes. The elephant is offered
# sugar cane thrown in the player's name, the vulture raw chicken (thrown, then by hand): their own mods tame them.
# Screenshots named `look-*` must be looked at. The game is muted: the creatures' sounds are not checked here.

$evidence = Join-Path $PSScriptRoot '../evidence/creatures-157'
New-Item -ItemType Directory -Force $evidence | Out-Null
$chest = '8 100 8'
$pen = 'x=-21,y=99,z=-7,dx=9,dy=3,dz=10'
$checks = [ordered]@{}
foreach ($n in 'a wild elephant and vulture are not adopted', 'the elephant is tamed by its own mod and adopted', 'the elephant is led into the pasture',
    'Foundry does not tame a wild vulture itself', 'the vulture is tamed by its own mod', 'adoption keeps the vulture owner',
    'guard gets the fight job with a colonist walled in', 'a downed scorpion is marked and tamed',
    'butterflies have no animal entry', 'the Wild page lists only the cow', 'the hunting list takes only the cow', 'butterflies are in no colony list') { $checks[$n] = $false }
# Without the scorpion mod its two checks are left out and named as not run, never counted as passed.
$scorpions = @($drv.extras) -match 'scorpions[^\\/]*\.smod$'
if (-not $scorpions) { $checks.Remove('guard gets the fight job with a colonist walled in'); $checks.Remove('a downed scorpion is marked and tamed') }

function Try-Cmd([string] $c) { try { Cmd $c | Out-Null } catch { Note "setup: $_" } }
function Text([string] $c) { (Cmd $c).chat -join ' ' }
function Evidence-Shot([string] $label) { Shot $label; Copy-Item "$log.$label.png" "$evidence/$label.png" -Force }
function Count-Of([string] $selector) {
    try { $answer = Text "execute if entity $selector" } catch { if ("$_" -match 'Test failed') { return 0 }; throw }
    if ($answer -notmatch 'count: (\d+)') { throw "No count in: $answer" }
    [int] $Matches[1]
}
function Owner-Of([string] $tag) {
    # `data get` cuts the saved bytes off after 128.
    $answer = Say "foundry debug animal $tag"
    if ($answer -notmatch '\{.*\}') { throw "No animal data: $answer" }
    if ($answer -match '"owner":\{"(Colony|Player)"') { $Matches[1] } else { '' }
}
# The creature mod's own tamed state; empty while it has none.
function Friend-Of([string] $tag) {
    try { $answer = Text "data get entity @e[tag=$tag,limit=1] `"sunrise:attachments`".creature.friend.value.Friend" }
    catch { if ("$_" -match 'Found no elements') { return '' }; throw }
    if ($answer -notmatch '\[I;([-\d,\s]+)\]') { throw "No Friend uuid: $answer" }
    $Matches[1] -replace '\s'
}
function Offer([string] $tag, [string] $item) {
    Cmd "execute at @e[tag=$tag,limit=1] run summon minecraft:item ~ ~ ~ {Item:{id:`"minecraft:$item`",count:1},Thrower:$me}" | Out-Null
    Ctl wait 10 | Out-Null
}
function Press([string] $button) { Say "foundry debug press $button" | Out-Null; Ctl wait 10 | Out-Null }
# True when the open window has no such button.
function No-Button([string] $button) {
    try { Press $button; $false } catch { if ("$_" -notmatch 'has no \w+ button') { throw }; $true }
}
function Run-Group([string] $name, [int] $need, [scriptblock] $body) {
    if ((Seconds-Left) -lt $need) { Note "group $name not run, $([int] (Seconds-Left)) s left"; return }
    try { & $body } catch { Note "group $name stopped: $_" }
    finally { try { Ctl key shift up | Out-Null; Ctl close | Out-Null } catch { Note "group $name cleanup: $_" } }
}

foreach ($c in 'gamerule spawn_mobs false', 'time set 1000', 'gamerule advance_time false', 'weather clear', 'difficulty easy', 'effect give @s minecraft:resistance 600 4', 'gamemode creative') { Try-Cmd $c }
Cmd 'tp @s 0 101 0' | Out-Null
Ctl wait 40 | Out-Null
Try-Cmd 'fill -24 100 -18 24 105 20 minecraft:air'
Cmd 'fill -24 99 -18 24 99 20 minecraft:grass_block' | Out-Null
foreach ($kind in 'elephant:elephant', 'vulture:vulture', 'scorpions:scorpion', 'butterflies:butterfly', 'butterflies:moth') { Try-Cmd "kill @e[type=$kind]" }
Go 0.5 100 0.5 0 0
Say 'foundry found CreatureTest' | Out-Null
Say 'foundry learn outpost' | Out-Null
$crew = @()
foreach ($i in 1..3) {
    $joined = Say 'foundry recruit'
    if ($joined -notmatch '(\w+) joined') { throw "No recruit: $joined" }
    $crew += $Matches[1]
}
$guard, $walled, $handler = $crew
foreach ($n in $crew) { Say "foundry priority $n haul 0" | Out-Null; Say "foundry needs $n 100 100" | Out-Null }
Say "foundry priority $guard guard 1" | Out-Null
Say "foundry priority $guard ranch 0" | Out-Null
Say "foundry priority $walled ranch 0" | Out-Null
Say "foundry priority $handler ranch 1" | Out-Null
Say "foundry skill set $handler ranch 20" | Out-Null
foreach ($rule in 'animal_downed_seconds 300', 'animal_death_down_percent 0', 'animal_low_health_down_percent 0', 'tame_revenge_percent 0') { Say "foundry config $rule" | Out-Null }
Cmd "setblock $chest minecraft:chest" | Out-Null
Cmd "item replace block $chest container.0 with minecraft:spider_eye 32" | Out-Null
Say "foundry zone stockpile $chest $chest" | Out-Null
# A fenced pasture with a five-gate gateway: the elephant is four blocks wide.
foreach ($wall in '-22 100 -8 -11 100 -8', '-22 100 4 -11 100 4', '-22 100 -7 -22 100 3', '-11 100 -7 -11 100 3') { Cmd "fill $wall minecraft:oak_fence" | Out-Null }
Cmd 'fill -11 100 -4 -11 100 0 minecraft:oak_fence_gate[facing=east]' | Out-Null
Say 'foundry zone pasture -21 100 -7 -12 100 3' | Out-Null
$uuid = Text 'data get entity @s UUID'
if ($uuid -notmatch '\[I;\s*([-\d,\s]+)\]') { throw "No player UUID: $uuid" }
$mine = $Matches[1] -replace '\s'
$me = "[I;$mine]"

# Both wait through two adoption passes before anyone tames them.
Cmd 'summon elephant:elephant 6 100 0 {Tags:["t_ele"]}' | Out-Null
Cmd 'summon vulture:vulture 8 100 -8 {Tags:["t_vul"]}' | Out-Null
Ctl wait 200 | Out-Null
try {
    $checks['a wild elephant and vulture are not adopted'] = (Count-Of '@e[tag=t_ele]') -eq 1 -and (Count-Of '@e[tag=t_vul]') -eq 1 -and
        (Count-Of '@e[tag=t_ele,tag=foundry.tamed]') -eq 0 -and (Count-Of '@e[tag=t_vul,tag=foundry.tamed]') -eq 0 -and
        (Friend-Of 't_ele') -eq '' -and (Friend-Of 't_vul') -eq ''
} catch { Note "wild check: $_" }

# A selector's box also catches a body that only overlaps the pen: the animal is in when its whole width is past the gates.
function In-Pen([string] $tag, [double] $half = 2.0) {
    if ((Text "data get entity @e[tag=$tag,limit=1] Pos") -notmatch '\[(-?[\d.]+)d, -?[\d.]+d, (-?[\d.]+)d\]') { return $false }
    $x = [double] $Matches[1]; $z = [double] $Matches[2]
    # A shut gate's near face is at x -10.625: a body flush against it is in.
    $x -ge -21 -and $x -le (-10.625 - $half) -and $z -ge -7 -and $z -lt 4
}
Run-Group 'elephant' 150 {
    if (Count-Of "@e[tag=t_ele,$pen]") { throw 'The elephant already stands in the pasture' }
    foreach ($try in 1..40) {
        Offer 't_ele' 'sugar_cane'
        if ((Friend-Of 't_ele') -ne '') { break }
    }
    $adopted = Wait-Until { (Count-Of '@e[tag=t_ele,tag=foundry.tamed]') -eq 1 } 300 20
    # Where the owner sits in the saved data, for a failed taming check.
    try { Note (Text "data get entity @e[tag=t_ele,limit=1] `"sunrise:attachments`"") } catch { Note "attachments: $_" }
    $checks['the elephant is tamed by its own mod and adopted'] = $adopted -and (Friend-Of 't_ele') -eq $mine -and (Owner-Of 't_ele') -eq 'Colony'
    Say 'foundry animals' | Out-Null
    Cmd 'tp @s @e[tag=t_ele,limit=1]' | Out-Null
    Say 'foundry animal info' | Out-Null
    Cmd 'tp @s 0 101 0' | Out-Null
    $seen = @{ rope = ''; polls = 0 }
    $arrived = Wait-Until {
        $work = "$((Cmd 'foundry jobs').chat -join ' | ') | $((Cmd 'foundry roster').chat -join ' | ')"
        if ($work -match 'Lead the elephant to its pen') { $seen.rope = $Matches[0] }
        if ($seen.polls++ % 10 -eq 0) { Note "elephant at $((Text 'data get entity @e[tag=t_ele,limit=1] Pos') -replace '.*data: '), leashed $((Count-Of '@e[tag=t_ele,nbt={leash:{}}]') -eq 1): $work" }
        In-Pen 't_ele'
    } 1600 20
    Note "rope job seen: '$($seen.rope)'"
    $row = Say 'foundry animals'
    # Walking in by itself is no proof: a handler had the job and the herd list names its pen.
    $checks['the elephant is led into the pasture'] = $adopted -and $arrived -and $seen.rope -ne '' -and $row -match '\(elephant\) \[[^\]]*pen:\d'
    # From outside: a camera beside the pen ends up inside a four-wide body.
    Cmd 'tp @s -5 102 7 135 20' | Out-Null
    Ctl wait 20 | Out-Null
    Evidence-Shot 'look-elephant-in-pasture'
    Say 'foundry menu pens' | Out-Null
    Ctl wait 20 | Out-Null
    Evidence-Shot 'look-pens-page'
    Ctl close | Out-Null
    Try-Cmd 'kill @e[tag=t_ele]'
    # Control for a slow or stuck elephant: a vanilla cow led from the same spot, timed the same way.
    if (-not $arrived -and (Seconds-Left) -gt 250) {
        Cmd 'summon minecraft:cow 6 100 0 {Tags:["t_ctl"]}' | Out-Null
        Cmd 'execute at @e[tag=t_ctl,limit=1] run tp @s ~ ~ ~1' | Out-Null
        Say 'foundry animal tame' | Out-Null
        Cmd 'tp @s 0 101 0' | Out-Null
        $ctl = Wait-Until { In-Pen 't_ctl' 0.45 } 1600 20
        Note "control cow arrived: $ctl, at $((Text 'data get entity @e[tag=t_ctl,limit=1] Pos') -replace '.*data: ')"
        Try-Cmd 'kill @e[tag=t_ctl]'
    }
}

Run-Group 'vulture' 60 {
    Cmd 'tp @s @e[tag=t_vul,limit=1]' | Out-Null
    try { Say 'foundry animal tame' | Out-Null }
    catch { $checks['Foundry does not tame a wild vulture itself'] = "$_" -match 'did not work' -and (Count-Of '@e[tag=t_vul,tag=foundry.tamed]') -eq 0 }
    foreach ($try in 1..10) {
        Offer 't_vul' 'chicken'
        if ((Friend-Of 't_vul') -ne '') { Note 'the vulture took thrown chicken'; break }
    }
    if ((Friend-Of 't_vul') -eq '') {
        Cmd 'item replace entity @s weapon.mainhand with minecraft:chicken 64' | Out-Null
        foreach ($try in 1..30) {
            Cmd 'tp @s @e[tag=t_vul,limit=1]' | Out-Null
            Ctl wait 5 | Out-Null
            $bird = @((Ctl entities 4 vulture:vulture | ConvertFrom-Json).entities | Sort-Object distance)[0]
            if (-not $bird) { Note 'no vulture within 4 blocks to hand the chicken to'; continue }
            Ctl look-at entity $bird.id | Out-Null
            Ctl interact-entity $bird.id | Out-Null
            Ctl wait 10 | Out-Null
            if ((Friend-Of 't_vul') -ne '') { Note 'the vulture took chicken by hand'; break }
        }
    }
    $native = Friend-Of 't_vul'
    Note "vulture friend '$native' at $((Text 'data get entity @e[tag=t_vul,limit=1] Pos') -replace '.*data: '), player at $((Text 'data get entity @s Pos') -replace '.*data: ')"
    $checks['the vulture is tamed by its own mod'] = $native -eq $mine
    $adopted = Wait-Until { (Count-Of '@e[tag=t_vul,tag=foundry.tamed]') -eq 1 } 300 20
    $checks['adoption keeps the vulture owner'] = $checks['the vulture is tamed by its own mod'] -and $adopted -and (Friend-Of 't_vul') -eq $native -and (Owner-Of 't_vul') -eq 'Colony'
    Say 'foundry animals' | Out-Null
    Evidence-Shot 'look-vulture'
}

# One try per animal per 12,000 ticks (scorpion 27%, spider 41% at skill 10): a failed try is repeated on a fresh one.
function Tame-Downed([string] $kind, [string] $tag) {
    foreach ($try in 1..10) {
        if ((Seconds-Left) -lt 100) { Note "$kind : stopped before try $try to leave time for the rest"; break }
        Try-Cmd "kill @e[tag=$tag]"
        # The killed one keeps its tag while it dies, and the commands below would pick it.
        Ctl wait 30 | Out-Null
        # A colonist within reach of the fresh one strikes it dead before it is downed.
        Cmd "tp @e[type=foundry_settlements:colonist,name=$guard] -20 100 -16" | Out-Null
        Cmd "tp @e[type=foundry_settlements:colonist,name=$handler] -20 100 -14" | Out-Null
        Cmd "summon $kind 14 100 8 {Tags:[`"$tag`"],PersistenceRequired:1b}" | Out-Null
        Ctl wait 10 | Out-Null
        Cmd "tp @s @e[tag=$tag,limit=1]" | Out-Null
        Say 'foundry animal down' | Out-Null
        Ctl wait 20 | Out-Null
        if ((Count-Of "@e[tag=$tag,tag=foundry.downed]") -ne 1) { throw "The $kind is not downed" }
        Say 'foundry animal mark tame' | Out-Null
        Cmd 'tp @s 0 108 0' | Out-Null
        $seen = Wait-Until { (Count-Of "@e[tag=$tag,tag=foundry.tamed]") -eq 1 -or (Say "foundry debug animal $tag") -match '"next_tame":[1-9]' } 600 20
        if ((Count-Of "@e[tag=$tag,tag=foundry.tamed]") -eq 1) { Note "$kind tamed on try $try"; return $true }
        if (-not $seen) { Note "$kind : no taming try within 600 ticks: $(Say 'foundry roster')"; break }
    }
    $false
}

if ($scorpions) { Run-Group 'scorpion' 130 {
    # One colonist stands walled in beside the scorpion, the guard starts far off.
    Cmd 'fill -1 100 9 1 102 11 minecraft:glass' | Out-Null
    Cmd 'fill 0 100 10 0 101 10 minecraft:air' | Out-Null
    Cmd "tp @e[type=foundry_settlements:colonist,name=$walled,limit=1] 0.5 100 10.5" | Out-Null
    Cmd "tp @e[type=foundry_settlements:colonist,name=$guard,limit=1] 20 100 -12" | Out-Null
    Cmd "tp @e[type=foundry_settlements:colonist,name=$handler,limit=1] -20 100 -16" | Out-Null
    Cmd 'tp @s 0 108 0' | Out-Null
    Try-Cmd 'setblock 0 107 0 minecraft:glass'
    Cmd 'summon scorpions:scorpion 3 100 10 {Tags:["t_sco"]}' | Out-Null
    Ctl wait 20 | Out-Null
    Note "walled $walled at $((Text "data get entity @e[type=foundry_settlements:colonist,name=$walled,limit=1] Pos") -replace '.*data: '), scorpion at $((Text 'data get entity @e[tag=t_sco,limit=1] Pos') -replace '.*data: '): $((Cmd 'foundry roster').chat -join ' | ')"
    $checks['guard gets the fight job with a colonist walled in'] = Wait-Until { ((Cmd 'foundry roster').chat -join ' | ') -match "$guard \([^|]*Fight the [^|]*scorpion" } 1200 20
    Say 'foundry roster' | Out-Null
    Cmd 'tp @s 3.5 101 16 180 15' | Out-Null
    Ctl wait 10 | Out-Null
    Evidence-Shot 'look-scorpion'
    Cmd 'tp @s 0 108 0' | Out-Null
    Say "foundry priority $guard guard 0" | Out-Null
    $tamed = Tame-Downed 'scorpions:scorpion' 't_sco'
    $checks['a downed scorpion is marked and tamed'] = $tamed -and (Owner-Of 't_sco') -eq 'Colony'
    # The same steps on a vanilla spider, to tell the mod's kind from the rule.
    if ((Seconds-Left) -gt 180) { Note "control spider tamed: $(Tame-Downed 'minecraft:spider' 't_spi')"; Try-Cmd 'kill @e[tag=t_spi]' }
} } else { foreach ($n in 'guard gets the fight job with a colonist walled in', 'a downed scorpion is marked and tamed') { Note "CREATURES157 $n NOT RUN (the scorpion mod is not built for this pin)" } }

# A cow is the control: it is in the Wild and hunting lists where the butterflies are not.
Run-Group 'butterflies' 40 {
    Cmd "tp @e[type=foundry_settlements:colonist] 0 100 -14" | Out-Null
    foreach ($kind in 'elephant:elephant', 'vulture:vulture', 'scorpions:scorpion', 'minecraft:spider') { Try-Cmd "kill @e[type=$kind]" }
    Cmd 'tp @s 0 101 0' | Out-Null
    Cmd 'summon minecraft:cow -6 100 14 {Tags:["t_cow"],NoAI:1b}' | Out-Null
    Cmd 'summon butterflies:butterfly 18 101 16 {Tags:["t_bf"],NoAI:1b,PersistenceRequired:1b}' | Out-Null
    Cmd 'summon butterflies:moth 18 101 17 {Tags:["t_mo"],NoAI:1b,PersistenceRequired:1b}' | Out-Null
    # The mod spawns butterflies of its own: only the tagged pair is counted.
    foreach ($t in 1, 20, 100) { Ctl wait $t | Out-Null; Note "tagged after +$t ticks: $(Count-Of '@e[tag=t_bf]') butterfly, $(Count-Of '@e[tag=t_mo]') moth; all: $(Count-Of '@e[type=butterflies:butterfly]') butterfly, $(Count-Of '@e[type=butterflies:moth]') moth" }
    if ((Count-Of '@e[tag=t_bf]') -ne 1 -or (Count-Of '@e[tag=t_mo]') -ne 1) { throw 'The butterfly or the moth is gone' }
    Cmd 'tp @s 18 100 14' | Out-Null
    Ctl wait 10 | Out-Null
    try { Say 'foundry animal info' | Out-Null } catch { $checks['butterflies have no animal entry'] = "$_" -match 'No animal nearby' }
    Cmd 'tp @s 0 101 0' | Out-Null
    Say 'foundry menu herd' | Out-Null
    Ctl wait 20 | Out-Null
    Press 'Open 1'
    Evidence-Shot 'look-wild-page'
    Press 'ToggleTame 0'
    $list = Say 'foundry animals'
    $checks['the Wild page lists only the cow'] = $list -match '\(cow\) \[wild[^\]]*mark:tame' -and (No-Button 'ToggleTame 1')
    Press 'Slaughter 0'
    $checks['the hunting list takes only the cow'] = (No-Button 'Slaughter 1') -and (Wait-Until { (Say 'foundry jobs') -match 'Hunt the cow' } 200 20) -and
        (Say 'foundry jobs') -notmatch '(?i)hunt the (butterfly|moth)'
    $checks['butterflies are in no colony list'] = $checks['the Wild page lists only the cow'] -and (Say 'foundry animals') -notmatch '(?i)butterfl|moth'
}

foreach ($k in $checks.Keys) { Note ("CREATURES157 $k " + $(if ($checks[$k]) { 'PASS' } else { 'FAIL' })) }
$ok = -not ($checks.Values -contains $false)
