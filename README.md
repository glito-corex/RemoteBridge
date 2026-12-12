# RemoteBridge

A lightweight native Win32 launcher for Desktop Commander Remote, written in Rust.

## What it does

RemoteBridge replaces the original batch launcher with a native Windows desktop window.

It runs the same command as `desktop-commander-remote.bat`:

```bat
npx @wonderwhy-er/desktop-commander@latest remote
```

The application displays the process output directly in its window.

## Requirements

- Windows 10 or later
- Node.js and npm available in PATH
- Rust toolchain to compile locally

## Build

```powershell
cargo build --release
```

The executable is created at `target/release/remote-bridge.exe`.

## GitHub Actions

Every push to `main` or `master` builds the Windows x64 release executable. Download it from the workflow run's Artifacts section.

## License

MIT
