# Family photo library for Windows

**Product outline · December 2026 · Approved design**

The app should make it easy to spend ten minutes looking at photos for fun, bring home a card full of pictures without a sorting chore, and find the right hundred photographs for a book. It will run on the family's existing PC, with one shared library, no separate profiles and no subscription.

[Explore the combined design](Design/Together.html) · [Compare the three original directions](Design/Options.html) · [Album selection](Design/Previews/G-Book-light.png) · [Comparing similar shots](Design/Previews/E-Compare-dark.png) · [Warnings on thumbnails](Design/Previews/F-Status-dark.png)

These are static design studies. The sample family, dates, locations, counts and file states are fictional. The [first Windows build](README.md) uses the combined design. This outline includes future work as well as features available today.

## What opening the app should feel like

Open directly to **Recent photos**, with the newest captures first. Keep portraits upright, show the full width of a landscape and mix videos into the same continuous timeline. A photo from 2017 imported today belongs in 2017. The import summary links straight to it.

| Direction | How it feels | Tradeoff |
| --- | --- | --- |
| [A · Library](Design/Previews/A-Library-light.png) | Quiet day headings, small album covers and a collapsible sidebar. Drag straight into an album. | The open sidebar uses some photo space. |
| [B · Panorama](Design/Previews/B-Panorama-dark.png) | A nearly edge-to-edge wall of photos with a slim year scale. | Album names are one action away when the sidebar is closed. |
| [C · Journal](Design/Previews/C-Journal-light.png) | Warm background, larger photos, dates and locations in the margin. | Getting through 5,000 shots takes more scrolling. |

**Approved direction** Open with A’s album sidebar and day-by-day grid. Use C’s warm paper tones, with warm charcoal in dark mode. Set all labels and headings in Segoe UI. Set both the month and year in bold, keeping the year in the warm accent color. Borrow B’s date navigation on demand. The year scale appears at the right edge when the pointer approaches or the control receives keyboard focus. Folding away the sidebar makes the photos larger and keeps the same moment in view.

- Drag the scrollbar to see the current month and year. Click the date heading to jump to any month or year. Offer a size slider and Ctrl + wheel.
- Use a small magnifying glass and Ctrl + F. Search begins with dates and albums. Leave room for the photos until richer search proves useful.
- A heart is the only favorite control. A small, optional **On this day** link opens earlier years. Memories never take over the opening screen.
- Offer light and dark themes. Try a subtle 120–180 ms transition from a thumbnail to the viewer and a shorter fade for controls. Interrupt instantly on new input and honor reduced motion.
- Double-click or press Enter to enlarge. Use arrow keys to move, wheel to zoom toward the pointer, drag to pan and Escape to return to the exact scroll position. Let the controls fade. Full screen is optional.
- Either 1920 × 1080 display can hold the large preview while the other shows the grid. A single monitor still supports the whole workflow.

## Proposed first usable version

### 1. Browse the existing collection

Index `I:\FamilyPhotos` and `I:\CaptureOne\PhotoLibrary\Originals` in place. The first catalog scan found 26,431 photographs and 189 videos before duplicate checks. This snapshot covers only those paths. Plan for 70,000 or more items as other sources join.

Skip Capture One caches, adjustments, database files, GoPro preview files and temporary downloads. Leave the separate RAW archive alone. Keep Capture One available until any important edited versions have been identified and exported. The original JPEG may lack those adjustments.

Use capture metadata, including orientation, before folder names or copy dates. Keep an uncertain timestamp visible in Details, with a correction that only changes the catalog. Support JPEG, HEIC and the family's MP4 and MOV videos. Test actual camera and phone codecs. Show unsupported items explicitly so a decode problem never looks like a missing file.

### 2. Import with one decision

1. After initial Windows setup, inserting a recognized card should open the import view. Also provide an Import button if automatic launch is unavailable.
2. Preselect new photos and videos. Show the count, total size and previously imported count. Skip RAW companions when JPEGs are available. Call out RAW-only shots separately for review. No album or naming prompts.
3. **Import All** copies to the external SSD, with a proposed date path of `I:\FamilyPhotos\YYYY\MM\DD`. Keep the original filename whenever possible. If two files share a name but have different contents, retain both without overwriting either.
4. Check free space and the identity of the destination drive. Stage each copy, compare its contents with the source, then commit and record it. A failed copy stays pending. Retrying or reinserting the card must not create another copy of a verified file.
5. Show a short summary of imported, skipped and failed files. Leave the card intact. Report local copy verification and backup coverage separately.

Use content comparison to confirm identical files. Filename and size can narrow the list. If a previous copy is missing, offer recovery from the card. Similar photos stay separate even if the app suggests viewing them together.

### 3. Choose the year's photographs

Keep one photo in any number of virtual albums. Taking it out of a collection leaves the original, favorites and all other albums alone. Add by dragging from the grid or preview, choosing **Add to album**, or setting an active album for a longer session.

For a yearbook, select a year and start in January. Press A to toggle the current picture in the active album. A checkmark means selected for this album. A heart means a family favorite. Show the album name and a count, without a target. Save progress as selections change. Opening the app normally still starts at recent photos. Resuming the album returns to the last picture reviewed.

Select two frames for side-by-side comparison, with optional linked zoom for faces. Allow either or both to be added. **Stack similar photos** is available in All photos with **S** or the layers button. Stacking is optional and starts off. Click the count to reveal all frames, or right-click to compare. Yearbook selection keeps all frames visible and uses the number to open comparison.

### 4. Take an album to Mixbook

The first dependable handoff is **Export album** to a new folder. Export original-quality photos or the chosen edited versions from full-resolution sources. Preserve dates and resolve name collisions in the output folder. List unavailable originals and any videos that need a still frame. Never silently substitute cached previews or mark an incomplete export as complete.

A Mixbook preset could generate sRGB JPEG copies within the service’s [15 MB per-photo limit](https://help.mixbook.com/hc/en-us/articles/61128747521305-What-is-the-recommended-file-format-quality-specs-for-my-photos). Retain pixel dimensions when possible. This controls upload quality without promising a change in printing results. [Mixbook accepts a folder selection on Windows](https://help.mixbook.com/hc/en-us/articles/61128800081049-How-do-I-upload-photos-from-my-Windows-computer). Test dragging directly from the app onto [a page in Mixbook](https://help.mixbook.com/hc/en-us/articles/61248786159641-How-do-I-add-a-photo-to-my-page) as a convenience. Page design stays manual in Mixbook.

## Originals and backups

Keep a warning **on every affected thumbnail**, including in albums, comparison and the enlarged viewer. Show a short label plus an icon. Small tiles can use the icon with an accessible label and a tooltip. A drive-wide message can supplement these labels.

| State | Meaning and next action |
| --- | --- |
| Checking | Show that availability is pending until the app can check. |
| Drive offline | The expected volume is unavailable. Keep the preview and offer to reconnect. Avoid thousands of missing-file alerts. |
| File missing | The correct drive is online and the file is absent. Show its last location and offer to locate or restore it. |
| Unreadable | The file exists but access or decoding failed. Show the reason and offer a retry. |
| Original available | The original is accessible. This says nothing about its cloud backup. |

Keep the original paths, album memberships, favorites, edits and import history in a catalog on D:. Store disposable thumbnails and previews separately on D: with a size limit. Provide restorable catalog snapshots on a separate drive and a way to reconnect folders after a PC change. Prioritize a second verified copy of the originals on another physical device. Include the catalog in backups. Avoid automatic deletion, including during duplicate review.

### A backup check worth doing now

Google [ended Google Photos backup through Drive for desktop on August 10, 2026](https://support.google.com/drive/answer/13470231?hl=en). The family's upload method and actual coverage are unverified. Old uploads in Google Photos do not establish that new camera imports are still arriving.

- Pick a recent camera JPEG and a video, ideally from after August 10. Compare each local item against the same capture in the shared Google Photos account. Check its Info panel for the filename, backup status, size and upload source where shown. A successful spot check confirms only those items.
- Check which folders, if any, are listed in Google Photos under **Add → Back up folders**. [Google’s computer backup instructions](https://support.google.com/photos/answer/6193313?co=GENIE.Platform%3DDesktop&hl=en) describe browser backup, which requires the tab or Photos web app to stay open. Evaluate the two original locations and the new import destination separately.
- For a broader check, compare a [Google Takeout export](https://support.google.com/photos/answer/3024190?hl=en) to the local catalog. Report confirmed matches, uncertain matches and items seen on only one side. Never infer loss from an unmatched filename or assume a cloud copy from a folder preference.

## Getting both phones into the same timeline

Phone pictures are essential to the annual book. The first local version will be incomplete for that purpose until phone coverage is established. Test a single month with both phones and a camera before attempting a full historical import.

**Past photos.** Support Takeout archives in batches. Check space first, read embedded and accompanying dates, keep a record of the source and avoid importing exact copies already on the SSD. Report ambiguous matches. Existing albums and edited versions deserve a pilot before any migration. [Google's Photos APIs](https://developers.google.com/photos/support/updates) limit background library access to app-created items. The picker lets people choose existing media, so the app cannot promise an automatic account-wide audit through those APIs.

**Future photos.** Explore a paired Android companion on both phones. Transfer camera photos and videos over home Wi-Fi when the PC and drive are available. Queue interrupted transfers, verify received originals, and leave phone copies alone. Check for duplicate upload paths before adding a local phone folder to any cloud backup. Keep Google Photos for family sharing.

## Additions after the core workflow works

| Feature | Intended experience |
| --- | --- |
| Video | Include duration, silent hover and autoplay on open in the initial viewer. Follow with frame extraction at source resolution and simple trimming to a new copy. |
| Touch-ups | Available through **Edit** or **E**. Crop, straighten, rotate, flip, auto enhance, exposure, contrast, highlights, shadows, warmth, saturation, vibrance, sharpening and black and white. Undo, redo, original comparison and revert are included. Edits stay in the catalog and **With edits** or Mixbook export renders adjusted copies. |
| Further adjustments | Red-eye correction and copying adjustments across photos remain open. |
| Details | Let someone fix a date or add a caption or location later. Require no manual tags or descriptions. |
| Discovery | Prioritize local visual tagging and natural language search, then a map for photos with coordinates. Face grouping is an optional lower priority. No network lookup of personal locations by default. |
| Cleanup | Offer occasional duplicate reports with proof of exact matches. Keep every original. Review similar moments independently. |

Omit slideshows, camera and lens filters, ratings, flags, color labels, professional shoot management, object removal, a dedicated book review screen, automatic page layouts and separate user accounts.

## Implementation proposal and acceptance checks

The first build uses Rust and SQLite with a local WebView2 interface. Keep only visible rows and nearby images in memory, prioritize the selected frame, and prefetch its neighbors. Run indexing, video previews, integrity checks and later recognition in bounded background queues. Stop obsolete work when the user scrolls away.

The following are targets to measure on the family PC. The [build notes](README.md) include initial results for indexing and reading thumbnails.

| Test | Proposed pass condition |
| --- | --- |
| Open the warm library | Recent cached rows appear within one second, even with the external SSD unplugged. |
| Scroll and jump across years | Aim for 60 frames per second on a 60 Hz screen. The viewport stays anchored when new thumbnails arrive or the sidebar opens. |
| Move between cached photos | Aim for a visible response within 50 ms for 95% of steps. Measure uncached full-resolution loads separately. |
| Import during browsing | Continue scrolling and viewing while importing a mixed card. Test a repeated card, two different photos with one name, a full drive and a disconnected drive. Verify every successful file against the card. |
| Trust the library | Simulate a disconnected volume, a missing file, an unreadable copy and a drive letter change using test copies. Warnings stay visible through export and clear on recovery. |
| Finish a family book | Review a 5,000-item sample year, resume midyear, compare frames, place one photo in two albums and export around 100 choices. Reopen the export and check counts, dates and original resolution. |
| Recover after a PC change | Restore the catalog from a snapshot, reconnect originals and rebuild thumbnails. Preserve album memberships, edits and favorites. |

## Decisions still open

1. Are there Capture One edits or existing Google Photos albums worth bringing along?
2. For ongoing Android transfers, should a phone send its camera roll only, or also include screenshots, downloads and saved messages?
3. Which backup method is active today, and where should the second verified copy live?

## Working on the design yourself

Open [the combined preview](Design/Together.html) in a modern browser and choose a view and theme. **Full size** opens a PNG. **Editable SVG** gives you a self-contained 1920 × 1080 drawing. Save a copy before experimenting. In a vector editor, ungroup the controls or change the text, icons and spacing. The photographic tiles use clipped instances of embedded image sheets. The separate PNG previews stay unchanged when an SVG is edited. The combined design uses Segoe UI throughout. The [original options](Design/Options.html) remain available for comparison.

The original [fictional photo sheets and built-in ImageGen prompts](Design/Assets/Prompts.md) are available for your own sketches.

