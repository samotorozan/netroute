# Architecture

NetRoute sends chosen apps out over a phone's mobile data (USB tethering) and
everything else over home internet. It does not contain a routing engine: it
runs [sing-box](https://github.com/SagerNet/sing-box) as a child process,
writes its configuration and watches it.

```
NetRoute app (user, unprivileged)          NetRoute engine (administrator or LocalSystem)
Tauri 2 + React                  named     Rust: adapters, config, routes, metrics
window, tray icon          <---- pipe ---->        |
                                                   | child process + API on 127.0.0.1
                                                   v
                                           sing-box: TUN adapter "netroute"
                                              |                       |
                                         home adapters           phone adapter
```

## Two ways to run the engine

| Mode | Started by | UAC prompt |
|---|---|---|
| Host: `netroute run` | the app, elevated | every time routing is started |
| Windows service `NetRoute` | Windows, at boot | once, when "Start with Windows" is turned on |

Turning on "Start with Windows" while the host runs installs the service, stops
the host and starts the service. Turning it off keeps the service installed but no
longer starts it at boot.

## Routing

- sing-box opens a TUN adapter and takes the default route. Apps are matched by
  process name; nothing is injected into any process.
- The list of mobile apps is a separate rule-set file. sing-box reloads it while
  running, so moving an app needs no restart. The engine then closes that app's
  open connections so it reconnects over the new network.
- Adapters are remembered by GUID, because names such as "Ethernet 4" change with
  the USB port. Tethering adapters are "mobile"; physical Ethernet, then Wi-Fi,
  are "home" with failover. VPN and virtual adapters are never picked.
- The phone gets a high interface metric, so Windows prefers home internet even
  when NetRoute is not running.

## Valve games

CS2 and Dota 2 send game packets to Valve's relay networks. Those networks are
always excluded from the TUN. While a Valve game is set to mobile, the engine adds
Windows routes for them over the phone, so game packets skip sing-box. Routes are
by address: all Valve games that use the relays move together.

## Security

- Only the engine has privileges. The app talks to it over `\\.\pipe\netroute`,
  open to SYSTEM, Administrators and the interactive user. Nothing listens on the
  network; sing-box's API is on `127.0.0.1` with a random secret.
- The engine makes its data directory writable only by administrators each time it
  starts. The API secret, sing-box config and log are in `private`, which other users
  cannot read.
- The service runs as LocalSystem, so it can only be installed from Program Files.
- sing-box is version-pinned and checked against a SHA-256 before it is used.

## Data

`%ProgramData%\NetRoute`: `settings.json`, `mobile-apps.json` (rule-set),
`valve-nets.txt` (refreshed weekly), `usage.json`, and `private\` with `api-secret`,
`sing-box.json` and `sing-box.log`.

## Code

| Path | Contents |
|---|---|
| `crates/core` | Pure logic: settings, adapter choice, sing-box config, Valve list, usage |
| `crates/win` | Windows API: adapters, routes, ping, processes |
| `crates/ipc` | Pipe protocol, server and client |
| `crates/engine` | Decisions (`plan`) and the loop that applies them |
| `crates/cli` | `netroute.exe`: engine host, service and command line |
| `ui` | React front end; runs in a browser with a mock service |
| `ui/src-tauri` | Desktop shell |
