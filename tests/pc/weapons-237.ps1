# Material weapons and bows in use (#237, #497), dot-sourced by the maintainer's game driver in a fresh superflat scratch
# world with an English locale. Steps for a person: ../recipes/weapons-237.md. A check starts as FAIL and passes only on
# what a command, the overlay's chat line or the saved world says.

$evidence = Join-Path $PSScriptRoot '../evidence/weapons-237'
New-Item -ItemType Directory -Force $evidence | Out-Null
$clock = [Diagnostics.Stopwatch]::StartNew()
$wallLimit = New-TimeSpan -Seconds 510
$ns = 'foundry_settlements'
$checks = [ordered]@{}
foreach ($k in 'steel axe: the saved body reads back empty before a blow', 'steel axe: ten blows landed on the armoured raider',
    'steel axe: a cut wound', 'steel axe: a bruise wound', 'steel axe: the armour stopped or halved a blow',
    'steel axe: every Hit line names the wound on the body',
    'smith: steel and sticks in stock, no weapon, the guard unarmed', 'smith: the guard holds a steel spear or longsword',
    'smith: the stock paid for that weapon',
    'fletcher: leather, string and arrows in stock, no bow, the hunter unarmed', 'fletcher: the hunter holds the short bow',
    'fletcher: the stock paid for that bow') { $checks[$k] = $false }

function Try-Cmd([string] $c) { try { Cmd $c | Out-Null } catch { Note "setup: $_" } }
function Evidence-Shot([string] $label) { Shot $label; Copy-Item "$log.$label.png" "$evidence/$label.png" -Force }
# A colonist who is down or crawling carries that word in its name, so it is selected by a tag set while it stood.
function Sel([string] $n) { "@e[tag=fs_$n,limit=1]" }
function Add-Tag([string] $n) { Cmd "tag @e[type=foundry_settlements:colonist,name=$n,limit=1] add fs_$n" | Out-Null }
function Pos-Of([string] $selector) {
    $text = (Cmd "data get entity $selector Pos").chat -join ' '
    if ($text -notmatch '\[(-?[\d.E-]+)d, (-?[\d.E-]+)d, (-?[\d.E-]+)d\]') { throw "No position: $text" }
    , @([double] $Matches[1], [double] $Matches[2], [double] $Matches[3])
}
function Time-Left { $clock.Elapsed -lt $wallLimit }

# ---- 1. A steel axe on an armoured raider: the overlay's line against the wound in the saved body.

$foe = '@e[tag=foundry_raid_probe,limit=1]'
$wounds = @{ cut = 'Cut'; bruise = 'Blunt' }

# The overlay's lines while $act runs. A marker line in the chat tells old lines from new ones.
function Blows([scriptblock] $act) {
    $mark = "mark$([Guid]::NewGuid().ToString('N').Substring(0, 8))"
    Cmd "tellraw @s `"$mark`"" | Out-Null
    & $act
    Ctl wait 5 | Out-Null
    # `messages` lists the newest line first, so the lines after the marker stand before it.
    $said = @((Ctl messages 100 | ConvertFrom-Json).chat)
    $from = 0
    while ($from -lt $said.Count -and "$($said[$from])" -notmatch $mark) { $from++ }
    if ($from -eq $said.Count) { throw 'The marker line is not in the chat' }
    $text = if ($from) { $said[($from - 1)..0] -join "`n" } else { '' }
    , @([regex]::Matches($text, 'Hit [^(]+\(organ: [^)]*\): ([^,]+), armour (\w+), [\d.]+ health lost'))
}
# Every saved chunk of entities, unpacked, as one-byte text.
function Saved-Entity-Chunks {
    foreach ($folder in Get-ChildItem -LiteralPath "$instance\saves" -Recurse -Directory -Filter entities) {
        foreach ($file in Get-ChildItem -LiteralPath $folder.FullName -Filter '*.mca') {
            $in = New-Object IO.FileStream($file.FullName, [IO.FileMode]::Open, [IO.FileAccess]::Read, [IO.FileShare]'ReadWrite, Delete')
            try {
                $bytes = New-Object byte[] $in.Length
                $got = 0
                while ($got -lt $bytes.Length) {
                    $n = $in.Read($bytes, $got, $bytes.Length - $got)
                    if ($n -le 0) { break }
                    $got += $n
                }
            } finally { $in.Dispose() }
            if ($got -lt 8192) { continue }
            for ($i = 0; $i -lt 4096; $i += 4) {
                $at = (([int] $bytes[$i] -shl 16) -bor ([int] $bytes[$i + 1] -shl 8) -bor [int] $bytes[$i + 2]) * 4096
                if ($at -eq 0) { continue }
                $size = ([int] $bytes[$at] -shl 24) -bor ([int] $bytes[$at + 1] -shl 16) -bor ([int] $bytes[$at + 2] -shl 8) -bor [int] $bytes[$at + 3]
                if ($bytes[$at + 4] -ne 2) { throw "Chunk packed with method $($bytes[$at + 4]), not zlib" }
                # The first two bytes are the zlib header.
                $packed = New-Object IO.MemoryStream($bytes, ($at + 7), ($size - 3))
                $plain = New-Object IO.MemoryStream
                $unpack = New-Object IO.Compression.DeflateStream($packed, [IO.Compression.CompressionMode]::Decompress)
                try { $unpack.CopyTo($plain) } finally { $unpack.Dispose() }
                [Text.Encoding]::GetEncoding(28591).GetString($plain.ToArray())
            }
        }
    }
}
# The kinds of the wounds on the raider's saved body. `data get` cuts the body's bytes off after 128, so the world is
# saved and the file read. Throws when the raider is not in it, so an unread body never looks like an unhurt one.
function Raider-Wounds {
    Ctl save | Out-Null
    $chunk = @(Saved-Entity-Chunks | Where-Object { $_.Contains('foundry_raid_probe') })
    if ($chunk.Count -ne 1) { throw "The raider is in $($chunk.Count) saved chunks" }
    $bodies = [regex]::Matches($chunk[0], '\{"body":\{"parts":.*?"mortal_since":(?:null|\d+)\}', 'Singleline')
    if ($bodies.Count -gt 1) { throw "$($bodies.Count) saved bodies" }
    if ($bodies.Count -eq 0) { return , @() }
    $body = $bodies[0].Value | ConvertFrom-Json
    # A stump is what a lost part leaves, not the blow's own wound.
    , @($body.body.parts | ForEach-Object { $_.injuries } | Where-Object { $_ -and $null -eq $_.stump_of } | ForEach-Object { $_.kind })
}
# A new unhurt raider in full iron at 0.5 100 4.5, so its body holds the wounds of one blow only.
function New-Raider {
    Try-Cmd "kill $foe"
    Ctl wait 25 | Out-Null
    Try-Cmd 'kill @e[type=minecraft:item]'
    Cmd 'foundry debug raider barbarian melee' | Out-Null
    Cmd "data merge entity $foe {NoAI:1b,PersistenceRequired:1b}" | Out-Null
    Cmd "attribute $foe minecraft:max_health base set 200" | Out-Null
    Cmd "data merge entity $foe {Health:200f}" | Out-Null
    foreach ($piece in 'head helmet', 'chest chestplate', 'legs leggings', 'feet boots') {
        $slot, $name = $piece -split ' '
        Cmd "item replace entity $foe armor.$slot with minecraft:iron_$name" | Out-Null
    }
    Cmd "tp $foe 0.5 100 4.5 180 0" | Out-Null
    Ctl wait 10 | Out-Null
    # A new raider cannot be hurt for 40 ticks (spawn protection, Resistance V): a blow in that time leaves no wound.
    if (-not (Wait-Until { try { Cmd "data get entity $foe active_effects" | Out-Null; $false } catch { "$_" -match 'Found no elements' } } 400 5)) { throw 'The spawn protection never ran out' }
}

Flat-Site
Try-Cmd 'gamemode creative'
Try-Cmd 'difficulty easy'
$landed = 0; $agree = 0; $cuts = 0; $bruises = 0; $stopped = 0
try {
    Go 0.5 100 2.5 0 10
    Cmd "item replace entity @s weapon.mainhand with $ns`:steel_axe" | Out-Null
    Say 'foundry debug hitboxes on' | Out-Null
    New-Raider
    Note ((Cmd "data get entity $foe equipment").chat -join ' ')
    $checks['steel axe: the saved body reads back empty before a blow'] = (Raider-Wounds).Count -eq 0
    # One blow in three is blunt, the others sharp. Iron (0.74 sharp, less the axe's 0.196) deflects a sharp blow 27 times
    # in 100 and halves it into a bruise as often, so a blow leaves a cut about 30 times in 100 and a bruise about 45.
    # Thirty blows without a cut: about 1 in 45000. The loop ends after ten blows once it has seen all it looks for.
    foreach ($n in 1..30) {
        if ($n -gt 1) { New-Raider }
        $at = Pos-Of $foe
        $lines = Blows {
            Ctl look-at $at[0] ($at[1] + 1.1) $at[2] | Out-Null
            Ctl wait 3 | Out-Null
            Ctl attack | Out-Null
            Ctl wait 5 | Out-Null
        }
        if ($n -eq 1) { Evidence-Shot '10-raider-hit' }
        if ($lines.Count -eq 0) { Note "blow ${n}: no Hit line"; continue }
        $landed++
        $type = $lines[0].Groups[1].Value
        $armour = $lines[0].Groups[2].Value
        $found = Raider-Wounds
        $wrong = @($found | Where-Object { $_ -ne $wounds[$type] })
        $fits = $lines.Count -eq 1 -and $wounds.ContainsKey($type) -and $wrong.Count -eq 0 -and (($armour -eq 'deflected') -eq ($found.Count -eq 0))
        if ($fits) { $agree++ }
        if ($armour -ne 'penetrated') { $stopped++ }
        if ($found -contains 'Cut') { $cuts++ }
        if ($found -contains 'Blunt') { $bruises++ }
        Note "blow ${n}: $($lines[0].Value) | wounds: $($found -join ', ') | $(if ($fits) { 'agree' } else { 'DISAGREE' })"
        if (($landed -ge 10 -and $cuts -and $bruises -and $stopped) -or $clock.Elapsed.TotalSeconds -gt 170) { break }
    }
    Note "steel axe: $landed blows, $agree agree, $cuts cut, $bruises bruised, armour told on $stopped"
} catch { Note "steel axe ERROR: $_ ($($_.InvocationInfo.ScriptLineNumber))"; $agree = -1 }
$checks['steel axe: ten blows landed on the armoured raider'] = $landed -ge 10
$checks['steel axe: a cut wound'] = $cuts -gt 0
$checks['steel axe: a bruise wound'] = $bruises -gt 0
$checks['steel axe: the armour stopped or halved a blow'] = $stopped -gt 0
$checks['steel axe: every Hit line names the wound on the body'] = $landed -gt 0 -and $agree -eq $landed
Try-Cmd 'foundry debug hitboxes off'
Try-Cmd "kill $foe"
Try-Cmd 'difficulty peaceful'
Try-Cmd 'item replace entity @s weapon.mainhand with minecraft:air'
Ctl wait 25 | Out-Null
Try-Cmd 'kill @e[type=minecraft:item]'

# ---- 2 and 3. A smith arms a guard, a fletcher's hut arms a hunter. The stock is read before the one who needs the
# weapon is hired, and nobody is given a weapon.

$chest = '-1 100 0'
function Chest-Data { (Cmd "data get block $chest").chat -join ' ' }
function Stored([string] $item) {
    $sum = 0
    foreach ($m in [regex]::Matches((Chest-Data), '\{[^{}]*\}')) {
        if ($m.Value.Contains("`"$item`"") -and $m.Value -match 'count: (\d+)') { $sum += [int] $Matches[1] }
    }
    $sum
}
# What the colonist holds, '' for nothing. A colonist that cannot be found throws.
function Hand-Of([string] $n) {
    Pos-Of (Sel $n) | Out-Null
    try { (Cmd "data get entity $(Sel $n) equipment.mainhand").chat -join ' ' } catch {
        if ("$_" -notmatch 'no elements') { throw }
        ''
    }
}
function Look-At-Colonist([string] $n, [string] $label) {
    try {
        # Stilled, and seen from the front on the side of the weapon hand.
        Cmd 'tick freeze' | Out-Null
        $p = Pos-Of (Sel $n)
        $turn = (Cmd "data get entity $(Sel $n) Rotation[0]").chat -join ' '
        if ($turn -notmatch ':\s*(-?[\d.]+)f') { throw "No rotation: $turn" }
        $a = [double] $Matches[1] * [Math]::PI / 180
        $x = $p[0] - 1.8 * [Math]::Sin($a) - 1.0 * [Math]::Cos($a)
        $z = $p[2] + 1.8 * [Math]::Cos($a) - 1.0 * [Math]::Sin($a)
        Go $x $p[1] $z ([Math]::Atan2($x - $p[0], $p[2] - $z) * 180 / [Math]::PI) 18
        Evidence-Shot $label
    } catch { Note "shot ${label}: $_" } finally { Try-Cmd 'tick unfreeze' }
}
function Fill-Slot([int] $slot, [string] $item) { Cmd "item replace block $chest container.$slot with $item" | Out-Null }

$guard = ''
$camp = $false
try {
    Cmd "setblock $chest minecraft:chest" | Out-Null
    Go 0.5 100 -3.5 0 10
    Say 'foundry found Arms' | Out-Null
    foreach ($topic in 'metallurgy', 'smith', 'fletcher', 'hunt') { Try-Cmd "foundry learn $topic" }
    $names = @(foreach ($i in 1..4) {
        $joined = Say 'foundry recruit'
        if ($joined -notmatch '(\w+) joined') { throw "No recruit: $joined" }
        $Matches[1]
    })
    foreach ($n in $names) { Add-Tag $n }
    $smith, $guard, $fletcher, $hunter = $names
    foreach ($n in $names) { Say "foundry needs $n 100 100" | Out-Null }
    # The camp sews clothes for whoever can, from the same leather and string the bow needs.
    foreach ($n in $names) { Say "foundry priority $n tailor 0" | Out-Null }
    Finish-Hut 'smith_hut' 10 99 -10 0 -1 100 0 | Out-Null
    Finish-Hut 'guard_hut' -10 99 -10 0 -1 100 0 | Out-Null
    Say "foundry hire $smith smith" | Out-Null
    Say "foundry zone stockpile $chest $chest" | Out-Null
    Fill-Slot 0 "$ns`:steel 8"
    Fill-Slot 1 'minecraft:stick 64'
    # The camp must have scanned its tables and its store.
    Ctl wait 200 | Out-Null
    $camp = $true

    $steel = Stored "$ns`:steel"; $sticks = Stored 'minecraft:stick'
    $hand = Hand-Of $guard
    Note "smith, before: $(Chest-Data) | $guard holds: '$hand'"
    $checks['smith: steel and sticks in stock, no weapon, the guard unarmed'] = $steel -eq 8 -and $sticks -eq 64 -and $hand -eq '' -and (Chest-Data) -notmatch 'steel_'
    Say "foundry hire $guard guard" | Out-Null
    $made = ''
    for ($spent = 0; $spent -lt 2400 -and (Time-Left); $spent += 20) {
        if ((Hand-Of $guard) -match "$ns`:steel_(spear|longsword)") { $made = $Matches[1]; break }
        Ctl wait 20 | Out-Null
    }
    # Steel and sticks of the recipe.
    $cost = @{ spear = @(1, 2); longsword = @(2, 1) }[$made]
    $steelLeft = Stored "$ns`:steel"; $sticksLeft = Stored 'minecraft:stick'
    Note "smith, after $spent ticks: $(Chest-Data) | $guard holds: '$(Hand-Of $guard)'"
    Note (Say 'foundry roster')
    $checks['smith: the guard holds a steel spear or longsword'] = $made -ne ''
    $checks['smith: the stock paid for that weapon'] = $made -ne '' -and ($steel - $steelLeft) -ge $cost[0] -and ($sticks - $sticksLeft) -ge $cost[1]
    Look-At-Colonist $guard '20-guard-armed'
} catch { Note "smith ERROR: $_ ($($_.InvocationInfo.ScriptLineNumber))" }

try {
    if (-not $camp) { throw 'No camp with a smith to go on with' }
    # A guard with no melee weapon would take the bow.
    if (-not $checks['smith: the guard holds a steel spear or longsword']) {
        Try-Cmd "foundry fire $guard"
        Try-Cmd "foundry priority $guard guard 0"
    }
    Go 0.5 100 -3.5 0 10
    Finish-Hut 'hunt_hut' -10 99 8 0 -1 100 0 | Out-Null
    Finish-Hut 'medievaloak.fletcher1' 10 100 10 0 -1 100 0 | Out-Null
    Note (Say 'foundry workplaces')
    Say "foundry hire $fletcher craft" | Out-Null
    # Enough for two short bows, and no iron for a better one.
    Fill-Slot 10 'minecraft:leather 4'
    Fill-Slot 11 'minecraft:string 8'
    Fill-Slot 12 'minecraft:arrow 16'
    Ctl wait 100 | Out-Null

    $leather = Stored 'minecraft:leather'; $string = Stored 'minecraft:string'; $arrows = Stored 'minecraft:arrow'
    $hand = Hand-Of $hunter
    Note "fletcher, before: $(Chest-Data) | $hunter holds: '$hand'"
    $checks['fletcher: leather, string and arrows in stock, no bow, the hunter unarmed'] = $leather -eq 4 -and $string -eq 8 -and $arrows -eq 16 -and $hand -eq '' -and (Chest-Data) -notmatch 'bow'
    Say "foundry hire $hunter hunt" | Out-Null
    $held = $false
    for ($spent = 0; $spent -lt 2400 -and (Time-Left); $spent += 20) {
        if ((Hand-Of $hunter).Contains("`"$ns`:short_bow`"")) { $held = $true; break }
        Ctl wait 20 | Out-Null
    }
    $leatherLeft = Stored 'minecraft:leather'; $stringLeft = Stored 'minecraft:string'
    Note "fletcher, after $spent ticks: $(Chest-Data) | $hunter holds: '$(Hand-Of $hunter)'"
    Note (Say 'foundry roster')
    $checks['fletcher: the hunter holds the short bow'] = $held
    $checks['fletcher: the stock paid for that bow'] = $held -and ($leather - $leatherLeft) -ge 2 -and ($string - $stringLeft) -ge 4
    Look-At-Colonist $hunter '30-hunter-armed'
} catch { Note "fletcher ERROR: $_ ($($_.InvocationInfo.ScriptLineNumber))" }

foreach ($k in $checks.Keys) { Note ("WEAPONS $k " + $(if ($checks[$k]) { 'PASS' } else { 'FAIL' })) }
$ok = -not ($checks.Values -contains $false)
