# Measurements

December 23, 2026. Windows 11 Pro (22631), Ryzen 5 5500, 16 GB RAM, 144 Hz display. Release build, demo server on the same computer.

| Measure | Result |
|---|---|
| Memory, 2 tabs and 2 terminals | 103 MB (4 MB in its own process, the rest WebView2) |
| Memory, with a 50,000-file folder open as well | 112 MB |
| Opening a folder with 50,000 files | under 0.3 s |
| Sorting 50,000 rows | under 40 ms |
| Scrolling at 2,500 and 30,000 px/s | No blank rows, longest frame 14 ms |
| 200,000 lines of terminal output | 0.3 s, longest frame 104 ms |

Memory and times are single measurements; memory was taken with `app/e2e/reconnect.mjs` while the debugging port was open. Scrolling was produced through the browser's debugging interface, not with a mouse. A real server and a slow link were not measured.
