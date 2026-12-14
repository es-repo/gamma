# GAMMA pilot • Three judges on a fourth phone’s hotspot

## Decision

Run the existing HTML unchanged first. Phone 4 provides Wi-Fi only. The Windows laptop displays the scoreboard and receives scores directly from phones 1–3 over WebRTC. Keep one browser tab per device. No new server, executable or cloud account for this pilot.

The hotspot must accept four clients and permit them to communicate. The current page loads styling and QR code scripts from the internet. Keep mobile data available for setup. The QR contains the page address with #judge1. A laptop file path cannot open the file on another device, and scanning does not finish WebRTC pairing.

## 1. Run the baseline test • Allow 20–30 minutes

Follow [the Russian setup and test sheet](TEST_RU.md). Use the intended devices, dummy names and a three-round preset. Record the hotspot model, judge phones, browsers and any failed step.

- Load a working copy on each device. Confirm that the judge buttons work before troubleshooting Wi-Fi. Pair one judge at a time using fresh invitation and answer codes.
- Submit three distinct scores sequentially, then simultaneously in round 2. Check the actual laptop cells against the sheet. The current green dots and phone success messages can be wrong.
- Leave the hotspot running for 15 minutes. Lock and wake each judge phone in turn, then submit round 3. Record whether manual pairing was needed and how long recovery took.

**Pass for a trial** — All nine expected cells match, no score lands in another column or round, and all three phones can be used together. Manual re-pairing after sleep is acceptable if demonstrated and understood by the operator. Record it separately from uninterrupted operation.

## 2. Decide from the results

| Observation | Next action |
| --- | --- |
| All three work | Retain the single HTML and manual pairing. Proceed to small fixes. |
| Only sleep causes loss | Keep screens awake during bouts and document manual re-pairing. Retest. |
| One phone fails | Swap its judge assignment with a working phone using fresh codes. Check whether failure follows the phone or judge number. |
| Phones cannot load or run the file | Resolve browser or file access first. Check external assets. Changing hotspots alone cannot fix a local file link. |
| Four clients cannot join or scores fail to cross the network | Repeat with Windows Mobile Hotspot using the same devices and scores. Check for hotspot client isolation. A different network can work without a rewrite. |
| Both networks fail | Record exact pairing errors and inspect WebRTC channel states before deciding whether to revisit the [local server alternative](WINDOWS_SERVER_ALTERNATIVE.md). |

## 3. Make only the changes justified by the trial

Keep the original file untouched. Work on a versioned copy. Prioritize failures that look like success.

1. Mark a judge online only after the data channel opens. Clear stale status on close, error or missed heartbeat. Show a clear manual reconnect action. Bind the seat to the paired channel and retire replaced connections.
2. Show pending until the laptop accepts a score and replies with the same submission ID, bout, round, judge and values. Allow manual retry without double counting. Reject stale bout or round submissions and flag conflicting changes.
3. Block points decisions with incomplete scorecards. Show missing entries and keep stoppage controls independent.
4. Add local recovery after refresh, automatic reconnect or bundled offline assets only if the trial warrants them. Keep a paper backup until recovery is proven.

## 4. Rehearse the revised copy

Repeat the nine-score test at the intended judge positions. Disconnect one phone before sending and verify it never displays false success. Re-pair, retry and check the correct cell. Start another mock bout and verify that a late score cannot alter it. Check that a blank card blocks the points decision. If any score is missing, use the paper record and manual operator entry before announcing a result.

**Scope** — This pilot tests connectivity and score delivery. Approval of competition rules, timer accuracy and official use remains separate.
