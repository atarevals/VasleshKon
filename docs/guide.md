# VasleshKon guide

Everything the [README](../README.md) leaves out: setup details, console commands, exit codes and troubleshooting.

## Requirements

- Windows 10 version 1809 (build 17763) or later, or Windows 11. Windows 10 is not tested yet.
- The release package is x64 only.
- Install, uninstall, start, stop and DNS changes need administrator rights.

## Install

1. Run `VasleshKon-Windows-Setup-x64.exe`. It puts the app in `%ProgramFiles%\VasleshKon\App`.
2. Open VasleshKon.
3. Click **Install** and approve the Windows prompt. Discord and Roblox are selected by default. You can change the selection before setup in **Advanced settings → Details**.

Click a service icon to toggle it, then choose **Apply changes**. Click the orange power icon in the center to connect. Once connected, click the green Vaslesh Kon logo to disconnect. Hover over an icon to see its name.

Right-click the tray icon or the logo in the top bar and choose **Advanced settings**. You can also use the sliders button or press Ctrl+, to access settings, connection tests, details, logs and help. Press Esc to return home.

The console does the same: in an administrator window, run `VasleshKon.bat install`. Add `-Services Discord,Roblox,Wattpad` to include Wattpad.

## Portable

The portable ZIP has no Install button. The power button connects and asks for administrator rights once each time you open the app, because Windows needs them for the hosts file and DNS.

While you are connected, a copy of the app and its service are in `%ProgramFiles%\VasleshKon`. They, the hosts entries and the DNS rule go away when you disconnect or exit, and also if the window crashes. The log stays there. After a power cut the connection keeps working until you open the app and exit it.

Your choices are saved in `settings.conf` beside the app. There is no start with Windows. If VasleshKon is already installed on the PC, the portable app only controls that installation.

## Repair

Choose **Advanced settings → Details → Repair**, or click **Repair** on the home screen when prompted. Repair rewrites the service, hosts block, DNS rule, tray task and Discord setting. Console: `VasleshKon.bat install`.

## Background and startup

Minimize hides the window. Click the tray icon to bring it back. The icon is orange while connected and red while disconnected. Closing the window or choosing **Exit** from the tray asks whether to **Hide** or **Exit**. Exit stops the service and removes the tray icon for this session. It keeps your startup preferences.

Both switches in **Advanced settings → Settings → General** are on by default. **Auto start** shows the tray icon at sign-in without opening a window. **Auto connect** starts the service at boot, independently of the tray. Click **Apply** to save. With Auto connect off, use the power button to connect manually after the next boot.

## Change settings

After you change services or switches, click **Apply changes** on the home screen or **Apply** on the **Settings** page. Console: `VasleshKon.bat install` with the options you want.

## Update from 2.7.0

Run the new package's **Install** (or `VasleshKon.bat install`). Setup stops the 2.7.0 proxy, removes its scheduled task and keeps your saved settings. The install folder is the same as in 2.7.0.

## Remove

Choose **Advanced settings → Settings → Maintenance → Uninstall**. Console: `VasleshKon.bat uninstall`. Uninstall:

- stops and deletes the service and removes the tray task;
- removes the hosts block and the DNS rule;
- clears VasleshKon's Discord setting;
- restores your DNS settings if VasleshKon changed them with `cfdns`;
- deletes the program files it installed.

The log and any file it did not install stay, so the folder may remain.

## What it changes on this PC

- **Service `VasleshKonProxy`**: starts automatically with Windows by default. It listens on 127.0.0.1 port 443 and, when `-Bridge` is on, on 127.0.0.1 port 44380.
- **Hosts block**: entries for the selected services go between `# >>> VasleshKon BEGIN` and `# <<< VasleshKon END` in `%SystemRoot%\System32\drivers\etc\hosts`. Other lines that name those domains are commented out with `# VasleshKon disabled: ` and restored on removal.
- **DNS rule**: a Name Resolution Policy rule marked `VasleshKon` sends the selected services' names to the local DNS listener at 127.53.53.53 port 53.
- **Discord setting** (when `-Bridge` is on, the default): Discord's update address is pointed at the local bridge. Only VasleshKon's own keys change. `stop` clears them.
- **Tray** (`-Tray on`, the default): a scheduled task named `VasleshKon Tray` starts the tray icon when your user signs in, without administrator rights.
- **Cloudflare DNS** (only with `cfdns`): active network adapters use 1.1.1.1 and 1.0.0.1 with DNS over HTTPS. The earlier settings are saved. `resetdns` restores them. If Cloudflare does not answer, the change is undone automatically.

Install and start restart Discord, unless you add `-NoAppRestart`.

## Console commands

Run `VasleshKon.bat <command> [options]`. With no command it opens the window. `VasleshKon.bat console` opens a numbered menu.

| Command | What it does | Exit codes |
| --- | --- | --- |
| `install` | Install, repair or change settings | 0, 1, 2, 3, 4 |
| `uninstall` | Remove what VasleshKon installed | 0, 1, 2 |
| `start` | Start the proxy and restart Discord | 0, 1, 7 |
| `stop` | Stop the proxy and clear the Discord setting | 0, 1 |
| `status` | Show the current state | 0 |
| `statusjson` | Show the same state as one line of JSON | 0 |
| `test` | Test each selected service | 0, 1, 6 |
| `diagnose` | Check Windows and the installation without changing anything | 0, 6 |
| `log` | Show the last 40 lines of the log | 0 |
| `clearlog` | Empty the log | 0 |
| `fixdiscord` | Repair the Discord setting while the proxy runs | 0, 1 |
| `cfdns` | Set Cloudflare DNS on active adapters | 0, 1 |
| `resetdns` | Restore the DNS settings | 0, 1 |

The command can also be given as `-Action install`. Options take a value as `-Mode splitsni` or `-Mode:splitsni`. An unknown option or extra argument is refused with exit code 1.

Options for `install` and `start`:

- `-Services` Discord, Roblox and Wattpad, comma separated. Default: `Discord,Roblox`.
- `-Mode` `auto` (default) or a named method such as `splitsni` or `oob2`. The menu says: automatic mode finds a method that works with your provider; choose a method manually only for troubleshooting.
- `-Dns` `auto`, `cloudflare`, `google`, `adguard` or `quad9`. This picks the DNS-over-HTTPS resolver that the local DNS listener prefers. It does not change your system DNS.
- `-Bridge` `on` (default) or `off`: Discord update bridge.
- `-Tray` `on` (default) or `off`.
- `-LogLevel` `normal` (default) or `problems`.
- `-NoAppRestart`: do not restart Discord or Roblox.
- `-NoPrompt`: answer no to questions instead of asking.
- `-StopConflicts`: stop other programs that setup found in conflict with it.
- `-FreePort`: stop the program that holds port 443, without asking.

Options you leave out keep their saved values.

## Exit codes

- `0`: done.
- `1`: failed, refused or cancelled with Ctrl+C. This includes a missing administrator right and a bad option.
- `2`: a route, the hosts block or the DNS rule, could not be changed. Install rolls back. Uninstall puts the other route back.
- `3`: Windows is older than 1809.
- `4`: port 443 is in use by another program. Setup names it.
- `6`: `test` found that a selected service failed, or `diagnose` found a problem.
- `7`: the proxy did not start.

## Check Windows and share a report

If setup fails or VasleshKon does not start, let it check Windows. The check only reads. It works without administrator rights and also after a failed setup.

1. Open **Advanced settings → Connection test** and click **Check Windows**. When a setup, start or stop fails, **Run diagnostics** in the error window does the same.
2. Each line shows a part of Windows or of the installation and how its check ended: `PASS`, `WARN`, `FAIL`, `SKIPPED`, `UNSUPPORTED` or `UNKNOWN`.
3. Click **Copy debug report** to paste the result into an issue, or **Export report** to save it. The report also has the last change that failed.

Export writes `VasleshKon-diagnostics-<date>-<time>.txt` and a `.json` file with the same content to your Downloads folder. Without that folder they go to `%LOCALAPPDATA%\VasleshKon`.

Personal data, such as your Windows user name, is masked. Nothing is uploaded: the report stays on your PC until you share it. Read it first.

Console: `VasleshKon.bat diagnose`. Exit code 6 means that a check failed.

## If it does not work

1. Setup, start or stop fails: read the error window and open its **Technical details**, then run `VasleshKon.bat diagnose` or click **Check Windows**.
2. It runs, but a service does not open: run `VasleshKon.bat status`, then `VasleshKon.bat test`. Exit code 6 means a selected service failed; read the lines printed above it.
3. Run `VasleshKon.bat log` for the last 40 lines. The full log is in `%ProgramFiles%\VasleshKon\Data\VasleshKon.log`.
4. Exit code 4: stop the program that holds port 443, such as XAMPP or Apache, IIS or VMware, then try again. Setup asks before it stops that program. To let setup stop it without questions, run `install` with `-FreePort`.
5. Discord does not update or connect: start the proxy with Discord selected and `-Bridge on`, then run `VasleshKon.bat fixdiscord`.
6. Discord not found: install it from discord.com/download, then run `install` again.
7. Roblox is running during install or start: close it and open it again.
8. Automatic mode fails: try one named method with `-Mode`, then run `test`.
9. A network proxy that presents its own certificate authority as a server is refused by VasleshKon. Such a proxy blocks some of its checks, including the DNS over HTTPS and update bridge checks.
10. Discord voice or a live stream stays on "No Route": run `VasleshKon.bat voice-check`. It names the media servers that did not answer. Discord picks the server, so change Edit Channel > Region Override and try again.
