"""Build and validate only. No VM launch or image creation."""
import re, os, subprocess as sp, tempfile, argparse
import inspect_dev as d
from inspect_dev import HERE, require, c

BASE = HERE.parent/'run-apex-w8dqcxup/runner.m'
LOG = BASE.with_name('serial.log')
RD = '../../run-apex-w8dqcxup/enforcing.img'


def early(log):
    pre, sep, post = log.partition('enforcing=1 old_enforcing=0')
    mounts = sorted(map(int,re.findall(r'__mount\(source=/dev/block/loop(\d+),target=[^,]+,type=erofs\)=0: Success',pre)))
    errors = sorted(set(map(int,re.findall(r'Could not set context for /dev/block/loop(\d+):',post))))
    require(sep and mounts==list(range(5)) and errors==list(range(16)),'unexpected loop topology')
    require('name="loop5" dev="tmpfs"' in post and 'bootstrap-apexd-failed' in post,'unexpected baseline')
    return mounts, errors


def source():
    raw=BASE.read_bytes()
    require(c.digest(raw)=='ae3e361154000fc66235565feeb4f7455630e9ad21d30dcc38d068c80335d579','runner changed')
    early(LOG.read_text())
    src=raw.decode().replace('loop.max_part=7','loop.max_part=7 loop.max_loop=5').replace('@"enforcing.img"','@"'+RD+'"')
    require(src.count('loop.max_loop=5')==1 and src.count('androidboot.vendor.apex.')==4 and 'permissive' not in src,'flags')
    return src


def main():
    p=argparse.ArgumentParser()
    p.add_argument('--build',action='store_true')
    args=p.parse_args()
    os.umask(0o077)
    out=HERE/'out'
    require((out/RD).resolve()==BASE.with_name('enforcing.img'),'ramdisk location')
    s=source()
    if args.build:
        out.mkdir(mode=0o700)
        with (out/'runner.m').open('x') as f:
            f.write(s)
        with tempfile.TemporaryDirectory(dir=out) as tmp:
            env=dict(os.environ,TMPDIR=tmp,CLANG_MODULE_CACHE_PATH=tmp)
            sp.run(['clang','-arch','x86_64','-fobjc-arc','-Wall','-Wextra','-Werror','-framework','Cocoa','-framework','Virtualization','runner.m','-o','trial'],cwd=out,env=env,check=True)
            sp.run(['codesign','-s','-','--entitlements',HERE.parent.parent/'vz.plist','trial'],cwd=out,env=env,check=True)
    require(not out.is_symlink() and not (out/'trial').is_symlink() and (out/'runner.m').read_text()==s,'unexpected output')
    sp.run(['codesign','--verify','--strict',out/'trial'],check=True)
    sp.run([out/'trial','--check'],check=True)
    print('runner SHA256',c.digest((out/'trial').read_bytes()))


if __name__=='__main__':
    main()
