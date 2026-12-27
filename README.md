# WhatsApp Lite (`whatsapp-rust`)

> **Disclaimer:** This is an independent, unofficial open-source desktop wrapper for WhatsApp Web (`https://web.whatsapp.com`). It is not affiliated with, endorsed by, or associated with Meta Platforms, Inc. or WhatsApp LLC. All trademarks belong to their respective owners.

Lightweight desktop wrapper for WhatsApp Web built with **Rust + Tauri v2** for Windows, focused on lower memory footprint, system tray hibernation, and native taskbar/notification integration.

## Features
- **WebView2 memory containment:** starts with a 256 MB V8 heap cap, limits disk/media cache, and restricts renderer processes. If the page runs out of memory, the app reopens it with the next cap (512, 1024, 2048 MB) and remembers it.
- **Single instance:** launching the app again brings back the window that is already running in the tray.
- **External links:** links open in your default browser. Twitter/X links open in [twitter-rust](https://github.com/carabalonepedro/twitter-rust) (v1.3.0+) when it is installed.
- **System Tray + Hibernation:** closing the window minimizes to the tray; clicking **Hibernar (liberar RAM)** destroys the WebView2 process leaving only the Rust tray host (~8–15 MB RAM) while keeping your session saved.
- **Native Windows Toast notifications:** bridges WhatsApp Web notifications directly to Windows native Toast notifications.
- **Native Taskbar Unread Badge:** displays unread count on the Windows Explorer taskbar (`ITaskbarList3::SetOverlayIcon`) and in parallel publishes `WinRustBadge` + `WinRustBadgeChanged` for the **WinRust** topbar.

## Download
Download the standalone `whatsapp-rust.exe` from the **Releases** page (Windows 10/11 with WebView2).

## Build from source
```powershell
# Run in dev mode
cargo run

# Build optimized standalone executable
cargo build --release
```

## Releases
Releases are published automatically: when a push to `main` carries a `version` in `Cargo.toml` that has no GitHub Release yet, the `Release` workflow runs the tests, builds `whatsapp-rust.exe`, and publishes `v<version>` with `SHA256SUMS.txt`. The in-app updater (tray → *Verificar atualizações*) picks it up from there. Pushes that don't bump the version publish nothing.

## License
Licensed under the [MIT License](LICENSE).
