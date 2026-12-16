---
name: body-default-gaze
description: Use the product face-tracking turn where no local measurement is available. A measured turn always wins.
---

This core reflex runs locally in the motion step. It cannot request raw joint writes or override a safety limit.

The product camera's turn (`--usb 01da:5875`), between the three lamps
measured with a face: lamp-4ace 727,553, lamp-fc4b 755,555, lamp-52e6 and
lamp-06c1 782,557, within about 4% of each other. A gain a few percent
off still settles: each correction takes `SHARE` of what it sees, so
any gain under about 2.8 times the true one converges, and it never
searches.
