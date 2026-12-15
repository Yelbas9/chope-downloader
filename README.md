# Chope

A simple desktop and iOS app to download a video or its audio from a link: YouTube, Instagram,
X, TikTok, Twitch, Reddit, Facebook and the 1,000+ other sites supported by
[yt-dlp](https://github.com/yt-dlp/yt-dlp).

Windows, macOS, iPhone and iPad. The interface is in French for now
([README en français](README.fr.md)).

## Usage

1. Copy a link. When Chope opens, it pastes it automatically (or click **Coller**).
2. Click **Vidéo** (best quality, MP4) or **Audio (MP3)**.
3. The first time, choose where files are saved. Chope remembers it.

Options: ask for the resolution every time (4K, 1440p, 1080p…), "maximum quality" (original
codec) or "compatible everywhere" (H.264, hardware-accelerated conversion with NVIDIA or Apple
silicon when needed), and a download history.

## Build

Desktop (Rust, `eframe`/egui):

```bash
cargo test
cargo build --release              # Windows: target\release\chope.exe
./scripts/bundle-mac.sh            # macOS: target/release/Chope.app
./scripts/bundle-mac.sh --install  # and copy it to /Applications
```

iOS: see [ios/README.md](ios/README.md) (Python for iOS + yt-dlp embedded, JavaScriptCore for
YouTube challenges, AVFoundation instead of ffmpeg). Set your own Apple Developer Team ID in
`ios/project.yml` before building.

## Security notes

- Chope does not run in the background and has no telemetry.
- On desktop, the yt-dlp engine is downloaded and updated (at most once a day) from the official
  yt-dlp GitHub releases over HTTPS, into `%LOCALAPPDATA%\Chope\bin` or
  `~/Library/Application Support/Chope/bin`. ffmpeg is taken from your system if installed,
  otherwise downloaded from the yt-dlp FFmpeg builds (Windows) or ffmpeg.martin-riedl.de (macOS).
  Deno is downloaded from its GitHub releases if Node.js is not installed. Downloads are not
  checksum-verified yet: a pull request adding verification would be very welcome.
- On iOS, yt-dlp updates itself from the official GitHub releases the same way.
- Links are always passed to yt-dlp as plain `http(s)://` URLs, never through a shell.

## Legal

Download only content you have the right to download, for personal use. Respect copyright and
each site's terms of service.

## License

MIT. yt-dlp, ffmpeg, Deno and Python keep their own licenses.
