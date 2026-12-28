# The frame cost of drawing wounds with about 60 wounded mobs in view (#157), run by pc-driver.ps1 on a flat world.
# The same herd is timed unhurt and then wounded, from the same spot, with the frame limit off.

$n = 60
function Spot([int] $i) { @((-13 + 3 * ($i % 10)), (4 + 3 * [math]::Floor($i / 10))) }
function Measure-Frames([string] $label) {
    Go 0.5 104 -8.5 0 22
    Ctl wait 60 | Out-Null
    Shot $label
    $null = Ctl bench 3
    $reply = (Ctl bench 10) | ConvertFrom-Json
    Note "$label $($reply | ConvertTo-Json -Compress -Depth 5)"
    $reply
}

Flat-Site
Ctl options-set enableVsync false | Out-Null
Ctl options-set maxFps 260 | Out-Null
foreach ($i in 0..($n - 1)) {
    $x, $z = Spot $i
    Cmd "summon minecraft:cow $($x + 0.5) 100 $($z + 0.5) {NoAI:1b,Silent:1b,PersistenceRequired:1b,Rotation:[90f,0f]}" | Out-Null
}
$a = Measure-Frames 'unhurt'
$wounds = @('cut torso', 'deep_cut head', 'bandage torso')
$done = 0
foreach ($i in 0..($n - 1)) {
    $x, $z = Spot $i
    Cmd "tp @s $($x + 0.5) 100 $($z - 0.4)" | Out-Null
    try {
        # A bandage on a part with no wound draws nothing.
        if ($i % 3 -eq 2) { Say 'foundry debug wound mob cut torso' | Out-Null }
        Say "foundry debug wound mob $($wounds[$i % 3])" | Out-Null; $done++
    } catch { Note "wound $($i): $_" }
}
Check "wounded $done of $n" ($done -ge 55)
Note (Say 'foundry debug wound show')
$b = Measure-Frames 'wounded'
$c = Measure-Frames 'wounded-again'
# The timing says nothing if no wound is drawn: two of the wounded cows from beside them.
foreach ($i in 0, 1) {
    $x, $z = Spot $i
    Go ($x + 0.5) 101 ($z - 1.2) 0 35
    Say 'foundry debug wound show' | Out-Null
    Ctl wait 40 | Out-Null
    Shot "close-$i"
}
