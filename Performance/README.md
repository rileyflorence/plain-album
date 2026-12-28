# Family Photos for Windows · Benchmark notes

[Shareable image](Family-Photos-Benchmarks.png) · [Anonymized measurements](Measurements.csv)

**The median viewer preview took 53 ms from cache and 312 ms on first generation.** Caching cut that time by 83%. Reading a full-resolution original and drawing a 1:1 crop took 342 ms for the 18 MP group and 1.02 seconds for the 40 MP group.

## Library and startup

The release build of Family Photos 0.1.0 ran on Windows 10 Home, with an Intel Core i5-8400, 16 GB of memory and a GeForce GTX 1080. The external SSD held 26,431 photos and 189 videos totaling 388.3 GB. SQLite and the preview cache lived on a separate volume.

| Measurement | Time or memory | Sample |
| --- | ---: | --- |
| First cached thumbnail after restarting | 1.817 s | One launch |
| First ten cached thumbnails after restarting | 1.827 s | Same launch |
| Read and assemble all 26,620 catalog records | 68.64 ms | Median of 15 reads |
| Check an already indexed library for changes | 127.22 ms | One rescan |
| Initial index of both source folders | 3 min 22 s | Original setup run |
| Private committed memory for the desktop app and its WebView2 processes | 358.8 MiB | Median of five samples |

The startup clock starts inside the application. The UI reports the first and tenth thumbnail loads after two animation callbacks. This measured a restart with recent thumbnails already prepared. A fresh installation or an operating system reboot may produce different results. The one-second startup goal remains open.

The catalog read runs in Rust and ends before the UI receives its data. The rescan checks file information for changes. Full-file integrity verification would require reading the original bytes. Memory covers seven processes while the app was open and able to prepare previews in the background. Physical RAM usage can differ from the private memory figures.

## Rendering a photo

| Request | Sample | Median | 95th percentile |
| --- | ---: | ---: | ---: |
| Thumbnail from cache | 48 | 6.55 ms | 7.50 ms |
| Thumbnail generated from original | 48 | 94.55 ms | 234.70 ms |
| Viewer preview from cache | 48 | 52.85 ms | 67.30 ms |
| Viewer preview generated from original | 48 | 311.50 ms | 519.80 ms |
| Full resolution, 18 MP | 30 | 341.55 ms | 422.10 ms |
| Full resolution, 40 MP | 18 | 1,018.05 ms | 1,117.20 ms |

The benchmark picked one JPEG from the midpoint of each of 48 equal groups ordered by capture date. The sample included 30 images at 17.9 MP and 18 at 39.8 MP. File sizes ranged from 4.0 to 24.3 MB. Each row reports a median and the nearest-rank 95th percentile. The latter gives an indication of slower requests in this sample.

The benchmark used the production Rust media handlers, a private copy of the catalog, an empty test preview cache and a hidden WebView2 window. For each request it timed loading, decoding and drawing to an offscreen canvas. The test read a pixel to complete the draw. The numbers exclude physical display refresh, interaction delays, UI transitions and scroll frame rate. Desktop graphics acceleration and the real viewer's neighboring-photo prefetch can make interactive performance differ.

The first pass requested full originals and drew a 1920 × 1080 crop at native resolution. The next two passes generated and saved 520 px thumbnails and 2,000 px viewer previews, measured along the long edge. The final two passes read those previews back from the test cache. Each pass processed one image at a time. The operating system's file cache stayed active, so a first generation could still benefit from a previous disk read. The regular app stayed open throughout.

## Repeating the test

The packaged app accepts `--measure` to record the two startup checkpoints in `Startup.txt` beside its catalog. With the project toolchain installed, run `cargo run --locked --release --example photo_bench` from the project folder for a separate catalog and rendering run. That benchmark writes results to `.dev/photo-bench.json`. The CSV and image here preserve the original measurements. The CSV includes cumulative time through decoding within each image timing. Sample numbers correspond across image passes and reveal no file paths or names.
