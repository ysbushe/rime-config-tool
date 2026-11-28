param([string]$Python = "", [string]$EnvironmentName = ".venv-upgrade")
$ErrorActionPreference = "Stop"
$projectRoot = Split-Path -Parent $PSScriptRoot
if ([IO.Path]::GetFileName($EnvironmentName) -ne $EnvironmentName -or $EnvironmentName -eq ".venv") {
    throw "Use a new environment directory name; the legacy .venv is preserved."
}
$runtime = Join-Path $projectRoot $EnvironmentName
$interpreter = Join-Path $runtime "Scripts\python.exe"
if (!$Python) {
    $launcher = Get-Command py.exe -ErrorAction SilentlyContinue
    if ($launcher) { $Python = (& $launcher.Source -3.13 -c "import sys; print(sys.executable)").Trim() }
    else { $Python = (Get-Command python.exe -ErrorAction Stop).Source }
}
& $Python -c "import sys; assert sys.version_info[:2] == (3,13), 'Python 3.13 required'; print(sys.version)"
if ($LASTEXITCODE -ne 0) { throw "Python version check failed" }
$temporary = Join-Path $projectRoot "Temp\environment-restore"
New-Item -ItemType Directory -Path $temporary -Force | Out-Null
$env:TEMP = $temporary
$env:TMP = $temporary
if (Test-Path -LiteralPath $runtime) {
    if (!(Test-Path -LiteralPath $interpreter)) { throw "Existing environment incomplete; preserve it and choose another name" }
    & $interpreter -c "import sys; assert sys.version_info[:2] == (3,13)"
    if ($LASTEXITCODE -ne 0) { throw "Existing environment invalid; preserve it and choose another name" }
} else {
    & $Python -m venv $runtime
    if ($LASTEXITCODE -ne 0) { throw "Environment creation failed; directory preserved" }
}
& $interpreter -m pip install -r (Join-Path $projectRoot "requirements-upgrade-lock.txt")
if ($LASTEXITCODE -ne 0) { throw "Dependency restore failed" }
& $interpreter -c "from PySide6.QtWidgets import QApplication; import pypinyin, yaml, pytest; print('Source runtime ready')"
if ($LASTEXITCODE -ne 0) { throw "Dependency check failed" }
Write-Output "Source environment: $interpreter"
