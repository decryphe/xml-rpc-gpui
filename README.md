# xml-rpc-gpui

`xml-rpc-gpui` is a desktop XML-RPC client built with Rust and GPUI. It lets you save server connections, connect to XML-RPC endpoints, introspect available methods, build calls from method metadata, and inspect responses and faults.

## Features

- Saved XML-RPC connections with optional basic auth
- Introspection via `system.listMethods`, `system.methodSignature`, and `system.methodHelp`
- Method browser with manual and introspected methods
- Structured request editing, response formatting, and per-connection call history
- Local settings for theme, language, timeouts, and response display behavior

## Screenshots

![Connection list and workspace](img/screenshot_1.png)
![Workspace with requests and history](img/screenshot_2.png)
![RPC Method editor](img/screenshot_3.png)

## Run

```bash
cargo run
```

Settings are stored at `~/.config/xml-rpc-gpui/settings.conf`.

## License

This project is licensed under the GNU General Public License v3 (or newer). See `LICENSE.txt`.

## AI Disclaimer

This README and parts of this repository version were produced with assistance from Codex, a GPT-5 based model. All generated code has been reviewed by the listed author(s) before publishing.
