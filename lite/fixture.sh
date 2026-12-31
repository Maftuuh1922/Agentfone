set -eu
cd "$(dirname "$0")"
export JAVA_HOME="$HOME/Library/Android/runtime/jdk21/Contents/Home"
export PATH="$JAVA_HOME/bin:$HOME/Library/Android/sdk/build-tools/35.0.0:$PATH"
a="$HOME/Library/Android/sdk/platforms/android-35/android.jar"
mkdir -p out
javac --release 8 -classpath "$a" -d out Main.java
d8 --min-api 21 --lib "$a" --output out out/dev/gawai/Main.class
aapt2 link -I "$a" --manifest AndroidManifest.xml -o out/demo.apk
cd out; zip -q -0 demo.apk classes.dex
dexdump -d classes.dex
