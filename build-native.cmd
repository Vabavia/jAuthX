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
if not exist "%PROJECT%JAuth\fonts\digital.ttf" (
  echo Missing JAuth\fonts\digital.ttf. See docs\java-notices.md for font requirements.
  exit /b 1
)

if not exist "%PROJECT%dist-native" mkdir "%PROJECT%dist-native"
call "%VSDEVCMD%" -arch=x64 -host_arch=x64 || exit /b 1

cd /d "%PROJECT%" || exit /b 1
set "CLASSES=.build\native-%RANDOM%-%RANDOM%"
mkdir "%CLASSES%" || exit /b 1
"%NIK_HOME%\bin\javac.exe" --release 11 -encoding UTF-8 -cp "jars/zxing-core-3.5.3.jar" -sourcepath . -d "%CLASSES%" JAuth\AuthenticatorGUI.java || exit /b 1
pushd "%CLASSES%" || exit /b 1
"%NIK_HOME%\bin\jar.exe" xf "..\..\jars\zxing-core-3.5.3.jar" com/google/zxing || exit /b 1
popd
"%NIK_HOME%\bin\jar.exe" cfm JAuth.jar manifest -C "%CLASSES%" JAuth -C "%CLASSES%" com/google/zxing @java-resources.txt || exit /b 1

rc.exe /nologo /fo "%PROJECT%.build\JAuth.res" "%PROJECT%JAuth.rc" || exit /b 1

call "%NIK_HOME%\bin\native-image.cmd" ^
  --no-fallback ^
  -Djava.awt.headless=false ^
  -o "%PROJECT%dist-native\JAuth" ^
  -H:IncludeResources="(JAuth/.*\.(png|ttf|txt)|LICENSE|docs/java-notices\.md|jars/ZXing-LICENSE\.txt)" ^
  -H:ConfigurationFileDirectories="%PROJECT%native-image" ^
  -H:NativeLinkerOption="%PROJECT%.build\JAuth.res" ^
  -H:+ReportExceptionStackTraces ^
  -jar "%PROJECT%JAuth.jar"

if errorlevel 1 exit /b %errorlevel%
editbin.exe /nologo /SUBSYSTEM:WINDOWS "%PROJECT%dist-native\JAuth.exe" || exit /b 1

"%PROJECT%.tools\inno\ISCC.exe" "%PROJECT%JAuth.iss" || exit /b 1

echo Built: %PROJECT%dist\JAuth-Setup-1.0.1.exe
exit /b 0
