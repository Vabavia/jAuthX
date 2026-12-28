@echo off
setlocal
cd /d "%~dp0"
if not defined JAVA_HOME for /d %%D in (".tools\jdk\*") do set "JAVA_HOME=%%~fD"
if not exist "%JAVA_HOME%\bin\jpackage.exe" exit /b 1
if not exist "JAuth\fonts\digital.ttf" (
  echo Missing JAuth\fonts\digital.ttf. See docs\java-notices.md for font requirements.
  exit /b 1
)
set "PATH=%JAVA_HOME%\bin;%PATH%"
set "WORK=.build\win-%RANDOM%-%RANDOM%"
mkdir "%WORK%\classes" "%WORK%\input" "%WORK%\output" || exit /b 1
javac --release 11 -encoding UTF-8 -cp "jars/zxing-core-3.5.3.jar" -sourcepath . -d "%WORK%\classes" JAuth\AuthenticatorGUI.java || exit /b 1
pushd "%WORK%\classes" || exit /b 1
jar xf "..\..\..\jars\zxing-core-3.5.3.jar" com/google/zxing || exit /b 1
popd
jar cfm "%WORK%\input\JAuth.jar" manifest -C "%WORK%\classes" JAuth -C "%WORK%\classes" com/google/zxing @java-resources.txt || exit /b 1
jpackage --type app-image --input "%WORK%\input" --main-jar JAuth.jar --main-class JAuth.AuthenticatorGUI --name jAuthX --icon JAuth\logo\logo.ico --dest "%WORK%\output" --add-modules java.desktop,java.logging,java.naming,jdk.crypto.ec || exit /b 1
if not exist dist mkdir dist
tar -a -cf "dist\jAuthX-Windows-x64.zip" -C "%WORK%\output" jAuthX || exit /b 1
