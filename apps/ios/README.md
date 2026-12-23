# Fairshare for iOS

A thin shell around [`packages/client`](../../packages/client/README.md): this folder holds only the iOS runner and a two-line `lib/main.dart`.

Requires macOS with Xcode.

```bash
flutter pub get                 # once, at the repository root
cd apps/ios
open -a Simulator && flutter run
```

`make ipa` at the repository root builds the unsigned `dist/fairshare-ios-unsigned.ipa`. It needs no Apple developer account. The iOS workflow builds the same file weekly and on demand and starts the app in a simulator, while the Actions variable `IOS_BUILDS` is `true`.

Servers on the local network may use plain HTTP; anywhere else use HTTPS. The app asks before using a plain HTTP address outside the local network: App Transport Security does not cover Dart's HTTP client, so the app checks this itself.

## Install

The app is distributed through [AltStore Classic](https://faq.altstore.io/altstore-classic/your-altstore) only, which signs it with the Apple Account of the person who installs it. There is no App Store or TestFlight build.

1. Set up AltStore Classic on the iPhone with AltServer on a computer.
2. Get the `.ipa`: from the [releases](https://github.com/host39/fairshare/releases) (`fairshare-ios-<tag>-unsigned.ipa`), or as the `fairshare-ios` artifact of a run of the **iOS** workflow (signed in to GitHub, and unzipped).
3. In AltStore, open My Apps, tap +, and choose the file.

A free Apple Account can have three such apps active at once, AltStore included, and each stops opening after 7 days. AltStore refreshes them while the iPhone can reach AltServer. Installing a newer `.ipa` over the app keeps its data; deleting the app deletes it.
