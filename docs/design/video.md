# Video (design only)

- **Status:** design, not built. No milestone yet. It needs a heavy dependency or a helper program, so it starts with a trial and the maintainer's decision.
- ArduPilot facts are from the source at `d0846bf` (master, December 2026).

## Goal
Show live video in the Live view beside or instead of the map, with less than about 300 ms of delay, on macOS, Windows and Linux, and record it.

## Where video comes from
Video does not go through the autopilot. It arrives over the network from a camera, a companion computer or a digital video link, almost always as **RTSP** or plain **RTP over UDP** with H.264 or H.265.

ArduPilot can say where the stream is: `VIDEO_STREAM_INFORMATION` with the address, type, size and rate, on request. The content comes from a Lua script (`AP_Scripting/applets/video-stream-information.lua`), so most vehicles do not have it. **The address field in our settings is the normal case; the message only fills it in.** An address from a vehicle is not trusted: only `rtsp`, `rtspu`, `udp` and `http(s)` are accepted, and the pilot confirms before the app connects.

## The difficulty
No browser engine plays RTSP. Our window is WKWebView on macOS, WebView2 on Windows and WebKitGTK on Linux. So something has to receive RTSP and hand the page a format it can play.

| Way | For | Against |
|---|---|---|
| **A. Unpack in Rust, decode in the page** (WebCodecs, drawn on a canvas) | No extra program, no copy of a codec in the app, small delay. The hardware decodes | WebCodecs is missing or partial in WebKitGTK. H.265 depends on the system |
| **B. Unpack in Rust, give the page WebRTC** | Made for low delay. The page needs only a `<video>` | WebRTC is often left out of WebKitGTK packages. No H.265 in many engines. A large Rust dependency |
| **C. GStreamer** decodes, the app draws the picture | Plays nearly everything on every system | LGPL libraries of about 100 MB to ship and sign on three systems |
| **D. A helper program** such as MediaMTX turns RTSP into WebRTC | Little code of our own | One more program to ship, update and watch; the same limits as B |

**Proposal: A, with C as the later answer for Linux.** RTSP in Rust with the `retina` crate (MIT/Apache-2.0). The Rust side sends whole encoded frames to the page through the same kind of channel as telemetry. The page decodes them with `VideoDecoder`.

## The trial that decides (about one milestone step)
1. A test stream from a file, over RTSP, with a clock in the picture.
2. The way A on a Mac: delay from a photo of both clocks, CPU load, what happens with 5 % lost packets.
3. The same on a Windows computer and on Ubuntu: does `VideoDecoder` exist, does it decode H.264, does it decode H.265?
4. Decide with these numbers. None of the claims about the web engines above has been measured by us yet.

## Design around it
- **State machine** per stream: `Off → Connecting → Playing → Stalled → Failed`, with a new attempt after 1, 2, 5 and 10 s. "Stalled" after 1 s without a frame: the picture is greyed out and marked with its age. A frozen picture must never look live.
- **Place:** picture in picture over the map, swapped with the map by one tap. The map stays the one MapLibre instance. Never over the HUD, the E-stop or the status pill.
- **Recording** writes the received frames unchanged into an `.mp4` beside the logs, without encoding again.
- **Password** in an RTSP address: not written to the app log or to a bug report.

## Open questions
- Which cameras and video links do pilots use, and do they send H.264 or H.265?
- Is Linux needed at first, or may it say "not supported yet"?
