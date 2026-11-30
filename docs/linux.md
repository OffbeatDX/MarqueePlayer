# Linux

## Building

On Ubuntu 24.04 (other distributions have the same libraries under their own names):

    sudo apt install build-essential cmake pkg-config clang libclang-dev \
        libpipewire-0.3-dev libspa-0.2-dev libasound2-dev \
        libfontconfig1-dev libfreetype-dev libxkbcommon-dev libwayland-dev \
        libx11-dev libxcursor-dev libxrandr-dev libxi-dev libgl1-mesa-dev libegl1-mesa-dev
    rustup toolchain install 1.99.1      # the same toolchain as Windows
    cargo build -p marquee-player --release      # target/release/MarqueePlayer

`clang` and `libclang-dev` are for the PipeWire bindings, `cmake` for libopus. Tests:
`cargo test --workspace --release` with ffmpeg 8 or newer on PATH (an older one skips the MP4
gapless check, and says so).

`packaging/linux/` holds the desktop file, the AppStream metainfo, the icons (`make-icons.sh`
renders them), `FIRST-TEST.md` (the checklist for a first run on a real desktop) and
`headless-session.sh` (a private session to run the app without a desktop: see
[Tested in WSL](#tested-in-wsl-and-what-was-not)).

## Running, and what it needs

glibc (the build system's version or newer), libstdc++, libfontconfig, libfreetype,
libpipewire-0.3 (0.3.50 or newer) and libasound; Wayland (libwayland-client, libxkbcommon) or
X11; libEGL and libGL from the GPU driver (Mesa's llvmpipe without one); a D-Bus session bus for
the media controls, the tray and "Show in file manager". A package should bundle none of the
graphics, sound or D-Bus libraries (libpipewire must be the system's).

## What is different on Linux

- **Sound: PipeWire.** The desktop's mixer shows the stream with its own volume. **System
  default** follows the default device without a gap; a chosen device that goes away plays on
  the default until it is back. Settings and the technical details name the device really
  playing.
- **Bit-perfect playback** stands for Windows' exclusive mode: it asks PipeWire to run at the
  track's rate (other programs are resampled instead). The output line says whether it did.
- **Without PipeWire** the app plays through ALSA's `default` device (no device list);
  `MP_AUDIO=alsa` forces it.
- **The window** draws its own title bar on every desktop (KDE included). Drag the top strip to
  move (snapping and tiling work), double-click to maximize, right-click for the window menu
  (Wayland). The position comes back only on X11.
- **The tray** is a StatusNotifierItem: KDE, GNOME with an AppIndicator extension, and most
  panels show it. Click plays or pauses, the middle button skips (KDE), the wheel sets the
  volume. Without a tray, closing the window quits.
- **Media controls** through MPRIS (Plasma's applet, GNOME, `playerctl`, media keys).
- **Files**: XDG directories (see [Files](architecture.md#files)). The folder watcher uses
  inotify; when `fs.inotify.max_user_watches` is too low, the pill says so once with the command
  that raises it. Tag editing keeps permissions, owner and extended attributes, not the creation
  time, and refuses symbolic links.
- **Drops** from a file manager work on X11 (they play), not on Wayland.
- **Fonts**: the desktop's UI font unless `theme.toml`'s `font_family` names one. The Chinese,
  Japanese and Korean interfaces, and CJK titles, need a CJK font: `fonts-noto-cjk` (Debian,
  Ubuntu), `google-noto-sans-cjk-fonts` (Fedora), `noto-fonts-cjk` (Arch), `noto-sans-cjk-fonts`
  (openSUSE). The AppImage carries Noto Sans CJK as a fallback.
- **Not on Linux**: snap layouts, "Default apps" (the desktop file declares the formats), "Start
  with Windows" (use the desktop's Autostart).

## Tested in WSL, and what was not

Built and tested in WSL2 (Ubuntu 24.04) without WSLg, in a private session
(`packaging/linux/headless-session.sh`): its own D-Bus, PipeWire 1.0.5 and WirePlumber with two
null sinks, headless Weston (Wayland) and Xvfb (X11), Mesa's llvmpipe and lavapipe. Installed
besides the build packages and rustup 1.99.1:

    ffmpeg dbus dbus-user-session pipewire pipewire-bin wireplumber pipewire-alsa weston xvfb
    xauth libgl1-mesa-dri libegl1 libgles2 libvulkan1 mesa-vulkan-drivers libxkbcommon-x11-0
    libx11-xcb1 fontconfig fonts-dejavu-core fonts-noto-cjk python3 strace wayland-utils x11-utils
    # for the decorations, with --no-install-recommends:
    kwin-wayland kwin-x11 kwin-style-breeze

There the whole tree builds, lints and tests, and the quick benches run on Wayland and X11.
Also checked: KWin's client-side decorations (at protocol level), the tray through a stand-in
panel, the default device following `wpctl set-default` (`MP_BENCH=output-default`), the
interface size at compositor scales of 1.25 and 1.5, and X11's clipboard.

Known: under `kwin_x11` the window's position comes back as 0, 0.

Not verifiable there (see `packaging/linux/FIRST-TEST.md`): real sound hardware and Bluetooth,
a real panel's tray and wheel direction, the Plasma media applet, KWin on a screen, touch and
touchpad pinches, file manager drops, file associations, HiDPI and several monitors, a real
GPU, and the clipboard on Wayland.
