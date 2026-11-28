# Source GUI only; synthetic user data and safeguards are installed by isolated_gui.py.
$projectRoot = Split-Path -Parent $PSScriptRoot
$pythonGui = Join-Path $projectRoot '.venv-upgrade\Scripts\pythonw.exe'
$launcher = Join-Path $PSScriptRoot 'isolated_gui.py'
$testRoot = Join-Path $projectRoot 'Temp\release-0.10.2\source-gui'
if (-not (Test-Path -LiteralPath $pythonGui -PathType Leaf)) {
    throw 'The restored .venv-upgrade Python GUI runtime is missing.'
}
$testArguments = '"{0}" --user-root "{1}"' -f $launcher, $testRoot
Start-Process -FilePath $pythonGui -ArgumentList $testArguments -WorkingDirectory $projectRoot -WindowStyle Normal
