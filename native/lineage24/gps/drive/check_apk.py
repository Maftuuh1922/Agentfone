import sys, subprocess, zipfile
apk = sys.argv[1]
manifest = subprocess.check_output(['aapt2','dump','badging',apk],text=True)
assert "package: name='dev.gawai.drive'" in manifest
assert "launchable-activity: name='dev.gawai.gps.Main'" in manifest
assert {line.split("'")[1] for line in manifest.splitlines() if line.startswith('uses-permission')} == {
    'android.permission.ACCESS_MOCK_LOCATION','android.permission.FOREGROUND_SERVICE','android.permission.POST_NOTIFICATIONS'}
with zipfile.ZipFile(apk) as z:
    dex = z.read('classes.dex')
    for label in (b'addTestProvider',b'setTestProviderLocation',b'removeTestProvider',b'onTimeout',b'stopForeground',b'stopSelf',b'areNotificationsEnabled',b'Ldev/gawai/gps/Playback;'):
        assert label in dex, label
    for label in (b'requestLocationUpdates',b'getLastKnownLocation',b'PlanTest',b'RouteTest'):
        assert label not in dex, label
print('Drive APK package, activity, permissions, DEX lifecycle checks OK')
