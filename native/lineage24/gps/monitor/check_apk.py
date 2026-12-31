from pathlib import Path
import subprocess, zipfile, sys
apk = Path(sys.argv[1])
assert apk.is_file(), 'no receiver APK'
out = subprocess.check_output(['aapt2', 'dump', 'badging', str(apk)], text=True)
assert "package: name='dev.gawai.receiver'" in out
assert "launchable-activity: name='dev.gawai.receiver.Main'" in out
assert {s.split("'")[1] for s in out.splitlines() if s.startswith('uses-permission')} == {
    'android.permission.ACCESS_FINE_LOCATION', 'android.permission.ACCESS_COARSE_LOCATION'}
with zipfile.ZipFile(apk) as archive:
    dex = archive.read('classes.dex')
    for name in (b'isMock', b'getElapsedRealtimeNanos', b'requestLocationUpdates', b'removeUpdates', b'onStop', b'setKeepScreenOn', b'Ldev/gawai/receiver/FixGate;'):
        assert name in dex, name
    for name in (b'addTestProvider', b'getLastKnownLocation', b'FixGateTest', b'setTestProviderLocation'):
        assert name not in dex, name
print('Receiver package, permissions and DEX checks OK')
