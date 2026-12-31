<div align="center">

<img src="assets/rustypop-256.png" width="112" alt="RustyPop's logo">

# RustyPop

**A notification for every device you connect to your PC.**

![Rust](https://img.shields.io/badge/written_in-Rust-B7410E?logo=rust) ![Windows](https://img.shields.io/badge/Windows-10_%7C_11-0078D4) ![MIT](https://img.shields.io/badge/license-MIT-3DA639)

**English** · [Español](README.es.md)

<img src="assets/en/cards.gif" width="560" alt="Notifications for earbuds, a gamepad, a USB drive, a keyboard and a phone come and go">

</div>

Connect your earbuds, a gamepad, a USB drive, a monitor or a printer, and RustyPop tells you: a notification with its name, the battery or the
free space where the device reports it, and an animated model of that type of device. After a few seconds it is gone, and so is everything it needed.

It also warns you when a battery runs low and, if you want, tells you when a device disconnects.

RustyPop is an add-on for [rustyfiles](https://github.com/gelenmedya/rustyfiles) and follows its look. It also works alone.

## New in 0.1.3

<img src="assets/en/new-devices.png" alt="The seven new devices: monitor, printer, scanner, drawing tablet, steering wheel, wired headphones and SD card">

Seven more types of device, 22 in all. You decide when it tells you, each device has a switch of its own, and the settings explain themselves with drawings.
There is a new icon, and Korean thanks to [scarlel96-design](https://github.com/scarlel96-design). And after an update
in rustyfiles the new version takes over by itself. [Everything that changed](CHANGELOG.md).

## Written in Rust, light on your PC

RustyPop is native Rust that talks to Windows directly: no web view, no Electron, no .NET, nothing to install beside it. The 3D is drawn by the
program's own renderer on Direct3D 11.

| | Measured |
|---|---|
| Waiting in the system tray | **4.6 MB** of memory, **0 ms of processor time in 20 s** |
| While a notification is shown | up to 40 MB more with the glass background, 21 MB with a plain one; about 3 % of the processor and 15 % of the integrated graphics, up to 60 frames per second |
| After the notification | back to 5 MB: the notification is a process of its own that ends |
| While the settings are open | up to 44 MB more, no processor time when nothing moves |
| Download | 1.2 MB, a single exe |

<sub>Release build on Windows 10, Intel Core i5-6200U with its integrated graphics, private memory. The processor's share is of all its cores.</sub>

Why it stays this small: Windows tells RustyPop when something connects, so nothing asks again and again. Nothing 3D is loaded while no notification is
shown. The models and sounds are computed by code, not loaded from files.

## Four styles

<div align="center"><img src="assets/en/styles.gif" width="836" alt="The same devices as Premium, Retro, Clay and Hologram, moving side by side"></div>

Choose one for all devices, for a type of device, or for just one of yours.

### Premium: real materials

<img src="assets/en/devices-premium.png" alt="All 22 devices in the style Premium">

<details><summary>Its settings</summary><br><img src="assets/en/settings-premium.png" alt="The settings with Premium chosen"></details>

### Retro: like an old console

<img src="assets/en/devices-retro.png" alt="All 22 devices in the style Retro">

<details><summary>Its settings</summary><br><img src="assets/en/settings-retro.png" alt="The settings with Retro chosen"></details>

### Clay: soft and matte

<img src="assets/en/devices-clay.png" alt="All 22 devices in the style Clay">

<details><summary>Its settings</summary><br><img src="assets/en/settings-clay.png" alt="The settings with Clay chosen"></details>

### Hologram: lines of light

<img src="assets/en/devices-hologram.png" alt="All 22 devices in the style Hologram">

<details><summary>Its settings</summary><br><img src="assets/en/settings-hologram.png" alt="The settings with Hologram chosen"></details>

## Backgrounds and sizes

Glass, light, dark, black, or none at all: only the device and its text. *Automatic* follows rustyfiles, or Windows. Glass, which it starts with, bends
and frosts what is behind the notification. Windows keeps a notification of glass out of your screenshots.

<img src="assets/en/backgrounds.png" alt="The backgrounds Glass, Automatic, Light, Dark, Black and None">

A compact notification or a large one, each as big as you like:

<img src="assets/en/sizes.png" alt="The compact and the large notification">

## Settings

<div align="center"><img src="assets/en/settings.gif" width="799" alt="Going through the styles and backgrounds with the live preview"></div>

Every choice is shown at once in a live preview, on a small desktop with your own wallpaper.

| | |
|---|---|
| <img src="assets/en/settings-position.png" alt="Position"> **Position**: bottom right, five other places, or drag the notification to your own | <img src="assets/en/settings-sounds.png" alt="Sounds"> **Sounds**: a gallery for arriving and for leaving |
| <img src="assets/en/settings-type.png" alt="Device types"> **Device types**: style, colour and sound for each type | <img src="assets/en/settings-device.png" alt="One device"> **My devices**: a name, model, style and sound for each |
| <img src="assets/en/introduction.png" alt="Introduction"> **The first time**: choose your language | <img src="assets/en/settings-general.png" alt="General"> **General**: start, system tray, language and performance |
| <img src="assets/en/settings-notices.png" alt="When to tell me"> **When to tell me**: what is worth a notification, and how long it stays | <img src="assets/en/settings-help.png" alt="Help"> **Help**: the log, to read it or save a copy |

## Install

- **From rustyfiles** (1.3.4 or later, which tells add-ons its look): *Settings › Add-ons › RustyPop › Install*.
- **Alone**: download the zip from the [releases](../../releases), unpack it where you like and start `rustypop.exe`. It is not signed, so
  Windows may warn the first time.

It needs Windows 10 or 11 on a 64-bit Intel or AMD processor. RustyPop waits in the system tray: a click on its icon opens the settings, a right click lets you see
a demo, pause it or quit. It starts with Windows only if you turn that on. The icon can be hidden under General; to open the settings then,
open RustyPop again.

**To remove it** use rustyfiles' *Remove*, or run `rustypop.exe --uninstall` and delete the folder. Your settings stay in `%APPDATA%\rustypop` until
you delete them.

## What it knows, and what it does not

- **No network**: no telemetry, no updates of its own, no ads. The names of your devices never leave your PC and are not written to the log. You can read the log and save
  a copy of it in the settings, under *Help*: it helps when something fails.
- No administrator rights, no drivers, no services. It only reads what devices report to Windows and never writes to them.
- A battery appears only when the device tells Windows how much is left; RustyPop never guesses. Many devices with a wireless receiver do not tell.
- Printers and network adapters are told when they are plugged in with a cable. Printers on the network, plain USB hubs and what is built into the PC are not.
- Headphones with a cable are told where Windows notices that something is in the socket; it does not say which ones they are, so all of them share their choices. Memory cards are told when they get a drive letter.
- Two devices with the same name are numbered in **My devices**, and each has its own switch, name, style and sounds.
- When Windows does not say what kind of device it is, a generic model is shown, and you can choose the right one.
- No notification appears while a full-screen program, a presentation or Windows' quiet time is active, and none is shown later for it.
- Mice and keyboards that switch off to save power do not notify you each time they wake up, unless you ask for it under *When to tell me*.

Known limits: the settings do not support screen readers yet, though the keyboard reaches everything. Windows on ARM was not tried.

## Help translate it

Each language is one file in [`lang/`](lang/README.md). Copy `es.json`, translate the right side and open a pull request: no code to touch.

## Build it

With [Rust](https://rustup.rs) and Microsoft's C++ Build Tools:

```powershell
cargo test
.\package.ps1        # the zip, in dist\
cargo run -- --demo buds
cargo run -- --film assets   # draws every picture on this page again
```

## Licence

[MIT](LICENSE). HyperGlass comes from rustyfiles; see [THIRD-PARTY-NOTICES.md](THIRD-PARTY-NOTICES.md).
