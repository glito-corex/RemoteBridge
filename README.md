# RemoteBridge

RemoteBridge is a lightweight native Windows launcher for Desktop Commander Remote, written in Rust.

## Features

- Native Win32 window: no browser, WebView, Electron or Tauri.
- Dark interface with native Windows controls.
- Live process output in the application.
- UTF-8 output decoding and UTF-16 Windows UI text.
- Resizable output console.

## What it launches

The application runs the same command as the original batch file:

```bat
npx @wonderwhy-er/desktop-commander@latest remote
```

The command environment is switched to UTF-8 before npm starts.

## Requirements

- Windows 10 or later
- Node.js and npm available in PATH

## Build locally

```powershell
cargo build --release
```

The executable is created at `target/release/remote-bridge.exe`.

## GitHub Actions

Pushes to `main` or `master` build a Windows x64 executable. Download the artifact from the corresponding GitHub Actions run.

## License

MIT
