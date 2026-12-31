# Image security review before networking

The guest currently has no NIC. Keep that default.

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

Until that review is stored with a build id, networking stays unavailable.
This file is the review gate, not evidence that the review has passed.
