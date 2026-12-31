"""Run against a fresh Apple VZ guest only, never the SDK emulator."""
import ipaddress, re, subprocess, tempfile, time
from pathlib import Path

def lease(text, mac, now):
    hw = '1,' + ':'.join(format(int(b,16),'x') for b in mac.split(':'))
    for block in re.findall(r'\{([^{}]*)\}', text):
        d = dict(re.findall(r'(\w+)=([^\s]+)', block))
        if d.get('hw_address','').lower() != hw:
            continue
        try:
            ip = ipaddress.IPv4Address(d['ip_address'])
            if int(d['lease'],0) > now and any(ip in ipaddress.ip_network(n) for n in ('192.168.0.0/16','172.16.0.0/12','10.0.0.0/8')):
                return str(ip)
        except (ValueError, KeyError):
            continue

def adb(*args):
    return subprocess.run([str(Path.home()/'Library/Android/sdk/platform-tools/adb'),*args],capture_output=True,text=True,timeout=6)

def run():
    with tempfile.TemporaryDirectory() as tmp:
        log=Path(tmp)/'serial'
        with log.open('wb') as out, subprocess.Popen(['sh','vz.sh'],cwd=Path(__file__).parent,stdout=out,stderr=out) as vm:
            ip=None
            text=""
            while vm.poll() is None:
                time.sleep(0.5)
                text=log.read_text(errors='replace')
                m=re.search(r'GW-NIC=([0-9a-fA-F:]{17})',text)
                if not m: continue
                if not ip:
                    ip=lease(Path('/var/db/dhcpd_leases').read_text(),m[1],time.time())
                    if ip: print('VZ DHCP:',ip,flush=True)
                if ip and "starting service 'adbd'" in text:
                    target=ip+':5555'
                    attempted=False
                    try:
                        import socket
                        for i in range(12):
                            if vm.poll() is not None: return 2
                            try:
                                with socket.create_connection((ip,5555),timeout=1): break
                            except OSError as e:
                                print('TCP',e,flush=True)
                                if i==2:
                                    subprocess.run(['route','-n','get',ip])
                                    subprocess.run(['arp','-n',ip])
                                    subprocess.run(['ping','-c','1','-W','500',ip])
                                time.sleep(1)
                        else: return 4
                        attempted=True
                        print(adb('connect',target).stdout.strip())
                        state=adb('-s',target,'get-state')
                        print(state.stdout,state.stderr)
                        if state.stdout.strip()!='device': return 3
                        result=adb('-s',target,'shell',"getprop ro.boot.hardware; ip -4 addr show eth0; ip route; getprop sys.boot_completed; getprop init.svc.surfaceflinger; getprop init.svc.zygote; getprop ro.hardware.egl; getprop ro.hardware.gralloc; logcat -b crash -d | grep -E 'Abort message|EmuHWC' | tail -6; ping -c 1 -W 2 1.1.1.1")
                        print(result.stdout,result.stderr)
                        return result.returncode
                    finally:
                        if attempted: adb('disconnect',target)
                        serial=log.read_text(errors='replace')
                        for svc in ('vendor.hwcomposer-2-3','netd','zygote','surfaceflinger'):
                            print(svc,'signal exits:',sum(f"Service '{svc}'" in line and 'received signal' in line for line in serial.splitlines()))
            print('DHCP:',ip,'adbd started:',"starting service 'adbd'" in text)
            if vm.returncode: print(text[-500:])
            return 2
if __name__=='__main__': raise SystemExit(run())
