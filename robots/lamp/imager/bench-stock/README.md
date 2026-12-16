# Stock migration guest

Run only in disposable ARM64 VMs. Prepare separate clones of the verified
Orange Pi 20876 ext4 root for 21233 and 21434. Never use a live device,
a previously seeded root or a private signing key.

1. On the host run `python3 -B prepare.py 21434 RELEASE NEW` from this
   folder. Repeat with 21233 and a new output directory. RELEASE needs
   `lampos-manifest.json`, `lamp-update` and `lamp-product-skills` from
   the matching public release. The verifier uses the repository public key.
   Use a host Python with SQLite 3.42 or newer and FTS5. It builds
   memory-days.sqlite3 and people.json from synthetic data. Bookworm
   verifies stock.sha256 and copies both files without executing the
   newer FTS5 secure-delete directive in its system SQLite.
2. In the network-filtered builder mount NEW read-only at /media/seed
   and attach the expanded unmounted partition clone as /dev/vdc.
   Run `bash /media/seed/install.sh`. Stock install uses the signed
   HTTPS payload URLs. Keep only a successfully unmounted image.
3. Boot a private copy offline as lamp-f3a7 with the same seed, a verified
   guest channel at /opt/pai-bench and the observer only. Run
   `python3 -IB /media/seed/observe.py seed` once, then capture the
   per-person proof with the migration observer before normal boot.
   Seeding waits up to 30 seconds for the live memory service to open
   its socket, then stops the writer before the baseline.
   Discard a failed seed and restart from the clean stock copy.
4. On normal boot run `python3 -IB /media/seed/observe.py boot` before
   the updater handoff. After a successful authorized migration use
   `python3 -IB /media/seed/observe.py switched` on the same candidate
   channel. These checks complement the signed release, activation,
   fresh health and per-person proofs. They do not authorize a switch.

For the eight-vCPU bench use `observe.py seed-lamp` instead of `observe.py seed`
in step 3. Use only an offline disposable copy with no motor passthrough.
The guest verifies that ext4 fills /dev/vda (at least 32 GiB), then checks
both stock resize scripts, units and links before removing those six files
as the scripts do after expansion. It installs the synthetic factory test
poses and creates a random 0600 Policy key locally. Discard the clone after
the run. The adapter on bus 0 is provided separately by the guest kernel.
No health result is overridden.
