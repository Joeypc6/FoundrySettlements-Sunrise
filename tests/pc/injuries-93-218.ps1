# Part hits, damage types and raider bodies (#93, #218), dot-sourced by the maintainer's game driver in -Mode scenario,
# in a fresh superflat scratch world with an English locale. Outlines, limps and lying down are checked on screenshots.

$evidence = Join-Path $PSScriptRoot '../evidence/injuries'
New-Item -ItemType Directory -Force $evidence | Out-Null
$checks = [ordered]@{}

function Try-Cmd([string] $c) { try { Cmd $c | Out-Null } catch { Note "setup: $_" } }
function Evidence-Shot([string] $label) { Shot $label; Copy-Item "$log.$label.png" "$evidence/$label.png" -Force }
# A marker line in the chat tells the lines of one action from older ones.
function Mark {
    $script:mark = "mark$([Guid]::NewGuid().ToString('N').Substring(0, 8))"
    Cmd "tellraw @s `"$($script:mark)`"" | Out-Null
}
# Hit lines since the last Mark. `messages` lists the newest line first.
function Hits([string] $part) {
    $said = @((Ctl messages 100 | ConvertFrom-Json).chat)
    $from = 0
    while ($from -lt $said.Count -and "$($said[$from])" -notmatch $script:mark) { $from++ }
    if ($from -eq $said.Count) { throw 'The marker line is not in the chat' }
    if (-not $from) { return 0 }
    ([regex]::Matches(($said[0..($from - 1)] -join "`n"), "(?i)Hit $part[^(]*\(organ:")).Count
}
# The wounds of the raider on its saved body: `data get` cuts the body's bytes off, so the world is saved and read.
function Saved-Raider-Wounds {
    Ctl save | Out-Null
    $found = @()
    foreach ($folder in Get-ChildItem -LiteralPath "$instance\saves" -Recurse -Directory -Filter entities) {
        foreach ($file in Get-ChildItem -LiteralPath $folder.FullName -Filter '*.mca') {
            $in = New-Object IO.FileStream($file.FullName, [IO.FileMode]::Open, [IO.FileAccess]::Read, [IO.FileShare]'ReadWrite, Delete')
            try {
                $bytes = New-Object byte[] $in.Length
                $got = 0
                while ($got -lt $bytes.Length) { $n = $in.Read($bytes, $got, $bytes.Length - $got); if ($n -le 0) { break }; $got += $n }
            } finally { $in.Dispose() }
            if ($got -lt 8192) { continue }
            for ($i = 0; $i -lt 4096; $i += 4) {
                $at = (([int] $bytes[$i] -shl 16) -bor ([int] $bytes[$i + 1] -shl 8) -bor [int] $bytes[$i + 2]) * 4096
                if ($at -eq 0) { continue }
                $size = ([int] $bytes[$at] -shl 24) -bor ([int] $bytes[$at + 1] -shl 16) -bor ([int] $bytes[$at + 2] -shl 8) -bor [int] $bytes[$at + 3]
                if ($bytes[$at + 4] -ne 2) { throw "Chunk packed with method $($bytes[$at + 4]), not zlib" }
                $packed = New-Object IO.MemoryStream($bytes, ($at + 7), ($size - 3))
                $plain = New-Object IO.MemoryStream
                $unpack = New-Object IO.Compression.DeflateStream($packed, [IO.Compression.CompressionMode]::Decompress)
                try { $unpack.CopyTo($plain) } finally { $unpack.Dispose() }
                $text = [Text.Encoding]::GetEncoding(28591).GetString($plain.ToArray())
                if ($text.Contains('foundry_raid_probe')) { $found += $text }
            }
        }
    }
    if ($found.Count -ne 1) { throw "The raider is in $($found.Count) saved chunks" }
    $body = [regex]::Match($found[0], '\{"body":\{"parts":.*?"mortal_since":(?:null|\d+)\}', 'Singleline')
    if (-not $body.Success) { return '' }
    @(($body.Value | ConvertFrom-Json).body.parts | ForEach-Object { $part = $_; $part.injuries | Where-Object { $_ } | ForEach-Object { "$($part.kind) $($part.side) $($_.kind)" } }) -join '; '
}
# A colonist who is down or crawling carries that word in its name, so it is selected by a tag set while it stood.
function Sel([string] $n) { "@e[tag=fs_$n,limit=1]" }
function Add-Tag([string] $n) { Cmd "tag @e[type=foundry_settlements:colonist,name=$n,limit=1] add fs_$n" | Out-Null }
function Pos-Of([string] $selector) {
    $text = (Cmd "data get entity $selector Pos").chat -join ' '
    if ($text -notmatch '\[(-?[\d.E-]+)d, (-?[\d.E-]+)d, (-?[\d.E-]+)d\]') { throw "No position: $text" }
    , @([double] $Matches[1], [double] $Matches[2], [double] $Matches[3])
}
# The target faces north, so its left side is west of its centre.
function Strike-At([double[]] $at, [double] $west, [double] $up) {
    Ctl look-at ($at[0] - $west) ($at[1] + $up) $at[2] | Out-Null
    # The server reads the aim from the last movement packet: an attack in the same tick lands where the old aim pointed.
    Ctl wait 3 | Out-Null
    Ctl attack | Out-Null
    Ctl wait 25 | Out-Null
}

foreach ($c in 'gamerule spawn_mobs false', 'gamerule advance_time false', 'time set 1000', 'weather clear', 'difficulty easy', 'gamemode creative', 'effect give @s minecraft:instant_health 1 4') { Try-Cmd $c }
Cmd 'tp @s 0 101 0' | Out-Null
Ctl wait 40 | Out-Null
Try-Cmd 'fill -20 99 -20 20 99 40 minecraft:stone'
Try-Cmd 'fill -20 100 -20 20 112 40 minecraft:air'
Go 0.5 100 0.5 0 15
Say 'foundry found Wounds' | Out-Null
Cmd 'effect give @s minecraft:resistance 600 4 true' | Out-Null
if ((Say 'foundry recruit') -notmatch '(\w+) joined') { throw 'No recruit' }
$ada = $Matches[1]
Add-Tag $ada
Say "foundry needs $ada 100 100" | Out-Null
Try-Cmd "data merge entity $(Sel $ada) {NoAI:1b}"
Cmd "tp $(Sel $ada) 0.5 100 3.5 180 0" | Out-Null
Try-Cmd "item replace entity $(Sel $ada) armor.head with minecraft:iron_helmet"
Try-Cmd 'summon minecraft:cow 3.5 100 4.5 {NoAI:1b}'
Say 'foundry debug hitboxes on' | Out-Null
Ctl wait 30 | Out-Null
Evidence-Shot '01-outlines-helmet'

Try-Cmd 'item replace entity @s weapon.mainhand with minecraft:stick'
Go 0.5 100 1.5 0 15
$ada0 = Pos-Of (Sel $ada)
Mark
Strike-At $ada0 0.31 1.18
Evidence-Shot '02-left-arm'
$checks['a punch on the left arm is reported on the left arm'] = (Hits 'left arm') -gt 0
$checks['the body sheet shows the wound on that arm'] = (Say "foundry body list $ada") -match 'Arm Left:'

Try-Cmd "item replace entity $(Sel $ada) armor.head with minecraft:air"
Ctl wait 20 | Out-Null
Mark
Strike-At $ada0 0.09 1.76
$checks['a punch on the face lands on that eye'] = (Hits 'left eye') -gt 0

Say "foundry body hit $ada frostbite 10 left_hand" | Out-Null
# Read before the bomb: it takes the arm off, and the hand with its frostbite goes too.
$sheet = Say "foundry body list $ada"
Note $sheet
$checks['frostbite shows on the hand or a finger'] = $sheet -match '(Hand|Finger) Left: Frostbite'
Say "foundry body hit $ada bomb 60 left_arm" | Out-Null
$sheet = Say "foundry body list $ada"
Note $sheet
$checks['the bomb tears the arm off or cracks it'] = $sheet -match 'stump|Arm Left: Bomb'
# The torn arm needs a moment to leave the drawn model.
Ctl wait 40 | Out-Null
Evidence-Shot '03-frostbite-bomb'
# The outlines of a crawling colonist lie flat with it.
Say "foundry body heal $ada" | Out-Null
Say "foundry body set $ada left_leg missing" | Out-Null
Say "foundry body set $ada right_leg missing" | Out-Null
Ctl wait 40 | Out-Null
$lies = Pos-Of (Sel $ada)
Go $lies[0] 100 ($lies[2] - 2.5) 0 35
Evidence-Shot '03a-outlines-downed'
Try-Cmd "data merge entity $(Sel $ada) {NoAI:0b}"
# The merge resets the game's pose; the mod lays a downed body down again on its next 200 tick pass.
Ctl wait 220 | Out-Null
$lies = Pos-Of (Sel $ada)
Go $lies[0] 100 ($lies[2] - 2.5) 0 35
Evidence-Shot '03b-outlines-crawling'
Say "foundry body heal $ada" | Out-Null
# She leaves the camp: a colonist fights the raider, and the camp walks a moved one back.
Note (Say "foundry banish $ada")
Ctl wait 40 | Out-Null
Try-Cmd 'kill @e[type=minecraft:cow]'

$spawned = Say 'foundry debug raider barbarian melee'
Note $spawned
$foe = '@e[tag=foundry_raid_probe,limit=1]'
Try-Cmd "data merge entity $foe {NoAI:1b,PersistenceRequired:1b}"
Cmd "tp $foe 0.5 100 3.5 180 0" | Out-Null
Go 0.5 100 1.5 0 30
$at = Pos-Of $foe
Mark
foreach ($n in 1..6) { Strike-At $at 0.11 0.45 }
Note "$(Ctl messages 12)"
$checks['blows on a raider name its legs or feet'] = (Hits '(left|right) (leg|foot)') -gt 0
Try-Cmd "data merge entity $foe {NoAI:0b}"
Ctl wait 30 | Out-Null
$p = Pos-Of $foe
Go $p[0] 100 ($p[2] - 3) 0 25
Evidence-Shot '04-raider-limp-or-down'
$checks['the raider lives on with wounded legs'] = ((Cmd "data get entity $foe Health").chat -join ' ') -match '[1-9][\d.]*f'

# Save and reload: the wounded raider keeps its leg wounds.
$checks['a reload keeps the leg wounds of the raider'] = $false
try {
    $wounds = Saved-Raider-Wounds
    Note "before the reload: $wounds"
    Ctl pause | Out-Null
    Ctl click-button 'Save and Quit' | Out-Null
    Ctl wait-for screen title --timeout 120 | Out-Null
    Ctl open $world | Out-Null
    Ctl wait-for screen playing --timeout 120 | Out-Null
    Ctl wait-ready | Out-Null
    Ctl wait 100 | Out-Null
    Say 'foundry debug hitboxes on' | Out-Null
    $again = Saved-Raider-Wounds
    Note "after the reload: $again"
    $legs = { param($t) @($t -split '; ' | Where-Object { $_ -match '(?i)^(leg|foot|toe)' } | Sort-Object) -join '; ' }
    $checks['a reload keeps the leg wounds of the raider'] = (& $legs $wounds) -ne '' -and (& $legs $again) -eq (& $legs $wounds)
    Go 0.5 100 0.5 0 20
    Evidence-Shot '04b-raider-after-reload'
} catch { Note "reload stopped: $_ ($($_.InvocationInfo.ScriptLineNumber))" }

# A downed raider holds still in the air, so the fall and the arrow each take a fresh one.
function New-Foe {
    Try-Cmd 'kill @e[tag=foundry_raid_probe]'
    Ctl wait 25 | Out-Null
    Note (Say 'foundry debug raider barbarian melee')
    Try-Cmd "data merge entity $foe {PersistenceRequired:1b}"
}
New-Foe
Cmd "tp $foe 0.5 100 6.5 180 0" | Out-Null
Ctl wait 20 | Out-Null
Mark
$at = Pos-Of $foe
Cmd "tp $foe $($at[0]) $($at[1] + 8) $($at[2])" | Out-Null
Ctl wait 60 | Out-Null
$checks['an eight block fall wounds the raider body'] = (Hits '') -gt 0

New-Foe
Try-Cmd "data merge entity $foe {NoAI:1b}"
Cmd "tp $foe 0.5 100 6.5 180 0" | Out-Null
Try-Cmd 'item replace entity @s weapon.mainhand with minecraft:bow[minecraft:enchantments={"minecraft:flame":1}]'
Try-Cmd 'give @s minecraft:arrow 16'
Go 0.5 100 0.5 0 5
$at = Pos-Of $foe
Mark
Ctl look-at $at[0] ($at[1] + 1.2) $at[2] | Out-Null
Ctl mouse right down | Out-Null
Ctl wait 25 | Out-Null
Ctl mouse right up | Out-Null
Ctl wait 30 | Out-Null
Evidence-Shot '05-burning-arrow'
$named = (Hits '') -gt 0
# Only a burning arrow leaves a burn beside its stab: nothing else before this burned the raider.
$checks['a burning arrow names the struck part'] = $false
try { $checks['a burning arrow names the struck part'] = $named -and (Saved-Raider-Wounds) -match '(?i) burn' } catch { Note "arrow: $_" }
Try-Cmd "kill $foe"

$checks['a raid on 24 colonists keeps 20 ticks a second'] = $false
try {
# Raiders start up to a hundred blocks off and need ground at the camp's height there.
Cmd 'fill -88 99 -88 88 99 88 minecraft:stone' | Out-Null
# Raiders pick their start from the camp's buildings, so it needs one.
foreach ($topic in 'metallurgy', 'smith') { Try-Cmd "foundry learn $topic" }
Finish-Hut 'smith_hut' 10 99 -10 0 -1 100 0 | Out-Null
foreach ($n in 1..24) { Say 'foundry recruit' | Out-Null }
$raid = Say 'foundry debug raid now 24'
Note $raid
Try-Cmd 'gamemode spectator'
Go 0.5 118 -24 0 35
# The tick time counts only with raiders at the camp: they wait 3000 ticks at their fires, then march.
$kinds = '^foundry_settlements:(amazon|amazonchief|amazonspearman|archerbarbarian|archermummy|archerpirate|barbarian|chiefbarbarian|chiefpirate|mummy|norsemenarcher|norsemenchief|pharao|pirate|shieldmaiden)$'
$near = 0
$said = -1
$march = [Diagnostics.Stopwatch]::StartNew()
while ($near -lt 4 -and $march.Elapsed.TotalSeconds -lt 240) {
    Ctl wait 40 | Out-Null
    $all = @((Ctl entities 200 | ConvertFrom-Json).entities | Where-Object { $_.type -match $kinds })
    $away = @($all | ForEach-Object { [math]::Sqrt([math]::Pow($_.pos[0] - 0.5, 2) + [math]::Pow($_.pos[2] - 0.5, 2)) } | Sort-Object)
    $near = @($away | Where-Object { $_ -lt 40 }).Count
    if ([int] ($march.Elapsed.TotalSeconds / 15) -ne $said) { $said = [int] ($march.Elapsed.TotalSeconds / 15); Note "march $([int] $march.Elapsed.TotalSeconds) s: $($all.Count) raiders seen, $near within 40 blocks, nearest $(if ($away) { [int] $away[0] } else { '-' }), farthest $(if ($away) { [int] $away[-1] } else { '-' })" }
}
Ctl wait 100 | Out-Null
$tick = (Cmd 'tick query').chat -join ' '
Note "$near raiders within 40 blocks of the camp after $([int] $march.Elapsed.TotalSeconds) s"
Note $tick
Evidence-Shot '06-raid-24'
Try-Cmd 'gamemode creative'
$checks['a raid on 24 colonists keeps 20 ticks a second'] = $near -ge 4 -and $raid -match 'started' -and $tick -match 'per tick: ([\d.]+) ?ms' -and [double] $Matches[1] -lt 50
} catch { Note "raid: $_ ($($_.InvocationInfo.ScriptLineNumber))" }
Say 'foundry debug hitboxes off' | Out-Null

foreach ($k in $checks.Keys) { Note ("INJURIES $k " + $(if ($checks[$k]) { 'PASS' } else { 'FAIL' })) }
$ok = -not ($checks.Values -contains $false)
