# Player's guide

How to put BathynomOS on a computer, add your games, keep it up to date, and what to do when something goes wrong. You do not need to have installed an operating system before.

> [!IMPORTANT]
> **There is no version to download yet.** This guide is ready for the first one, and nothing in it has been tried on a real machine: so far, BathynomOS has only run in virtual machines. Do not install it on a computer whose content you need.

1. [What you need](#1-what-you-need)
2. [Prepare the USB drive](#2-prepare-the-usb-drive)
3. [Start the computer from the drive](#3-start-the-computer-from-the-drive)
4. [Install](#4-install)
5. [Add your games](#5-add-your-games)
6. [Play](#6-play)
7. [Update](#7-update)
8. [When something goes wrong](#8-when-something-goes-wrong)
9. [Known issues](#9-known-issues)
10. [Report a problem](#10-report-a-problem)

## 1. What you need

- **A computer to turn into a console**, desktop, laptop or handheld, with:
  - a 64-bit Intel or AMD processor;
  - AMD or Intel graphics, or NVIDIA from the GeForce GTX 16 and RTX 20 on;
  - internal storage of at least 32 GB, which will be erased. The system takes about 17 GB of it, and your games the rest;
  - firmware that starts with UEFI, as on nearly every PC sold since Windows 8.
- **A USB drive** of 8 GB or more, which will be erased too.
- **Another USB drive** for your games, or the same one afterwards.
- **A controller**, with a cable or Bluetooth. Step 3 also needs a keyboard on most computers.
- **A computer with Windows, macOS or Linux** to prepare the drive. It can be the one that you will turn into a console.

BathynomOS needs no account, and no network once you have downloaded it.

BathynomOS is also built for some computers with a 64-bit ARM processor, such as the Raspberry Pi 4 and a few Chromebooks. None has been tried, each family starts in its own way, and Windows games do not run there. This guide does not cover them: see the [list of ARM machines](arm-machines.md).

## 2. Prepare the USB drive

**This erases the USB drive.** Copy what you want to keep from it first.

1. On the page of the [latest version](https://github.com/bathynomos/bathynomos/releases/latest), download the file whose name starts with `bathynomos-installer` and ends with `x86-64.raw.zst`. It is about 2 GB. Leave it as it is, without unpacking it.
2. Install [Raspberry Pi Imager](https://www.raspberrypi.com/software/), a free program for Windows, macOS and Linux. It is made for another computer, but writes the file of any system to a drive.
3. Plug in the USB drive and open Imager.
4. As the device, choose **No filtering**. As the operating system, choose **Use custom**, at the end of the list, then the file you downloaded.
5. As the storage, choose your USB drive. Check its name and its size: everything on it will be erased.
6. Start writing, and wait until Imager has also checked the drive.

If Windows then offers to format the drive, refuse: it cannot read all of it, which is normal.

## 3. Start the computer from the drive

These settings belong to the computer, not to BathynomOS, so their names change from one maker to another. If you do not find them, search for the model of your computer with "boot menu" and "Secure Boot".

**Before you start, if this computer has Windows:**

- Copy what you want to keep to another drive now.
- Find its BitLocker recovery key, at [account.microsoft.com/devices/recoverykey](https://account.microsoft.com/devices/recoverykey) if you use a Microsoft account, and write it down. Many computers are encrypted without saying so, and Windows may ask for this key once Secure Boot is off, even if you install nothing.

1. Turn the computer off, and plug in the USB drive and your controller.
2. Turn it on and press the key of its setup several times, often F2 or Delete. From Windows, you can go there without that key: Settings > System > Recovery in Windows 11, Settings > Update & Security > Recovery in Windows 10, then Advanced startup > Restart now, then Troubleshoot > Advanced options > UEFI Firmware Settings.
3. **Turn Secure Boot off**, often under "Security" or "Boot". It only lets a computer start the systems that its maker knows, and BathynomOS is not one of them.
4. Save and leave the setup. As the computer starts again, press the key of its boot menu, often F12, F11, F8 or Escape, and choose the USB drive.

On a handheld, buttons replace these keys, often a volume button held while you press Power: look in its maker's documentation. If it only has USB-C ports, the drive needs an adapter.

BathynomOS then asks for your language. From here on, the controller is enough. A wireless one has to be paired. If there is no keyboard either, BathynomOS tells you how on the screen. If there is one, as on a laptop, connect the controller with a cable or use the arrows, Enter and Escape, and pair it at the end in Settings > Controllers.

## 4. Install

**The installation erases the disk that you choose, all of it:** Windows or any other system, programs, photos, documents. Nothing can bring them back, and BathynomOS cannot share a disk with another system. Copy what matters to another drive first.

The other disks of the computer are left as they are. If you are not sure which one is which, turn the computer off and unplug those you want to keep.

1. Choose your language.
2. Choose the disk, then **Install**. BathynomOS shows its name and its size, and asks once more before it erases it. On battery power, a computer needs a battery at 50 % or more, or its charger.
3. Leave the USB drive in and the computer on until the end.
4. Choose **Power off**, remove the USB drive, and turn the computer on.

BathynomOS then asks for a few things, such as the time and your name, and opens the home screen. A wireless controller that you paired during the installation has to be paired again.

If another system starts instead, or none, open the setup of the computer again (step 3) and put the disk with BathynomOS first in the boot order.

To use the USB drive for something else, choose **Erase** in the list of operating systems of Imager.

## 5. Add your games

BathynomOS comes without games: you bring your own.

1. On a computer, use a USB drive in the exFAT or FAT32 format, as nearly all are sold. FAT32 does not hold files of 4 GB or more.
2. Copy your games to it, in any folder.
3. Plug it into the console. On the home screen, choose **Add**, then **USB drive**.
4. Choose the games, then **Import**. They are copied to the console, and you can unplug the drive at the end.

BathynomOS never writes to that drive.

| Games for | Files |
|---|---|
| NES | `.nes` |
| Super NES | `.sfc`, `.smc` |
| Game Boy, Game Boy Color, Game Boy Advance | `.gb`, `.gbc`, `.gba` |
| Mega Drive | `.md`, `.gen` |
| Master System, Game Gear | `.sms`, `.gg` |
| PlayStation | `.chd`, or `.cue` with all its `.bin` files |
| PlayStation 2 | `.iso`, `.cso`, `.chd`, or `.cue` with all its `.bin` files |
| Dreamcast | `.chd`, `.cdi`, or `.gdi` or `.cue` with all its track files |
| GameCube, Wii | `.iso`, `.gcm`, `.ciso`, `.wbfs`, `.gcz`, `.wia`, `.rvz` |
| PlayStation Portable | `.iso`, `.cso`, `.chd` |
| Nintendo DS | `.nds` |
| Nintendo 3DS | `.3ds`, `.cci`, `.cxi`, `.3dsx`, `.cia`, decrypted |
| Windows | the whole folder of the game, or its installer |

- **ZIP archives** work too, except for Windows games and `.chd` files, which have to be unpacked first.
- **PlayStation 2 games** also need the system software of a PlayStation 2, copied from your own console. Put its file anywhere on the drive, as it is or in a ZIP archive, and import it with the games: BathynomOS recognises it, whatever its name. It is needed once.
- **A PlayStation, PlayStation 2, Dreamcast or GameCube game on several discs:** put the discs in the same folder, as the same type of file, with the same name but for "(Disc 1)", "(Disc 2)". They become one game.
- **An update or an add-on of a Nintendo 3DS game:** a decrypted `.cia` file goes into its game, which keeps its saves. The game has to be on the console, or in the same import.
- **A cover:** put a PNG or JPEG picture with the name of the game beside it.
- **Windows games** have to be free of copy protection and of a store's program. An installer that asks questions does not work yet.

A game that is not imported is listed at the end, with the reason.

## 6. Play

| To | Do this |
|---|---|
| Go back to the home screen | Press HOME, the button with the logo in the middle of most controllers. The game is paused, and waits for you there |
| Change the volume, close the game, put the console to sleep | Hold HOME |
| Remove a game, or see its details | Press the menu button on the game |
| Pair a controller or headphones | Settings > Controllers, or Settings > Sound |
| Add a player | The round picture at the top left of the home screen. Each player has their own saves |

Games save as they do on their own console, in the game. **The saves are on the console only**: there is no way to copy them elsewhere yet.

## 7. Update

An update keeps your games, saves and settings. On battery power, it needs a battery at 30 % or more, or the charger.

**Over the network.** Connect the console in Settings > Network. It then tells you when a new version is out, and downloads nothing until you choose to. To update, open **Settings > System > System update**.

**With a USB drive.** No network is needed on the console.

1. On the page of the [latest version](https://github.com/bathynomos/bathynomos/releases/latest), download `SHA256SUMS`, `SHA256SUMS.gpg` and the three files whose names start with `bathynomos_` and contain `x86-64`.
2. Copy these five files to a USB drive in the exFAT or FAT32 format, outside any folder. Do not rename or unpack them.
3. Plug the drive into the console, and open **Settings > System > System update**.

**Going back to the previous version** happens by itself. The console keeps the version before the update: if the new one does not start after three tries, the previous one comes back with your games and saves, and a message says so. The computer restarts a few times meanwhile, so leave it on.

BathynomOS has no button to go back from a version that starts. You can install the older version again from a USB drive, but that erases the games and the saves.

## 8. When something goes wrong

| What happens | What to try |
|---|---|
| The computer does not offer the USB drive | Try another USB port. Write the drive again. Check that the computer is not set to start in "Legacy" or "CSM" mode |
| It refuses to start the drive, or speaks of a "security violation" | Secure Boot is still on ([step 3](#3-start-the-computer-from-the-drive)) |
| The screen stays dark | Wait two minutes. Then try another output of the computer, and another screen or cable. With both Intel or AMD and NVIDIA graphics, plug the screen into the output of the first |
| "No internal storage large enough was found" | BathynomOS needs an internal disk of 32 GB, and does not install on a USB drive. If the setup of the computer has a storage mode called RAID or Intel RST, choose AHCI instead. A Windows on another disk may then not start |
| The controller does nothing | Connect it with a cable. A keyboard works too: the arrows, Enter and Escape |
| A game does not start | Remove it and add it again. Its save is kept |
| Nothing answers any more | Hold the power button until the computer turns off, then turn it on |
| "The console couldn't start" | Choose **Restart**. If it comes back each time, **Factory reset** may repair it |

**A factory reset**, also in Settings > System, erases every game, profile, save and setting, and keeps the system.

**To remove BathynomOS**, install another system over it, such as Windows from a USB drive made with Microsoft's tool.

## 9. Known issues

- **No real computer has been tried.** Sound, sleep, Wi-Fi, Bluetooth, the built-in controls of handhelds, heat and battery life may not work as they should on yours. The [full list](../ARCHITECTURE.md#unproven-until-real-hardware) says what is not proven.
- **No commercial game has been tried**, only small games written for the tests.
- **NVIDIA graphics** have not been tried on a real card. Those older than the GeForce GTX 16 and RTX 20 are not supported.
- **The most recent Intel graphics** may leave the screen dark.
- **Steam Deck OLED:** no sound from the speakers or the headphone jack, and no microphone ([#221](https://github.com/bathynomos/bathynomos/issues/221)).
- **Laptops with some Realtek Wi-Fi adapters** can lose the connection often ([#232](https://github.com/bathynomos/bathynomos/issues/232)).
- **The firmware of the computer** cannot be updated from BathynomOS ([#226](https://github.com/bathynomos/bathynomos/issues/226)). Update it before you install.

## 10. Report a problem

Look first in the [open issues](https://github.com/bathynomos/bathynomos/issues): someone may have reported it. If not, fill in [this form](https://github.com/bathynomos/bathynomos/issues/new?template=problem.yml). It needs a free GitHub account, and everything you write there is public.

What helps most:

- the version, the processor and the memory, in Settings > System > About;
- the model of the computer and of the controller;
- what you did, step by step, and what you saw;
- a photo of the screen, without anything private on it.

Never attach a game or a file copied from a console.
