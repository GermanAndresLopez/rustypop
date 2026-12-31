# What changed

**English** · [Español](CHANGELOG.es.md)

## 0.1.3

### New

- **An update in rustyfiles takes effect at once.** From this version on, a RustyPop that is running gives way to the new version by itself.

### Fixed

- Opening RustyPop after an update opens the new version, also when the older one was still running. When you update from 0.1.0, press *Open* once.

## 0.1.2

<img src="assets/en/new-devices.png" alt="The seven new devices: monitor, printer, scanner, drawing tablet, steering wheel, wired headphones and SD card">

### New

- **Seven more types of device**, 22 in all: monitor, printer, scanner, drawing tablet, steering wheel, wired headphones and SD card.
- **Everything on a cable is told**, also what has no model of its own. Only plain USB hubs are left out.
- **You decide when it tells you**: *Smart* keeps quiet about what only slept, *Always* tells every coming and going, and *Like Windows* tells it at
  the very moment Windows does. Pictures show what each one tells.
- **How long mice and keyboards may sleep** without a notification when they wake up can be chosen, or turned off. It is 30 minutes to begin with; before, it was two hours.
- **A switch for each device** in *My devices*. Devices with the same name are numbered, and one can be hidden from the list.
- **The icon in the system tray can be hidden.** To open the settings then, open RustyPop again.
- **The log is in the settings**, under *Help*, to read it or save a copy. It also says what was not told, and why.
- **Korean**, a third language, contributed by [scarlel96-design](https://github.com/scarlel96-design) ([pull request 1](https://github.com/GermanAndresLopez/rustypop/pull/1)). Thank you!
- **After an update RustyPop says once what is new**, and again whenever you like under *Help*.
- **A new icon.**

### Changed

- **The settings are easier to understand**: three groups (Notification, Devices, Program), and drawings that explain the choices.
- **The live preview is the real notification** with its real glass, on a small desktop with your own wallpaper.
- **Glass, at the bottom right**, is what a new installation begins with. Whoever already uses RustyPop keeps their background and place.
- The texts speak of notifications and devices, in every language.

### Fixed

- The window of the settings could stay white.
- A device that was told to have left was not always told when it came back.
- Phones that share their internet over USB were not recognised as phones.
- Several sounds had one more hit after their melody.
- After an update *Start with Windows* could still open the older version, or none.
- The settings stretched to the edges of a wide window.

## 0.1.0

The first version: 15 models in four styles, six backgrounds, sounds for arriving and leaving, a warning when a battery runs low, and settings with a live
preview for each type and each device. In English and Spanish.
