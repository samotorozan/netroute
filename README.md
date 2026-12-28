<p align="center"><img src="ui/src-tauri/icons/128x128@2x.png" width="112" alt=""></p>
<h1 align="center">NetRoute</h1>
<p align="center">Send chosen games and apps over your phone's mobile data.<br>Everything else stays on home internet.</p>
<p align="center">
  <a href="https://github.com/samotorozan/netroute/releases/latest"><b>Download for Windows</b></a> ·
  <a href="README.tr.md">Türkçe</a>
</p>

![NetRoute window with home internet and mobile data side by side, and a list of apps](docs/images/app-en.png)

When other people share your home connection, a download in the next room can ruin
your ping. Plug in your phone, set the game to **Mobile**, and only that game uses
mobile data. Your downloads and browser keep using home internet.

## Features

- **One switch per app.** Home or Mobile, from the window or the tray icon. No restart needed.
- **Live numbers.** Ping, jitter, packet loss and speed for both networks.
- **Mobile data counter** for today and this month.
- **Direct route for CS2 and Dota 2.** Their game packets leave over the phone without passing through the virtual network.
- **Fallback.** Unplug the phone and everything returns to home internet. If Ethernet drops, home traffic moves to Wi-Fi.
- **Start with Windows** as a service, without a permission prompt each time.
- Turkish and English.

## Install

You need 64-bit Windows 10 or 11 and a phone that can share its connection over USB.

1. Download `NetRoute_…_x64-setup.exe` from [Releases](https://github.com/samotorozan/netroute/releases/latest) and run it.
2. The installer is not code-signed, so Windows SmartScreen may show "Windows protected your PC". To continue, choose **More info**, then **Run anyway**.
   To check the file first, compare its SHA-256 with `SHA256SUMS.txt` on the release page:
   ```powershell
   Get-FileHash .\NetRoute_*_x64-setup.exe
   ```

## Use

1. Connect the phone by USB and turn on sharing: **Personal Hotspot** on iPhone, **USB tethering** on Android.
   An iPhone also needs Apple's USB driver, which comes with iTunes or Apple Devices.
2. Open NetRoute and press **Start**. Windows asks for administrator permission, because NetRoute adds a virtual network adapter.
3. Set an app to **Mobile**. Use **Add app** for programs that are open but not listed.

The app reconnects when you move it, so switch between matches rather than during one.
Closing the window keeps NetRoute in the tray; choose **Quit** there to exit.

> Mobile data use counts against your phone plan. Games use little, but updates and downloads can use a lot.

## Anti-cheat

NetRoute works like a VPN app: it does not touch game processes, memory or files.
It has **not been tested** with Riot Vanguard (VALORANT, League of Legends) or FACEIT.
If a game refuses to start, stop NetRoute and please [open an issue](https://github.com/samotorozan/netroute/issues).

## Troubleshooting

| Problem | What to do |
|---|---|
| "Phone not connected" | Turn sharing off and on, unlock the phone and accept "Trust this computer". |
| No internet after a crash | Start and stop NetRoute, or restart the PC. NetRoute's routes do not survive a restart. |
| An app stays on the old network | Close and reopen the app. |
| An app has no connection on mobile, but works on home | Your mobile carrier may block it (in some countries carriers block Discord, for example). Move the app to home. |
| Another VPN is on | Two programs that take over routing can conflict. Turn the VPN off and try again. |

The log is `%ProgramData%\NetRoute\private\sing-box.log` (administrators only).

## Privacy

NetRoute has no account, telemetry or server. While it runs it pings `1.1.1.1` to
measure both networks, uses `1.1.1.1` for DNS, and downloads Valve's public relay
list from `api.steampowered.com` once a week. Settings stay on your PC.

## How it works

NetRoute runs [sing-box](https://github.com/SagerNet/sing-box) with a virtual network
adapter and matches traffic by program name. A small Rust engine writes its
configuration, follows adapters as they come and go, and talks to the window over a
local pipe. See [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md).

## Build from source

Requires Rust (MSVC toolchain) and Node.js 24.

```powershell
scripts/build-installer.ps1            # installer, in target/release/bundle/nsis
scripts/fetch-singbox.ps1; cargo test  # engine tests (create an empty ui/dist first)
cd ui; npm ci; npm test; npm run dev   # interface in a browser, with made-up data
```

## License

[MIT](LICENSE). The installer includes sing-box, which is under GPL-3.0 or later;
see [THIRD_PARTY.md](THIRD_PARTY.md). NetRoute is not affiliated with sing-box, Valve,
Riot Games, FACEIT or Discord.
