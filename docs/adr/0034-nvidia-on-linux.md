# ADR 0034: More open files with NVIDIA's driver on Linux

- **Status:** Accepted (2026-12-26, for M9)

## Context
On Ubuntu 26.04 (WebKitGTK 2.52.6) with an NVIDIA card (driver 580.159.03), the whole page froze after about two and a half minutes. The kernel log said `nv_drm_semsurf_fence_wait_ioctl: Attempt to wait on invalid sync FD: -24`, which is `EMFILE`, too many open files. In a normal start, the `sync_file` handles of `WebKitWebProcess` rose from 26 to 210 within about a minute of use and never fell. A process may open 1024 files there.

It is a known fault of the driver: it doesn't close the handle of a fence when a second wait follows on the same context. WebKit has a workaround since November 2026 (bug 332147), which older systems won't get. Reports name the 580 drivers; 615.71.09 is said to be free of it. Without NVIDIA's driver the number of open files stays the same (measured with software graphics).

## Decision
- **With NVIDIA's own driver, the app raises its limit of open files as far as the system lets it** (524,288 on the computer above) before the web view starts, whose processes get the same limit. The driver is there if `/proc/driver/nvidia/version` exists. Nothing changes for other cards or for nouveau.
- **The app asks for a restart in good time:** once a minute it looks how many files the page has open, and at 80 % of the limit a message says to land and start the app again. It stays on the screen until it is closed.
- Not `WEBKIT_DISABLE_DMABUF_RENDERER=1`, which ends the fault: on the computer above it made the map lag. Pilots can still set it themselves.
- Not `__NV_DISABLE_EXPLICIT_SYNC=1`: another project measured that the handles still pile up with it.

## Consequences
- **The freeze is put off, not gone.** At the fastest rate reported, 60 handles a second while the page draws without a pause, 524,288 last about 2.4 hours, and the message comes after about 1.9. A screen with more pictures a second may use them up sooner; on the computer above, normal use took about 3 a second.
- A page that freezes during a motor test still stops the motor, because nothing renews the test (ADR 0010).
- CI has no NVIDIA card, so the fault itself can only be tried on a real computer.
- To be removed once the supported systems have WebKit's workaround.

## References
- https://github.com/WebKit/WebKit/pull/81392
- https://github.com/openclaw/openclaw/pull/216837 (same system, same fault, measurements)
- https://forums.developer.nvidia.com/t/linux-drivers-egl-bug-sync-file-fd-leaked-when-two-eglwaitsync-calls-are-issued-on-one-context/384832
- https://v2.tauri.app/develop/debug/linux-graphics/
