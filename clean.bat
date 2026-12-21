@echo off
setlocal EnableExtensions

set "PATH=%USERPROFILE%\.cargo\bin;%PATH%"

echo Cleaning target ...
cargo clean
if errorlevel 1 (
    echo [ERROR] Clean failed, exit code %errorlevel%
    exit /b 1
)
echo Done.
