@echo off
rem Build gotiengviet (Rust, x64) va chay toan bo test.
rem GTV_VERSION dat so phien ban trong exe; khong co thi la 0.0.0-dev.
setlocal
cd /d "%~dp0"

cargo test --release || exit /b 1
cargo build --release || exit /b 1
if not exist build mkdir build
copy /y target\release\gotiengviet.exe build\gotiengviet.exe >nul || exit /b 1
echo Da build build\gotiengviet.exe

rem ---- Ban cai (neu da cai Inno Setup 6) ----
set "ISCC="
for %%p in ("%ProgramFiles(x86)%\Inno Setup 6\ISCC.exe" "%ProgramFiles%\Inno Setup 6\ISCC.exe" "%LOCALAPPDATA%\Programs\Inno Setup 6\ISCC.exe") do if exist %%p set "ISCC=%%~p"
if not defined ISCC (echo Bo qua ban cai: chua cai Inno Setup 6 & exit /b 0)
set "ISSDEF="
if defined GTV_VERSION set "ISSDEF=/DAppVersion=%GTV_VERSION%"
"%ISCC%" /Q %ISSDEF% installer\gotiengviet.iss || exit /b 1
echo Da build build\installer
