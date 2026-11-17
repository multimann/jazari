<#
.SYNOPSIS
  Builds the G6 curve-timing probes (motion guides) in Flash 8.

.DESCRIPTION
  Runs the builders that make.py wrote (default target\oracle\g6\NAME.jsfl)
  in Flash 8 under the shared Flash lock (run-jsfl.ps1), then converts each
  FLA with JPEXS into an xfl folder. Outputs go to target\oracle\g6\out\NAME
  (NAME.fla, flash8.swf, xfl). The fixtures tests\fixtures\guide-probes\NAME
  are copies of them: copy the three over to replace one, and only on
  purpose (they are what Flash 8 did). A build that hangs (MANIFEST J29) or
  ends with FAILED STEPS above 0 (a Dot not placed, J10) is simply rerun.
  The probes are synthetic (our own geometry); MANIFEST.md, "guide-probes"
  and "How Flash 8 publishes motion guides", describes them.

.EXAMPLE
  python -I tools\oracle\fixtures\guide-probes\g6\make.py
  powershell -NoProfile -ExecutionPolicy Bypass -File tools\oracle\fixtures\guide-probes\g6\build.ps1 -Names g6a,g6b,g6c,g6d,g6f,g6g
#>
param(
    [Parameter(Mandatory = $true)] [string[]] $Names,
    [string] $Builders = '',
    [int] $TimeoutSec = 600,
    [string] $Jar = 'C:\dev\tools\jpexs-fla-convert-3.0.0\fla_convert.jar'
)
$ErrorActionPreference = 'Stop'
$oracle = (Resolve-Path (Join-Path $PSScriptRoot '..\..\..')).Path
. (Join-Path $oracle 'flash-lock.ps1')
$repo = Get-JazariRoot
if (-not $Builders) { $Builders = Join-Path $repo 'target\oracle\g6' }
$root = Join-Path $Builders 'out'
$genDir = Join-Path $Builders 'gen'
$logDir = Join-Path $Builders 'logs'
New-Item -ItemType Directory -Force $genDir, $logDir, $root | Out-Null
$cmd = Get-Command java -ErrorAction SilentlyContinue
$Java = if ($cmd) { $cmd.Source } else { 'C:\Program Files\Eclipse Adoptium\jdk-21.0.12.101-hotspot\bin\java.exe' }
$Names = @($Names | ForEach-Object { $_ -split ',' } | ForEach-Object { $_.Trim() } | Where-Object { $_ })
foreach ($n in $Names) {
    $builder = Join-Path $Builders "$n.jsfl"
    $dir = Join-Path $root $n
    New-Item -ItemType Directory -Force $dir | Out-Null
    $log = Join-Path $logDir "$n.log"
    $prelude = @(
        "// Generated from $n.jsfl; do not edit.",
        "var JZ_OUT = `"$(ConvertTo-FileUri $dir)/`";",
        "var JZ_SRC = `"$(ConvertTo-FileUri $dir)/`";",
        "var JZ_LOG = `"$(ConvertTo-FileUri $log)`";",
        "var JZ_WORK = `"$(ConvertTo-FileUri $logDir)/`";",
        ''
    ) -join "`r`n"
    $gen = Join-Path $genDir "$n.jsfl"
    [byte[]] $bytes = [System.Text.Encoding]::ASCII.GetBytes($prelude) + [System.IO.File]::ReadAllBytes($builder)
    [System.IO.File]::WriteAllBytes($gen, $bytes)
    & powershell -NoProfile -ExecutionPolicy Bypass -File (Join-Path $oracle 'run-jsfl.ps1') `
        -Script $gen -Log $log -TimeoutSec $TimeoutSec
    if ($LASTEXITCODE -ne 0) { Write-Host "$n : BUILD FAILED (launcher exit $LASTEXITCODE)"; continue }
    $xfl = Join-Path $dir 'xfl'
    if (Test-Path $xfl) { Remove-Item -Recurse -Force $xfl }
    $ErrorActionPreference = 'Continue'
    $conv = & $Java -jar $Jar convert --format CS5 --container xfl --charset WINDOWS-1256 (Join-Path $dir "$n.fla") $xfl 2>&1 |
            ForEach-Object { "$_" } | Select-Object -Last 1
    $ErrorActionPreference = 'Stop'
    Write-Host "$n : JPEXS: $conv"
}
