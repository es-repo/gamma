# GAMMA connectivity tester

Run the Apple Silicon build by opening `dist/GAMMA-Test` in Finder, or run `./dist/GAMMA-Test` in Terminal from this folder. The operator page opens in the default browser. Keep the terminal running. Press Control-C to stop. The executable embeds the Russian web pages and needs no internet service.

## One Mac and one iPhone

1. Join the same private Wi-Fi on both devices, or join the iPhone's Personal Hotspot from the Mac. Start the app after joining.
2. In **Сеть ноутбука**, check the Wi-Fi address. The loopback option 127.0.0.1 only works on the laptop. Use ↻ to refresh the interface list if the network changes. Switching addresses invalidates old invitations.
3. Scan **Судья 1** on the iPhone and open the link in Safari. Open the links under **Судья 2** and **Судья 3** in separate Mac tabs to simulate the other two judges. Leave one tab per judge. Use **Обновить код** to replace a browser.
4. Send different scores and check **Получено на ноутбуке** on each judge and the matching cells on the laptop. Click **Следующий раунд**. Lock the phone for two minutes, unlock, return to Safari and check that scoring resumes. Follow [the trial matrix](TEST_RU.md) for all three rounds.
5. Click **Скачать журнал** before stopping. The JSON file contains the current score grid, heartbeat metrics and up to 1,500 timestamped events. Times are Unix seconds. **Новый тест** clears scores and invitations, retaining the event history until exit.

If a phone cannot load the page, check the selected adapter, firewall app permission and hotspot client isolation. If the operator shows **Страница открыта** without **На связи**, the page reached the laptop but WebSocket pairing has not completed. If the server restarts, all scores and invitations expire. This is an in-memory test tool for dummy scores on trusted networks, using unencrypted HTTP/WS.

## Development

Use stable Rust with edition 2024 support. Run `cargo test --locked` and `cargo run --release --locked`. Use `-- --ip 127.0.0.1 --port 8080 --no-open` for loopback-only testing without opening a browser. The app picks an available port if the requested port is occupied. The operator always uses a separate loopback port.

For Windows, run `cargo build --release --locked` on a Windows Rust build machine and copy `target/release/gamma-test.exe` as `GAMMA-Test.exe`. Run the same tests there and follow [the physical trial](TEST_RU.md). No Windows build is included in the Mac package.
