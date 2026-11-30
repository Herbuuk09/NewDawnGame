@echo off
setlocal
cd /d "%~dp0"

rem Derleme ciktilari oyun klasorunu sisirmesin: disarida tutulur
rem (.cargo\config.toml ile ayni yer). O klasoru silmek guvenlidir.
set "CARGO_TARGET_DIR=%LOCALAPPDATA%\NewDawnBuild\target"
set "OUT=%CARGO_TARGET_DIR%\release"

echo [1/4] Cargo ve proje kontrol ediliyor...
where cargo >nul 2>nul
if errorlevel 1 (
    echo HATA: Cargo bulunamadi. Rustup ile Rust arac zincirini kurun.
    pause
    exit /b 1
)

if not exist "Cargo.toml" (
    echo HATA: Cargo.toml bulunamadi. Bu dosya src klasorunun bir ustunde olmali.
    pause
    exit /b 1
)

rem Surum numarasi Cargo.toml'daki version satirindan alinir
set "VER="
for /f "tokens=2 delims==" %%v in ('findstr /b /c:"version" Cargo.toml') do if not defined VER set "VER=%%~v"
set "VER=%VER: =%"
set "VER=%VER:"=%"
if "%VER%"=="" set "VER=dev"

echo [2/4] Oyun ve launcher derleniyor (surum %VER%)...
cargo build --release --bin new_dawn --bin new_dawn_launcher --bin new_dawn_relay
if errorlevel 1 (
    echo.
    echo HATA: Derleme basarisiz. Yukaridaki Rust hatalarini kontrol edin.
    pause
    exit /b 1
)

if not exist "%OUT%\new_dawn.exe" (
    echo HATA: Derleme tamamlandi gorunuyor, EXE dosyasi bulunamadi.
    pause
    exit /b 1
)

echo [3/4] Oyun versions\%VER% klasorune kopyalaniyor...
if not exist "versions\%VER%" mkdir "versions\%VER%"
copy /Y "%OUT%\new_dawn.exe" "versions\%VER%\NewDawn.exe" >nul
if errorlevel 1 (
    echo HATA: Oyun EXE'si kopyalanamadi. Oyun acik olabilir, kapatip tekrar deneyin.
    pause
    exit /b 1
)

echo [4/4] Launcher kopyalaniyor...
copy /Y "%OUT%\new_dawn_launcher.exe" "NewDawnLauncher.exe" >nul
if errorlevel 1 (
    echo HATA: Launcher kopyalanamadi. Launcher acik olabilir, kapatip tekrar deneyin.
    pause
    exit /b 1
)

rem Relay sunucusu (CGNAT icin, public IP'li bir makinede calistirilir)
copy /Y "%OUT%\new_dawn_relay.exe" "NewDawnRelay.exe" >nul

echo.
echo BASARILI!
echo   Launcher: "%~dp0NewDawnLauncher.exe"
echo   Oyun    : "%~dp0versions\%VER%\NewDawn.exe"
echo Eski bir surumu saklamak icin Cargo.toml'daki version'u yukseltip tekrar derleyin;
echo her surum versions klasorunde ayri durur ve launcher'dan secilebilir.
pause
exit /b 0
