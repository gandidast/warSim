@echo off
setlocal
cd /d "%~dp0"

if "%~1"=="--build" (
    shift
    echo Building WarSim in release mode...
    cargo build --release
    if errorlevel 1 (
        echo Build failed!
        pause
        exit /b 1
    )
) else if not exist "target\release\warsim-app.exe" (
    echo Release binary not found. Building WarSim in release mode...
    cargo build --release
    if errorlevel 1 (
        echo Build failed!
        pause
        exit /b 1
    )
)

"target\release\warsim-app.exe" %*
set EXITCODE=%ERRORLEVEL%
if not "%EXITCODE%"=="0" (
    echo WarSim exited with error code %EXITCODE%.
    pause
    exit /b %EXITCODE%
)
