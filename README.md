# WindowsStartMeasurer

WindowsStartMeasurer records how long a Windows sign-in actually takes. It is meant for machines where boot looks fine, but the desktop, taskbar, or a custom shell appears late.

The tool works on a normal Windows installation. It always tracks the standard boot and logon path. If it sees WinRust or 360 Total Security processes, it adds those marks too. You can also list your own programs in `watch.txt`.

No administrator rights are required for the basic timestamps. Some Windows event channels stay closed without elevation; those lines in `boot-events.txt` say `access denied`.

## What it measures

On each run the tool writes a timeline:

- Windows boot time
- LogonUI, if the process is still running or the Winlogon diagnostic log has the event
- Logon start from `Microsoft-Windows-Winlogon/Operational`
- Last keyboard or mouse input
- Windows session start
- Tool start
- `winlogon.exe`, `userinit.exe`, `explorer.exe`
- Progman and the taskbar window
- Optional extras: WinRust processes and windows, 360 processes, and anything listed in `watch.txt`

It also writes duration lines such as `boot -> session` and `session -> taskbar`.

`last input` is only a useful password mark if nothing was typed or clicked afterwards. The tool itself does not record keys.

## Output files

All files live in `%LOCALAPPDATA%\WindowsStartMeasurer\`:

| File | Purpose |
| --- | --- |
| `last.txt` | Latest report |
| `log.txt` | Every report, appended |
| `boot-events.txt` | Event-log dump for this boot |
| `watch.txt` | Extra process names, one exe per line |
| `autostart.off` | Present only while autostart is disabled |

`boot-events.txt` covers Winlogon, User Profile Service, Group Policy, Diagnostics-Performance, Shell-Core, and selected System log events from boot until the tool finishes. It also lists gaps longer than 5 seconds, which is usually where a slow sign-in hides.

## Requirements

- Windows 10 or Windows 11
- A Rust toolchain if you build from source
- The current user account; administrator rights are optional

The release profile builds a windowed executable. Double-clicking it opens the control window and does not leave a console behind.

## Build

```powershell
cargo build --release
```

The binary is `target\release\windows-start-measurer.exe`.

If you use a custom `CARGO_TARGET_DIR`, the file is written there instead of `target\release`.

## Use the window

1. Open `windows-start-measurer.exe`.
2. Click **Enable** to turn autostart on.
3. Reboot and sign in as usual.
4. Open the program again. The latest report is shown in the window.

Window buttons:

- **Enable** / **Disable** — turn logon autostart on or off
- **Refresh** — reload the status and `last.txt`
- **Open last.txt** — open the latest report
- **Open log.txt** — open the full history
- **Log folder** — open `%LOCALAPPDATA%\WindowsStartMeasurer`
- **Boot events** — open `boot-events.txt`

Autostart uses two user-level mechanisms:

- a Startup entry, `WindowsStartMeasurer.vbs`, which launches the tool with `--measure`
- a scheduled task named `WindowsStartMeasurer`, if Windows allows this user to create it

**Disable** writes `autostart.off`, removes the Startup entry, and tries to delete or disable the scheduled task. If Windows refuses to delete the task, the flag still stops the next logon measurement.

## Command line

```powershell
.\target\release\windows-start-measurer.exe
.\target\release\windows-start-measurer.exe --gui
.\target\release\windows-start-measurer.exe --install
.\target\release\windows-start-measurer.exe --uninstall
.\target\release\windows-start-measurer.exe --measure
```

- no arguments, or `--gui` — open the window
- `--install` — enable autostart
- `--uninstall` — disable autostart
- `--measure` — measure the current session only

`--measure` does not change autostart. If autostart is off, a leftover logon launch exits without writing a new report.

## Stock Windows and custom shells

On stock Windows the tool waits until Progman or the taskbar window is visible. It does not wait for WinRust windows that are not there.

If a WinRust process starts during the watch, the tool also waits for the `rs-desktop` and `topbar` windows, up to 180 seconds.

If the desktop is already open when the tool starts, it writes a snapshot of the current session and marks the report as such. That is useful after a manual launch, but the useful numbers come from a real reboot with autostart enabled.

## Watch extra programs

After the first measurement, edit:

`%LOCALAPPDATA%\WindowsStartMeasurer\watch.txt`

or put a `watch.txt` next to the executable.

Example:

```text
discord.exe
steam.exe
OneDrive.exe
```

Lines starting with `#` are ignored. A name without `.exe` is accepted and treated as `name.exe`.

The tool waits up to 30 seconds after the desktop appears for those processes. If a listed program never starts, the report still finishes and shows `-` for that name.

## How to read a slow logon

A typical slow sign-in looks like this:

1. `boot -> session` is large. The delay is before the user session exists: firmware, drivers, disk, or the logon screen.
2. `logon start -> session` is large. Authentication or profile loading is slow.
3. `session -> explorer` or `session -> taskbar` is large. The shell is late.
4. `boot-events.txt` shows a gap longer than 5 seconds between two events. That gap is the next place to look.

If `LogonUI screen` is `-`, the logon UI had already closed. Check `logon started` and `boot-events.txt`.

If a process says `running, start time unavailable`, the process exists but Windows did not give its creation time.

## Limitations

- The tool measures one interactive user session on the local machine.
- It does not capture firmware or POST time before the Windows kernel starts.
- Event LogonUI diagnostic events are often disabled by default.
- Some event channels require administrator rights.
- Antivirus or endpoint software may delay process start times or block scheduled-task changes.
- A snapshot taken long after sign-in cannot reconstruct the original desktop timing.

## Privacy

The logs stay on the local machine. They contain timestamps, process names, and event-log text from that boot. They do not contain passwords or keystrokes.

Run the tool only on a computer you own or administer.

## License

This project is licensed under the MIT License. See [LICENSE](LICENSE).
