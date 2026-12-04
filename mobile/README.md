# Kalker Android app

Build the WebAssembly engine and install the web dependencies using the
[instructions in web/](../web/README.md#build-this-fork-from-source), then:

```sh
cd mobile
npm ci
npm test
npm run build
npx cap sync android
cd android
./gradlew assembleDebug
```

An Android SDK and a Java version supported by this project's Gradle wrapper
are required. The mobile app uses the web bundle built from the same
checkout, not the upstream web component from npm.

When changing the release version, edit `mobile/package.json` and regenerate
`mobile/version.txt` with `python3 mobile/extract-version.py`. Gradle and
F-Droid both use that generated metadata.

The original Android application ID is preserved. An APK signed with a
different key cannot update an existing installation of the same ID.
