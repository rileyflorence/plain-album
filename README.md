# Family Photos

Open [FamilyPhotos.exe](dist/FamilyPhotos.exe) on this PC. The first Windows build opens at the newest date in the shared family catalog. The month and year are both bold. Click either to jump back in time.

## Five things to try

1. **Browse.** Scroll through the days or drag the date control on the right. Ctrl + wheel changes thumbnail size. Click the moon for dark mode. Use Ctrl + F to search by date, month, filename or album. Places filters to items with embedded GPS coordinates.
2. **Get closer.** Double-click a photo, use the arrow keys to move and roll the wheel to zoom toward a face. Drag to pan. F toggles a favorite, I opens Details and F11 switches full screen. The top-right X returns you from a photo, video or comparison to the grid. From the grid, X closes Family Photos. Escape goes back one step. The monitor icon opens a separate preview that follows the selection.
3. **Choose a book.** Create an album with the plus beside Albums. Open it, choose **Select for album**, then a year. Start with January or resume where you stopped. Move with the arrows and press A to toggle the current picture. Compare holds one photo still while you step through nearby options. You can zoom both together and pick either or both. Choose Done to return to regular browsing.
4. **Collect and export.** Drag thumbnails onto albums or press A to choose an album while viewing. Ctrl + click two stills to compare them. Removing an album or a membership leaves every original and other album intact. Open an album and choose Export. Pick a parent folder outside the indexed folders. Original files keeps the bytes and embedded metadata. JPEGs for Mixbook takes stills only. It preserves unedited JPEGs up to 15 MB and re-encodes edited or larger files and other image formats at up to 15 MB each. Re-encoded files omit camera metadata. Upload the resulting folder in Mixbook and lay out the book there.
5. **Watch.** Hover over a video for a silent preview. Open for playback. Pause or seek to the frame you want and use **Save frame** for a JPEG at the player's video resolution. Choose an output folder outside the cataloged folders. This creates an independent file.

## Touch up a photo

Open a photo and click **Edit** at the bottom. You can also select a thumbnail and press **E**, or right-click and choose **Edit photo**. Editing requires an available original still photo.

- **Looks** previews 10 film stocks, 16 open-source film LUTs and 8 everyday looks on your photo. Click one, then set its **Strength**. **Match a look from photos** reads the color, contrast and fade of up to 16 sample photos from your PC or library and applies the blend to your photo. You can also drag sample photos from File Explorer into its window. **Save as preset** keeps any combination of color settings under **My looks**. Presets leave out crop and rotation. Renaming or deleting one never changes photos you already saved.
- **Import .cube LUT…** under **My looks** adds your own 3D `.cube` or `.lut16` files. You can also drop them on the **Looks** tab. Each becomes a saved look with its own **Strength**. The catalog keeps a copy, so the file can move or go afterward. 1D LUTs are not supported. The bundled **Film LUTs** come from Spectral Film LUT (MIT) and the RawTherapee Film Simulation Collection (CC BY-SA 4.0). Credits and licenses are in [luts/ATTRIBUTION.txt](luts/ATTRIBUTION.txt).
- **Grade** has separate color wheels for shadows, midtones and highlights. Drag toward a color, then set the zone's luminance. Double-click a wheel to reset its color. **Film finish** adds warmth, tint, matte fade and grain.
- **Adjust** offers **Auto enhance** and manual exposure, contrast, highlights, shadows, warmth, tint, saturation, vibrance and sharpening. Try **Black & white** for a monochrome version. Click a slider's number to reset just that setting.
- **Crop** lets you drag the corners or sides, move the frame, or choose a fixed aspect ratio. You can also rotate, flip and straighten. Straightening trims the edges to avoid empty corners. Switch to another tab to see the final crop.
- **Original** or Space toggles the before and after view. Use Ctrl + Z and Ctrl + Y to undo and redo while editing. **Save** or Ctrl + S records your adjustments in the catalog. **Revert to original** followed by **Save** removes them later. X or Escape checks for unsaved changes.
- A saved edit follows the photo into every album, the grid and the preview monitor. Other shots in the stack are unchanged. The source file stays untouched. Include the catalog in your backups so you keep the edits.

Use the export arrow beside **Edit**, or export an album. **With edits** appears when any chosen photo has edits. It renders those photos as JPEGs from the full-resolution originals and copies the rest unchanged. **Original files** always copies untouched files. **JPEGs for Mixbook** includes saved edits and limits each still to 15 MB. Newly encoded JPEGs omit embedded camera metadata.

## Stack similar photos

In **All photos**, press **S** or click the layers icon beside the second-display button. You can also choose **More → Stack similar photos**. Stacking starts off and remembers your preference. The first check runs locally in the background, starting with shots on screen. The line under the button shows progress. Hover for a percentage.

- Click the **number** on a stack to reveal every frame. Click a fraction such as **2/4** to fold it back up. Press **S** again to show every photo across the timeline.
- Right-click a stack and choose **Compare similar photos**. The left photo stays put while the arrow keys move through candidates on the right. In the viewer, the arrows visit individual frames.
- **Select for album** always shows every shot. With stacking on, click a numbered badge to compare. Albums, favorites, search results and the list of originals needing attention stay ungrouped.

Family Photos looks for consecutive stills taken on the same day, up to 30 seconds apart, then checks framing, color and brightness patterns. A stack spans at most 90 seconds. Matches are estimates. The first photo in the current sort order is the cover. Each photo keeps its own file, heart and album memberships. The catalog caches a small color sample per candidate for faster repeat visits.

## Bringing home a camera card

Keep Family Photos open and insert a removable card with a DCIM folder. If the card is already connected, or Windows presents it as a fixed disk, click **Import** and select the folder. Automatic detection can be turned off in Settings. The app does not register itself for Windows AutoPlay or start at login.

All new photos and videos start selected. Import compares file contents and may take time on a full card. It ignores RAW companions and lists RAW-only shots for attention. **Import all** copies into `I:\FamilyPhotos\YYYY\MM\DD` based on capture time. It keeps the original name and adds a number if another file already has that name. Each copy is staged and checked with SHA-256 before being recorded. The card is left intact. Review any errors and reopen Import to retry.

**Keep your card until you have verified another backup.** Local copy verification covers the copy to the external SSD. Family Photos has no connection to Google Photos, cannot verify cloud coverage and cannot display phone photos that exist only in the cloud.

## Your originals and catalog

- Existing sources are `I:\FamilyPhotos` and `I:\CaptureOne\PhotoLibrary\Originals`. The initial index found 26,431 photos and 189 videos. It reads files in place. The separate RAW archive and Capture One edits stay where they are. This build has no command to delete original media.
- The app checks the identity of the external drive. An offline drive, missing file, changed file or failed decode gets a warning on affected thumbnails. Cached previews can still appear when the original is unavailable. For a warning, open Details, check the path and reconnect the original drive or restore the file in its original location. Run **Settings → Check originals**. An export stops if an original is unavailable.
- **Settings → Add folder** indexes another local folder in place. Correcting a date in Details only updates the catalog. Windows codecs determine support for HEIC and individual video formats. An unsupported video can still be exported as its original file.
- `D:\Codex\PhotoApp\Library\Library.sqlite` contains photo adjustments, saved looks, imported LUTs, favorites, album membership, review progress, paths, corrected dates and preferences. **Settings → Save catalog snapshot** makes a consistent database copy under `Library\Snapshots`. Copy snapshots to independent storage along with a separate backup of the original media. A snapshot contains no photographs or videos.
- The cache at `Library\Previews` is rebuilt as needed. Idle preparation can be disabled in Settings. It pauses during foreground media requests or a transfer and has a 5 GB preparation budget. The app trims the cache toward 6 GB at startup. Closing the app stops preparation.

## First build and remaining work

- Card detection currently requires the app to be open. Reconnecting moved folders, guided recovery, a second verified backup and checking Google Photos coverage remain open.
- Phone photos stored only in Google Photos still need a local copy. Direct cloud transfers and a Google Takeout reconciliation tool remain open.
- The grid supports dragging to albums. In the viewer, use **A**. Dragging from the preview is still pending.
- Future work includes a map, captions, automatic tags, face grouping, a library-wide exact duplicate report, red-eye correction, copying adjustments between photos and video trimming. Keep Capture One available for its edited versions you might want to retain.

The interface runs locally in Windows WebView2. Rust handles SQLite, file transfers, metadata, Windows image decoding and serving media to the two windows. All interface assets are embedded in the executable. There is no external server or account.

### Build and test

With Rust for Windows MSVC, the Windows SDK and WebView2 installed, use `.\build.ps1` from PowerShell. Close any running copy first. The script runs isolated release tests and writes `dist\FamilyPhotos.exe`. To use a completely separate test catalog, set `FAMILY_PHOTOS_DATA` to a fresh folder for that process. This disables the two default photo sources. Choose a disposable source under Settings.

For troubleshooting, `--index` refreshes the catalog and writes `Index.txt`, `--warm` reads the latest 80 still previews twice and writes `Warm.txt`, and `--measure` opens the app and records local startup timings in `Startup.txt`. These files live alongside the catalog. Start timing begins inside the executable. Thumbnail checkpoints are reported after image load and two animation callbacks.

The first scan of 26,620 files on this PC took 202 seconds. The catalog query and in-memory result took about 76 ms. Generating 80 recent thumbnails serially took 18.2 seconds and reading them again from cache took 75 ms. These timings measure backend work separately from rendering. First visits to uncached dates take longer.

On the first launch of the packaged app with the recent thumbnails already cached, the window reported its first thumbnail at 1.27 seconds and ten at 1.59 seconds. That run exceeded the one-second startup goal. Sustained scrolling speed and individual camera codecs still need testing.
