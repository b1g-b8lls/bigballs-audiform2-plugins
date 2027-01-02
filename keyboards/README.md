# Vintage keyboards

Five instruments for [AudiForm 2](https://github.com/AudiFormer/AudiForm2) and for any music software that loads VST3 plug-ins. Everything you hear is calculated live. Four of the six pianos are rebuilt from measurements of real ones, with their short hammer noises kept as recordings.

The [plug-in guide](../docs/plugins.md#vintage-keyboards) describes each instrument and how to play it.

## Install in AudiForm 2

Follow the [install steps on the main page](../README.md#install), using the installer in this folder. The keyboards then appear in the instrument menu of a MIDI track.

Click the instrument's name on the track to open its panel, and arm the track to play it live or with the mouse. Your settings are saved with the session.

## Install as VST3

1. Build the plug-ins: see [For developers](#for-developers).
2. Copy the five `.vst3` items from `target/bundled` into your VST3 folder:
   - **Windows:** `C:\Program Files\Common Files\VST3`
   - **Linux:** `~/.vst3`
   - **Mac:** `~/Library/Audio/Plug-Ins/VST3`
3. Rescan plug-ins in your music software.

The VST3 and AudiForm 2 versions sound the same but are separate plug-ins. A session made with one does not switch to the other.

So far they have been tested on Linux, with only limited checks of the Windows versions and none on a Mac.

## For developers

Install [Rust](https://rustup.rs). On Linux, the VST3 versions also need the development packages for OpenGL, X11, ALSA and JACK. Run these in this folder:

| To | Run |
|---|---|
| Build and install the AudiForm 2 versions | `sh install-af2.sh`, or `install-af2.ps1` on Windows |
| Build the VST3 and CLAP versions into `target/bundled` | `cargo xtask bundle -p tonewheel-organ -p ladder-mono -p grand-piano -p string-machine -p funk-clav --release` |
| Play one without any music software | `cargo run --release -p standalone -- organ` (or `mono`, `grand`, `strings`, `clav`) |
| Test the sound engines | `cargo test -p keys-dsp` |

How the code is laid out:

- `keys-dsp`: the five sound engines. They know nothing about plugins. The `demo` example renders audio clips of them.
- `keys-plugin`: wraps any engine as a plugin and draws its panel.
- `plugins/*`: one small crate per instrument, with its panel layout and permanent IDs.
- `keys-af2` and `native/*`: the same for AudiForm 2, using its `af2-plugin` kit.
- `face`: the panel layout and painting that both versions compile.
- `vendor/nice-plug`: the [nice-plug](https://crates.io/crates/nice-plug) 0.4.2 framework (ISC licence) with one crash fix for Linux, marked `PATCHED`.

## Credits

The real pianos were measured from the [Versilian Community Sample Library](https://github.com/sgossner/VCSL), which is in the public domain (CC0).

## Licence

Your choice of [MIT](LICENSE-MIT) or [Apache 2.0](LICENSE-APACHE). The panel fonts are Barlow Semi Condensed (OFL) and Yellowtail (Apache 2.0); their licences are in `keys-plugin/assets`.
