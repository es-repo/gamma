# GAMMA Arena 0.2.3

Local MMA scoreboard for rehearsals. The Apple Silicon binary is in `dist/GAMMA`. The combined dist/GAMMA-0.2.3.zip includes Apple Silicon, Windows x64 and Windows x86 executables and the Russian guide. Both Windows builds are cross-compiled on macOS and have not been run on Windows. Test with dummy data before using real records.

## Run from source

Install stable Rust with Cargo. From the repository root, run `cargo run --release --locked`. The server opens the operator page in your browser. The web assets are embedded at compile time. Restart with the same command after editing them.

The source repository excludes packaged builds, runtime databases, and local logs. The paths under `dist/` below refer to locally packaged builds. The current application lives in `src/` and `web/`. The original standalone HTML, `tester/` and `archive/` are retained for reference. The Russian guide is in `output/pdf/`. To regenerate it on macOS with Arial installed, install ReportLab and pypdf and run `python3 scripts/guide.py`.

## Quick start on Mac

1. Connect the Mac to the iPhone's hotspot, or put both on the same private Wi-Fi. Stop the old tester if still running. Open `dist/GAMMA` or run `./dist/GAMMA`. Leave the terminal and one operator tab open. The operator URL is printed in the terminal.
2. Select **Настроить бой**, enter both names and configure the bout. To rehearse quickly use 2 rounds of 15 seconds and a 10-second rest.
3. Open **Пульты судей**. Select the Wi-Fi adapter. Scan Judge 1 on the iPhone, then open the links for Judges 2 and 3 in separate Mac tabs. Keep the QR links private. If the server address changes or the application restarts, pair again. Phones stay paired between bouts.
4. Open **Экран арены** on a second screen and double-click for full screen. For a single screen, toggle the arena view with Р (H on an English keyboard). Only the operator tab plays audio. Keep it in the foreground, test the audio and prevent laptop sleep.
5. Start the clock. Scoring opens at zero or when the operator ends a paused round with **Открыть приём оценок**. Submit a score from each seat and check all three receipts. Run a rest if desired, then advance the round. Try locking the phone and check that it reconnects.
6. Finalize by decision or stoppage. **Протоколы** lists previous fights and allows printing, CSV and audit downloads. **Следующий бой** keeps the event details and clears both fighters.

## Tournament management

With the clock stopped, open **Управление турниром**. **Новый турнир** archives the current bout and starts fight 1 under a new event name. An unfinished bout cannot be resumed from the archive. **Полный сброс** requires typing СБРОС and creates a checked SQLite backup in the backups subdirectory of the data folder. The program displays its path. The active database starts fresh, previous backup files remain available. Both actions revoke previous judge codes. To restore, close GAMMA, keep a copy of the current database and copy the chosen backup to arena.sqlite3 in the data directory.

## Scope and recovery

The server stores bouts and revisions in SQLite in the current user's application data directory. On macOS the file is `~/Library/Application Support/GAMMA/arena.sqlite3`. On Windows it is `%LOCALAPPDATA%\GAMMA\arena.sqlite3`. For backup, exit the program with Ctrl-C, then copy the database folder. To restore, close the program, preserve the current folder and replace it with the saved copy. If interrupted while running, the clock reopens paused at the last checkpoint. Reconcile with an independent stopwatch using **Время**.

Use a trusted, password-protected LAN. Judge connections use unencrypted HTTP and WebSockets. Pairing links grant a single seat. Operator and audience pages are on the laptop's loopback interface. Keep the laptop under operator control. The audience view is for a second monitor, not a separate guest machine. Private judging hides individual cards from other judges. Public mode shows per-judge totals on the arena screen.

The scoring assumptions are inherited from the supplied prototype and need head-official review. Each corner can receive 7–10 independently, with confirmation on the judge page if both are below 10. Signed adjustments apply once per judge, limited to ±10 per corner. Swapping corners after the start requires a paused timer and a reason. Accepted cards move with the athletes. Unsent scores must be reselected. Decisions count judge votes. A tied decision allows one optional two-minute extra round added to the totals. No automatic rule-specific tiebreak after that round. The operator selects the winner for DQ. A confirmed outcome locks the bout. Use a backup timer and paper cards for the field trial.

## Development

Use stable Rust supporting edition 2024 and let-chains. Run `cargo test --locked` and `cargo run --release --locked`. To isolate another event, use a separate directory, for example `./dist/GAMMA --data-dir ./second-arena --port 8081`. Use `--ip 127.0.0.1 --port 0 --no-open` for local browser automation. For Windows x64 from this Mac use `cargo build --release --locked --target x86_64-pc-windows-gnu` with MinGW installed. Both builds embed SQLite, CSS, JS, QR and sound synthesis.

The original HTML is unchanged. The earlier diagnostic executable remains in `dist/GAMMA-Test` and its source is in `tester/`. The old tester has its own test sheet.

For the 32-bit Windows build on this Mac, use the DWARF exception library from the official rust-mingw component for the matching Rust toolchain and i686-pc-windows-gnu target. Homebrew's i686 compiler ships a different exception library. With libgcc_eh.a from that component in tmp/mingw32, run `cargo rustc --release --locked --target i686-pc-windows-gnu -- -L native="$PWD/tmp/mingw32"`.
