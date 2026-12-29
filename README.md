# Plain Album

![Plain Album](docs/screenshot.png)

Plain Album is a fast, local, non-destructive photo library and color-grading app for **Omarchy / Linux** and **Windows**. It indexes your photo folders in place—your original files are never modified, and there is no cloud service, telemetry, or account required.

## Install

### GitHub Releases (Prebuilt)

Download the latest release from GitHub Releases:

- **Linux (`x86_64`):** extract `plain-album-linux-x86_64.tar.gz` and run `./install.sh` (installs the binary, icon, and desktop launcher into `~/.local`). Requires `gtk3` and `webkit2gtk-4.1` (already installed on Omarchy).
- **Windows (`x86_64`):** run `PlainAlbum-windows-x86_64.exe` (or extract the zip). WebView2 is built into Windows 10/11. Unsigned builds may trigger a SmartScreen prompt (*More info → Run anyway*).

### Arch Linux / Omarchy (AUR)

An AUR recipe is provided in [packaging/aur/PKGBUILD](packaging/aur/PKGBUILD) with optional runtime packages (`ffmpeg`, `libheif`, `gst-plugins-good`, `gst-plugins-bad`, `gst-libav`) for video playback, video thumbnails, and native HEIC decoding.

## Core workflows

1. **Add folders & browse.** On first launch, click **Add a photo folder** (or open **Settings → Add folder**) to index one or more folders in place. Scroll through days, click the month/year header to jump in time, or drag the timeline rail on the right. Use **Ctrl + wheel** to resize thumbnails and **Ctrl + F** to search by date, month, filename, or album. **Places** filters to files with embedded GPS coordinates.
2. **Omarchy live theme.** On Omarchy, Plain Album reads `~/.local/state/omarchy/current/theme/colors.toml` and watches for live theme switches automatically (with contrast-safe button foregrounds). Click the theme button at the bottom of the sidebar to cycle **Omarchy → Light → Dark**. On Windows and other desktops, it toggles **Light ↔ Dark**.
3. **View, zoom & compare.** Double-click any photo or press **Enter** to open it, arrow keys to step, and the wheel to zoom. Drag to pan, **F** to favorite, **I** for Details (including catalog-only date corrections), and **F11** for full screen. **Ctrl + click** two stills (or click **Compare**) to inspect them side by side with linked or independent zoom. **Escape** steps back one level; the top-right **X** closes the viewer, or quits from the grid.
4. **Second display.** Click the monitor icon in the toolbar to open a synchronized preview window for a second monitor.
5. **Albums & selection mode.** Create albums from the sidebar **+**, drag thumbnails onto albums, or press **A** while viewing. Open an album and choose **Select for album** to review a year chronologically, resume where you left off, and toggle picks with **A**. Removing an album or membership never deletes or alters original files.
6. **Videos.** Hover over a video thumbnail for a silent preview, or open it for full playback. Pause or seek to any frame and click **Save frame** to export a JPEG to a folder outside your indexed library.
7. **Export.** Select photos or open an album and choose **Export**, then pick a destination folder outside your indexed folders:
   - **Original files** copies untouched files (including videos) with embedded metadata intact.
   - **With edits** renders edited stills at full resolution as JPEGs and copies everything else unchanged.
   - **Print-ready JPEGs** exports stills with saved edits, keeping unedited JPEGs ≤ 15 MB and re-encoding larger/edited/other formats to fit within 15 MB each (for photobooks & printing). Newly encoded JPEGs omit camera metadata.

## Color grading, film stocks & LUTs

Open a still photo and click **Edit** (or select a thumbnail and press **E**, or right-click → **Edit photo**):

- **Looks** previews 10 film stocks, 16 open-source film LUTs, and 8 everyday presets live on your photo, each with a **Strength** slider.
  - **Match a look from photos** reads the tone, contrast, and color mood of up to 16 sample photos from your computer, your library, or dragged in from your file manager.
  - **Save as preset** keeps any combination of color settings under **My looks** (leaving out crop and rotation). Renaming or deleting a preset never alters already-saved photo edits.
  - **Import .cube LUT…** (or dragging `.cube` / `.lut16` files onto **Looks**) stores a copy of the 3D LUT inside the catalog so it stays available even if the original LUT file moves. 1D LUTs are not supported.
  - Bundled **Film LUTs** come from Spectral Film LUT (MIT) and the RawTherapee Film Simulation Collection (CC BY-SA 4.0). Credits and licenses are in [luts/ATTRIBUTION.txt](luts/ATTRIBUTION.txt).
- **Grade** offers 3-way color balance wheels for shadows, midtones, and highlights (double-click a wheel to reset), per-zone luminance, warmth, tint, matte fade, and deterministic film grain.
- **Adjust** provides **Auto enhance**, exposure, contrast, highlights, shadows, warmth, tint, saturation, vibrance, sharpening, and **Black & white**. Click any slider's value to reset it.
- **Crop** supports corner/side dragging, moving, fixed aspect ratios, rotate, flip, and straighten.
- **Space** (or **Original**) toggles before/after, **Ctrl + Z** / **Ctrl + Y** undo/redo, and **Ctrl + S** (or **Save**) stores the non-destructive recipe in the catalog. **Revert to original** followed by **Save** clears it.

## Stack similar photos

In **All photos**, press **S** or click the layers icon (also under **More → Stack similar photos**). Stacking groups consecutive stills taken on the same day (up to 30 s apart, spanning at most 90 s) that share framing, brightness, and color patterns. Click a stack's number to expand it or right-click → **Compare similar photos** to review candidates side by side. Stacking is view-only and remembered across launches.

## Import from camera cards or folders

Keep Plain Album open and insert a removable card containing a `DCIM` folder, or click **Import** to pick any folder. Plain Album hashes each file with SHA-256 to skip duplicates already in your library, ignores RAW companions (listing RAW-only shots for attention), and copies new files into `<destination>/YYYY/MM/DD` without overwriting existing names. Each copy is verified before being recorded, and the source card is never modified.

## Your catalog and backups

- Original files stay untouched inside the folders you add. If a folder or removable drive is offline, cached previews remain viewable with a status badge, and exports pause until the original is available again. Run **Settings → Check originals** after reconnecting a folder or drive.
- The local SQLite catalog stores edits, saved presets, imported LUTs, favorites, albums, review cursors, corrected dates, and preferences:
  - **Omarchy / Linux:** `$XDG_DATA_HOME/plain-album` (typically `~/.local/share/plain-album`).
  - **Windows:** `%LOCALAPPDATA%\PlainAlbum` (if an existing legacy catalog is present, it continues to be used automatically).
  - Override either platform with the `PLAIN_ALBUM_DATA` environment variable (legacy `FAMILY_PHOTOS_DATA` is also supported).
- **Settings → Save catalog snapshot** writes a consistent copy under `<catalog>/Snapshots`. Back up snapshots separately from your original media.
- Cached thumbnails live in `<catalog>/Previews` and rebuild automatically as needed. Idle preview preparation can be toggled in **Settings**.

## Architecture

The UI runs locally in the platform's native webview (**WebKitGTK** on Linux, **WebView2** on Windows), with all HTML/CSS/JS/LUT assets embedded in a single binary. Rust handles SQLite, image/video decoding, color grading, file verification, and local custom-protocol streaming. OS-specific code is isolated under `src/platform/`.

### Build and test

#### Omarchy / Linux

Install system dependencies (`gtk3` and `webkit2gtk-4.1` are pre-installed on Omarchy; `libheif` and GStreamer plugins add native HEIC and extra video codec support):

```bash
sudo pacman -S --needed rust gtk3 webkit2gtk-4.1 ffmpeg libheif gst-plugins-good gst-plugins-bad gst-libav
```

Build and run tests with `./build.sh` (writes `dist/plain-album`), or run `./build.sh --install` to also install the binary to `~/.local/bin/plain-album`, icon, and desktop launcher entry. Pass `--skip-tests` to skip tests during quick iteration.

#### Windows

With Rust (MSVC), the Windows SDK, and WebView2 installed, run `.\build.ps1` from PowerShell (close any running copy first). It runs the release tests and writes `dist\PlainAlbum.exe`.

#### Troubleshooting flags

- `--index`: refreshes the catalog and writes `Index.txt` inside the catalog directory.
- `--warm`: reads the latest 80 still previews twice and writes `Warm.txt`.
- `--measure`: launches the app and records startup thumbnail checkpoints in `Startup.txt`.

## License

Plain Album is licensed under the [MIT License](LICENSE). Bundled open-source film LUTs carry their respective licenses (MIT and CC BY-SA 4.0) documented in [luts/ATTRIBUTION.txt](luts/ATTRIBUTION.txt).
