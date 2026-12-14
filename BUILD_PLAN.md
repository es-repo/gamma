# GAMMA • Local scoring over WebSockets

**First deliverable** — A small connectivity tester that runs on the MacBook Pro and builds as a Windows executable. Prove that three judges can reach the laptop, send distinct test scores and recover after screen lock. Reuse the tested server and browser code in the scoreboard.

## Architecture

One laptop runs one competition. The operator starts the app after joining the event network. Judges join that network and scan separate QR codes. Each phone downloads the same web client from the laptop and opens a WebSocket to it. The phone providing the hotspot also scans its own judge code. No cloud, manual exchange of WebRTC codes, app installation on phones or external asset downloads.

| Component | Implementation |
| --- | --- |
| Mac and Windows | One Rust project with Axum and Tokio. Keep launch, data paths and network discovery behind small OS-specific functions. |
| Operator | Laptop browser on loopback. Show network selection, three invitations, connection status and received scores. Keep control endpoints off the LAN. |
| Judge | Embed HTML, CSS, JS and QR generation in the executable. Serve the page and WebSocket upgrade on the selected LAN address and port. Use the page host for the socket. Target Safari on iPhone and Chrome on Android. |
| Storage | Start with disposable test messages. Add SQLite with bundled engine for real bouts. Store data in a writable user directory outside the executable. |
| Arena | Later, add a read-only laptop window for HDMI. Show only approved scores and results. |

Keep the original HTML as the Russian design reference. The [earlier WebRTC pilot](archive/webrtc/BUILD_PLAN.md) is archived. Each additional laptop runs an independent instance with its own invitations and database. Test isolation with two server instances on different ports on the Mac.

## 1. Build the diagnostic tool on macOS

- Detect candidate LAN addresses, show the selected interface and allow manual correction. Show a readable URL beside each QR code. If the address changes, rebind and issue new links. Never put localhost in a phone link.
- Use a unique session ID and three random, single-use invitations. Exchange each invitation for a reconnectable seat credential. Bind the seat on the server. Allow the operator to replace one device and revoke its previous credential. Check the expected origin and session. Keep secrets out of logs.
- Show the path from page load to socket connection to test receipt. Display last heartbeat, round-trip time, disconnect count and last test value per seat. Report separate states for connected and received. Export a short timestamped test log with app version and no credentials.
- Send application heartbeats every 3 seconds. Show offline after 10 seconds of silence. Retry with backoff capped at 5 seconds and retry immediately on return to the foreground. On reconnect, fetch current state before retrying a pending test. Do not rely on the phone staying awake.
- Use dummy data and local HTTP/WS on a private password-protected test network. This traffic is unencrypted. Decide whether the event network is acceptable or trusted HTTPS/WSS is needed before live use. Avoid dependencies on secure-context-only browser features.

## 2. What we can prove now

| Setup | Test | Evidence |
| --- | --- | --- |
| Mac only | Start the real server and three independent automated WebSocket clients. Send simultaneous messages, duplicate a request, drop a receipt and replace a seat. | Exactly three correct records per round. No duplicate or cross-seat writes. |
| Mac + iPhone on shared Wi-Fi, if available | Open one invitation in iPhone Safari. Use two simulated judges on the Mac. Refresh, switch apps and lock the phone for two minutes. | Page loads, scores return to the correct seat and Safari reconnects after wake. |
| iPhone as hotspot + Mac connected to it | Scan the Mac's QR code on that same iPhone. Repeat the test with the other two seats simulated. | Tests whether the hotspot phone can reach its connected laptop. Lock the phone and record whether the Mac remains connected. |
| Two local server instances | Use three simulated seats per instance and try an invitation from the other event. | No shared state or accepted foreign invitations. |

**Mac acceptance** — Three distinct values appear in the correct columns within one second on a healthy connection. A dropped receipt never produces a false success. Aim to reconnect within ten seconds of returning to the foreground with the same address and a working network. Record any need to rescan. If the iPhone hotspot fails, continue on shared Wi-Fi and record that topology as unverified.

The two simulated clients do not test traffic between separate Wi-Fi clients, Android behavior, Windows Firewall or radio coverage. A passing Mac test is enough to send the Windows tester to the colleague.

## 3. Windows build and physical trial

Build the same commit on a native Windows runner as soon as the tester works. Use Windows CI if available or a Windows build machine. Confirm the target CPU before selecting the release binary. Run Rust tests and a loopback HTTP/WebSocket smoke test on both operating systems. Package a double-click GAMMA-Test.exe and [Russian trial sheet](TEST_RU.md). Test on a Windows laptop without development tools.

1. Use the intended Windows laptop and three actual phones, including Android Chrome and iPhone Safari. Record OS, browser, hotspot model and network arrangement. Check the app is reachable on the selected Wi-Fi interface. Keep Windows Firewall enabled and scope any required inbound permission to the app and test network.
2. Try a judge's phone as hotspot first. The laptop and two other judges join. Verify both the hotspot owner's access to the laptop and the two other phones' access. Repeat with the other phone OS hosting if practical.
3. If this fails, try Windows Mobile Hotspot, then a fourth phone or a dedicated router. Reissue QR codes after changing networks. A fourth phone still requires communication between connected clients.
4. Run the three-round matrix in the trial sheet. Test simultaneous sends, 15 minutes of operation, two-minute screen locks, Wi-Fi interruption on a non-host phone and reconnection. Test from ringside positions before the event.

**Decision** — Select the simplest setup that delivers all nine values to the intended cells, with no false confirmations or duplicate writes. Record recovery time and any manual intervention. If only the host phone fails, change the hotspot. If only guests fail, check client isolation. If nobody can open the page, check the address, listener and firewall first. If pages work but messages fail, inspect socket and session logs. A failed topology does not require a new application architecture.

## 4. Turn the tester into the scoreboard

- Keep the network diagnostic as a pre-event check. Replace test messages with bout and round IDs, submission ID, expected revision and score. Store pending submissions on the phone and show pending, saved or rejected explicitly.
- Validate the seat, active bout, round and score. Commit the score and audit entry in one SQLite transaction before acknowledging. Return the original receipt on identical retries. Reject conflicting changes and never apply stale scores to a new bout. Recover saved cards after restart.
- Confirm rules with the head official. Port round presets, deductions, extra rounds and verdicts. Block points decisions on incomplete cards. Keep stoppages separate. Support logged manual correction and results export.
- Reuse the Russian interface, large clock and red/blue layout. Keep timing authoritative on the laptop with a monotonic clock, local audio and a paused recovery state after restart. Keep judges' cards private until the configured publication point.

**Release check** — Repeat the physical trial using GAMMA.exe with real scoring logic and dummy fighters. Restart after a saved score, interrupt before and after a save, check late submissions and confirm a blank card blocks a points decision. Compare one full mock bout against paper cards and an independent stopwatch. Keep paper cards available for the first event.
