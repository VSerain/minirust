<p align="center"><img src="site/logo.svg" alt="minirust logo" width="128"></p>

# minirust

*[Français](README.md) · English*

Free and **unofficial** firmware for the **Snowsky Echo Mini** music player, written in
Rust, together with the hardware SDK it is built on.

The player is built around a Rockchip RKnano chip (two Cortex-M3 cores) and two CS43131
DACs. This project is neither affiliated with nor endorsed by FiiO/Snowsky. "Snowsky" and
"Echo Mini" are trademarks of their owners, mentioned only to say which device this
firmware is for.

The emulator used to work all of this out lives in a separate repository:
**minirust-emu**.

> **Status**: the firmware runs on a real 512 MB player (UI, sound, keys, SD card, USB).
> The 8 GB model has not been tried yet. Read "Trying it on a real player" before flashing
> anything: a mistake can require a MaskRom recovery.

Code comments and the documents in `docs/` are written in French.

## Layout

| Folder | Contents |
|---|---|
| `sdk/` | the hardware SDK: one module per component (screen, keys, DAC, storage, USB, Bluetooth…). The only place that touches registers |
| `firmware/` | the firmware; see `firmware/README.md` |
| `firmware/core1/` | our program for the second core: MP3 (Helix) and FLAC decoding, equalizer |
| `firmware/decoders/` | decoders written in Rust (FLAC), with no hardware dependency |
| `diag/` | a minimal diagnostic firmware; see `diag/README.md` |
| `tools/` | fonts, packing, loading over USB, flashing |
| `docs/HARDWARE_API.md` | the hardware reference, for writing your own firmware |
| `docs/ROADMAP_FIRMWARE.md` | what is done, what is left, and intended differences from stock |
| `docs/MOTEURS.md` | audio on the two cores: design and measurements |

The `crates/…` paths and test tools (`tools/parcours.py`, `tools/perfdiff.py`,
`tools/hwdiff.py`…) mentioned in `docs/` are in **minirust-emu**.

## Requirements

- Rust with the `thumbv7m-none-eabi` target: `rustup target add thumbv7m-none-eabi`
- `arm-none-eabi-binutils` (`objcopy`, `size`) and Python 3

The official update is no longer needed to build: keep it only to put the stock firmware
back (`HIFIEC40.IMG` for the 8 GB model, `MINIV400.IMG` for the 512 MB one, from Snowsky).

## Building

```sh
./firmware/build.sh
```

This produces `firmware/HIFIRUST.IMG` (8 GB) and `firmware/MINIRUST.IMG` (512 MB), plus a
diagnostic build in `firmware/etapes/` (serial console over USB, debug mode).

The firmware has the features of the stock one: file browser, media library (artists,
albums, genres, `.m3u` playlists, shuffle), playback screen with cover art and lyrics,
equalizers including a custom one, filter, gain, balance, clock, Bluetooth, USB storage,
playback resume. Its interface is drawn by the code, in a plain style until it is
redesigned. MP3, FLAC and WAV are decoded by our second-core program;
other formats are not played.

A few differences are intended: one media library for internal memory and SD card, titles
rather than file names, `.m3u` playlists in the library. The full list is in
`docs/ROADMAP_FIRMWARE.md`.

> **Faithful to stock up to the `parite-origine` tag.** Until then, the firmware recreates
> the stock one as closely as possible; from there on, it deliberately goes its own way.
> For a player that behaves like Snowsky's, build that tag: `git checkout parite-origine`.

### Nothing comes from the stock firmware

The `.IMG` files you build contain only this repository: our code, our drawings, our texts
in French and English, and free fonts (`firmware/fonts/`, OFL license). They can be shared: ready-made images
are published in the [Releases](https://github.com/VSerain/minirust/releases), prepared by
`tools/release.sh`. The precautions below apply to them too.
The `parite-origine` tag, however, still builds from your copy of the official firmware,
and its images must not be redistributed.

## Trying it on a real player

- Use a spare player, not your everyday one.
- Go **only** through MaskRom mode, with `sudo tools/flash_maskrom.sh IMAGE.IMG`. Never
  drop a modified image into the player's storage: the built-in updater can loop forever.
- To go back to stock, run the same script with the stock image for the same model.
- With the diagnostic build flashed, `tools/usb_load.py` loads a new build into RAM over
  the cable, without flashing: switching the player off brings back the flashed one.

## License

The code in this repository is licensed under **MIT OR Apache-2.0**, at your option
(`LICENSE-MIT`, `LICENSE-APACHE`).

Exception: `firmware/core1/helix/` is RealNetworks' Helix MP3 decoder, under its own
licenses (RPSL, RCSL; see the files in that folder). The fonts are under the OFL. What a
built image contains, and the notices that come with it: `NOTICE.md`.
