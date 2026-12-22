# Cutroom and Ambit

Two free plug-ins for [AudiForm 2](https://github.com/AudiFormer/AudiForm2), the open-source audio editor.

- **Cutroom** gives your music the sound of a 1960s record: tape, warm EQ, a vintage limiter and the final cut to vinyl, all on one console.
- **Ambit** makes a stereo mix sound wider and roomier without hurting how it sounds in mono.

![Cutroom](docs/cutroom.png)
![Ambit](docs/ambit.png)

## Install

1. Install [AudiForm 2](https://github.com/AudiFormer/AudiForm2).
2. Install [Rust](https://rustup.rs). The installer uses it to build the plug-ins.
3. Download this project and open its folder.
4. Run the installer:
   - **Windows:** right-click `install.ps1` and choose **Run with PowerShell**. If Windows blocks it, open PowerShell in the folder and run `powershell -ExecutionPolicy Bypass -File install.ps1`.
   - **Mac or Linux:** open a terminal in the folder and run `sh install.sh`.
5. In AudiForm 2, open the **Audio Plug-In Manager** and press **Reload Native Plug-ins**.

Cutroom appears under **Mastering** and Ambit under **Stereo**. Both come with ready-made presets: pick one from the presets row at the top of the plug-in window.

## Cutroom

A mastering console that works like a 1960s record-cutting room. Choose one of two sounds with the **Chain** knob:

- **West Coast '65:** bright, punchy and loud, with a smooth valve limiter.
- **London '65:** softer and more polished, with a fast cutting-room limiter.

Your audio runs through these sections, left to right on the console:

| Section | What it does |
|---|---|
| Tape | The warmth, low-end bump and slight wobble of a tape machine |
| Program EQ | Gentle bass and treble shaping |
| Chamber | Echo from a real-sounding reverb room |
| Limiter | Evens out the level and makes it louder |
| Space | Widens the stereo while keeping the bass centred |
| Cut | The final step to vinyl: tames harsh treble and keeps the bass in mono |
| Output | Final level and a mono switch |

Tape, Program EQ, Chamber, Limiter and Cut each have a green lamp. Click it to switch that section off.

## Ambit

A stereo widener. It adds a sense of space to the sides of the mix but leaves the centre and the bass alone.

- **Space** sets how much width it adds.
- **Distance** sets how far away the room sounds, from 0 to 30 feet.
- **Auto** adjusts the width for you, aiming for the **Target** shown on the meter.
- **Mono Guard** makes sure the mix sounds the same when played in mono.
- The **Phase** lamp warns you if the width could make the mix lose level in mono.

To use Ambit with Cutroom, load Cutroom's **Wide Hollywood for Ambit** preset, so the two don't both widen the mix.

## For developers

The plug-ins are written in Rust. Run the tests with `cargo test`. The code is in `cutroom-dsp` (the sound), `cutroom` and `ambit` (the plug-ins and their panels).

## Licence

Free to use, change and share, under your choice of the [MIT](LICENSE-MIT) or [Apache 2.0](LICENSE-APACHE) licence.
