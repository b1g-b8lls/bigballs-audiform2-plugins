# AudiForm 2 plug-ins

John's native Rust plug-ins and extras for [AudiForm 2](https://github.com/AudiFormer/AudiForm2).

## cutroom-dsp

The DSP stages of **Cutroom** (working name), a cut-to-disc mastering chain voiced
after two mid-1960s studio systems, "West Coast '65" and "London '65". Four stages
run in a fixed order:

1. `tape`: tape replay (pre-emphasis, asymmetric saturation, head bump, HF roll-off, wow and flutter, hiss)
2. `eq`: passive program EQ with valve make-up
3. `limiter`: variable-mu limiter (West Coast) or cutting-room peak limiter (London)
4. `cut`: RIAA-path HF limiter, elliptical bass-to-mono filter, optional playback colour

`chain` wires them together with the two voicings and four presets. Nothing in
`tick` allocates, locks or blocks.

## cutroom

The AudiForm 2 plug-in: the chain wrapped with AudiForm 2's native plug-in SDK
(`af2-plugin`, pinned to a known AudiForm2 commit). 33 automatable parameters in
six sections (Chain, Tape, Program EQ, Limiter, Cut, Output, plus per-stage
bypass), reported latency for delay compensation, and six presets in
`cutroom/presets/` (the four starting presets and each chain's defaults). For now
AudiForm 2 draws its generic device panel from the parameters; a panel of its own
comes later.

Install (Windows: `install.ps1`; macOS and Linux: `install.sh`), then press
Reload Native Plug-ins in AudiForm 2's Audio Plug-In Manager. Cutroom shows under
Mastering. Load a preset from the presets row in its window.

After changing a preset in `cutroom-dsp/src/chain.rs`, rewrite the files with
`cargo run -p cutroom --example presets`.

```sh
cargo test
cargo run --release --example render                  # built-in test program
cargo run --release --example render -- song.wav out  # your own file
```

Design notes and sources: see the spec doc "Vintage mastering plugin: research and spec".

## Ambit

`ambit/` is a separate plug-in: a stereo field conditioner after the method
in US patent 5,412,731 (lapsed 1999). The difference signal is high-passed
at 300 Hz (18 dB/oct), delayed by Distance (a virtual boundary 0 to 30 ft
away), set in level by Space (or automatically, toward Target, with Rise and
Fall times), lifted 2 dB near 1.5 kHz for the left and
3 kHz for the right, then added to the left and taken from the right. A mono
gate with its own threshold, a phase warning lamp, a latching Protect alarm
and clip lamp with Reset, and an optional Mono Guard (same EQ on both
sides, so the mono sum is exact) round it out. Its panel is its own 1970s
rack unit. A four-channel WAV (front L/R, rear L/R) renders in the patents'
four-bus form; the host itself is stereo only. Pair it with Cutroom's
"Wide Hollywood for Ambit" preset, which leaves Cutroom's Space stage off.
Render a file through it with
`cargo run --release -p ambit --example ambit_render -- in.wav out.wav "Hollywood matrix"`.
