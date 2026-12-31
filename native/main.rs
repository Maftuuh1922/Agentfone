#[link(name = "Hypervisor", kind = "framework")]
extern "C" {
    fn hv_vm_create(flags: u64) -> i32;
    fn hv_vm_destroy() -> i32;
    fn hv_vm_map(addr: *const u8, gpa: u64, size: usize, flags: u64) -> i32;
    fn hv_vm_unmap(gpa: u64, size: usize) -> i32;
}
macro_rules! check { ($f:ident($($a:expr),*)) => {{
 let rc=$f($($a),*);
 if rc!=0 {Err(format!("{}: {rc:#x}",stringify!($f)))} else {Ok::<(),String>(())}
}} }
#[repr(align(4096))]
struct Page([u8; 4096]);
#[test]
fn lifecycle() -> Result<(), String> {
    unsafe {
        let mut page = Box::new(Page([0; 4096]));
        page.0[..5].copy_from_slice(&[0xb8, 0x34, 0x12, 0x0f, 0xa2]);
        check!(hv_vm_create(0))?;
        let result = check!(hv_vm_map(page.0.as_ptr(), 0, 4096, 5)).and_then(|_| {
            let guest = execute().and_then(|state| {
                println!("(exit, RIP, RAX) = {state:#x?}");
                if state == (10, 3, 0x1234) {
                    Ok(())
                } else {
                    Err("expected CPUID after MOV AX,1234h".into())
                }
            });
            guest.and(check!(hv_vm_unmap(0, 4096)))
        });
        let end = check!(hv_vm_destroy());
        if end.is_err() {
            std::mem::forget(page);
        }
        result.and(end)
    }
}
extern "C" {
    fn mach_absolute_time() -> u64;
    fn hv_vcpu_create(id: *mut u32, flags: u64) -> i32;
    fn hv_vcpu_destroy(id: u32) -> i32;
    fn hv_vcpu_run_until(id: u32, deadline: u64) -> i32;
    fn hv_vcpu_write_register(id: u32, r: u32, v: u64) -> i32;
    fn hv_vcpu_read_register(id: u32, r: u32, v: *mut u64) -> i32;
    fn hv_vmx_read_capability(c: u32, v: *mut u64) -> i32;
    fn hv_vmx_vcpu_write_vmcs(id: u32, f: u32, v: u64) -> i32;
    fn hv_vmx_vcpu_read_vmcs(id: u32, f: u32, v: *mut u64) -> i32;
}
unsafe fn execute() -> Result<(u64, u64, u64), String> {
    let mut id = 0;
    check!(hv_vcpu_create(&mut id, 0))?;
    let state = guest(id);
    let end = check!(hv_vcpu_destroy(id));
    end?;
    state
}
unsafe fn guest(id: u32) -> Result<(u64, u64, u64), String> {
    let set = |field, value| {
        check!(hv_vmx_vcpu_write_vmcs(id, field, value))
            .map_err(|e| format!("{e} field={field:#x} value={value:#x}"))
    };
    // Pin, primary, secondary (unrestricted guest), entry controls.
    for (cap, field, bits) in [
        (0, 0x4000, 0),
        (1, 0x4002, 1u64 << 31),
        (2, 0x401e, 128),
        (3, 0x4012, 0),
    ] {
        let mut mask = 0;
        check!(hv_vmx_read_capability(cap, &mut mask))?;
        set(field, ((mask & 0xffffffff) | bits) & (mask >> 32))?;
    }
    // ES CS SS DS FS GS LDTR TR: selectors, bases, limits, access rights.
    for i in 0..8 {
        set(0x800 + i * 2, 0)?;
        set(0x6806 + i * 2, 0)?;
        set(0x4800 + i * 2, 65535)?;
        set(
            0x4814 + i * 2,
            match i {
                1 => 0x9b,
                6 => 0x10000,
                7 => 0x8b,
                _ => 0x93,
            },
        )?;
    }
    // Leave VMCS link pointer to Hypervisor.framework.
    // CR0, CR4, flags, RIP, RAX
    for (reg, v) in [(36, 0x20), (40, 0x2000), (1, 2), (0, 0), (2, 0)] {
        check!(hv_vcpu_write_register(id, reg, v))?;
    }
    check!(hv_vcpu_run_until(id, mach_absolute_time() + 10_000_000))?;
    let (mut reason, mut rip, mut ax) = (0, 0, 0);
    check!(hv_vmx_vcpu_read_vmcs(id, 0x4402, &mut reason))?;
    check!(hv_vcpu_read_register(id, 0, &mut rip))?;
    check!(hv_vcpu_read_register(id, 2, &mut ax))?;
    Ok((reason, rip, ax))
}
