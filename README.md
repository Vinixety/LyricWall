# LyricWall

Synced lyrics as a live wallpaper on Windows 11, behind your desktop icons, following the Spotify desktop app.

## Use

1. Run `LyricWall.exe`. There is no installer. From then on it opens by itself when your PC starts.
2. Windows may say "Windows protected your PC", because the file is not signed with a paid certificate. Choose *More info*, then *Run anyway*, or build it yourself (below).
3. Play something in Spotify. Right-click the LyricWall icon near the clock for the menu.

To preview it without Spotify, run `LyricWall.exe --demo` from a terminal. The demo keeps playing around open windows, and changes made in it are not saved.

To update, just open the new `LyricWall.exe`. It closes the old one, keeps your settings and is the version that starts with Windows from then on.

| Menu | What it does |
| --- | --- |
| Everything | On by default. A new style every few lines, in a different order for every song |
| Big pop words, Floating words, Word tower, Playful letters, Typewriter and doodles, Word wall, Spiral | Stay with one style |
| Lyrics 0.1 s earlier / later | Fixes timing if the words feel off (Bluetooth headphones, for example) |
| Time this song by tapping... | Gives a song exact timing, see "Lyrics" |
| Show lyrics that have no timing | On by default, see "Lyrics" |
| Start with Windows | On from the first time you open LyricWall. Untick it and it stays off |
| Add my own lyrics... | Opens the folder for your own files, see "Lyrics" |

The background is a slow moving gradient made from the colours of the album cover. Playful letters and Typewriter sit on a light version of those colours. Black, white and grey covers get a dark background with one neon colour, always the same one for the same song.

## Lyrics

Lyrics come from [LRCLIB](https://lrclib.net), a free database that people fill in themselves. If the first search finds nothing, LyricWall tries again with a simpler title, in the other alphabet (Latin or Cyrillic), and by artist. The menu says what was found:

- **Timed word by word:** exact.
- **Timed line by line:** each line starts at the right time and the words inside it are estimated, typically within about 0.3 seconds.
- **Without times:** LRCLIB has the words but nobody has timed them. LyricWall spreads them over the song, so lines are often 5 to 15 seconds off. You can fix that by tapping (below), or untick "Show lyrics that have no timing" to see the title and artist instead.

**Time a song by tapping:** choose "Time this song by tapping..." while the song is on. Press Space to start it from the beginning, then press Space each time a new line starts. Backspace goes back one line, the right arrow skips a line that is not sung, Enter saves what you have so far and Esc stops without saving. The keys only work while that window is in front. Your timing is saved on your PC and used from then on.

To use your own lyrics, choose "Add my own lyrics..." and save a file named `Artist - Title.lrc` there. It is used the next time the song starts. A `.txt` file with only the words also works, with estimated timing.

## When it pauses

- **An app is maximised or full screen:** this pauses the lyrics on the monitor it is on. Other monitors keep going. Minimise, shrink or close the app and the lyrics fade back in at the right spot in the song. Ordinary windows never pause it.
- **The music stops:** after about 8 seconds.

While paused you see your normal wallpaper, which LyricWall never changes. Once every monitor is paused it stops drawing, releases the graphics card and hands its memory back to Windows. It also stops looking up lyrics.

The menu and the log both say which app is keeping it paused. While it runs, every other program gets the graphics card first.

## What it touches

- **Internet:** only `lrclib.net`, a free lyrics database. It sends the song title and artist, up to six searches for a song that is hard to find, and nothing else. See `src/net.rs`; that is all the network code.
- **Files:** `%LOCALAPPDATA%\LyricWall` holds `settings.txt`, `log.txt` and lyrics you added or timed yourself. While "Start with Windows" is ticked it also holds a copy of `LyricWall.exe`, which is the one Windows starts, so you can delete the download. The log lists the songs played and the apps that paused the wallpaper since the last start. It never leaves your PC.
- **Registry:** one `Run` entry, only while "Start with Windows" is ticked.
- No admin rights, no account, no updater, no tracking.

To remove it: untick "Start with Windows", quit, then delete the exe and that folder.

## Build it yourself

Install Rust from <https://rustup.rs> (accept the Visual Studio build tools it offers), then in this folder:

    cargo build --release

The result is `target\release\LyricWall.exe`. `cargo test` runs the tests.

Bundled fonts, all under the SIL Open Font License (texts in `assets`):

- LyricWall Sans, a modified Archivo Black
- LyricWall Serif, a modified Abril Fatface
- Pinyon Script, Latin letters only
- Noto Emoji, only the little pictures the app uses

The first two were re-saved without changing the letter shapes, see `tools/fix_fonts.py`. Letters these fonts lack, such as Cyrillic, come from the fonts in Windows.
