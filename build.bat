@echo off
setlocal EnableExtensions

set "ROOT=%~dp0"
if "%ROOT:~-1%"=="\" set "ROOT=%ROOT:~0,-1%"
set "TARGET=x86_64-pc-windows-gnu"
set "WATCH_TARGET=x86_64-unknown-linux-musl"
set "RELEASE=%ROOT%\target\%TARGET%\release"
set "PATH=%USERPROFILE%\.cargo\bin;%USERPROFILE%\.mingw64\mingw64\bin;%PATH%"
set "RUNNER_TEMP=%TEMP%"
set "WINC_ROOT=%ROOT%"
set "WINC_RELEASE=%RELEASE%"

echo [1/4] Building winc + winc-pty ...
cargo build --release --locked --target %TARGET% -p winc -p winc-pty
if errorlevel 1 goto :err

echo [2/4] Generating icons ...
cargo xtask icons "%RELEASE%\bundle\icons"
if errorlevel 1 goto :err

echo [3/4] Cross-compiling winc-watch ...
set "CARGO_TARGET_X86_64_UNKNOWN_LINUX_MUSL_LINKER=rust-lld"
cargo build --release --locked --target %WATCH_TARGET% -p winc-watch
if errorlevel 1 goto :err

echo [4/4] Packaging portable zip ...
if not exist "%RELEASE%\conpty.dll" call :conpty
if errorlevel 1 goto :err
if not exist "%RELEASE%\OpenConsole.exe" call :conpty
if errorlevel 1 goto :err
call :config
if errorlevel 1 goto :err
powershell -NoProfile -ExecutionPolicy Bypass -File "%ROOT%\release\windows\package.ps1" -Phase portable -Target %TARGET%
if errorlevel 1 goto :err

echo.
echo Done: %RELEASE%\bundle\portable\Winc-*-windows-x64-portable.zip
exit /b 0

:conpty
powershell -NoProfile -ExecutionPolicy Bypass -Command "$ProgressPreference='SilentlyContinue'; $u='https://api.nuget.org/v3-flatcontainer/microsoft.windows.console.conpty/1.25.260930003/microsoft.windows.console.conpty.1.25.260930003.nupkg'; $p=Join-Path $env:TEMP 'conpty.nupkg'; Invoke-WebRequest -Uri $u -OutFile $p -UseBasicParsing; Add-Type -AssemblyName System.IO.Compression.FileSystem; $a=[IO.Compression.ZipFile]::OpenRead($p); $d=$env:WINC_RELEASE; [IO.Compression.ZipFileExtensions]::ExtractToFile($a.GetEntry('runtimes/win-x64/native/conpty.dll'),(Join-Path $d 'conpty.dll'),$true); [IO.Compression.ZipFileExtensions]::ExtractToFile($a.GetEntry('build/native/runtimes/x64/OpenConsole.exe'),(Join-Path $d 'OpenConsole.exe'),$true); $a.Dispose(); Remove-Item $p"
exit /b %errorlevel%

:config
powershell -NoProfile -ExecutionPolicy Bypass -Command "$v=(Get-Content -Raw (Join-Path $env:WINC_ROOT 'VERSION')).Trim(); [pscustomobject]@{version=$v;msiVersion=$v;channel='stable';productName='winc';identifier='com.deeix.winc';certificateThumbprint='';updateChannels='';updatePublicKey=''} | ConvertTo-Json | Out-File (Join-Path $env:RUNNER_TEMP 'build-config.json') -Encoding utf8"
exit /b %errorlevel%

:err
echo.
echo [ERROR] Build failed, exit code %errorlevel%
exit /b 1
