# MOBS PC proof (#372, FEATURES rows 150, 155 and 158). A flat world, at most 10 minutes; one CHECK PASS/FAIL line
# per check. The Jade case needs Jade. Run: pc-driver.ps1 -Tree <worktree> -Scenario <worktree>\tests\pc\mobs-372.ps1
# -ExtraSmods <jade.smod built against the same Sunrise pin>

$evidence = Join-Path $PSScriptRoot '../evidence/mobs-372'
New-Item -ItemType Directory -Force $evidence | Out-Null
$narrateKey = 'key.keyboard.keypad.5'

function Try-Cmd([string] $c) { try { Cmd $c | Out-Null } catch { Note "setup: $_" } }
function Evidence-Shot([string] $label) { Shot $label; Copy-Item "$log.$label.png" "$evidence/$label.png" -Force }
function Chat([string] $c) { (Cmd $c).chat -join ' ' }
function Entities([string] $kind) { @((Ctl entities 96 $kind | ConvertFrom-Json).entities) }
function Gap($a, $b) { [math]::Sqrt([math]::Pow($a[0] - $b[0], 2) + [math]::Pow($a[1] - $b[1], 2) + [math]::Pow($a[2] - $b[2], 2)) }
function Flat-Gap($a, $b) { [math]::Sqrt([math]::Pow($a[0] - $b[0], 2) + [math]::Pow($a[2] - $b[2], 2)) }
function Pack-Lines { @((Cmd 'foundry debug mobs pack').chat) }
function Chest-Text([string] $pos) { Chat "data get block $pos" }
# The client is far behind after a sprint: it shows old scenes and misses what is summoned next, so it rejoins.
function Rejoin {
    foreach ($try in 1..3) { try { Ctl pause | Out-Null; break } catch { if ($try -eq 3) { throw }; Ctl wait 20 | Out-Null } }
    Ctl click-button 'Save and Quit' | Out-Null
    Ctl wait-for screen title --timeout 120 | Out-Null
    Ctl open $world | Out-Null
    Ctl wait-for screen playing --timeout 120 | Out-Null
    Ctl wait-ready | Out-Null
    Ctl wait 100 | Out-Null
}
function Game-Time { if ((Chat 'time query gametime') -notmatch '(\d+)') { throw 'No game time' }; [long] $Matches[1] }

foreach ($c in 'gamerule spawn_mobs false', 'gamerule advance_time false', 'gamerule advance_weather false', 'weather clear', 'time set 1000', 'difficulty peaceful', 'effect give @s minecraft:instant_health 1 4 true', 'gamemode creative') { Try-Cmd $c }
Cmd 'tp @s 0 101 0' | Out-Null
Ctl wait 40 | Out-Null
Ctl wait-ready | Out-Null
foreach ($y in 100, 108) { Try-Cmd "fill -16 $y -16 56 $($y + 7) 24 minecraft:air" }
Try-Cmd 'fill -16 99 -16 56 99 24 minecraft:stone'
Try-Cmd 'kill @e[type=minecraft:item]'
Go 0.5 100 0.5 0 0

# `colonist awake 1` needs a world older than one day. The sprint runs while nobody lives in it, so it is short.
$sprint = [Diagnostics.Stopwatch]::StartNew()
Cmd 'tick sprint 24600' | Out-Null
while ((Game-Time) -le 24500 -and $sprint.Elapsed.TotalSeconds -lt 240) { Ctl wait 40 | Out-Null }
Try-Cmd 'tick sprint stop'
Note "world age $(Game-Time) ticks after $([int] $sprint.Elapsed.TotalSeconds) s of sprint"
Rejoin

Say 'foundry found MobTest' | Out-Null
$joined = Say 'foundry recruit'
if ($joined -notmatch '(\w+) joined') { throw "No recruit: $joined" }
$name = $Matches[1]
# A recruit with the Night Owl trait sleeps all day.
Say "foundry schedule $name day" | Out-Null
Say "foundry priority $name haul 1" | Out-Null

# Row 150: a finished order leaves 192 cobblestone 40 blocks from the store; only a pack animal carries that.
$store = '0 100 -4'
$site = '40 100 -4'
Cmd "setblock $store minecraft:chest" | Out-Null
Cmd "setblock $site minecraft:chest" | Out-Null
Say "foundry zone stockpile $store $store" | Out-Null
$order = Say "foundry build farm_hut 44 100 6 0 $site"
if ($order -notmatch '#(\d+)') { throw "No order: $order" }
Note (Say "foundry debug complete $($Matches[1])")
Go 0.5 100 0.5 0 0
Cmd 'summon minecraft:donkey 0 100 4' | Out-Null
Ctl wait 20 | Out-Null
Note (Say 'foundry animal tame')
# The strider stands behind, so the donkey stays the nearest animal to the first tame.
Cmd 'summon minecraft:strider -12 100 4' | Out-Null
Go -11.5 100 4.5 0 0
Ctl wait 20 | Out-Null
Note (Say 'foundry animal tame')
Ctl wait 40 | Out-Null
$before = Pack-Lines
$before | ForEach-Object { Note $_ }
$free = @($before | Where-Object { $_ -match '^Pack animal \d+ free' })
Check 'pack donkey is free and the strider is not' ($free.Count -eq 1 -and $free[0] -match '6 slots')

$start = (Entities 'minecraft:donkey')[0].pos
Go 6.5 100 6.5 -90 15
foreach ($slot in 0..2) { Cmd "item replace block $site container.$slot with minecraft:cobblestone 64" | Out-Null }
$seen = [ordered]@{}
$far = 0.0
$shot = $false
foreach ($poll in 1..200) {
    Ctl wait 10 | Out-Null
    $line = @(Pack-Lines | Where-Object { $_ -match '^Pack job' })
    if ($line) {
        $step = if ($line[0] -match ' by \w+: (\w+)') { $Matches[1] } else { 'open' }
        if (-not $seen.Contains($step)) { $seen[$step] = $line[0]; Note $line[0] }
    }
    $donkey = @(Entities 'minecraft:donkey')
    # The picture is taken part of the way back, where the load and the walk can be seen.
    if (-not $shot -and $donkey -and $line -and $line[0] -match ': carrying' -and $donkey[0].pos[0] -lt 28) {
        $shot = $true
        $p = $donkey[0].pos
        Ctl look-at $p[0] ($p[1] + 1) $p[2] | Out-Null
        Evidence-Shot '10-donkey-carrying'
    }
    if ($donkey) { $far = [math]::Max($far, (Flat-Gap $donkey[0].pos $start)) }
    if ($seen.Contains('returning') -and -not $line) { break }
}
Note "pack steps: $($seen.Keys -join ', '); donkey walked up to $([math]::Round($far, 1)) blocks"
Check 'pack job taken by a colonist' ($seen.Contains('leading') -or $seen.Contains('loading') -or $seen.Contains('carrying'))
Check 'donkey walked to the site' ($far -ge 30)
Check 'load arrived in the store' ((Chest-Text $store).Contains('minecraft:cobblestone'))
Check 'site chest emptied' (-not (Chest-Text $site).Contains('minecraft:cobblestone'))
Note (Chest-Text $store)
Evidence-Shot '11-donkey-after'

# Row 150, Jade: the box of a caravan llama.
Try-Cmd 'kill @e[type=minecraft:strider]'
Say 'foundry caravan bulk' | Out-Null
$llama = $null
foreach ($poll in 1..60) {
    Ctl wait 20 | Out-Null
    $llama = @(Entities 'minecraft:llama') | Select-Object -First 1
    if ($llama) { break }
}
if ($llama) {
    Ctl options-set narrator 3 | Out-Null
    $box = ''
    foreach ($try in 1..4) {
        # A walking llama is missed by the look.
        Try-Cmd 'data merge entity @e[type=minecraft:llama,limit=1,sort=nearest] {NoAI:1b}'
        Ctl wait 10 | Out-Null
        $llama = @(Entities 'minecraft:llama')[0]
        $p = $llama.pos
        Go $p[0] $p[1] ($p[2] + 2.5) 180 10
        Ctl look-at $p[0] ($p[1] + 1.2) $p[2] | Out-Null
        Ctl wait 30 | Out-Null
        $was = @((Ctl narration | ConvertFrom-Json).recent) -join "`n"
        Ctl key $narrateKey down | Out-Null
        try { Ctl wait 4 | Out-Null } finally { Ctl key $narrateKey up | Out-Null }
        Ctl wait 6 | Out-Null
        $now = @((Ctl narration | ConvertFrom-Json).recent)
        if (($now -join "`n") -ne $was) { $box = $now[-1] }
        if ($box -match 'Visiting with traders') { break }
    }
    Note "llama box: $box"
    Evidence-Shot '20-caravan-llama-jade'
    Check 'caravan llama Jade box' ($box -match 'Visiting with traders')
} else {
    Note 'No caravan llama arrived.'
    Check 'caravan llama Jade box' $false
}

# Row 155: the water the Fisher counts.
Try-Cmd 'fill -10 97 12 -4 99 18 minecraft:water'
Go -6.5 100 10.5 0 30
foreach ($i in 1..3) { Cmd 'summon minecraft:squid -7 98 15' | Out-Null }
Ctl wait 20 | Out-Null
$fish = Say 'foundry debug mobs fish'
Note $fish
Check 'squid: ink, bite x0.8' ($fish -match 'ink' -and $fish -match 'x0\.8')
foreach ($i in 1..3) { Cmd 'summon minecraft:cod -7 98 15' | Out-Null }
Ctl wait 20 | Out-Null
$fish = Say 'foundry debug mobs fish'
Note $fish
Check 'cod and squid: school, ink, bite x1.25' ($fish -match 'school' -and $fish -match 'ink' -and $fish -match 'x1\.25')
Evidence-Shot '30-pond'

# Row 158: a sleepless colonist under open sky at night.
Try-Cmd 'kill @e[type=minecraft:llama]'
Try-Cmd 'kill @e[type=minecraft:trader_llama]'
Try-Cmd 'difficulty easy'
Say 'foundry config phantom_after_days 1' | Out-Null
Try-Cmd 'kill @e[type=!minecraft:player,type=!foundry_settlements:colonist,type=!minecraft:donkey]'
Cmd 'time set 18000' | Out-Null
Try-Cmd 'gamemode creative'
$col = (Entities 'foundry_settlements:colonist')[0].pos
Go ($col[0] + 12) $col[1] $col[2] 90 -30
function Keep-Awake {
    Say "foundry needs $name 100 100" | Out-Null
    Say "foundry colonist awake $name 1" | Out-Null
}
Keep-Awake
Cmd 'tick sprint 24000' | Out-Null
$phantoms = @()
# One roll in four every 1200 ticks: twelve rolls miss together about three times in a hundred.
$from = Game-Time
$sprint.Restart()
while ((Game-Time) - $from -lt 14400 -and $sprint.Elapsed.TotalSeconds -lt 150) {
    Ctl wait 20 | Out-Null
    $phantoms = @(Entities 'minecraft:phantom')
    if ($phantoms) { break }
    Keep-Awake
}
Note "phantom wait: $((Game-Time) - $from) ticks, $($phantoms.Count) phantom(s)"
Try-Cmd 'tick sprint stop'
Check 'sleepless colonist draws a phantom' ($phantoms.Count -gt 0)

$script:seenPhantom = $false
# The dive: the nearest the phantom gets to the colonist, and the health it takes, per player mode.
function Watch-Dive([string] $mode) {
    Try-Cmd "gamemode $mode"
    Try-Cmd 'effect give @s minecraft:resistance 600 4 true'
    Say "foundry body heal $name" | Out-Null
    $min = [double]::MaxValue
    $hurt = $false
    foreach ($poll in 1..120) {
        Ctl wait 10 | Out-Null
        if ($poll % 10 -eq 1) { Keep-Awake }
        $c = @(Entities 'foundry_settlements:colonist')
        $near = @(Entities 'minecraft:phantom')
        if (-not $c -or -not $near) { continue }
        foreach ($ph in $near) { $min = [math]::Min($min, (Gap $ph.pos $c[0].pos)) }
        # Late in the sprint backlog the client shows old scenes, so the picture waits for a few seconds of play.
        if ($poll -ge 40 -and -not $script:seenPhantom -and (Gap $near[0].pos $c[0].pos) -lt 14) {
            $script:seenPhantom = $true
            $p = $near[0].pos
            Ctl look-at $p[0] $p[1] $p[2] | Out-Null
            Evidence-Shot '40-phantom'
        }
        if ((Say "foundry body list $name") -match 'health (\d+)%' -and [int] $Matches[1] -lt 100) { $hurt = $true; break }
    }
    Note "$mode player: nearest phantom $([math]::Round($min, 1)) blocks, colonist hurt $hurt"
    @{ near = $min; hurt = $hurt }
}
$watched = @(Watch-Dive 'survival')[-1]
Check 'phantom dives with a survival player in sight' ($watched.hurt -or $watched.near -lt 3)
Evidence-Shot '41-dive-survival'
$alone = @(Watch-Dive 'creative')[-1]
# Sunrise tests the selected player instead of the phantom's own target; this line stays FAIL until that is fixed.
Check 'phantom dives with no survival player (Sunrise phantom can_attack)' ($alone.hurt -or $alone.near -lt 3)

Try-Cmd 'gamemode creative'
Say 'foundry config phantom_after_days 3' | Out-Null
Say "foundry body heal $name" | Out-Null
Cmd 'time set 1000' | Out-Null
Try-Cmd 'difficulty peaceful'
