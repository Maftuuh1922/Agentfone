# Image security review before networking

The guest starts with no internet NIC. The network toggle is off until Settings or `set_network on` turns it on.

Before anyone enables a virtual network adapter, record answers for the same
ISO and ramdisk pins that the host will boot:

1. Confirm `androidboot.selinux=enforcing` is still on the kernel command line.
2. Confirm the Phone ISO still disables the unused Bluetooth HAL without
   changing SELinux policy.
3. List listening guest ports on a booted offline session (`ss` or `netstat`
   from a serial or later ADB session). Unexpected listeners block networking.
4. Confirm the host process still has no inbound port.
5. If NAT is added later, bind nothing on `0.0.0.0`. Guest DNS and HTTPS tests
   must use disposable test data, then disconnect and reconnect.
6. Re-run the offline isolation checks after the network trial.

The review items above still apply to a Mac boot. On Linux, QEMU keeps the default `-nic none`. Internet adds `user,id=gwanet` only when the toggle is on, and ADB stays on `127.0.0.1`. The lite runtime uses the same toggle for `HttpURLConnection`, sockets, and DNS, and it refuses the request when the app manifest lacks `INTERNET`.
