@echo off
chcp 65001 >nul
setlocal EnableExtensions
cd /d "%~dp0"
title NooXBT - Kurulum paketi olusturucu

set "VER="
rem Sürüm Cargo.toml'daki "version" satırından okunur
for /f "tokens=2 delims== " %%v in ('findstr /B /C:"version = " Cargo.toml') do if not defined VER set "VER=%%~v"
if not defined VER set "VER=0.0.0"
set "PF86=%ProgramFiles(x86)%"
if "%PF86%"=="" set "PF86=%ProgramFiles%"

echo.
echo   ███╗   ██╗ ██████╗  ██████╗ ██╗  ██╗██████╗ ████████╗
echo   ████╗  ██║██╔═══██╗██╔═══██╗╚██╗██╔╝██╔══██╗╚══██╔══╝
echo   ██╔██╗ ██║██║   ██║██║   ██║ ╚███╔╝ ██████╔╝   ██║
echo   ██║╚██╗██║██║   ██║██║   ██║ ██╔██╗ ██╔══██╗   ██║
echo   ██║ ╚████║╚██████╔╝╚██████╔╝██╔╝ ██╗██████╔╝   ██║
echo   ╚═╝  ╚═══╝ ╚═════╝  ╚═════╝ ╚═╝  ╚═╝╚═════╝    ╚═╝
echo   Bluetooth tepsi yöneticisi v%VER%  ·  NooXRii · NIGHTCREW
echo.

rem ------------------------------------------------------------ 1/4 Rust
echo [1/4] Rust kontrol ediliyor...
if exist "%USERPROFILE%\.cargo\bin\cargo.exe" set "PATH=%USERPROFILE%\.cargo\bin;%PATH%"
where cargo >nul 2>nul
if not errorlevel 1 goto :rust_ok
echo       Rust (cargo) bulunamadı.
where winget >nul 2>nul
if errorlevel 1 goto :rust_manual
choice /C EH /N /M "      Rust'ı winget ile şimdi kurayım mı? [E=Evet / H=Hayır] "
if errorlevel 2 goto :rust_manual
winget install -e --id Rustlang.Rustup --accept-source-agreements --accept-package-agreements
set "PATH=%USERPROFILE%\.cargo\bin;%PATH%"
where cargo >nul 2>nul
if not errorlevel 1 goto :rust_ok
:rust_manual
echo.
echo   Rust gerekli. https://rustup.rs adresinden rustup-init.exe ile kurun,
echo   sonra bu dosyayı yeniden çalıştırın.
goto :fail
:rust_ok
for /f "delims=" %%v in ('rustc --version') do echo       %%v

rem ------------------------------------------------------------ 2/4 MSVC derleyici
echo [2/4] Visual C++ derleme araçları kontrol ediliyor...
set "VSWHERE=%PF86%\Microsoft Visual Studio\Installer\vswhere.exe"
set "VCFOUND="
set "TC="
if exist "%VSWHERE%" for /f "usebackq delims=" %%i in (`"%VSWHERE%" -latest -products * -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath`) do set "VCFOUND=%%i"
if defined VCFOUND goto :vc_ok
echo       "C++ ile masaüstü geliştirme" araçları (MSVC) bulunamadı.
echo.
echo       [V] Visual Studio Build Tools kur (önerilen, ~2-3 GB, winget ile)
echo       [G] GNU araç zinciriyle derle (Visual Studio gerekmez, ~300 MB)
echo       [H] İptal
choice /C VGH /N /M "      Seçimin [V/G/H]: "
if errorlevel 3 goto :fail
if errorlevel 2 goto :use_gnu
where winget >nul 2>nul
if errorlevel 1 goto :vc_manual
winget install -e --id Microsoft.VisualStudio.2022.BuildTools --accept-source-agreements --accept-package-agreements --override "--wait --passive --add Microsoft.VisualStudio.Workload.VCTools --includeRecommended"
goto :vc_ok
:use_gnu
echo       GNU araç zinciri hazırlanıyor...
rustup toolchain install stable-x86_64-pc-windows-gnu --profile minimal
if errorlevel 1 goto :fail
set "TC=+stable-x86_64-pc-windows-gnu"
goto :vc_ok
:vc_manual
echo.
echo   https://visualstudio.microsoft.com/visual-cpp-build-tools/ adresinden
echo   Build Tools'u kurup "C++ ile masaüstü geliştirme" iş yükünü seçin.
goto :fail
:vc_ok
echo       "C++ ile masaüstü geliştirme" araçları bulunamadı (Rust'ın bağlayıcısı için gerekli).
where winget >nul 2>nul
if errorlevel 1 goto :vc_manual
choice /C EH /N /M "      Visual Studio Build Tools (C++) winget ile kurulsun mu? ~2-3 GB [E/H] "
if errorlevel 2 goto :vc_manual
winget install -e --id Microsoft.VisualStudio.2022.BuildTools --accept-source-agreements --accept-package-agreements --override "--wait --passive --add Microsoft.VisualStudio.Workload.VCTools --includeRecommended"
goto :vc_ok
:vc_manual
echo.
echo   https://visualstudio.microsoft.com/visual-cpp-build-tools/ adresinden
echo   Build Tools'u kurup "C++ ile masaüstü geliştirme" iş yükünü seçin.
goto :fail
:vc_ok
echo       Tamam.

rem ------------------------------------------------------------ 3/4 derleme
echo [3/4] NooXBT derleniyor (release)...
cargo %TC% build --release
if errorlevel 1 goto :build_fail
if not exist "target\release\NooXBT.exe" goto :build_fail
if not exist "dist" mkdir "dist"
copy /Y "target\release\NooXBT.exe" "dist\NooXBT.exe" >nul
for %%A in ("dist\NooXBT.exe") do echo       NooXBT.exe hazır (%%~zA bayt)

rem ------------------------------------------------------------ 4/4 kurulum paketi
echo [4/4] Kurulum paketi hazırlanıyor (NSIS)...
set "MAKENSIS="
for /f "delims=" %%i in ('where makensis 2^>nul') do if not defined MAKENSIS set "MAKENSIS=%%i"
if not defined MAKENSIS if exist "%PF86%\NSIS\makensis.exe" set "MAKENSIS=%PF86%\NSIS\makensis.exe"
if not defined MAKENSIS if exist "%ProgramFiles%\NSIS\makensis.exe" set "MAKENSIS=%ProgramFiles%\NSIS\makensis.exe"
if defined MAKENSIS goto :nsis_ok
echo       NSIS bulunamadı.
where winget >nul 2>nul
if errorlevel 1 goto :nsis_manual
choice /C EH /N /M "      NSIS (ücretsiz kurulum oluşturucu) winget ile kurulsun mu? [E/H] "
if errorlevel 2 goto :nsis_manual
winget install -e --id NSIS.NSIS --accept-source-agreements --accept-package-agreements
if exist "%PF86%\NSIS\makensis.exe" set "MAKENSIS=%PF86%\NSIS\makensis.exe"
if not defined MAKENSIS if exist "%ProgramFiles%\NSIS\makensis.exe" set "MAKENSIS=%ProgramFiles%\NSIS\makensis.exe"
if defined MAKENSIS goto :nsis_ok
:nsis_manual
echo.
echo   Kurulum paketi atlandı. https://nsis.sourceforge.io adresinden NSIS 3
echo   kurup bu dosyayı yeniden çalıştırın. Taşınabilir exe: dist\NooXBT.exe
goto :done
:nsis_ok
"%MAKENSIS%" /V2 /DVERSION=%VER% "installer\NooXBT.nsi"
if errorlevel 1 goto :nsis_fail
echo       dist\NooXBT-Setup-%VER%.exe hazır.

:done
echo.
echo   Bitti. Çıktılar "dist" klasöründe:
echo     - NooXBT-Setup-%VER%.exe  (kurulum)
echo     - NooXBT.exe              (taşınabilir)
echo.
start "" explorer "%~dp0dist"
pause
exit /b 0

:build_fail
echo.
echo   [HATA] Derleme başarısız. Yukarıdaki hata mesajına bakın.
goto :fail
:nsis_fail
echo.
echo   [HATA] NSIS kurulum derlemesi başarısız.
:fail
echo.
pause
exit /b 1
