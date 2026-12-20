# Run the Windows setup remotely or use -List for a read-only inventory.
#   install.ps1 -List
#   install.ps1 -Setup <path\TuneSync-x.y.z-setup.exe> [-App "SuperRack SoundGrid"] [-NoSurface]
#   install.ps1 -Uninstall
[CmdletBinding(DefaultParameterSetName='List')]
param(
    [Parameter(ParameterSetName='Setup',Mandatory=$true)][string]$Setup,
    [Parameter(ParameterSetName='Setup')][string]$App,
    [Parameter(ParameterSetName='Setup')][switch]$NoSurface,
    [Parameter(ParameterSetName='Remove',Mandatory=$true)][switch]$Uninstall,
    [Parameter(ParameterSetName='List')][switch]$List
)
$ErrorActionPreference = 'Stop'
function Get-TuneSyncHost {
    $paths = @(${env:ProgramFiles(x86)}, $env:ProgramW6432, $env:ProgramFiles) | Where-Object { $_ } | Select-Object -Unique
    foreach ($path in $paths) {
        $waves = Join-Path $path 'Waves'
        if (!(Test-Path -LiteralPath $waves -PathType Container)) { continue }
        if ((Get-Item -LiteralPath $waves).Attributes -band [IO.FileAttributes]::ReparsePoint) { continue }
        foreach ($folder in Get-ChildItem -LiteralPath $waves -Directory) {
            if ($folder.Attributes -band [IO.FileAttributes]::ReparsePoint) { continue }
            $modules = Join-Path $folder.FullName 'Modules'
            if (!(Test-Path -LiteralPath $modules -PathType Container)) { continue }
            if ((Get-Item -LiteralPath $modules).Attributes -band [IO.FileAttributes]::ReparsePoint) { continue }
            $core = (Test-Path -LiteralPath "$modules\MixerCoreSG.dll" -PathType Leaf) -or
                    (Test-Path -LiteralPath "$modules\MixerCore.dll" -PathType Leaf)
            if (!$core -or
                !(Test-Path -LiteralPath "$modules\SurfaceDriver_App.dll" -PathType Leaf)) { continue }
            $exe = Join-Path $folder.FullName ($folder.Name + '.exe')
            if (!(Test-Path -LiteralPath $exe -PathType Leaf)) {
                $exes = @(Get-ChildItem -LiteralPath $folder.FullName -File -Filter '*.exe')
                if ($exes.Count -ne 1) { continue }
            }
            $dll = Join-Path $modules 'TuneSync_Control.dll'
            $version = if (Test-Path -LiteralPath $dll -PathType Leaf) { (Get-Item -LiteralPath $dll).VersionInfo.FileVersion } else { 'Not installed' }
            [pscustomobject]@{App=$folder.Name; TuneSync=$version; Modules=$modules}
        }
    }
}

if ($PSCmdlet.ParameterSetName -eq 'List') { Get-TuneSyncHost; return }
# The installer handles running-host checks, including during uninstall.
$options = @('/VERYSILENT','/SUPPRESSMSGBOXES','/NORESTART')
if ($Uninstall) {
    $u = Get-ChildItem -LiteralPath "$env:ProgramW6432\TuneSync" -Filter 'unins*.exe' -ErrorAction SilentlyContinue | Select-Object -First 1
    if (-not $u) { 'TuneSync is not installed'; exit 0 }
    $program = $u.FullName
} else {
    $program = (Resolve-Path -LiteralPath $Setup).ProviderPath
    if ($App) {
        if (@(Get-TuneSyncHost | Where-Object App -eq $App).Count -ne 1) { throw "No unique Waves installation named $App" }
        $options += '/HOST="' + $App + '"'
    }
    $tasks = if ($NoSurface) { '' } else { 'addsurface' }
    $log = Join-Path $env:TEMP 'tunesync-setup.log'
    $options += "/TASKS=$tasks"
    $options += '/LOG="' + $log + '"'
    "Setup log at $log"
}
$p = Start-Process -Wait -WindowStyle Hidden -PassThru -FilePath $program -ArgumentList $options
if ($p.ExitCode -ne 0) { Write-Warning "TuneSync setup returned $($p.ExitCode). Check that the selected apps are closed."; exit $p.ExitCode }
Get-TuneSyncHost
