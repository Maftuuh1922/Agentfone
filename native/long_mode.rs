fn boot(k: &[u8], r: &[u8]) -> Result<String, String> {
    let mut ram = vec![0u8; RAM + 4095];
    let offset = ram.as_ptr().align_offset(4096);
    let mem = &mut ram[offset..offset + RAM];
    load(mem, k, r)?;
    unsafe {
        check!(hv_vm_create(0))?;
        let result = check!(hv_vm_map(mem.as_mut_ptr(), 0, RAM, 7)).and_then(|_| {
            let mut id = 0;
            let run = check!(hv_vcpu_create(&mut id, 0)).and_then(|_| {
                let log = run64(id);
                check!(hv_vcpu_destroy(id))?;
                log
            });
            check!(hv_vm_unmap(0, RAM))?;
            run
        });
        let end = check!(hv_vm_destroy());
        if end.is_err() {
            std::mem::forget(ram);
        }
        end?;
        result
    }
}
unsafe fn run64(id: u32) -> Result<String, String> {
    let set = |f, v| {
        check!(hv_vmx_vcpu_write_vmcs(id, f, v)).map_err(|e| format!("{e} field={f:x} value={v:x}"))
    };
    let get = |f| {
        let mut v = 0;
        check!(hv_vmx_vcpu_read_vmcs(id, f, &mut v))?;
        Ok::<_, String>(v)
    };
    let rd = |r| {
        let mut v = 0;
        check!(hv_vcpu_read_register(id, r, &mut v))?;
        Ok::<_, String>(v)
    };
    let wr = |r, v| {
        check!(hv_vcpu_write_register(id, r, v)).map_err(|e| format!("{e} reg={r} value={v:x}"))
    };
    extern "C" {
        fn hv_vcpu_enable_native_msr(id: u32, msr: u32, on: bool) -> i32;
    }
    for msr in [0xc0000081, 0xc0000082, 0xc0000083, 0xc0000084, 0xc0000102] {
        check!(hv_vcpu_enable_native_msr(id, msr, true))?;
    }
    // Enter startup_32; let the decompressor construct its own page tables.
    for (c, f, bits) in [
        (0, 0x4000, 0),
        (1, 0x4002, 0x81000080u64),
        (2, 0x401e, 128),
        (3, 0x4012, 0),
        (4, 0x400c, 1 << 20),
    ] {
        let mut mask = 0;
        check!(hv_vmx_read_capability(c, &mut mask))?;
        set(f, ((mask & 0xffffffff) | bits) & (mask >> 32))?;
    }
    set(0x4004, 0xffffffff ^ (1 << 14))?; // Let the early Linux page-fault handler populate its direct map.
                                          // VMXE is required by HVF but hidden from the guest.
    set(0x6002, 0x2000)?;
    set(0x6006, 0)?;
    for i in 0..8 {
        let (sel, ar) = match i {
            1 => (16, 0xc09b),
            6 => (0, 0x10000),
            7 => (32, 0x8b),
            _ => (24, 0xc093),
        };
        set(0x800 + i * 2, sel)?;
        set(0x6806 + i * 2, 0)?;
        set(0x4800 + i * 2, if i < 6 { 0xffffffff } else { 0xffff })?;
        set(0x4814 + i * 2, ar)?;
    }
    set(0x6816, 0x4000)?;
    set(0x4810, 31)?;
    for (reg, v) in [
        (40, 0x2000),
        (36, 0x31),
        (1, 2),
        (0, BASE as u64),
        (6, BP as u64),
        (8, 0x90000),
        (2, 0),
        (5, 0),
        (9, 0),
        (7, 0),
    ] {
        wr(reg, v)?;
    }
    let deadline = mach_absolute_time() + 2_000_000_000;
    let mut serial = String::new();
    let mut lcr = 0;
    for n in 0..50000 {
        if mach_absolute_time() >= deadline {
            break;
        }
        if let Err(e) = check!(hv_vcpu_run_until(
            id,
            deadline.min(mach_absolute_time() + 10_000_000)
        )) {
            for f in [
                0x4400, 0x4402, 0x4002, 0x4012, 0x2806, 0x681e, 0x6800, 0x6804,
            ] {
                println!("{f:x}={:x?}", get(f));
            }
            return Err(e);
        }
        let exit = get(0x4402)?;
        let rip = rd(0)?;
        let ax = rd(2)?;
        let cx = rd(3)?;
        let q = get(0x6400)?;
        if n < 12 || !matches!(exit, 10 | 30 | 1) {
            println!("#{n} exit={exit:#x} RIP={rip:#x} AX={ax:#x} CX={cx:#x} qual={q:#x} intr={:#x} err={:#x}",get(0x4404)?,get(0x4406)?);
        }
        if exit == 0 || exit == 32 {
            println!(
                "efer={:x} cr0={:x} cr4={:x} cs={:x} rsp={:x} entry={:x}",
                get(0x2806)?,
                rd(36)?,
                rd(40)?,
                get(0x4816)?,
                rd(8)?,
                get(0x4012)?
            );
        }
        match exit {
            1 | 52 => continue,
            28 if q == 0 && ax == 0x80050033 => {
                wr(36, ax)?;
                set(0x6004, ax)?;
            }
            32 if cx == 0xc0000101 => set(0x6810, (rd(4)? << 32) | (ax & 0xffffffff))?,
            32 if cx == 0x8b && ax == 0 && rd(4)? == 0 => {}
            31 if cx == 0x8b => {
                wr(2, 0)?;
                wr(4, 0)?;
            }
            31 if cx == 0x1a0 || cx == 0xc0000080 => {
                let val = if cx == 0x1a0 { 0 } else { get(0x2806)? };
                wr(2, val)?;
                wr(4, 0)?;
            }
            32 if cx == 0xc0000080 && ax & !0xd01 == 0 && rd(4)? == 0 => {
                set(0x2806, ax)?;
            }
            10 => {
                let mut cpu = std::arch::x86_64::__cpuid_count(ax as u32, cx as u32);
                match ax {
                    1 => {
                        cpu.ecx &= 0x00982201;
                        cpu.edx &= !(1 << 28);
                        cpu.ebx = 0x10800;
                    }
                    7 | 0xd | 0xb => {
                        cpu.eax = 0;
                        cpu.ebx = 0;
                        cpu.ecx = 0;
                        cpu.edx = 0;
                    }
                    _ => {}
                }
                wr(2, cpu.eax as u64)?;
                wr(5, cpu.ebx as u64)?;
                wr(3, cpu.ecx as u64)?;
                wr(4, cpu.edx as u64)?;
            }
            30 if q & 0x37 == 0 => {
                let port = q >> 16;
                if q & 8 != 0 {
                    let val = match port {
                        0x3fd => 0x60,
                        0x3fb => lcr,
                        0x3f8..=0x3ff => 0,
                        _ => 255,
                    };
                    wr(2, (ax & !255) | val)?;
                } else if port == 0x3fb {
                    lcr = ax & 255;
                } else if port == 0x3f8 && lcr & 128 == 0 {
                    serial.push(ax as u8 as char);
                    if serial.contains("Linux version") && serial.ends_with('\n')
                        || serial.len() >= 4096
                    {
                        break;
                    }
                }
            }
            _ => break,
        }
        let len = get(0x440c)?;
        if !(1..=15).contains(&len) {
            return Err("invalid instruction length".into());
        }
        wr(0, rip.wrapping_add(len))?;
    }
    println!("COM1={serial:?}");
    Ok(serial)
}
