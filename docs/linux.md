# Mochy on Linux

This guide gets Mochy running on a Linux desktop, from a package, a release download or from source, and covers the problems people run into most.

Mochy works on `x86_64` and `aarch64`, under both Wayland and X11. Releases only include an `x86_64` download, so on an ARM computer (a Raspberry Pi 5, an Asahi Mac, an ARM laptop) you build it from source.

---

## What your computer needs

**A GPU with Vulkan.** Mochy draws everything on the GPU through Vulkan, and it has no OpenGL fallback. Almost any graphics card from the last ten years works, as long as its Vulkan driver is installed:

| Distro | AMD and Intel | NVIDIA |
|---|---|---|
| Debian, Ubuntu, Mint, Pop!_OS | `sudo apt install mesa-vulkan-drivers` | the proprietary driver (it includes Vulkan) |
| Fedora, Nobara | `sudo dnf install mesa-vulkan-drivers` | the proprietary driver from RPM Fusion |
| Arch, EndeavourOS, Manjaro, CachyOS | `sudo pacman -S vulkan-radeon` (AMD) or `vulkan-intel` (Intel) | `sudo pacman -S nvidia-utils` |
| openSUSE | `sudo zypper install libvulkan_radeon` (AMD) or `libvulkan_intel` (Intel) | the proprietary driver from NVIDIA's repository |

To check that Vulkan works, install `vulkan-tools` and run `vulkaninfo --summary`. It should list your graphics card.

**Sound through ALSA.** Mochy plays audio through ALSA. Desktops that run PipeWire or PulseAudio route ALSA to them through a small bridge package, which most distros install by default. If Mochy plays but you hear nothing, see [No sound](#no-sound).

**ffmpeg (optional).** Animated album covers need `ffmpeg`. Without it, covers stay still and everything else works.

```bash
sudo apt install ffmpeg        # Debian, Ubuntu
sudo dnf install ffmpeg        # Fedora (from RPM Fusion)
sudo pacman -S ffmpeg          # Arch
sudo zypper install ffmpeg     # openSUSE (from Packman)
```

**A desktop portal (for file pickers).** Choosing a playlist cover or adding a music folder opens your desktop's own file picker through `xdg-desktop-portal`. GNOME, KDE and most full desktops already have it. On a bare window manager, install `xdg-desktop-portal` plus `xdg-desktop-portal-gtk`.

---

## Option 1: install the package for your distro (x86_64)

Debian, Ubuntu, Fedora and Arch each get a package of their own. It puts Mochy in your app launcher and pulls in the libraries it needs.

1. Download the one for your distro from the [releases page](https://github.com/ryukeicii/Mochy-Desktop/releases).
2. Install it from the folder you downloaded it to:

   ```bash
   sudo apt install ./mochy_*_amd64.deb            # Debian, Ubuntu, Mint, Pop!_OS
   sudo dnf install ./mochy-*.x86_64.rpm           # Fedora, Nobara
   sudo pacman -U mochy-*-x86_64.pkg.tar.zst       # Arch, EndeavourOS, Manjaro, CachyOS
   ```

3. Open Mochy from your app launcher, or run `mochy` in a terminal.

The `.rpm` uses Fedora's package names, so on openSUSE use Option 2 instead.

---

## Option 2: install the release tarball (x86_64)

This works on any distro.

1. Download `Mochy-<version>-linux-x64.tar.gz` from the [releases page](https://github.com/ryukeicii/Mochy-Desktop/releases).
2. Unpack it and put the three files where your desktop looks for apps:

   ```bash
   tar -xzf Mochy-*-linux-x64.tar.gz
   cd Mochy-*-linux-x64
   install -Dm755 mochy ~/.local/bin/mochy
   install -Dm644 mochy.png ~/.local/share/icons/hicolor/512x512/apps/mochy.png
   install -Dm644 mochy.desktop ~/.local/share/applications/mochy.desktop
   ```

3. Open Mochy from your app launcher, or run `mochy` in a terminal.

If the launcher entry doesn't start the app, `~/.local/bin` probably isn't on your `PATH`. Either add it to your shell profile or change the `Exec=` line in `~/.local/share/applications/mochy.desktop` to the full path, for example `Exec=/home/you/.local/bin/mochy`.

---

## Option 3: build from source

This works on any distro and is the only option on ARM.

1. Install Rust from [rustup.rs](https://rustup.rs):

   ```bash
   curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
   ```

2. Get the code:

   ```bash
   git clone https://github.com/ryukeicii/Mochy-Desktop.git
   cd Mochy-Desktop
   ```

3. Let the helper script install the build packages for your distro (apt, dnf, pacman or zypper), build Mochy, and add it to your launcher:

   ```bash
   chmod +x scripts/build-linux.sh
   ./scripts/build-linux.sh --deps --install
   ```

   The first build takes a while, often 10 to 30 minutes depending on the computer. Later builds are much faster.

To see the exact packages, or to build by hand, look at the [Linux part of the build guide](building.md#linux).

### Last.fm and Discord keys

A build from source has no Last.fm or Discord keys built in, so you add your own under Settings → Integrations. To build them in instead, export `LASTFM_API_KEY`, `LASTFM_SECRET` and `DISCORD_CLIENT_ID` in the same terminal before running the script.

---

## Updating

- **Package:** Mochy tells you when there's a new version. Download the new package and install it the same way as the first time, your library stays.
- **Release tarball:** Mochy checks GitHub for new versions and can update itself, as long as it can write to the folder it lives in (it can in `~/.local/bin`).
- **Built from source:** pull the new code and run the script again:

  ```bash
  git pull
  ./scripts/build-linux.sh --install
  ```

---

## Removing Mochy

If you installed a package, remove it with your package manager:

```bash
sudo apt remove mochy      # Debian, Ubuntu
sudo dnf remove mochy      # Fedora
sudo pacman -R mochy       # Arch
```

If you installed the tarball or built it yourself, delete the three files:

```bash
rm ~/.local/bin/mochy
rm ~/.local/share/applications/mochy.desktop
rm ~/.local/share/icons/hicolor/512x512/apps/mochy.png
```

Your library, playlists and settings stay in `~/.local/share/Mochy`. Delete that folder too if you want them gone.

---

## When something goes wrong

Start Mochy from a terminal with `mochy`. It prints a plain message there when something fails, which usually points straight at the cause.

### The window doesn't open, or it says "Couldn't find a graphics card to draw with"

The Vulkan driver is missing or broken. Install the package for your graphics card from the table above, then check with `vulkaninfo --summary`. On a laptop with two GPUs, the integrated one usually works best for Mochy.

In a virtual machine, Vulkan needs 3D acceleration to be turned on, and many VMs don't support it. Mochy may not start there.

### No sound

Mochy plays through ALSA, so on PipeWire or PulseAudio the ALSA bridge has to be installed:

| Distro | PipeWire | PulseAudio |
|---|---|---|
| Debian, Ubuntu | `pipewire-alsa` | `libasound2-plugins` |
| Fedora | `pipewire-alsa` | `alsa-plugins-pulseaudio` |
| Arch | `pipewire-alsa` | `pulseaudio-alsa` |
| openSUSE | `pipewire-alsa` | `alsa-plugins-pulse` |

Restart Mochy after installing it. You can test ALSA on its own with `speaker-test -c 2 -t wav`.

### Something looks wrong on Wayland

Mochy runs natively on Wayland. If the window misbehaves on your compositor, try it under X11 (through XWayland) to compare:

```bash
WAYLAND_DISPLAY= mochy
```

### "Add a music folder" or "Choose a picture" does nothing

No file picker is reachable. Install `xdg-desktop-portal` and a backend for your desktop (`xdg-desktop-portal-gtk`, `-kde` or `-gnome`), then log out and back in.

### Animated covers never move

Check that `ffmpeg -version` works in a terminal and that "Apple Music animated covers" is on in Settings → Now playing. Data saver keeps covers still. When a cover can't be found, the terminal prints a line explaining why.
