# #157, one real attack of a scorpion and of a vanilla spider on a held colonist: the body sheet must show a stab for the
# sting and a bite for the spider. Dot-sourced by the maintainer's game driver in -Mode scenario with Scorpions installed. A mob that
# does not start by itself is hit once by the colonist and then answers with its own attack.

function Text([string] $c) { (Cmd $c).chat -join ' ' }
function Try-Cmd([string] $c) { try { Cmd $c | Out-Null } catch { Note "setup: $_" } }
function Health-Of([string] $name) {
    if ((Text "data get entity @e[type=foundry_settlements:colonist,name=$name,limit=1] Health") -notmatch 'data: ([\d.]+)f') { throw "No health for $name" }
    [double] $Matches[1]
}
function Kinds([string] $name) {
    $sheet = (Cmd "foundry body list $name").chat -join ' | '
    Note "$name body: $sheet"
    @([regex]::Matches($sheet, '(?i)\b(bite|bruise|blunt|cut|stab|scratch)\b') | ForEach-Object { $_.Value.ToLower() } | Sort-Object -Unique) -join ','
}
# One attacker against one held colonist, gone after its first hit.
function Attack([string] $mob, [string] $name, [int] $x) {
    Cmd "execute as @e[type=foundry_settlements:colonist,name=$name,limit=1] run data merge entity @s {NoAI:1b}" | Out-Null
    Cmd "tp @e[type=foundry_settlements:colonist,name=$name] $x 100 10" | Out-Null
    Ctl wait 20 | Out-Null
    $before = Health-Of $name
    # Its own tag: a killed attacker stays in the world as a body and keeps its tags.
    $tag = "t_$($mob -replace '.*:')"
    Cmd "summon $mob $($x + 1.6) 100 10 {Tags:[`"$tag`"],PersistenceRequired:1b}" | Out-Null
    $hit = Wait-Until { (Health-Of $name) -lt $before } 200 5
    if (-not $hit) {
        Note "$mob did not start by itself; the colonist hits it once"
        foreach ($try in 1..5) {
            # What the game says about the mob, for a poke it refuses or does not answer.
            foreach ($field in 'Health', 'Pos') {
                try { Note (Text "data get entity @e[tag=$tag,limit=1] $field") } catch { Note "$field : $_" }
            }
            try {
                Cmd "damage @e[tag=$tag,limit=1] 1 minecraft:mob_attack by @e[type=foundry_settlements:colonist,name=$name,limit=1]" | Out-Null
                Note "$mob was hit on try $try"
                $hit = Wait-Until { (Health-Of $name) -lt $before } 300 5
                break
            } catch { Note "poke $try refused: $_" }
            Ctl wait 40 | Out-Null
            if ((Health-Of $name) -lt $before) { $hit = $true; break }
        }
    }
    Cmd "tp @s $($x + 0.8) 101.5 13.5 180 25" | Out-Null
    Ctl wait 5 | Out-Null
    Shot "look-sting-$($mob -replace '.*:')"
    Cmd "kill @e[tag=$tag]" | Out-Null
    Ctl wait 20 | Out-Null
    Note "$mob against $name : hit $hit, health $before -> $(Health-Of $name)"
    if ($hit) { Kinds $name } else { '' }
}

foreach ($c in 'gamerule spawn_mobs false', 'time set 18000', 'gamerule advance_time false', 'weather clear', 'difficulty easy', 'gamemode creative') { Try-Cmd $c }
Cmd 'tp @s 0 101 0' | Out-Null
Ctl wait 40 | Out-Null
Cmd 'fill -16 99 -4 20 99 20 minecraft:grass_block' | Out-Null
Go 0.5 100 0.5 0 0
Say 'foundry found StingTest' | Out-Null
Say 'foundry learn outpost' | Out-Null
$names = foreach ($i in 1..2) {
    $joined = Say 'foundry recruit'
    if ($joined -notmatch '(\w+) joined') { throw "No recruit: $joined" }
    $Matches[1]
}
foreach ($n in $names) { Say "foundry needs $n 100 100" | Out-Null }
$spider = Attack 'minecraft:spider' $names[0] -10
$sting = Attack 'scorpions:scorpion' $names[1] 10
Note "kinds: spider '$spider', scorpion '$sting'"
$checks = [ordered]@{
    'the spider lands a real attack' = $spider -ne ''
    'the scorpion lands a real attack' = $sting -ne ''
    'the spider bite is recorded as a bite and the sting as a stab' = $spider -eq 'bite' -and $sting -eq 'stab'
}
foreach ($k in $checks.Keys) { Note ("STING157 $k " + $(if ($checks[$k]) { 'PASS' } else { 'FAIL' })) }
$ok = @($checks.Values | Where-Object { -not $_ }).Count -eq 0
