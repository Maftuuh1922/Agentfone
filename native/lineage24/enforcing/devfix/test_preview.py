import unittest
from pathlib import Path
class Preview(unittest.TestCase):
    def test_bundle_names(self):
        build = Path('preview.sh').read_text()
        self.assertIn('CFBundleExecutable -string AgentfonePreview', build)
        self.assertIn('bin="$b/Contents/MacOS/AgentfonePreview"', build)
        self.assertIn('ln -s AgentfonePreview "$b/Contents/MacOS/GawaiPreview"', build)
        for helper in ('Test', 'Monitor', 'Drive'):
            name = 'Agentfone-GPS-' + helper
            self.assertIn('Resources/' + name + '.apk', build)
            self.assertIn('URLForResource:@"' + name + '"', Path('preview.m').read_text())

    def test_isolated(self):
        src=Path('preview.m').read_text()
        for k in ('androidboot.selinux=enforcing','clonefile(', 'c.networkDevices=@[]','c.directorySharingDevices=@[]','VZUSBScreenCoordinatePointingDeviceConfiguration','initWithFileHandleForReading:nil','LOCK_EX|LOCK_NB','NSWindowWillCloseNotification'):
            self.assertIn(k,src)
        for k in ('drm.debug=', 'permissive', '260LL*NSEC', 'blank.img'):
            self.assertNotIn(k,src)
        self.assertIn('requestStopWithError', src)
        self.assertIn('startSerialCapture', src)
        self.assertIn('--check-host', src)
        self.assertNotIn('androidboot.adb', src)
        self.assertNotIn('insecure_adb', src)
    def test_preview_pixel_budget(self):
        import re
        w,h=map(int,re.search(r'WidthInPixels:(\d+) heightInPixels:(\d+)',Path('preview.m').read_text()).groups())
        self.assertEqual((w,h),(540,960))
        self.assertLessEqual(w*h,540*960)
    def test_cpu_profile_budget(self):
        src=Path('preview.m').read_text()
        for rule in ('profile.cores<2 || profile.cores>4',
                     '(NSUInteger)profile.cores>VZVirtualMachineConfiguration.maximumAllowedCPUCount',
                     'c.CPUCount=(NSUInteger)profile.cores;',
                     'c.CPUCount!=(NSUInteger)profile.cores',
                     'for(NSInteger k=2;k<=4;k++)'):
            self.assertIn(rule,src)
    def test_guest_navigation(self):
        src=Path('preview.m').read_text()
        for k in ('NSEventTypeKeyDown','NSEventTypeKeyUp','[view keyDown:', '[view keyUp:', 'makeFirstResponder:view','@"Tab"','@"Enter"','@"Esc"'):
            self.assertTrue(k in src,k)
        self.assertNotIn('CGEventPost',src)
        self.assertIn('NSEventModifierFlagOption', src)
        self.assertIn('wakeScreen:', src)
        self.assertNotIn('Bangunkan layar · Spasi', src)
    def test_checked_profiles(self):
        src=Path('preview.m').read_text()
        self.assertTrue('bootPhone(NO,selectedProfile())' in src, 'UI selections do not reach the guest')
        self.assertTrue('--check-profiles' in src and 'bootPhone(YES,' in src, 'no non-boot profile validation')
        self.assertTrue('if(check)return 0;' in src and src.index('if(check)return 0;')<src.index('vm=[[VZVirtualMachine alloc]'), 'check mode initialized a VM')
        self.assertTrue('if(argc>1)return 64;' in src,'unknown check flag must not boot')
    def test_minimize(self):
        src=Path('preview.m').read_text()
        for k in ('NSWindowDidMiniaturizeNotification','NSWindowDidDeminiaturizeNotification','pauseWithCompletionHandler:', 'resumeWithCompletionHandler:', 'vm.canPause','vm.canResume'):
            self.assertTrue(k in src,k)
    def test_phone_disk(self):
        src=Path('preview.m').read_text()
        self.assertNotIn('unlink(session',src)
        self.assertIn('phone-v1',src)
        self.assertIn('data.img',src)
        self.assertIn('S_ISREG',src)
    def test_focus(self):
        src=Path('preview.m').read_text()
        for k in ('NSWindowDidBecomeKeyNotification','acceptsFirstMouse:', 'mouseDown:', 'NSWindowDidResizeNotification', 'NSImageSymbolConfiguration'):
            self.assertTrue(k in src,k)
    def test_select_derived_media(self):
        src=Path('preview.m').read_text()
        self.assertEqual(src.count('phone-vz-v4.iso'),2)
        self.assertTrue('vz_pins.h' in src and 'phone-touch-v1.iso' not in src)
        self.assertTrue('androidboot.lcd_density=' in src)
        self.assertTrue('4364271ff57970bbef0a211f0af9ceb58bbca053c72390ebeb855a976a674dd9' in Path('media_pins.h').read_text())
        self.assertIn('e46f949edbfe4f4afc330ea8b5c5fd2f359bec9824e3ecc6cf44e3c0b8e1031c',Path('vz_pins.h').read_text())
        self.assertIn('verifyPhoneISO(media)',src)
        self.assertIn('initWithURL:media readOnly:YES',src)
    def test_start_is_responsive(self):
        src=Path('preview.m').read_text()
        self.assertTrue('dispatch_get_global_queue' in src, 'hashing blocks window')
        self.assertTrue('NSProgressIndicator' in src)
        self.assertTrue('dispatch_get_main_queue' in src)
    def test_no_boot_preflight(self):
        src=Path('preview.m').read_text()
        self.assertTrue('--check-usb' in src,'staging requires a live guest')
        self.assertIn('usbDisk(image,',src)
        self.assertIn('initWithURL:image readOnly:YES',src)
        self.assertIn('VZXHCIControllerConfiguration',src)
        self.assertIn('detachDevice:',src)
        self.assertNotIn('NSSavePanel',src)
    def test_preview_sh_nounset_arch(self):
        src=Path('preview.sh').read_text()
        self.assertNotIn('arch=()', src)
        self.assertIn('arch=(-arch "$host_arch")', src)
        self.assertIn('libdrop-x86_64.a', src)
        self.assertIn('libdrop-arm64.a', src)
    def test_host_limits(self):
        src=Path('preview.m').read_text()
        self.assertIn('intelGuestSupported', src)
        self.assertIn('KeepAwake', src)
        self.assertIn('scrollDrag:', src)
        self.assertIn('data-backup.img', src)
        self.assertIn('VZVirtioSoundDeviceConfiguration', src)
        self.assertIn('Kamera, Bluetooth', src)
