# torflix, in Blood

A terminal app to browse films and series and stream them from torrents while
they download. This is a port of the Rust torflix to
[Blood](https://github.com/anomalyco/blood). It shares nothing with the Rust
app: its own folders, its own ports, its own binary.

## Download

Get the archive for your system from the
[latest release](https://github.com/surajssc1232/torflix-blood/releases/latest):

| | |
|---|---|
| Linux, x86_64 | `torflix-blood-linux-x64.tar.gz` |
| macOS, Apple silicon | `torflix-blood-macos-arm64.tar.gz` |
| Windows, x86_64 | `torflix-blood-windows-x64.zip` |

Unpack it and run `torflix-blood`. The binaries aren't signed, so macOS may
refuse at first: `xattr -d com.apple.quarantine torflix-blood` allows it.

## What it needs

- `mpv` (best) or `vlc` to play things. Without one, torrents are downloaded
  instead of streamed.

Everything else is in the one binary, the torrent engine included.

To build: Blood v0.0.23, `clang` and Rust 1.89 or newer. `engine/` is a small
Rust library around [librqbit](https://github.com/ikatson/rqbit) that is linked
in. It also fetches web pages, because Blood's own TLS speaks 1.3 only and some
hosts (Cinemeta and OpenSubtitles among them) are still on 1.2.

Linux is what it's used on. It is written for macOS and Windows as well, but
hasn't been run there yet.

## Build and run

    sh engine/build.sh                    # once, and after changing engine/
    blood pkg fetch                       # once, for the Blood packages
    blood build --release -o torflix-blood
    ./torflix-blood
    ./torflix-blood 'magnet:?xt=...'      # play something straight away
    ./torflix-blood --stop                # stop downloads left in the background

On NixOS, `nix shell nixpkgs#clang` puts clang on the path.

`?` shows every key, `/` searches, `:` lists the commands.

Closing the terminal keeps unfinished downloads going in the background, and so
does answering `y` when quitting: a second `torflix-blood --daemon` takes them
over, and stops by itself once they are done.

The page shows the poster of the film under the cursor from 100 columns up: a real
picture in foot and other terminals with sixels, and in kitty and Ghostty; drawn
in coloured blocks elsewhere. `1` to `6` open
the tabs. The terminal's own background, see-through or not, stays.

Letterboxd ratings come from the film's own page, matched by its IMDb id.
The critics' and audience scores come from the Rotten Tomatoes page Wikidata lists for that id, or
the page with the same name and year.

## Where things live

| | |
|---|---|
| settings, favorites, addons | `~/.config/torflix-blood` |
| history, positions, engine session | `~/.local/share/torflix-blood` |
| ratings, playlists, posters | `~/.cache/torflix-blood` |
| downloads | `~/Downloads/torflix-blood` |
| streams, deleted when the player closes | `/tmp/tfblood-*` |

| engine | `127.0.0.1:3031`, peers on port 41030 (both move with `TORFLIX_BLOOD_RQBIT_URL`) |

On Windows these are under `%APPDATA%` and `%LOCALAPPDATA%`, on macOS under
`~/Library`.

## Environment

`TORFLIX_PLAYER`,
`TORFLIX_PROWLARR_URL` and `_APIKEY`, `TORFLIX_JACKETT_URL` and `_APIKEY`,
`TORFLIX_BLOOD_CONFIG_DIR`, `TORFLIX_BLOOD_DOWNLOAD_DIR`,
`TORFLIX_BLOOD_RQBIT_URL`.

## How the code is laid out

`main` wires it together, `app` holds the state, `keys` changes it, `ui` draws
it. `jobs` is the background work, `net` the fetching, `rqbit` the engine,
`player` a playback from start to end. The rest is parsing and small stores.

    blood test && blood check
