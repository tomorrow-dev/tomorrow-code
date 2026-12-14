---
id: anli
title: "Pilot steps see no browser: the light sandbox hides tmrw's downloaded Chromium"
status: done
milestone: "0.2.0"
rank: zzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzznn
---
On the VPS (brained, ol55 steps 2241/2243/2245/2247, 2026-12-13 17:12-17:35 UTC) tmrw capture answered 'no browser on this machine' (exit 3) inside every step, while the same command outside works (Chromium downloaded at 15:12 into ~/.local/share/tmrw/browser). The light sandbox of pilot sessions denies reads of ~ and only allows caches and toolchains back; the allowance of tmrw's browser folder was only added for the read boundary, not for this sandbox. The steps then wrote no-capture and the item went on without a visual proof (or looped on it).