# Makes every picture and film in docs/media again, from the shell's own code
# and made-up data. It shows no window, takes no hotkey, reads no saved setting
# and uses no network. The same source gives the same pictures.
#
#   scripts/make-media.ps1 -Out docs/media
#   scripts/make-media.ps1 -Out C:\Temp\media -Only hero,dock
#
# It needs cargo, node and an ffmpeg with libwebp and libx264. Settings is
# filmed from its built page by a harness that is not part of the repository:
# name its folder with -Harness, or settings.webp is left as it is.
param(
    [Parameter(Mandatory)][string]$Out,
    # Where the frames go before they are packed, about 2 GB. The landscape is
    # kept there too, which saves the next run some minutes. Empty the folder
    # after a change to scenes/land.rs.
    [string]$Frames = (Join-Path ([IO.Path]::GetTempPath()) 'sable-media'),
    [string]$Harness,
    [string]$Ffmpeg = 'ffmpeg',
    [string[]]$Only
)
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot
$Out = [IO.Path]::GetFullPath($Out, $PWD.Path)
$Frames = [IO.Path]::GetFullPath($Frames, $PWD.Path)
New-Item -ItemType Directory -Force $Out, $Frames | Out-Null
# Whoever works on this PC goes first. What is started from here follows.
[Diagnostics.Process]::GetCurrentProcess().PriorityClass = 'BelowNormal'

$still = { param($from, $to, $m) & $Ffmpeg -v error -y -i $from -c:v libwebp -preset picture -quality $m.Quality -compression_level 6 $to }
$loop = { param($from, $to, $m) & $Ffmpeg -v error -y -i $from -vf "fps=$($m.Pace)" -c:v libwebp_anim -loop 0 -quality $m.Quality -compression_level 6 $to }
$exact = { param($from, $to) & $Ffmpeg -v error -y -i $from -pix_fmt rgb24 -pred sub -compression_level 9 $to }
$film = {
    param($from, $to, $m)
    & $Ffmpeg -v error -y -i $from -i (Join-Path $Frames 'tour.wav') -c:v libx264 -preset slow -crf $m.Quality `
        -vf 'scale=out_color_matrix=bt709:out_range=tv,format=yuv420p' -colorspace bt709 -color_primaries bt709 -color_trc bt709 `
        -c:a aac -b:a 160k -ar 48000 -shortest -movflags +faststart $to
}
# What there is: the scene that draws it, how it is packed, how good, how many
# pictures a second, and the most it may weigh in KB.
$media = @(
    @{ File = 'hero.webp';          Scene = 'stills::hero';      From = 'hero.png';           How = $still; Quality = 94; Most = 1500 }
    @{ File = 'styles-sable.webp';  Scene = 'stills::styles';    From = 'styles-sable.png';   How = $still; Quality = 95; Most = 400 }
    @{ File = 'styles-dither.webp'; Scene = 'stills::styles';    From = 'styles-dither.png';  How = $still; Quality = 83; Most = 400 }
    @{ File = 'styles-focus.webp';  Scene = 'stills::styles';    From = 'styles-focus.png';   How = $still; Quality = 95; Most = 400 }
    @{ File = 'looks.webp';         Scene = 'stills::looks';     From = 'looks.png';          How = $still; Quality = 95; Most = 500 }
    @{ File = 'named-looks.webp';   Scene = 'stills::named_looks'; From = 'named-looks.png';  How = $still; Quality = 90; Most = 500 }
    @{ File = 'widget-faces.webp';  Scene = 'stills::faces';     From = 'widget-faces.png';   How = $still; Quality = 95; Most = 500 }
    @{ File = 'dock-marks.webp';    Scene = 'stills::marks';     From = 'dock-marks.png';     How = $still; Quality = 95; Most = 500 }
    @{ File = 'files.webp';         Scene = 'stills::files';     From = 'files.png';          How = $still; Quality = 95; Most = 500 }
    @{ File = 'social-preview.png'; Scene = 'stills::social';    From = 'social-preview.png'; How = $exact; Most = 1000 }
    @{ File = 'sable-motion.webp';  Scene = 'loops::motion';     From = 'sable-motion.mkv';   How = $loop;  Quality = 82; Pace = 30; Most = 6000 }
    @{ File = 'dock.webp';          Scene = 'loops::dock';       From = 'dock.mkv';           How = $loop;  Quality = 74; Pace = 60; Most = 1500 }
    @{ File = 'notch.webp';         Scene = 'loops::notch';      From = 'notch.mkv';          How = $loop;  Quality = 78; Pace = 30; Most = 1500 }
    @{ File = 'side-notch.webp';    Scene = 'loops::side_notch'; From = 'side-notch.mkv';     How = $loop;  Quality = 74; Pace = 60; Most = 1500 }
    @{ File = 'search.webp';        Scene = 'loops::search';     From = 'search.mkv';         How = $loop;  Quality = 80; Pace = 60; Most = 1500 }
    @{ File = 'widgets.webp';       Scene = 'loops::widgets';    From = 'widgets.mkv';        How = $loop;  Quality = 80; Pace = 30; Most = 1500 }
    @{ File = 'capture.webp';       Scene = 'loops::capture';    From = 'capture.mkv';        How = $loop;  Quality = 76; Pace = 60; Most = 1500 }
    @{ File = 'settings.webp';      Scene = 'settings';          From = 'settings.mkv';       How = $loop;  Quality = 60; Pace = 30; Most = 1500 }
    @{ File = 'tour-poster.webp';   Scene = 'tour::tour';        From = 'tour-poster.png';    How = $still; Quality = 88; Most = 500 }
    @{ File = 'sable-v08-tour.mp4'; Scene = 'tour::tour';        From = 'tour.mkv';           How = $film;  Quality = 20; Most = 12000 }
)
$asked = @($media | Where-Object {
        ($Harness -or $_.Scene -ne 'settings') -and (-not $Only -or $Only -contains [IO.Path]::GetFileNameWithoutExtension($_.File))
    })

function Invoke-Checked([scriptblock]$what, [string]$failed) {
    $global:LASTEXITCODE = 0
    & $what
    if ($LASTEXITCODE) { throw $failed }
}
$clock = [Diagnostics.Stopwatch]::StartNew()
Push-Location $root
try {
    # Thousands of frames are drawn, so the test program is optimized.
    $env:CARGO_PROFILE_TEST_OPT_LEVEL = '2'
    $env:SABLE_SCENES = $Frames
    $env:SABLE_FFMPEG = $Ffmpeg
    foreach ($scene in $asked.Scene | Select-Object -Unique) {
        Write-Host ('{0,5:n1} min  {1}' -f $clock.Elapsed.TotalMinutes, $scene)
        if ($scene -eq 'settings') {
            Invoke-Checked { node scripts/settings-film.cjs $Harness (Join-Path $Frames 'settings.mkv') $Ffmpeg } 'Settings could not be filmed'
            continue
        }
        Invoke-Checked { cargo test --quiet --locked -p sable --bin sable "scenes::$scene" -- --ignored --exact --test-threads=1 | Out-Null } "$scene could not be drawn"
    }
    foreach ($m in $asked) {
        Invoke-Checked { & $m.How (Join-Path $Frames $m.From) (Join-Path $Out $m.File) $m } "$($m.File) could not be packed"
    }
    if (-not $Only -or $Only -contains 'benchmarks') {
        Invoke-Checked { node scripts/benchmarks.mjs $Out } 'The charts could not be drawn'
    }
}
finally { Pop-Location }

$heavy = foreach ($m in $asked) {
    $kb = [math]::Round((Get-Item (Join-Path $Out $m.File)).Length / 1000)
    Write-Host ('{0,-22}{1,7} KB of {2}' -f $m.File, $kb, $m.Most)
    if ($kb -gt $m.Most) { $m.File }
}
Write-Host "Made in $([math]::Round($clock.Elapsed.TotalMinutes, 1)) minutes."
if ($heavy) { throw "Too large: $($heavy -join ', ')" }
