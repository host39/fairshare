# Releasing

`.github/workflows/release.yml` builds a release when a version tag is pushed. A tag with a suffix (`v0.1.0-alpha.1`) becomes a pre-release. A plain one also moves the `latest` image tag.

```bash
git checkout main && git pull
git tag v0.1.0-alpha.1
git push origin v0.1.0-alpha.1
```

The workflow refuses a tag that is not a version or not on `main`, then runs the checks of a pull request on that commit. Nothing is built unless they pass. To keep others from tagging, add a tag ruleset for `v*` (Settings, Rules, Rulesets).

| File | Notes |
| --- | --- |
| `fairshare-server-<tag>-<system>.tar.gz` | The server and `fairshare-mcp` for Linux (amd64, arm64) and, once [switched on](#macos), macOS (arm64). The Linux ones need glibc 2.35 or newer |
| `fairshare-web-<tag>.tar.gz` | The web app, for `WEB_DIR` |
| `fairshare-android-<tag>.apk` | Started on an emulator before it is published. See [signing](#android-signing-secrets-optional) |
| `ghcr.io/host39/fairshare:<tag>` | The image for linux/amd64, with the web app |
| `SHA256SUMS` | Catches damaged downloads. It does not prove who built them |

Every server download and the image have `THIRD_PARTY_NOTICES.txt`, which `scripts/release/notices.sh` writes: the licence texts of every crate that goes into the programs, and of Rust's standard library. **Someone who knows licences should look at one before the first public release.** Crates that ship no licence text are listed with their licence name and source.

App versions use the tag without `v` and suffix, and the run number as the build number.

## macOS

The macOS build is switched off until shortly before the first release, because Mac runners are slow and scarce. Set the repository variable `WINDOWS_AND_MACOS` to `true` (Settings, Secrets and variables, Actions, Variables) to turn it on.

## Redoing a Release

If a run fails before anything is published, fix it on `main`, move the tag and push it again. Never move the tag of a published release: publish the next version instead.

## Workflow Actions

Every `uses:` in `.github/workflows` is pinned to a full commit SHA with the version in a trailing comment, because a tag can be moved to other code after review. Dependabot (`.github/dependabot.yml`) proposes updates as pull requests; review the action's changes before merging. When adding an action, pin it the same way, taking the SHA from the action's own repository:

```bash
git ls-remote https://github.com/actions/checkout 'refs/tags/v4*'
```

For an annotated tag use the commit of the `^{}` entry. In the repository settings (Actions, General) you can also require actions to be pinned to a full-length commit SHA.

## Android Signing Secrets (Optional)

Add these repository secrets to sign the APK with your upload key (see [apps/apk/README.md](../apps/apk/README.md)):

| Secret | Value |
| --- | --- |
| `ANDROID_KEYSTORE_BASE64` | `base64 -w0 upload-keystore.jks` |
| `ANDROID_STORE_PASSWORD` | Keystore password |
| `ANDROID_KEY_ALIAS` | Key alias, for example `upload` |
| `ANDROID_KEY_PASSWORD` | Key password |

Keep the same key for every release: Android only installs updates signed with the key of the installed app. Without these secrets the workflow still publishes the APK, as `fairshare-android-<tag>-debug-signed.apk` with a warning in the run and a line in the release notes, but every release is signed with a different debug key, so people must uninstall the previous version (losing the app's local data) before installing the next. Add the secrets before the first release people will keep using.
