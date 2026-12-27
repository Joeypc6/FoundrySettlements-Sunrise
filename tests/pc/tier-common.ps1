# Helpers of the Tier 1 and Tier 2 proof scripts: dot-source after $evidence is set, inside the driver, in a fresh creative superflat world.
Add-Type -AssemblyName System.Drawing
$checks = [ordered]@{}
. (Join-Path $PSScriptRoot 'events-common.ps1')
$ok = $true
$works = 'build', 'farm', 'mine', 'haul', 'smith', 'cook', 'guard', 'doctor', 'lumber', 'research', 'ranch', 'operate', 'firefight', 'hunt', 'clean', 'tailor', 'craft', 'art', 'warden', 'fish', 'electrician'
$store = '4 -60 4'

function Expect([string] $label, $passed, [string] $seen = '') {
    Note "$(if ($passed) { 'PASS' } else { 'FAIL' }): $label$(if ($seen) { " ($seen)" })"
    if (-not $passed) { $script:ok = $false }
}
# A block of checks that must not take the later ones down with it.
function Block-Of([string] $name, [scriptblock] $body) {
    Note "--- $name ($([int] (Seconds-Left)) s left)"
    try { & $body } catch { Note "FAIL: $name stopped: $($_.Exception.Message) (line $($_.InvocationInfo.ScriptLineNumber))"; $script:ok = $false }
    try { Close-Windows } catch { Note "close after ${name}: $_" }
}
# A command that may be refused; its answer either way.
function Ask([string] $command) {
    $reply = Ctl command $command | ConvertFrom-Json
    $text = $reply.chat -join ' | '
    Note "/$command -> $text"
    $text
}
function Setup([string] $difficulty = 'peaceful') {
    foreach ($c in "difficulty $difficulty", 'gamerule spawn_mobs false', 'gamerule advance_time false', 'gamerule advance_weather false', 'time set 1000', 'weather clear', 'gamemode creative') { Try-Cmd $c }
    foreach ($rule in 'events_enabled false', 'min_colony_distance 4', 'max_sites_per_owner 100') { Say "foundry config $rule" | Out-Null }
}
function Recruit([int] $count) {
    foreach ($n in 1..$count) {
        $joined = Say 'foundry recruit'
        if ($joined -notmatch '(\w+) joined') { throw "No recruit: $joined" }
        $Matches[1]
    }
}
function Info([string] $name) { (Cmd "foundry info $name").chat -join ' | ' }
function Ruled-Out([string] $name) { if ((Info $name) -match 'Incapable of: ([^|]+)') { $Matches[1].Trim() } else { '' } }
# Only these works, and no needs in the way. False when their past rules one out.
function Only([string] $name, [string[]] $wanted) {
    foreach ($w in $works) { if ($w -notin $wanted) { Cmd "foundry priority $name $w 0" | Out-Null } }
    foreach ($w in $wanted) {
        $reply = Ctl command "foundry priority $name $w 1" | ConvertFrom-Json
        if ($reply.success -eq $false) { return $false }
    }
    Cmd "foundry needs $name 100 100" | Out-Null
    Cmd "foundry recreation $name 100" | Out-Null
    $true
}
# Gives each work of the list to somebody of $names whose past allows it: a table work -> name.
function Assign([string[]] $names, [string[]] $list) {
    $free = [System.Collections.ArrayList]@($names); $table = @{}
    foreach ($w in $list) {
        foreach ($n in @($free)) { if (Only $n $w) { $table[$w] = $n; $free.Remove($n); break } }
        if (-not $table[$w]) { throw "Nobody can $w" }
    }
    foreach ($n in $free) { Only $n @() | Out-Null }
    Note "crew: $(($table.Keys | ForEach-Object { "$_ $($table[$_])" }) -join ', '); idle: $free"
    $table
}
function Refresh([string[]] $names) { foreach ($n in $names) { Try-Cmd "foundry needs $n 100 100"; Try-Cmd "foundry recreation $n 100" } }
function Items([string] $at) { try { (Cmd "data get block $at Items").chat -join ' ' } catch { '' } }
function Held([string] $item, [string] $at = $store) {
    $sum = 0
    foreach ($m in [regex]::Matches((Items $at), "(?:count: (\d+)[^{}]*id: `"$item`"|id: `"$item`"[^{}]*?count: (\d+))")) { $sum += [int] "$($m.Groups[1].Value)$($m.Groups[2].Value)" }
    $sum
}
# One stack into the first free slot below the one Set-Held uses.
function Stock([string] $item, [int] $count, [string] $at = $store) {
    $used = @([regex]::Matches((Items $at), 'Slot: (\d+)b') | ForEach-Object { [int] $_.Groups[1].Value })
    $free = 0..25 | Where-Object { $_ -notin $used } | Select-Object -First 1
    if ($null -eq $free) { throw "No free slot for $item" }
    Cmd "item replace block $at container.$free with $item $count" | Out-Null
}
# Leaves exactly $count of an item in the store.
function Set-Held([string] $item, [int] $count) {
    foreach ($m in [regex]::Matches((Items $store), "Slot: (\d+)b[^{}]*id: `"$item`"|id: `"$item`"[^{}]*Slot: (\d+)b")) { Cmd "item replace block $store container.$($m.Groups[1].Value)$($m.Groups[2].Value) with minecraft:air" | Out-Null }
    if ($count) { Cmd "item replace block $store container.26 with $item $count" | Out-Null }
}
function Store-Here {
    Cmd "setblock $store minecraft:chest" | Out-Null
    Say "foundry zone stockpile $store $store" | Out-Null
}
function Save-And-Quit {
    Ctl pause | Out-Null
    Ctl click-button 'Save and Quit' | Out-Null
    Ctl wait-for screen title --timeout 60 | Out-Null
    Ctl open $world | Out-Null
    Ctl wait-for loaded --timeout 120 | Out-Null
    Ctl wait-ready 120 | Out-Null
    Ctl wait 200 | Out-Null
}
# What the guest or the player was told since a mark.
function Since([string] $mark) { $chat = Chat-Text; $chat.Substring([math]::Max($chat.LastIndexOf($mark), 0)) }
function Click([double] $x, [double] $y, [switch] $right) { if ($right) { Ctl click-at $x $y right | Out-Null } else { Ctl click-at $x $y | Out-Null }; Ctl wait 12 | Out-Null }
# Windows are 420x244 at 110 58 of the 640x360 GUI: a rail entry every 28 pixels from y 10, tabs as chips as wide as their names (compose/nav.rs).
$glyph = New-Object System.Collections.Hashtable
foreach ($w in @(2, "i!.,:;|'"), @(3, 'l'), @(4, 'It ()[]'), @(5, 'fk')) { foreach ($c in $w[1].ToCharArray()) { $glyph["$c"] = $w[0] } }
function Text-Width([string] $s) { $sum = 0; foreach ($c in $s.ToCharArray()) { $sum += $(if ($glyph.ContainsKey("$c")) { $glyph["$c"] } else { 6 }) }; $sum }
$fs = 'foundry_settlements'
$hallTabs = [ordered]@{
    Home = "ui.$fs.tab_overview", "screen.$fs.permissions", "ui.$fs.tab_activity", "ui.$fs.events_tab", "ui.$fs.tutorial_tab"
    People = "ui.$fs.tab_citizens", "screen.$fs.work_tab", "ui.$fs.schedule_open", "ui.$fs.tab_wishes", "ui.$fs.tab_prison"
    Build = "screen.$fs.orders", "ui.$fs.tab_work_orders", "screen.$fs.requests", "screen.$fs.rooms_button", "area.$fs.areas"
    Stores = "screen.$fs.stock", "ui.$fs.tab_trade", "ui.$fs.tab_bills", "ui.$fs.tab_tonics", "screen.$fs.animals_title"
    Research = @("screen.$fs.research")
    World = "ui.$fs.factions_title", "ui.$fs.tab_caravans", "ui.$fs.quests_tab"
}
$bodyTabs = [ordered]@{
    Summary = @("ui.$fs.body_tab_overview")
    Health = "ui.$fs.body_tab_body", "ui.$fs.body_tab_issues", "ui.$fs.body_tab_operations"
    Mind = "ui.$fs.body_tab_mood", "ui.$fs.body_tab_social"
    Work = @("ui.$fs.body_tab_skills")
    Gear = "ui.$fs.body_tab_gear", "ui.$fs.body_tab_inventory"
}
$langs = @{}
$lang = 'en_us'
function Text-Of([string] $key, [string] $in = $lang) {
    if (-not $langs[$in]) {
        $reader = New-Object System.Web.Script.Serialization.JavaScriptSerializer; $reader.MaxJsonLength = [int]::MaxValue
        $langs[$in] = $reader.DeserializeObject([IO.File]::ReadAllText((Join-Path $PSScriptRoot "../../assets/$fs/lang/$in.json"), [Text.Encoding]::UTF8))
    }
    $langs[$in][$key]
}
# The research window is larger than the others, with its rail at the edge of the screen.
function Rail([int] $i) { if ($script:atResearch) { Click 16 (24 + 28 * $i) } else { Click 126 (58 + 10 + 28 * $i + 13) } }
$atResearch = $false
function Chip([string[]] $names, [int] $i, [string] $open = $names[0]) {
    $room = 348; $n = $names.Count
    $bare = ($names | ForEach-Object { Text-Width $_ } | Measure-Object -Sum).Sum + $n * 10 + ($n - 1) * 2
    $look = if ($bare + $n * 15 -le $room) { 'both' } elseif ($bare -le $room) { 'name' } else { 'open' }
    $x = 46
    foreach ($k in 0..($n - 1)) {
        $w = if ($look -eq 'open' -and $names[$k] -cne $open) { 18 } else { (Text-Width $names[$k]) + $(if ($look -eq 'name') { 10 } else { 25 }) }
        if ($k -eq $i) { Click (110 + $x + $w / 2) (58 + 11 + 8); return }
        $x += $w + 2
    }
}
# Presses the chip after the open one, found by the gold line under it: for scripts whose glyph widths are not known here.
function Next-Chip {
    Remove-Item -LiteralPath "$log.chip.png" -ErrorAction Ignore
    Click 40 340
    Shot 'chip'
    $image = [System.Drawing.Bitmap]::FromFile("$log.chip.png")
    try { $edge = 0; foreach ($x in 230..($image.Width - 270)) { $c = $image.GetPixel($x, 170); if ($c.R -eq 184 -and $c.G -eq 134 -and $c.B -eq 11) { $edge = $x } } } finally { $image.Dispose() }
    if (-not $edge) { throw 'No open tab in sight' }
    Click ($edge / 2 + 11) (58 + 11 + 8)
}
# Presses the rail entry and then the chip of the tab with this English name.
function Tab-Of($tabs, [string] $name) {
    $i = 0
    foreach ($group in $tabs.Keys) {
        $keys = @($tabs[$group])
        $at = [array]::IndexOf(@($keys | ForEach-Object { Text-Of $_ 'en_us' }), $name)
        if ($at -ge 0) { Rail $i; Ctl wait 20 | Out-Null; $script:atResearch = $name -eq 'Research'; if ($at -and $script:lang -eq 'ar_sa') { foreach ($k in 1..$at) { Next-Chip } } elseif ($at) { Chip @($keys | ForEach-Object { Text-Of $_ }) $at }; return }
        $i++
    }
    throw "No tab $name"
}
function Hall-Tab([string] $name) { Tab-Of $hallTabs $name }
function Body-Tab([string] $name) { Tab-Of $bodyTabs $name }
function Press([string] $button) { Say "foundry debug press $button" | Out-Null; Ctl wait 10 | Out-Null }

# --- a second client that joins over LAN, no operator ---
$gctl = "$lab/$key.guest.control.json"
$guest = $null
$marks = 0
function G { $r = & "$build/sunrise-ctl.exe" --socket $gctl --timeout 60 @args; if ($LASTEXITCODE) { throw "Guest command failed: $args : $r" }; $r }
function Guest-Joins {
    if ((Ctl lan open 0) -notmatch '"port"\s*:\s*(\d+)') { throw 'No LAN port' }
    $port = $Matches[1]
    $gdir = "$lab/$key-guest"
    New-Item -ItemType Directory -Force $gdir | Out-Null
    Copy-Item "$instance/options.txt" "$gdir/options.txt" -Force
    $script:guest = Start-Process -FilePath "$build/sunrise-client.exe" -WorkingDirectory $instance -ArgumentList @('--resources', $resources, '--game-dir', $instance, '--player-dir', $gdir, '--name', 'Guest', '--control', '--control-socket', $gctl, '--width', '1280', '--height', '720', '--offscreen') -WindowStyle Hidden -PassThru -RedirectStandardOutput "$log.guest.stdout" -RedirectStandardError "$log.guest.stderr"
    for ($n = 0; $n -lt 90 -and -not (Test-Path $gctl); $n++) { if ($guest.HasExited) { throw "The guest exited ($($guest.ExitCode))" }; Start-Sleep 1 }
    G hello | Out-Null
    G connect "localhost:$port" | Out-Null
    G wait-ready | Out-Null
    Note "the guest has joined; $([int] (Seconds-Left)) s left"
}
function Guest-Leaves {
    if ($guest -and -not $guest.HasExited) {
        try { G quit | Out-Null } catch { Note "guest quit: $_" }
        if (-not $guest.WaitForExit(30000)) { Stop-Process -Id $guest.Id -Force }
    }
}
function GSay([string] $command) {
    $script:marks++
    $mark = "guest-mark-$marks"
    Cmd "tellraw Guest `"$mark`"" | Out-Null
    foreach ($try in 1..20) { if ((@((G messages 5 | ConvertFrom-Json).chat) -join ' ') -match "$mark\b") { break }; G wait 2 | Out-Null }
    try { G command $command | Out-Null } catch { Note "guest command: $_" }
    foreach ($try in 1..20) {
        G wait 4 | Out-Null
        $new = @()
        foreach ($line in (G messages 30 | ConvertFrom-Json).chat) { if ("$line" -match "$mark\b") { break }; $new += "$line" }
        if ($new.Count) { break }
    }
    [array]::Reverse($new)
    $text = $new -join ' | '
    Note "/$command (guest) -> $text"
    $text
}
function G-Shot([string] $label) {
    G screenshot "$log.$label.png" | Out-Null
    Copy-Item "$log.$label.png" "$evidence/$label.png" -Force
}
function Walk-Time([string] $name, [int] $x) {
    # Counted from the start line to the finish line, so waiting for the order does not count.
    $sel = "@e[type=foundry_settlements:colonist,name=`"$name`",limit=1]"
    $to = if ($x -gt 0) { 24 } else { -24 }
    Cmd "foundry move $name $to -60 -12" | Out-Null
    $t0 = 0; $t1 = 0
    foreach ($k in 1..400) {
        $p = Entity-Pos $sel; $now = Game-Time
        if (-not $p) { throw "no $name" }
        $gone = if ($to -gt 0) { $p[0] + 20 } else { 20 - $p[0] }
        if (-not $t0 -and $gone -gt 0) { $t0 = $now }
        if ($gone -ge 36) { $t1 = $now; break }
        Ctl wait 1 | Out-Null
    }
    if (-not $t1) { throw "$name did not get there" }
    $t1 - $t0
}
