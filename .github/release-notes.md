## Downloads

| File | What it is |
| --- | --- |
| `fairshare-server-{{TAG}}-linux-amd64.tar.gz` (and `linux-arm64`, `macos-arm64`) | The server (`server`) and the MCP program (`fairshare-mcp`), with `env.sample`, the license, the third-party notices and the README |
| `fairshare-web-{{TAG}}.tar.gz` | The web app. Point the server at it with `WEB_DIR=/path/to/web` |
| `{{APK}}` | Android app. Open it on the phone to install (allow installs from your browser or files app).{{APK_NOTE}} |
| `fairshare-ios-{{TAG}}-unsigned.ipa` | iPhone app, **unsigned**: [install it with AltStore Classic](https://github.com/{{REPO}}/blob/{{TAG}}/apps/ios/README.md#install) and your own Apple Account |
| `SHA256SUMS` | Checksums for every file above |

The image has the server and the web app: `{{IMAGE_DIGEST}}`. Put it in `deploy/.env` as `FAIRSHARE_IMAGE` and follow [docs/HOSTING.md](https://github.com/{{REPO}}/blob/{{TAG}}/docs/HOSTING.md). Every setting is in [docs/env.md](https://github.com/{{REPO}}/blob/{{TAG}}/docs/env.md).

Free for personal and other noncommercial use under the PolyForm Noncommercial License 1.0.0. Commercial use needs permission.
