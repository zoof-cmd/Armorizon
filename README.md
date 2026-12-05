<p align="center">
  <img src="docs/media/meridian/north-star.svg" alt="Armorizon mark" width="112">
</p>

<h1 align="center">Armorizon</h1>

<p align="center">
  <strong>Minecraft: Java Edition 26.3 on Android, powered by Horizon.</strong><br>
  A personal, unofficial mobile port with native Vulkan rendering, a touch-first launcher,
  and customizable on-screen controls.
</p>

<p align="center">
  <a href="https://github.com/zoof-cmd/Armorizon/releases/latest"><strong>Download</strong></a> ·
  <a href="#what-you-can-do"><strong>Features</strong></a> ·
  <a href="packaging/android/README.md"><strong>Build guide</strong></a> ·
  <a href="https://github.com/zoof-cmd/Armorizon/issues"><strong>Report an issue</strong></a>
</p>

> [!IMPORTANT]
> **Armorizon is a fork of [Meridian](https://github.com/10yukine/meridian), itself a fork of
> [Horizon](https://playhorizon.dev/).** The Android port, launcher and touch controls come from
> Meridian; the game engine comes from Horizon. Armorizon only changes naming, packaging and the
> build setup. It is a personal build, not a maintained public product.
>
> Current builds are **dev builds**: they are not signed for distribution, Microsoft sign-in is
> not configured (no Azure app registration), and **Ely.by and offline accounts are the supported
> way to sign in**.

<p align="center">
  <img src="docs/media/meridian/gameplay.png" alt="The game running on a phone, looking up at a jungle cliff with the on-screen joystick and action buttons visible" width="100%"><br>
  <sub>Survival gameplay on a Galaxy A32, captured from an Android development build of Meridian.</sub>
</p>

## What you can do

- **Play on your phone.** Start a singleplayer world or play over LAN with another device on the same Wi-Fi.
- **Sign in with Ely.by.** Ely.by uses the standard Yggdrasil auth server directly, so no app
  registration is needed and it works out of the box. Offline accounts work too.
- **Make the controls your own.** Choose a joystick or classic D-pad, move and resize buttons, add custom keys, and save separate layouts. You can import Amethyst and Pojav control layouts.
- **Set up on-device.** Download and prepare the required game files on the phone, manage separate profiles, preview skins in 3D, and install compatible Horizon WebAssembly mods.
- **Bring your worlds with you.** Import Java Edition worlds, resource packs, and shader packs through Android's file picker. Export saves as ZIP files to back them up or move them to another device.

<details>
<summary>See the touch layout editor</summary>
<br>
<img src="docs/media/meridian/touch-layout-editor.png" alt="The touch layout editor with a draggable joystick, action buttons, and size and opacity controls" width="100%">
</details>

## Install and play

You'll need an **ARM64 phone running Android 8.0 or later** with Vulkan support, plus your own copy of **Minecraft: Java Edition**.

1. Install `armorizon-dev-arm64-v8a.apk` from the [latest release](https://github.com/zoof-cmd/Armorizon/releases/latest).
2. Sign in with **Ely.by** (or use an offline account). Microsoft sign-in is disabled in these builds.
3. On first start, the phone downloads and prepares the game files from Mojang. These files are not part of the APK.

To build it yourself, follow the [Android build guide](packaging/android/README.md).

## Credits and license

Armorizon is a fork of **[Meridian](https://github.com/10yukine/meridian)** by
[Yukine](https://github.com/10yukine), built on **[Horizon](https://playhorizon.dev/)** by
Ludovic Marie and the Horizon team. The Android port, launcher UI and touch controls are
Meridian's work; this fork keeps that code under the same license and only rebrands it.

The project's original work is licensed under [LGPL-3.0-or-later](LICENSE). Code retained under
the [MIT license](LICENSES/MIT.txt) and other third-party terms is documented in the
[third-party notices](THIRD_PARTY_NOTICES.md). As required by the LGPL, the full corresponding
source of this fork is this repository.

<sub>NOT AN OFFICIAL MINECRAFT PRODUCT. NOT APPROVED BY OR ASSOCIATED WITH MOJANG OR MICROSOFT. Minecraft is a trademark of Mojang Synergies AB. See the <a href="https://www.minecraft.net/en-us/eula">Minecraft EULA</a>.</sub>
