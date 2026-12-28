# jAuthX Java notices

The Java application includes these notices at `docs/java-notices.md` inside
`JAuth.jar`. Relative links point to files in the same archive or source tree.
The original licenses apply to their respective components.

## JAuth

Derived from [Harvard JAuth](https://github.com/harvardinformatics/JAuth/tree/41f9d2c796357d37e4e96a0514bb8984a21c2672).
Copyright (c) 2016 Harvard University. The full [MIT license](../LICENSE)
is included. The original project credits James Cuff, Michele Clamp,
Jonah Neugeboren and Aaron Kitzmiller. The JAR manifest also credits
John Brunelle. Christopher Grim contributed the secret key dialog.

## Google Authenticator code

Harvard JAuth adapted the passcode generator and Base32 codec for desktop
Java in the `JAuth` package. It credits Steve Weis for both classes and Neal
Gafter for the Base32 codec. These adaptations date back to the
[2011 JAuth import](https://github.com/harvardinformatics/JAuth/commit/2b8eb8cf75f8042a25fcf2fc9f245c527cc477ea).

Google's [archived project metadata](https://storage.googleapis.com/google-code-archive/v2/code.google.com/google-authenticator/project.json)
identifies the [Apache License, Version 2.0](../jars/ZXing-LICENSE.txt).
The 2011 Android sources include
[PasscodeGenerator.java](https://github.com/google/google-authenticator/blob/39bd8eea32a6934cbef261abab46b92edcf9ae1c/mobile/android/src/com/google/android/apps/authenticator/PasscodeGenerator.java)
(Copyright (C) 2009 Google Inc.) and
[Base32String.java](https://github.com/google/google-authenticator/blob/39bd8eea32a6934cbef261abab46b92edcf9ae1c/mobile/android/src/com/google/android/apps/authenticator/Base32String.java).
The JAuth versions use the local package and contain desktop adaptations.

## ZXing Core 3.5.3

[ZXing](https://github.com/zxing/zxing) by the ZXing authors is distributed
under the [Apache License, Version 2.0](../jars/ZXing-LICENSE.txt). The Java
build packages the original `com/google/zxing` classes from
`zxing-core-3.5.3.jar` for local QR decoding.

## Digital-7 Mono 1.02

Created by Sizenko Alexander. © 2008 Style-7. All rights reserved.
The [author's terms](../JAuth/fonts/Digital-7.txt) allow embedding and use
in freeware with credit. Commercial and business use have separate terms.

For a local build, obtain [Digital-7](https://www.1001fonts.com/digital-7-font.html)
under those terms and place the unmodified `digital-7 (mono).ttf` at
`JAuth/fonts/digital.ttf`. The expected SHA-256 is
`58a6983851a3e3c433bbad4d9ac97b01ec204ee81fb29a51222a9286a45598c2`.

## Java runtime

When the distribution includes a Java runtime, its own licenses and notices
are in the runtime's `legal` directory. Keep that directory with the runtime
and check the redistribution and source availability terms for that exact
JDK build.

## Oracle DocumentSizeFilter

The following notice accompanies `JAuth/DocumentSizeFilter.java` and its
compiled class.

```text
Copyright (c) 1995, 2008, Oracle and/or its affiliates. All rights reserved.

Redistribution and use in source and binary forms, with or without
modification, are permitted provided that the following conditions
are met:

  - Redistributions of source code must retain the above copyright
    notice, this list of conditions and the following disclaimer.

  - Redistributions in binary form must reproduce the above copyright
    notice, this list of conditions and the following disclaimer in the
    documentation and/or other materials provided with the distribution.

  - Neither the name of Oracle or the names of its
    contributors may be used to endorse or promote products derived
    from this software without specific prior written permission.

THIS SOFTWARE IS PROVIDED BY THE COPYRIGHT HOLDERS AND CONTRIBUTORS "AS
IS" AND ANY EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT LIMITED TO,
THE IMPLIED WARRANTIES OF MERCHANTABILITY AND FITNESS FOR A PARTICULAR
PURPOSE ARE DISCLAIMED.  IN NO EVENT SHALL THE COPYRIGHT OWNER OR
CONTRIBUTORS BE LIABLE FOR ANY DIRECT, INDIRECT, INCIDENTAL, SPECIAL,
EXEMPLARY, OR CONSEQUENTIAL DAMAGES (INCLUDING, BUT NOT LIMITED TO,
PROCUREMENT OF SUBSTITUTE GOODS OR SERVICES; LOSS OF USE, DATA, OR
PROFITS; OR BUSINESS INTERRUPTION) HOWEVER CAUSED AND ON ANY THEORY OF
LIABILITY, WHETHER IN CONTRACT, STRICT LIABILITY, OR TORT (INCLUDING
NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF THE USE OF THIS
SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE.
```
