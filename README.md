# LyricWall

Synced lyrics as a live wallpaper on Windows 11, behind your desktop icons, following the Spotify desktop app.

## Use

1. Run `LyricWall.exe`. There is no installer. From then on it opens by itself when your PC starts, and updates itself.
2. Windows may say "Windows protected your PC", because the file is not signed with a paid certificate. Choose *More info*, then *Run anyway*, or build it yourself (below).
3. Play something in Spotify. Right-click the LyricWall icon near the clock for the menu.

**Study mode:** press `Ctrl+Alt+S` for a calm desk with your album cover, a turning record and the lyrics written on the wall. Press it again to go back. It is also in the menu.

To preview LyricWall without Spotify, run `LyricWall.exe --demo` from a terminal. The demo keeps playing around open windows, and changes made in it are not saved.

| Menu | What it does |
| --- | --- |
| Study mode | The desk, on all monitors |
| Look | "Everything" changes the look every few lines, in a different order for every song. Or stay with one: Big pop words, Floating words, Word tower, Playful letters, Typewriter and doodles, Word wall, Spiral, Book page, Marked paragraph, Loud cards, Stacked lines, Neon sentences, Constellations |
| Timing: Lyrics 0.1 s earlier / later | Fixes timing if everything feels off (Bluetooth headphones, for example) |
| Timing: Time this song by tapping... | Gives a song times by hand, see "Lyrics" |
| Timing: Learn this song's timing again | Forgets what was learned about this song and listens again |
| Timing: Show lyrics that have no timing | On by default, see "Lyrics" |
| Follow Spotify's sound | On by default. Hears the beat and the singer, see "What it hears" |
| Share learned word times (public) | On by default. Others get the times that were learned on your PC, see "Sharing" |
| Start with Windows | On from the first time you open LyricWall. Untick it and it stays off |
| Update by itself | On by default, see "Updates" |
| Add my own lyrics... | Opens the folder for your own files, see "Lyrics" |

**Colours** come from the album cover, and are adjusted until they go together: hues are moved to a harmony and clashing pairs such as neon green on maroon are replaced. Some looks sit on a light version of the colours. Black, white and grey covers get a dark background with one neon colour, always the same one for the same song.

**While nobody sings** you see the title and artist, then sound bars, a ring, waves or a flight through space that move to the music. Each instrumental shows one of them, and the next one another.

## Lyrics

Lyrics come from [LRCLIB](https://lrclib.net), a free database that people fill in themselves. If the first search finds nothing, LyricWall tries again with a simpler title, in the other alphabet (Latin or Cyrillic), and by artist. If LRCLIB does not have a time for every word, [Unison](https://unison.betterlyrics.org) is asked once as well. It has exact word times for many well-known songs, and those are right from the first play. The title card and the menu then say who submitted the lyrics.

Most lyrics only say when each *line* begins. LyricWall works out the words itself:

- **The first time you play a song** it listens along. Words wait when the singer pauses and catch up when the singer is ahead. It has to guess a moment ahead, so some words are still early or late.
- **During the last seconds of the song** it works out when every single word was sung and remembers it. From the second time on, words come when they are sung. This needs the song to be played through once, with the wallpaper visible.
- **Spotify's clock is not always exact.** For songs whose word times are known, LyricWall listens to the first 30 words or so to see how far off it is, and moves the lyrics by that much.
- If the lyrics do not fit what was sung, nothing is remembered.
- The words wait, but the movement on the screen never stops for them.
- Lyrics without any times are spread over the song at first, so lines can be many seconds off, and are right from the second time on.

Measured on 20 songs in English, French, German and Spanish that the recognition was not trained on:

| Shown within 0.2 s of being sung | All words | Words after a pause inside a line |
| --- | --- | --- |
| Without listening (version 1.3.1) | 49 % | 10 % |
| First time | 55 % | 22 % |
| From the second time on | 90 % | 81 % |

In one of the 20 songs the singer was too hard to hear, so nothing was remembered.

It can read lyrics in Latin, Cyrillic and Greek letters aloud. For other scripts, such as Japanese, the words inside a line are estimated.

**Time a song by tapping:** choose "Time this song by tapping..." while the song is on. Press Space to start it from the beginning, then press Space each time a new line starts. Backspace goes back one line, the right arrow skips a line that is not sung, Enter saves what you have so far and Esc stops without saving. The keys only work while that window is in front.

To use your own lyrics, choose "Add my own lyrics..." and save a file named `Artist - Title.lrc` there. It is used the next time the song starts. A `.txt` file with only the words also works.

## Sharing

When LyricWall has learned a song, it gives the word times to LRCLIB, the database that the lyrics came from. Whoever plays that song afterwards has exact times from the first play, in LyricWall and in other programs that use LRCLIB.

- **What is sent:** the title, artist, album and length of the song as they already stand in LRCLIB, and the lyrics with a time for every word. Nothing about you, no account and never any sound. As with every website, LRCLIB's server sees your internet address.
- **It is public** and cannot be taken back from LyricWall.
- **Nothing gets lost:** every line stays exactly as it was written, at its old place in the song. Only the words inside get times.
- **Only good times are sent:** the lyrics have to come from LRCLIB, must not have word times yet, and have to fit the recording and the singing well. In a test with 20 songs, 13 were good enough. A song is sent once.
- LRCLIB asks for a small sum first, so that nobody floods it. Your PC works on it in the background for up to a few minutes, after everything else and never while a game or another maximised app is open.
- Your own lyrics, lyrics timed by tapping and lyrics from Unison are never sent.

Untick "Share learned word times (public)" and nothing is sent.

## What it hears

Windows 11 can hand one program's own sound to another. LyricWall asks for Spotify's, and only while the wallpaper is visible and music plays.

- It never uses your microphone and cannot hear other apps.
- The sound is looked at while it passes by. It is never saved and never sent anywhere.
- What is remembered about a song is a small text file with its words and their times. These times can be shared, see "Sharing".

Untick "Follow Spotify's sound" and it does not listen at all.

## When it pauses

The wallpaper freezes: the last picture stays on your desktop and stands still. The music is never touched. LyricWall only follows the song, so the lyrics go on at the right spot afterwards.

- **An app is maximised or full screen:** the wallpaper moves on for 3 seconds and then freezes, so a quick look at an app stops nothing. Minimise, shrink or close the app and it moves again within a second. This counts for the monitor the app is on; other monitors keep going. Ordinary windows never freeze it.
- **The music stops:** it comes to rest within 3 seconds and moves again when you press play.

Your normal wallpaper, which LyricWall never changes, comes back a few seconds after you close Spotify, or when you quit LyricWall.

Once every monitor is frozen LyricWall stops drawing and listening, releases the graphics card and hands its memory back to Windows. Only the plain picture is left. It also stops looking up lyrics.

The menu and the log both say which app is keeping it paused. While it runs, every other program gets the graphics card first.

## Updates

Once a day LyricWall looks at the `update` folder of [its page on GitHub](https://github.com/Vinixety/LyricWall). If there is a newer version it downloads it, checks that it arrived undamaged, and changes over while you cannot see the wallpaper: an app fills the screen, the PC is locked, or Spotify is closed. Your settings stay. If the new version does not start, the old one comes back. "Check for updates" in the menu does it at once, and "Update by itself" turns it off.

## What it touches

- **Internet:** all of the network code is in `src/net.rs`. It talks to three places:
  - `lrclib.net`: up to six searches per song with the title and artist, and the learned word times, see "Sharing";
  - `unison.betterlyrics.org`: at most one question per song with the title, artist and length;
  - `raw.githubusercontent.com`: once a day, for updates. This sends nothing about you or your music.
- **Files:** `%LOCALAPPDATA%\LyricWall` holds `settings.txt`, `log.txt` and `log-before.txt`, lyrics you added or timed yourself (`lyrics`), the learned times (`times`, one small file per song), and a copy of `LyricWall.exe`, which is the one that updates itself and starts with Windows, so you can delete the download. The log lists the songs played and the apps that paused the wallpaper since the last start, and what went wrong, if anything did; `log-before.txt` is the one from the start before. None of these files leaves your PC, apart from learned word times if you share them.
- **Registry:** one `Run` entry, only while "Start with Windows" is ticked.
- No admin rights, no account, no tracking.

To remove it: untick "Start with Windows", quit, then delete the exe and that folder.

## Build it yourself

Install Rust from <https://rustup.rs> (accept the Visual Studio build tools it offers), then in this folder:

    cargo build --release

The result is `target\release\LyricWall.exe`. `cargo test` runs the tests.

## Thanks

- **Recognising singing:** `assets/ears.bin` is based on the "Baseline" model of [LyricsAlignment-Multilingual](https://github.com/jhuang448/LyricsAlignment-Multilingual) by Jiawen Huang and Emmanouil Benetos (MIT licence, text in `assets`). It was trained further on 59 and tested on 20 songs of [JamendoLyrics](https://github.com/f90/jamendolyrics). None of that music is part of LyricWall, but several of the songs have non-commercial licences, so please do not use `ears.bin` commercially.
- **English pronunciation:** learned from the [CMU Pronouncing Dictionary](https://github.com/cmusphinx/cmudict) (licence in `assets`).
- **Fonts,** all under the SIL Open Font License (texts in `assets`): LyricWall Sans, a modified Archivo Black. LyricWall Serif, a modified Abril Fatface. LyricWall Book, made from Source Serif 4. Pinyon Script, Latin letters only. Noto Emoji, only the little pictures the app uses. How they were changed is in `tools`. Letters these fonts lack, such as Cyrillic, come from the fonts in Windows.
