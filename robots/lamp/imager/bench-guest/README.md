# Orange Pi bench root

Use a private scratch directory outside the checkout. Set B to the absolute
path of this directory. Use Python 3, xz, cpio and vfkit on Apple Silicon.
Use a trusted generic Linux ARM64 kernel and matching initramfs-tools initrd
with virtio block, console and ISO support. Give each guest eight virtual
CPUs. Stock lamp-name binds to CPUs 6 and 7 and fails with status 215
when neither exists. Record both SHA-256 sums. Mac 3
used Ubuntu generic 5.15.0-208 with the **Orange Pi userspace**.

```sh
umask 077
gh release download lamp-v2-image-20876 -R autonomous-ai/physical-ai --pattern lamp-os-v2.img.xz
python3 "$B/extract.py" lamp-os-v2.img.xz base.raw
"$B/prepare-initrd.sh" initrd bench-initrd
mkdir seed
cp "$B/control.sh" seed/check.sh
hdiutil makehybrid -o seed.iso seed -iso -joliet -default-volume-name BOOK
cp -c base.raw control.raw
"$B/boot.sh" control kernel bench-initrd control.raw seed.iso control.serial
```

Extraction checks the compressed release digest and the single Linux MBR
partition, then pads its ext filesystem to a sparse 32 GiB disk. Never boot
the master. The observer runs from /run, requires Bookworm, systemd 252,
ext4 on vda, no SELinux enforcement interface and only loopback. A control
boot checks Orange Pi 4 Pro 1.0.6 and build 20876. It earns no migration credit.

For each signed stock install (21233 and 21434), attach a separate fresh
clone as vdc to a disposable Linux builder. Before the stock installer run
`e2fsck -fp /dev/vdc` then `resize2fs /dev/vdc` on that unmounted clone.
Only the builder uses filtered network access. Keep credentials, host shares
and signing material out. Preserve the verified result offline.

Boot a **clone** of each installed disk with `normal` and a fresh read-only
ISO containing the trusted test as check.sh. Normal mode keeps the default
boot target. The script must wait for readiness and check activation itself.
The observer powers off on exit. Require successful exit and all three
observer markers in order. Control also requires BENCH:control-20876 before completion. Keep serial output private. Use an outer timeout.
For emulated recipe checks use the kernel arguments in boot.sh, hvc0,
writable vda and read-only vdb, with no network. Only native runs count.

## Bus 0 on the stock bench

For the migration rehearsal, supply the matching kernel's trusted,
uncompressed `i2c-stub.ko` as the third argument to prepare-initrd.sh.
Use a kernel with I2C and I2C character devices enabled, plus insmod or
kmod in the initrd. Keep the two-argument form for a no-adapter control.
The module stays in the initrd. The stub uses address 0x03 and supplies
no Air or Controls readings. A successful load on another bus is insufficient.
Require `BENCH:i2c-stub-0` in the serial log and verify that the stock
air-clock service finishes successfully on normal boot.

Mac 3 used the ARM64 Ubuntu 5.15.0-208.218 package below. The digest
comes from the builder's package index. For other kernels use their
matching distribution package and verify its digest independently.

```sh
set -euo pipefail
pkg=linux-modules-extra-5.15.0-208-generic_5.15.0-208.218_arm64.deb
curl -fsSL "https://ports.ubuntu.com/ubuntu-ports/pool/main/l/linux/$pkg" -o extra.deb
echo '20c1e7688bc40ae6ad5ff83275ccb198dcfb29c392c964b75d98d455e0917afa  extra.deb' | shasum -a 256 -c -
tar -xOf extra.deb data.tar.zst | tar -xOf - ./lib/modules/5.15.0-208-generic/kernel/drivers/i2c/i2c-stub.ko > i2c-stub.ko
echo '2db29c0bbf5416b210fb288677333b641e4963fb6f84e6d1ad429680db2589ee  i2c-stub.ko' | shasum -a 256 -c -
"$B/prepare-initrd.sh" initrd bench-i2c-initrd i2c-stub.ko
```

Use bench-i2c-initrd for both control and normal boots. Stop immediately
on any command error. A passing adapter check proves no physical sensor behavior.
