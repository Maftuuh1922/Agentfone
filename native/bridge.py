"""Isolated RenderControl and HWC probes; no public listener."""
import os, re, socket, subprocess, sys, tempfile, threading


def relay(pipe, log):
    # Drain the console while gfxstream waits for guest EOF. Keep a full
    # transcript for verification without waiting for VM exit to show ACKs.
    with pipe:
        for line in pipe:
            log.write(line)
            if b'LIVE ' in line or b'GW-PIPE' in line:
                print(line.decode(errors='replace').rstrip(), flush=True)


frame='--frame' in sys.argv
hwc=frame or '--hwc' in sys.argv
live=frame and bool(os.getenv('GW_LIVE'))
with tempfile.TemporaryFile() as log:
    a,b=socket.socketpair()
    with a,b,subprocess.Popen(['sh','vz.sh'],stdin=a,stdout=subprocess.PIPE if live else log,stderr=subprocess.STDOUT) as vm:
        a.close()
        if live:
            reader=threading.Thread(target=relay,args=(vm.stdout,log))
            reader.start()
        if hwc:
            b.settimeout(30)
            b.recv(1,socket.MSG_PEEK)
            b.setblocking(True)
        host=subprocess.run([sys.argv[1],sys.argv[2] if hwc else '--pipe-test'],stdin=b,stdout=subprocess.PIPE,stderr=subprocess.STDOUT,timeout=20)
        b.close()
        text=host.stdout.decode(errors='replace')
        print('\n'.join(x for x in text.splitlines() if x.startswith(('RC ','Error:', 'gfxstream ','RGBA ', 'rcGet')))[:1100])
        vm.wait(timeout=30)
        if live: reader.join()
        log.seek(0)
        guest=log.read().decode(errors='replace')
        for line in guest.splitlines():
            if live and ('LIVE ' in line or 'GW-PIPE' in line): continue
            if 'LIVE ' in line or 'GW-PIPE' in line or 'linker:' in line or 'cannot locate' in line or 'Fatal' in line or 'CANNOT LINK' in line or 'linker64' in line or 'panic' in line and 'Kernel panic' in line: print(line[:170])
        if vm.returncode: print(guest[-450:])
        for driver in ('goldfish_pipe','goldfish_sync','goldfish_address_space'):
            if 'GW-PIPE '+driver+' loaded=1' not in guest:
                sys.exit('Driver missing: '+driver)
        if '--require-devices' in sys.argv and guest.count('loaded=1 device=1') != 3:
            sys.exit('Goldfish host devices unavailable')
        if set(sys.argv) & {'--avd','--local'} and 'GW-PIPE AVD library connected' not in guest: sys.exit('No AVD connection')
        if hwc:
            with open(os.environ['GW_PIPE_STAGE'],'rb') as stage:
                if stage.read(11)!=b'GAWAI-STAGE':sys.exit('No shared staging data')
                print('Staging guest -> host verified')
            if vm.returncode or host.returncode or 'GW-PIPE HWC open=0 device=1' not in guest or 'GW-PIPE HWC display=540x960 buffers=3' not in guest or 'Fatal signal' in guest: sys.exit('HWC not ready')
            if frame:
                from frame_readout import export, export_live
                save=export_live if os.getenv('GW_LIVE') else export
                save(os.environ['GW_PIPE_STAGE'],guest,os.getenv('GW_FRAME_DIR','frames'))
            sys.exit(0)
        version=re.search(r'rcGetRendererVersion=(\d+)',text)
        if vm.returncode or host.returncode or not version or not re.search(r'GW-PIPE reply='+version[1]+r'\b',guest): sys.exit(1)
