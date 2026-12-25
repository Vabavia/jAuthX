@echo off
setlocal

set "PROJECT=%~dp0"
set "VSDEVCMD=C:\Program Files (x86)\Microsoft Visual Studio\18\BuildTools\Common7\Tools\VsDevCmd.bat"
for /d %%D in ("%PROJECT%.tools\nik-full\*") do set "NIK_HOME=%%~fD"

if not exist "%VSDEVCMD%" (
  echo Visual Studio Build Tools not found.
  exit /b 1
)
if not exist "%NIK_HOME%\bin\native-image.cmd" (
  echo Liberica Native Image Kit not found in .tools\nik-full.
  exit /b 1
)

if not exist "%PROJECT%dist-native" mkdir "%PROJECT%dist-native"
call "%VSDEVCMD%" -arch=x64 -host_arch=x64 || exit /b 1

cd /d "%PROJECT%" || exit /b 1
if not exist ".build\classes" mkdir ".build\classes"
"%NIK_HOME%\bin\javac.exe" --release 11 -encoding UTF-8 -cp "jars/*;." -d .build\classes JAuth\AuthenticatorGUI.java || exit /b 1
pushd .build\classes || exit /b 1
"%NIK_HOME%\bin\jar.exe" xf "..\..\jars\forms-1.1.0.jar" com || exit /b 1
"%NIK_HOME%\bin\jar.exe" xf "..\..\jars\zxing-core-3.5.3.jar" com || exit /b 1
popd
"%NIK_HOME%\bin\jar.exe" cfm JAuth.jar manifest -C .build\classes JAuth -C .build\classes com JAuth/fonts JAuth/logo jars/ZXing-LICENSE.txt || exit /b 1

rc.exe /nologo /fo "%PROJECT%.build\JAuth.res" "%PROJECT%JAuth.rc" || exit /b 1

call "%NIK_HOME%\bin\native-image.cmd" ^
  --no-fallback ^
  -Djava.awt.headless=false ^
  -o "%PROJECT%dist-native\JAuth" ^
  -H:IncludeResources="JAuth/.*\.(png|ttf|icns)" ^
  -H:ConfigurationFileDirectories="%PROJECT%native-image" ^
  -H:NativeLinkerOption="%PROJECT%.build\JAuth.res" ^
  -H:+ReportExceptionStackTraces ^
  -jar "%PROJECT%JAuth.jar"

if errorlevel 1 exit /b %errorlevel%
editbin.exe /nologo /SUBSYSTEM:WINDOWS "%PROJECT%dist-native\JAuth.exe" || exit /b 1

"%PROJECT%.tools\inno\ISCC.exe" "%PROJECT%JAuth.iss" || exit /b 1

echo Built: %PROJECT%dist\JAuth-Setup-1.0.1.exe
exit /b 0
