@echo off
rem Builds mdview.exe from a normal command prompt (no developer prompt needed: cargo finds the MSVC
rem linker and build.rs finds rc.exe of the Windows SDK). build.rs also runs npm for web/dist
rem (npm ci only when package-lock.json changed, npm run build only when web sources changed).
rem   build.cmd                build (x64)
rem   build.cmd --test         build, then run the unit tests (used by CI)
rem   build.cmd --arch arm64   cross-compile for ARM64 on an x64 machine (tests cannot run there)
rem Output: target\x86_64-pc-windows-msvc\release\mdview.exe or target\aarch64-pc-windows-msvc\release\mdview.exe
setlocal
set "ROOT=%~dp0"
set "ARCH=x64"
set "RUN_TESTS=0"
:args
if "%~1"=="" goto args_done
if /i "%~1"=="--test" (
  set "RUN_TESTS=1"
) else if /i "%~1"=="--arch" (
  set "ARCH=%~2"
  shift
) else (
  echo error: unknown option %1
  exit /b 1
)
shift
goto args
:args_done
if /i "%ARCH%"=="x64" (
  set "TARGET=x86_64-pc-windows-msvc"
) else if /i "%ARCH%"=="arm64" (
  set "TARGET=aarch64-pc-windows-msvc"
) else (
  echo error: --arch must be x64 or arm64
  exit /b 1
)
if /i "%ARCH%"=="arm64" if "%RUN_TESTS%"=="1" (
  echo error: ARM64 tests cannot run on an x64 machine.
  exit /b 1
)

where cargo >nul 2>nul
if errorlevel 1 (
  echo error: cargo not found. Install Rust from https://rustup.rs/ with the MSVC toolchain.
  exit /b 1
)
where npm >nul 2>nul
if errorlevel 1 (
  echo error: npm not found. Install Node.js 22.
  exit /b 1
)

pushd "%ROOT%"
rustup target add %TARGET%
if errorlevel 1 goto failed
cargo build --release --target %TARGET% -p mdview
if errorlevel 1 goto failed
if "%RUN_TESTS%"=="1" (
  cargo test --workspace --target %TARGET%
  if errorlevel 1 goto tests_failed
)
popd
echo.
echo Built: "%ROOT%target\%TARGET%\release\mdview.exe"
exit /b 0

:failed
popd
echo error: build failed.
exit /b 1
:tests_failed
popd
echo error: tests failed.
exit /b 1
