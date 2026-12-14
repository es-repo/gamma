# GAMMA local scoring system

## Release goal

One operator starts the application on a laptop. Three judges scan separate QR codes on their phones. Each judge submits a round score from ringside and sees confirmation when the laptop saves it. The operator sees incoming scores immediately. The arena screen shows only information approved for publication. All scoring traffic stays on the local network.

**First milestone** — Prove this workflow with three physical phones before rebuilding the rest of the scoreboard.

## Operating assumptions

- One cage, one Windows laptop, three judges, one optional HDMI screen. Use Windows Mobile Hotspot on the internet-connected laptop. Keep a standalone router with client communication enabled as a fallback. No cloud service is required.
- Keep the Russian interface, red and blue corners, large clock and quick score buttons. Preserve the original HTML as a reference.
- Package as GAMMA.exe. Record the event laptop's Windows version, Wi-Fi adapter and driver, and actual phone/browser mix during testing.
- Before implementing verdicts, have the head official confirm round presets, legal scores, deductions, draws, extra rounds, stoppages, corrections and when scores may be published. Record approved examples as tests. The prototype is not a rules specification.
- Default to private judging. Judges see only their own cards. Make immediate public scoring an explicit event setting if approved.
- Defer multiple cages, cloud services, tournament brackets, native phone apps and remote internet access.

## Architecture

Use a single Rust executable with Axum for HTTP and WebSockets, SQLite for durable records, and embedded HTML, CSS, JavaScript, fonts, QR generation and audio. Keep the database outside the executable in a writable application data directory. No runtime downloads.

| Interface | Access | Responsibility |
| --- | --- | --- |
| Operator | Laptop only | Pair devices, set up bouts, control time, review scores, correct errors, finalize and export |
| Judge | One assigned phone session per seat | Review bout and round, select and submit a score, see receipt and connection status |
| Arena | Read-only browser window on the laptop | Show names, clock, round, approved scores and result |

Serve operator controls on loopback only. Expose only the judge interface to the LAN. Validate WebSocket origins and permissions on the server. Use a private event network and unique expiring QR invitations. Exchange each invitation for a reconnectable session, derive the judge seat from that session and revoke the previous session on replacement. Never broadcast private cards to the arena or other judges.

For the first isolated rehearsal, use local HTTP and WebSockets with no sensitive personal data. Plain LAN traffic lacks transport encryption. Decide on trusted HTTPS/WSS provisioning for event devices before deployment. Test the actual connection method on the target phones. Keep screen wake lock optional and provide a manual auto-lock setup step. Recovery must work even when the browser suspends.

## Delivery sequence

### 0. Verify Windows Mobile Hotspot on the event laptop

- Connect the laptop to the internet. In [Windows Mobile Hotspot settings](https://support.microsoft.com/en-us/windows/experience/connectivity-networking/use-your-windows-device-as-a-mobile-hotspot), select the internet connection, share over Wi-Fi, set a password and enable the hotspot manually. Leave hotspot management to Windows.
- Connect all three phones to the hotspot. Detect the hotspot adapter address for judge QR links. Bind the judge service only to that interface and scope Windows Firewall access to its local subnet. Keep operator controls on localhost.
- Verify that the laptop remains reachable from the phones. Interrupt upstream internet separately from the hotspot and record whether Windows keeps the local network running. If the hotspot drops, test recovery and regenerate links if the address changes.

**Exit test** — Confirm simultaneous browser access and WebSocket messages from all three phones. Lock and reconnect phones, then repeat after restarting the laptop. If the hotspot is unreliable, test the fallback router.

### 1. Prove three-phone scoring

- Create a Rust project, embedded web assets, database migrations and a single sample bout. Show the selected laptop LAN address, three QR codes and a connection diagnostic on the laptop.
- Implement pairing, score submission, durable acknowledgments, connection monitoring and recovery as specified below. Provide a minimal operator grid with three judge columns.
- Test with three actual phones connected to the Windows hotspot. Record devices, OS versions and results.

**Exit test** — All three judges submit simultaneously. Each score appears in the correct column within one second on healthy Wi-Fi. Lock one phone for two minutes, unlock it and submit again without pairing. Repeat after toggling Wi-Fi and restarting the server. No missing, duplicated or misassigned scores.

### 2. Build the bout and scoring rules

- Model event, bout, round, judge assignment, score revision, adjustment, decision and audit entry. Give every bout and round a stable identifier independent of its display number.
- Implement setup, round in progress, scoring open, review and finalized states. Keep timer and rest controls independent of missing cards. Clearly flag outstanding submissions.
- Validate scores and permitted rounds server-side. Block a points verdict until every required card is present. Keep stoppages separate. Require operator confirmation for finalization, overrides and starting a new bout.
- Save prior values, actor, timestamp and reason for every correction. Lock finalized bouts. Export a readable result sheet and CSV.

**Exit test** — Run approved fixtures for every format and outcome, including incomplete cards, deductions, draws, extra rounds and stoppages. A delayed score from the previous bout cannot change the current one.

### 3. Build the operator and arena screens

- Adapt the existing layout into separate operator, judge and spectator views. Show live connection and score receipt separately. Make pending, saved and rejected states readable without color.
- Drive the clock from a monotonic deadline on the laptop. Render remaining time from elapsed time, resync views after interruptions and play each cue once on the laptop. Preserve pause, resume, reset, rest, extra round and keyboard shortcuts.
- Persist clock transitions and checkpoints. After an unexpected restart, show the last saved clock state paused and require operator reconciliation with the backup timekeeper before resuming.
- Add display and sound tests, configurable score visibility, and a final result screen. Keep controls and pairing codes off the projector.

**Exit test** — Run a complete mock bout on an extended HDMI desktop. Compare a five-minute round with an independent stopwatch, targeting less than one second of drift. Verify audio cues, pause/resume, private scoring and the published result.

### 4. Package and rehearse

- Build a double-click launcher for the target OS. Open the operator dashboard automatically. Explain network selection, firewall access, failed database writes and port conflicts in Russian.
- Include a one-page Russian setup and recovery guide, local backups, restore test and export location. Verify a clean offline startup with empty browser caches.
- Rehearse at the venue for at least ten consecutive mock bouts with the intended devices. Test from the actual judge positions. Keep paper cards and an independent stopwatch available.

**Release gate** — Reconcile all cards and decisions against the paper record. Require zero lost acknowledged scores, zero duplicate counts, no incorrect verdicts and successful recovery in every failure drill. Obtain operator and head official sign-off before competition use.

## Score delivery contract

1. The laptop sends the current bout, round, scoring status and the assigned judge's saved score on connection and reconnection.
2. Before sending, the phone stores the selection locally with a unique submission ID, bout ID, round ID and expected revision. Show “Pending” until acknowledged. If local storage fails, warn the judge and operator when possible.
3. The server validates the session, bout, round, revision and score. A single SQLite transaction records the submission and audit entry. Enforce one active card per bout, round and seat.
4. Only after commit, send a receipt with the submission ID and saved values and update the operator. Repeating an identical submission ID returns the same receipt, even if the round has since closed. Reject conflicting reuse. Corrections require explicit review.
5. Send a heartbeat every three seconds. Mark the seat unavailable after ten seconds without a response. Retry with bounded backoff and reconnect immediately when the page becomes visible or the network returns.
6. Reconcile queued submissions against the server snapshot. Retry unchanged pending requests for the same open round. Flag stale or conflicting entries for review. Never silently retarget a score to a new round or bout.

## Failure drills

| Simulated fault | Expected behavior |
| --- | --- |
| Disconnect before sending | Phone shows pending. Operator sees missing card. Reconnect delivers once. |
| Drop connection after save, before receipt | Retry returns original receipt. One card counts. |
| Lock phone or reload judge page | Seat recovers, saved score is visible and pending work is reconciled. |
| Replace a judge's phone | Old session loses access. Existing scores remain intact. |
| Restart laptop application mid-bout | Saved cards return, phones reconnect and clock awaits review. |
| Database write fails | No success receipt. Operator sees a blocking warning and can use paper fallback. |
| Hotspot stops or fallback router loses power | Laptop retains local control. Judges see pending status and reconcile after recovery. |
| Submit with missing cards or an outdated round | Server blocks incomplete points decisions and rejects stale new submissions. |

Automate scoring fixtures, transaction retries, permissions and simulated three-client reconnects. Keep physical phone sleep, Wi-Fi coverage, sound and HDMI checks in the rehearsal checklist.
