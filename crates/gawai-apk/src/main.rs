use std::env;
use std::io;
use std::path::Path;

fn main() -> io::Result<()> {
    let args: Vec<_> = env::args_os().collect();
    if !(3..=4).contains(&args.len()) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "usage: gawai-apk SRC.apk DEST.img [MONITOR.apk]",
        ));
    }
    gawai_apk::write_usb(
        Path::new(&args[1]),
        Path::new(&args[2]),
        args.get(3).map(Path::new),
    )
}
