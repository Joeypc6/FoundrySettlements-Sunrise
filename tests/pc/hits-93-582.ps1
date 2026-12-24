# The rest of the part-hit proof (#93) and a raider's broken arm (#582), dot-sourced by the maintainer's game driver in
# a fresh superflat scratch world with an English locale. Every blow is read from the overlay's "Hit ..." chat lines.

$checks = [ordered]@{}

function Try-Cmd([string] $c) { try { Cmd $c | Out-Null } catch { Note "setup: $_" } }
# A colonist who is down or crawling carries that word in its name, so it is selected by a tag set while it stood.
function Sel([string] $n) { "@e[tag=fs_$n,limit=1]" }
function Add-Tag([string] $n) { Cmd "tag @e[type=foundry_settlements:colonist,name=$n,limit=1] add fs_$n" | Out-Null }
# The blows reported while $act runs. A marker line in the chat tells old lines from new ones.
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
    $lines = @([regex]::Matches($text, 'Hit [^(]+\(organ: [^)]*\): [^,]+, armour \w+, [\d.]+ health lost') | ForEach-Object { $_.Value })
    foreach ($l in $lines) { Note $l }
    , $lines
}
function Pos-Of([string] $selector) {
    $text = (Cmd "data get entity $selector Pos").chat -join ' '
    if ($text -notmatch '\[(-?[\d.E-]+)d, (-?[\d.E-]+)d, (-?[\d.E-]+)d\]') { throw "No position: $text" }
    , @([double] $Matches[1], [double] $Matches[2], [double] $Matches[3])
}
# The target faces north, so its left side is west of its centre.
function Look([double[]] $at, [double] $west, [double] $up) { Ctl look-at ($at[0] - $west) ($at[1] + $up) $at[2] | Out-Null }
function Strike([double[]] $at, [double] $west, [double] $up) {
    Look $at $west $up
    Ctl attack | Out-Null
    Ctl wait 25 | Out-Null
}
function Hold([string] $item) {
    Try-Cmd "item replace entity @s weapon.mainhand with $item"
    Ctl wait 10 | Out-Null
}
function Shoot-Bow([double[]] $at, [double] $west, [double] $up) {
    Look $at $west $up
    Ctl mouse right down | Out-Null
    Ctl wait 25 | Out-Null
    Ctl mouse right up | Out-Null
    Ctl wait 20 | Out-Null
}
function Shoot-Crossbow([double[]] $at, [double] $west, [double] $up) {
    Hold 'minecraft:crossbow[minecraft:charged_projectiles=[{id:"minecraft:arrow"}]]'
    Look $at $west $up
    Ctl mouse right down | Out-Null
    Ctl wait 2 | Out-Null
    Ctl mouse right up | Out-Null
    Ctl wait 20 | Out-Null
}
# Spawns a probe raider alone: a killed one stays a second, and a selector would then pick either of the two.
function New-Raider([string] $role) {
    Try-Cmd 'kill @e[tag=foundry_raid_probe]'
    $gone = Wait-Until {
        try { Cmd 'execute if entity @e[tag=foundry_raid_probe]' | Out-Null; $false } catch {
            if ("$_" -notmatch 'Test failed') { throw }
            $true
        }
    } 100 10
    if (-not $gone) { throw 'An earlier probe raider is still there' }
    Note (Say "foundry debug raider barbarian $role")
    Try-Cmd "data merge entity $foe {NoAI:1b,PersistenceRequired:1b}"
    Try-Cmd "attribute $foe minecraft:max_health base set 1000"
    Try-Cmd "data merge entity $foe {Health:1000f}"
}
$foe = '@e[tag=foundry_raid_probe,limit=1]'
function Heal([string] $n) {
    Say "foundry body heal $n" | Out-Null
    Try-Cmd "effect give $(Sel $n) minecraft:instant_health 1 10 true"
    Ctl wait 12 | Out-Null
}

foreach ($c in 'gamerule spawn_mobs false', 'gamerule advance_time false', 'time set 1000', 'weather clear', 'difficulty easy', 'gamemode creative') { Try-Cmd $c }
Cmd 'tp @s 0 101 0' | Out-Null
Ctl wait 40 | Out-Null
Try-Cmd 'fill -20 99 -20 20 99 40 minecraft:stone'
Try-Cmd 'fill -20 100 -20 20 108 40 minecraft:air'
Go 0.5 100 0.5 0 0
Say 'foundry found Hits' | Out-Null
if ((Say 'foundry recruit') -notmatch '(\w+) joined') { throw 'No recruit' }
$ada = $Matches[1]
Add-Tag $ada
Try-Cmd 'give @s minecraft:arrow 64'
Say "foundry needs $ada 100 100" | Out-Null
Try-Cmd "data merge entity $(Sel $ada) {NoAI:1b}"
# One full bolt can destroy an organ and kill; the struck part is read the same from a softened blow.
Try-Cmd "effect give $(Sel $ada) minecraft:resistance 900 3 true"
Cmd "tp $(Sel $ada) 0.5 100 4.5 180 0" | Out-Null
Say 'foundry debug hitboxes on' | Out-Null
Ctl wait 20 | Out-Null
$at = Pos-Of (Sel $ada)

# 1. A bow and a crossbow on foot, torso and head.
# A right click within five blocks opens the colonist's window instead of drawing, so every shot is made from six off.
Go 0.5 100 -1.5 0 0
$spots = [ordered]@{ foot = @(0.11, 0.18, 'foot|toe'); torso = @(0.0, 1.1, 'torso|chest|spine|pelvis|rib'); head = @(0.0, 1.78, 'head|eye|jaw|nose|ear|brain') }
foreach ($weapon in 'bow', 'crossbow') {
    foreach ($spot in $spots.Keys) {
        $west, $up, $words = $spots[$spot]
        Heal $ada
        if ($weapon -eq 'bow') { Hold 'minecraft:bow' }
        $lines = Blows { if ($weapon -eq 'bow') { Shoot-Bow $at $west $up } else { Shoot-Crossbow $at $west $up } }
        $checks["$weapon on the $spot"] = [bool] ($lines | Where-Object { $_ -match "(?i)^Hit [^(]*($words)" })
    }
}
Shot 'hits-crossbow'

# 2. Only a helmet: it guards the head, wears alone, and the torso is bare.
Try-Cmd "item replace entity $(Sel $ada) armor.head with minecraft:iron_helmet"
Go 0.5 100 2.5 0 0
$head = @(); $torso = @()
foreach ($item in 'minecraft:iron_sword', 'minecraft:mace') {
    Hold $item
    foreach ($n in 1..4) {
        Heal $ada
        $head += Blows { Strike $at 0.0 1.62 }
        Heal $ada
        $torso += Blows { Strike $at 0.0 1.1 }
    }
}
Go 0.5 100 -1.5 0 0
foreach ($n in 1..4) {
    Heal $ada
    $head += Blows { Shoot-Crossbow $at 0.0 1.78 }
    Heal $ada
    $torso += Blows { Shoot-Crossbow $at 0.0 1.1 }
}
$onHead = @($head | Where-Object { $_ -match '(?i)^Hit [^(]*(head|eye|jaw|nose|ear|brain)' })
$onTorso = @($torso | Where-Object { $_ -match '(?i)^Hit [^(]*(torso|chest|spine|pelvis|rib)' })
Note "helmet only: $($onHead.Count) blows on the head, $($onTorso.Count) on the torso"
$checks['the helmet deflects or reduces blows on the head'] = [bool] ($onHead -match 'armour (deflected|reduced)')
$checks['nothing shields the bare torso'] = $onTorso.Count -gt 0 -and -not ($onTorso -match 'armour (deflected|reduced)')
$worn = (Cmd "data get entity $(Sel $ada) equipment.head").chat -join ' '
Note $worn
$checks['the helmet is worn'] = $worn -match 'damage"?: [1-9]'

# Spread: one mace blow on the left foot also bruises the leg it hangs on (an arm has no parent part).
$spread = $false
# Unsoftened from here, so that the leg's share is at least one health.
Try-Cmd "effect clear $(Sel $ada)"
Go 0.5 100 2.5 0 0
Hold 'minecraft:mace'
foreach ($n in 1..6) {
    Heal $ada
    $lines = Blows { Strike $at 0.11 0.1 }
    $sheet = Say "foundry body list $ada"
    if ($lines.Count -eq 1 -and $lines[0] -match '(?i)^Hit left foot' -and $sheet -match 'Foot Left: Blunt' -and $sheet -match 'Leg Left: Blunt') { $spread = $true; break }
}
$checks['one blunt blow on the foot also bruises the leg'] = $spread

# The neck bleeds more than an arm from the same wound, and a lost leg costs movement.
function Bleeding { if ((Say "foundry body list $ada") -match 'bleeding ([\d.]+)%/day') { [double]::Parse($Matches[1], [cultureinfo]::InvariantCulture) } else { -1 } }
function Moving { if ((Say "foundry body list $ada") -match 'moving (\d+)%') { [int] $Matches[1] } else { -1 } }
Heal $ada
$calm = Bleeding
Say "foundry body hit $ada stab 5 left_arm" | Out-Null
$arm = Bleeding
Heal $ada
Say "foundry body hit $ada stab 5 neck" | Out-Null
$neck = Bleeding
Note "bleeding a day: unhurt $calm, arm $arm, neck $neck"
$checks['the neck bleeds more than an arm'] = $calm -eq 0 -and $arm -gt 0 -and $neck -gt $arm
Heal $ada
$whole = Moving
Say "foundry body set $ada left_leg missing" | Out-Null
$lame = Moving
Note "moving: whole $whole, one leg $lame"
$checks['a lost leg costs movement'] = $whole -gt 0 -and $lame -ge 0 -and $lame -lt $whole
Heal $ada

# A full bolt can destroy the heart and kill her, so the depth shots come after everything else that needs her.
Try-Cmd "effect give $(Sel $ada) minecraft:resistance 900 1 true"
Go 0.5 100 -1.5 0 0
# 3. Depth: a bolt in the bare torso reaches the heart or a lung. A miss of all fifteen fails the check.
$deep = $false
foreach ($n in 1..15) {
    Heal $ada
    if (Blows { Shoot-Crossbow $at 0.0 1.32 } | Where-Object { $_ -match '(?i)organ: [^)]*(heart|lung)' }) { $deep = $true; break }
}
$checks['a bolt in the torso reaches the heart or a lung'] = $deep

# Fired first: a camp moves a stuck colonist back to where it was going, which was between the camera and the raider.
Note (Say "foundry fire $ada")
Try-Cmd "tp $(Sel $ada) -15 100 -15"

# 4. A raider archer whose arm is hacked useless drops its bow. The probe's own death drop is an emerald, so a bow on
# the ground was dropped alive.
Go 0.5 100 2.5 0 0
New-Raider 'archer'
Cmd "tp $foe 0.5 100 4.5 180 0" | Out-Null
Hold 'minecraft:iron_axe'
Ctl wait 20 | Out-Null
$before = (Cmd "data get entity $foe equipment.mainhand").chat -join ' '
Note "before: $before"
$bow = if ($before -match 'id: "([^"]+)"') { $Matches[1] } else { '' }
$at = Pos-Of $foe
function On-Ground([string] $id) {
    try { $t = (Cmd "execute if entity @e[type=minecraft:item,nbt={Item:{id:`"$id`"}}]").chat -join ' ' } catch {
        if ("$_" -notmatch 'Test failed') { throw }
        return 0
    }
    if ($t -notmatch '(?i)count:\s*(\d+)') { throw "No count in: $t" }
    [int] $Matches[1]
}
$dropped = 0
foreach ($n in 1..30) {
    Blows { Strike $at 0.31 1.18 } | Out-Null
    $dropped = On-Ground $bow
    if ($dropped -gt 0) { break }
}
Shot 'raider-disarmed'
$alive = (Cmd "data get entity $foe Health").chat -join ' '
# An empty hand has no such element.
$after = try { (Cmd "data get entity $foe equipment.mainhand").chat -join ' ' } catch { if ("$_" -notmatch 'no elements') { throw }; '' }
Note "after $n blows: $dropped on the ground; $alive; hand: $after"
$checks['the raider archer held a bow'] = $bow -match 'bow'
$checks['its broken arm drops the bow once'] = $dropped -eq 1 -and $after -notmatch [regex]::Escape($bow)
$checks['it is still alive'] = $alive -match '[1-9][\d.]*f'
Try-Cmd "kill $foe"
Try-Cmd 'kill @e[type=minecraft:item]'

# 5. Aim: a poor and a good fighter against the same standing raider. The share of blows on the head and neck is
# measured, and the limits were set before the run from the aim weights: about 3 % at skill 1 and 50 % at skill 10,
# so under 20 % and over 35 %, with 30 blows or more each.
$share = @{}
foreach ($level in 1, 10) {
    if ((Say 'foundry recruit') -notmatch '(\w+) joined') { throw 'No recruit' }
    $who = $Matches[1]
    Add-Tag $who
    Note (Say "foundry skill set $who guard $level")
    Say "foundry priority $who guard 1" | Out-Null
    Say "foundry needs $who 100 100" | Out-Null
    Try-Cmd "item replace entity $(Sel $who) weapon.mainhand with minecraft:wooden_sword"
    New-Raider 'melee'
    Cmd "tp $foe 0.5 100 8.5 180 0" | Out-Null
    Cmd "tp $(Sel $who) 0.5 100 6.5" | Out-Null
    Go 6.5 102 4.5 40 20
    $all = @()
    foreach ($n in 1..8) { $all += Blows { Ctl wait 160 | Out-Null } }
    $vital = @($all | Where-Object { $_ -match '(?i)^Hit (head|eye|jaw|nose|ear|brain|neck|left eye|right eye|left ear|right ear)\b' }).Count
    $share[$level] = if ($all.Count -ge 30) { $vital / $all.Count } else { -1 }
    Note ("aim level {0}: {1} blows, {2} on head or neck" -f $level, $all.Count, $vital)
    Shot "aim-$level"
    Try-Cmd 'kill @e[tag=foundry_raid_probe]'
    Cmd "tp $(Sel $who) -15 100 -15" | Out-Null
    Say "foundry move $who -15 100 -15" | Out-Null
}
$checks['skill moves blows to the head and neck'] = $share[1] -ge 0 -and $share[1] -lt 0.2 -and $share[10] -gt 0.35
Say 'foundry debug hitboxes off' | Out-Null

foreach ($k in $checks.Keys) { Note ("HITS $k " + $(if ($checks[$k]) { 'PASS' } else { 'FAIL' })) }
$ok = -not ($checks.Values -contains $false)
