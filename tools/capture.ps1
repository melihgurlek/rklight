# Records RK's Windows app talking to the keyboard, with a timestamped marker per step.
# Run from the repo root in an admin PowerShell. See docs/CAPTURE.md.

$ErrorActionPreference = "Stop"
$tshark = Join-Path $env:ProgramFiles "Wireshark\tshark.exe"
if (-not (Test-Path $tshark)) { throw "tshark not found. Install Wireshark and USBPcap (docs/CAPTURE.md)." }

$ifaces = & $tshark -D | ForEach-Object { if ($_ -match '(\\\\\.\\USBPcap\d+)') { $Matches[1] } }
if (-not $ifaces) { throw "No USBPcap interfaces. Install USBPcap, reboot, and run this as admin." }

New-Item -ItemType Directory -Force captures | Out-Null
$stamp = Get-Date -Format "yyyyMMdd-HHmmss"
$base = Join-Path (Resolve-Path captures) "rk-app-$stamp"
$pcap = "$base.pcapng"
$steps = "$base-steps.tsv"
$reports = "$base-reports.tsv"

function Mark([string]$what) {
    $t = [DateTimeOffset]::Now.ToUnixTimeMilliseconds() / 1000.0
    "{0:F3}`t{1}" -f $t, $what | Add-Content $steps
}

"epoch`tevent" | Set-Content $steps
$capArgs = @()
foreach ($i in $ifaces) { $capArgs += @("-i", $i) }
$capArgs += @("-w", $pcap)
$cap = Start-Process -FilePath $tshark -ArgumentList $capArgs -PassThru -WindowStyle Hidden
Start-Sleep -Seconds 3
Mark "capture started"

Write-Host ""
Write-Host "Recording. Close VIA and rklight. Don't type passwords. Never accept a firmware update." -ForegroundColor Yellow
$version = Read-Host "Which RK app version is this (Help/About), and does it show a keyboard firmware version?"
Mark "versions: $version"

$todo = @(
    "Unplug the keyboard, wait 2 s, plug it back in.",
    "Open RK's app and wait until it shows the keyboard.",
    "Pick a built-in effect, then change brightness once and colour once.",
    "Open per-key/custom lighting. Set Esc to red and apply.",
    "Set Esc to blue and apply.",
    "Set WASD red and every other key blue, and apply.",
    "If the app has a live mode (music, screen sync, game), turn it on for 10 s, then off. Otherwise just press Enter.",
    "Unplug the keyboard and plug it back in. Watch whether the custom lighting comes back."
)
$n = 0
foreach ($step in $todo) {
    $n++
    Write-Host ""
    Write-Host "Step $n of $($todo.Count + 1): $step" -ForegroundColor Cyan
    Mark "step $n begin: $step"
    $note = Read-Host "Press Enter when done (or type a note first)"
    Mark "step $n end: $note"
}
$back = Read-Host "After the replug, did the custom lighting come back? (y/n, plus what you saw)"
Mark "persists after replug: $back"
Write-Host ""
Write-Host "Step $($todo.Count + 1): Put the lighting back how you like it." -ForegroundColor Cyan
Mark "step $($todo.Count + 1) begin: restore lighting"
$note = Read-Host "Press Enter when done"
Mark "step $($todo.Count + 1) end: $note"
$extra = Read-Host "Anything else you did or noticed?"
Mark "notes: $extra"

Start-Sleep -Seconds 2
Stop-Process -Id $cap.Id
Start-Sleep -Seconds 1

# The keyboard's bus and address, from its descriptors (captured at each replug; the address
# can change between replugs, so take them all).
$devs = & $tshark -r $pcap -Y "usb.idVendor == 0x342d" -T fields -e usb.bus_id -e usb.device_address | Sort-Object -Unique
if (-not $devs) {
    Write-Host "Couldn't find the keyboard (342D) in the capture. Extract by hand: docs/CAPTURE.md." -ForegroundColor Red
    exit 1
}
$match = ($devs | ForEach-Object { $bus, $addr = $_ -split "`t"; "(usb.bus_id == $bus && usb.device_address == $addr)" }) -join " || "
$filter = "($match) && (usbhid.data || usb.capdata || usb.data_fragment)"
$fields = @("-e", "frame.number", "-e", "frame.time_epoch", "-e", "usb.src", "-e", "usb.dst", "-e", "usb.endpoint_address",
            "-e", "usb.transfer_type", "-e", "usb.setup.bRequest", "-e", "usb.setup.wValue", "-e", "usb.setup.wIndex",
            "-e", "usbhid.data", "-e", "usb.capdata", "-e", "usb.data_fragment")
& $tshark -r $pcap -Y $filter -T fields -E header=y -E separator=/t @fields | Set-Content $reports
$count = (Get-Content $reports | Measure-Object -Line).Lines - 1
Write-Host ""
Write-Host "Done: $count keyboard frames." -ForegroundColor Green
Write-Host "  $pcap (raw, keep local)"
Write-Host "  $steps"
Write-Host "  $reports"
