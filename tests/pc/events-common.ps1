# Helpers shared by the event proof scripts: dot-source after $evidence is set.
Add-Type -AssemblyName System.Web.Extensions
Add-Type -AssemblyName System.Numerics

function Try-Cmd([string] $c) { try { Cmd $c | Out-Null } catch { Note "setup: $_" } }
function Evidence-Shot([string] $label) { Shot $label; Copy-Item "$log.$label.png" "$evidence/$label.png" -Force }
function Clean-Shot([string] $label) { Ctl key f1 tap | Out-Null; Ctl wait 5 | Out-Null; try { Evidence-Shot $label } finally { Ctl key f1 tap | Out-Null; Ctl wait 5 | Out-Null } }
function Is-Block([string] $pos, [string] $state) {
    try { ((Cmd "execute if block $pos $state").chat -join ' ') -match 'Test passed' } catch { $false }
}
function Count-Entity([string] $selector) {
    try {
        $said = (Cmd "execute if entity $selector").chat -join ' '
        if ($said -match 'count: (\d+)') { [int] $Matches[1] } elseif ($said -match 'Test passed') { 1 } else { 0 }
    } catch { 0 }
}
# The control command lists chat newest first; the scripts read it in the order it was said.
function Chat-Text { $lines = @((Ctl messages 80 | ConvertFrom-Json).chat); [array]::Reverse($lines); $lines -join ' ' }
function Told([string] $text) { (Chat-Text) -match [regex]::Escape($text) }
function Mark-Chat {
    $mark = "pc-mark-$(Game-Time)"
    Cmd "say $mark" | Out-Null
    foreach ($try in 1..30) { if (Told $mark) { break }; Ctl sleep 1 | Out-Null }
    $mark
}
# Once the mark has left the window, every line still in it came later.
function Told-Since([string] $mark, [string] $text) { $chat = Chat-Text; $chat.Substring([math]::Max($chat.LastIndexOf($mark), 0)) -match [regex]::Escape($text) }
function Fire([string] $event, [string] $letter) {
    Say "foundry event fire $event" | Out-Null
    $got = Wait-Until { Told $letter } 200 10
    Note "$event letter '$letter' in chat: $got"
    $checks["$event letter"] = $got
}
# Creative players fall after a teleport unless they stand on something; a barrier is invisible.
function Camera([double] $x, [double] $y, [double] $z, [double] $yaw, [double] $pitch) {
    Try-Cmd "setblock $([math]::Floor($x)) $($y - 1) $([math]::Floor($z)) minecraft:barrier"
    Go $x $y $z $yaw $pitch
}
function Aim([double] $x, [double] $y, [double] $z, [double[]] $at) {
    $dx = $at[0] - $x; $dz = $at[2] - $z; $flat = [math]::Sqrt($dx * $dx + $dz * $dz)
    $yaw = [math]::Round([math]::Atan2(-$dx, $dz) * 180 / [math]::PI, 1)
    $pitch = [math]::Round([math]::Atan2($y + 1.62 - $at[1], $flat) * 180 / [math]::PI, 1)
    Camera $x $y $z $yaw $pitch
}
function Entity-Pos([string] $selector) {
    try {
        $said = (Cmd "data get entity $selector Pos").chat -join ' '
        if ($said -match '\[(-?[\d.]+)d, (-?[\d.]+)d, (-?[\d.]+)d\]') { return , @([double] $Matches[1], [double] $Matches[2], [double] $Matches[3]) }
    } catch { }
}
# Look at an entity from a few blocks north of it and a little above.
function Look-At-Entity([string] $selector, [double] $back = 6, [double] $up = 2) {
    $p = Entity-Pos $selector
    if ($p) { Aim $p[0] ([math]::Floor($p[1]) + $up) ($p[2] - $back) @($p[0], ($p[1] + 1), $p[2]) }
    $p
}
# The mod writes its data into the world's attachments every 200 ticks; save-all puts them on disk.
function Read-Camp { (Read-Camps)[0] }
function Read-Camps {
    # The mod saves its camp every 200 server ticks, and a slow server runs fewer of them than the client counts.
    $from = Game-Time
    Ctl wait 200 | Out-Null
    while ((Game-Time) - $from -lt 210 -and (Seconds-Left) -gt 60) { Ctl sleep 1 | Out-Null }
    # A busy machine can stall the server past the control command's 10 s; the retry is noted, not hidden.
    foreach ($try in 1..3) {
        try { Ctl save-all | Out-Null; break } catch {
            Note "save-all try $try at game time $(Game-Time): $($_.Exception.Message)"
            if ($try -eq 3) { throw }
            Ctl sleep 5 | Out-Null
        }
    }
    $file = "$instance\saves\$world\data\sunrise\attachments.dat"
    foreach ($try in 1..10) {
        try {
            if (-not (Test-Path -LiteralPath $file)) { $file = (Get-ChildItem "$instance\saves" -Recurse -Filter attachments.dat | Select-Object -First 1).FullName }
            $raw = [IO.File]::ReadAllBytes($file)
            if ($raw[0] -eq 0x1f -and $raw[1] -eq 0x8b) {
                $gz = New-Object IO.Compression.GZipStream((New-Object IO.MemoryStream(, $raw)), [IO.Compression.CompressionMode]::Decompress)
                $ms = New-Object IO.MemoryStream
                $gz.CopyTo($ms); $gz.Dispose()
                $raw = $ms.ToArray()
            }
            # A byte array tag named "json": type 7, name length, name, length, bytes.
            $at = [Text.Encoding]::GetEncoding(28591).GetString($raw).IndexOf("$([char]7)$([char]0)$([char]4)json")
            if ($at -lt 0) { throw 'no json tag in the attachments' }
            $from = $at + 7
            $len = [int] $raw[$from] * 16777216 + [int] $raw[$from + 1] * 65536 + [int] $raw[$from + 2] * 256 + [int] $raw[$from + 3]
            $text = [Text.Encoding]::UTF8.GetString($raw, $from + 4, $len) -replace '(?<=[:\[,])(\d{18,})(?=[,\]\}])', '"$1"'
            $reader = New-Object System.Web.Script.Serialization.JavaScriptSerializer
            $reader.MaxJsonLength = [int]::MaxValue
            return , $reader.DeserializeObject($text)
        } catch {
            if ($try -eq 10) { throw "The camp data can't be read: $_" }
            Ctl sleep 1 | Out-Null
        }
    }
}
# ConvertTo-Json takes both the save's dictionaries and the control command's objects.
function Json($value) { ConvertTo-Json -InputObject $value -Compress -Depth 20 }
function Person($camp, [string] $name) { @($camp.colonists) | Where-Object { $_.name -eq $name } | Select-Object -First 1 }
function Uuid-Text([string] $number) {
    $h = [System.Numerics.BigInteger]::Parse($number).ToString('x').PadLeft(32, '0')
    $h = $h.Substring($h.Length - 32)
    "$($h.Substring(0, 8))-$($h.Substring(8, 4))-$($h.Substring(12, 4))-$($h.Substring(16, 4))-$($h.Substring(20))"
}
function Game-Time { [long] (Cmd 'time query gametime').result }
function Sprint([int] $ticks) {
    $start = Game-Time
    Cmd "tick sprint $ticks" | Out-Null
    while ((Game-Time) - $start -lt $ticks -and (Seconds-Left) -gt 60) { Ctl sleep 2 | Out-Null }
    try { Cmd 'tick sprint stop' | Out-Null } catch { }
    Note "sprint $ticks ticks: $((Game-Time) - $start) passed"
    Ctl wait-ready | Out-Null
    # The client can be tens of seconds behind after a sprint; a marker in its chat shows it has caught up.
    $mark = "pc-sync-$(Game-Time)"
    Cmd "say $mark" | Out-Null
    foreach ($try in 1..60) { if (Told $mark) { break }; Ctl sleep 1 | Out-Null }
    Note "the client caught up with the sprint: $(Told $mark) after $try s"
    Ctl wait 20 | Out-Null
}
function Screen-Name { "$((Ctl screen | ConvertFrom-Json).screen)" }
# A window the server is still sending can reopen after a close, so close until the game is back to playing.
function Close-Windows {
    foreach ($try in 1..6) {
        if ((Screen-Name) -eq 'playing') { return }
        try { Ctl close | Out-Null } catch { Note "close: $_" }
        Ctl wait 20 | Out-Null
    }
    Note "a window stayed open: $(Screen-Name)"
}
function Open-Window([string] $command) {
    Say $command | Out-Null
    if (-not (Wait-Until { (Screen-Name) -ne 'playing' } 200 5)) { Note "no window after /$command" }
    Ctl wait 30 | Out-Null
}
function Window-Shot([string] $command, [string] $label) {
    Open-Window $command
    Evidence-Shot $label
    Close-Windows
}
# The town hall's Events tab: the twelfth icon of the tab strip (GUI pixels), which `Ctl ui` does not list.
function Events-Tab([string] $label) {
    Open-Window 'foundry hall'
    Ctl click-at 125 263 | Out-Null
    Ctl wait 60 | Out-Null
    Evidence-Shot $label
    Close-Windows
}

# How many chat lines still held match a pattern, so a repeat of a letter can be told from the first.
function Event-Block([string] $name, [string[]] $wants, [scriptblock] $body) {
    foreach ($want in $wants) { $checks["$name $want"] = $false }
    Note "--- $name ($([int] (Seconds-Left)) s left)"
    try { Go 0.5 100 -6.5 0 25; & $body } catch { Note "$name stopped: $($_.Exception.Message) (line $($_.InvocationInfo.ScriptLineNumber))" }
}
# A quiet superflat colony: a town hall placed by hand at 0 100 6, $count colonists, random events off.
# Returns the colonists' names.
function New-EventColony([int] $count, [int] $floor = 64) {
    foreach ($c in 'gamerule spawn_mobs false', 'gamerule advance_time false', 'gamerule advance_weather false', 'weather clear', 'time set 6000', 'difficulty peaceful', 'effect give @s minecraft:instant_health 1 4', 'gamemode creative', 'foundry config events_enabled false') { Try-Cmd $c }
    Cmd 'tp @s 0 101 0' | Out-Null
    Ctl wait 40 | Out-Null
    Try-Cmd 'fill -16 100 -16 16 108 16 minecraft:air'
    Try-Cmd "fill -$floor 99 -$floor $floor 99 $floor minecraft:grass_block"
    Go 0.5 100 -6.5 0 25
    Say 'foundry found Events' | Out-Null
    Cmd 'item replace entity @s weapon.mainhand with foundry_settlements:town_hall' | Out-Null
    Go 0.5 100 3.5 0 50
    Ctl wait 10 | Out-Null
    Ctl interact 0 99 6 up | Out-Null
    Ctl wait 20 | Out-Null
    try { Ctl close | Out-Null } catch { Note "close: $_" }
    Cmd 'item replace entity @s weapon.mainhand with minecraft:air' | Out-Null
    if (-not (Is-Block '0 100 6' 'foundry_settlements:town_hall')) { Note 'setup: the town hall was not placed by hand' }
    Go 0.5 100 -6.5 0 25
    foreach ($i in 1..$count) {
        $joined = Say 'foundry recruit'
        if ($joined -notmatch '(\w+) joined') { throw "No recruit: $joined" }
        $Matches[1]
    }
    Ctl wait 100 | Out-Null
}
