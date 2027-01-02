# Plug-ins for AudiForm 2

Free effects and instruments for [AudiForm 2](https://github.com/AudiFormer/AudiForm2), the open-source audio editor.

- **[Cutroom](docs/plugins.md#cutroom)** gives your music the sound of a 1960s record: tape, warm EQ, a vintage limiter and the final cut to vinyl, all on one console.
- **[Ambit](docs/plugins.md#ambit)** makes a stereo mix sound wider and roomier without hurting how it sounds in mono.
- **[Descant](docs/plugins.md#descant)** adds harmony voices, in key, to whatever plays through it: piano chords, a lead line or a vocal.
- **[Vintage keyboards](docs/plugins.md#vintage-keyboards)** are five instruments to play: an organ, a mono synth, a piano, a string machine and a funk clav.

![Cutroom](docs/cutroom.png)
![Ambit](docs/ambit.png)
![Descant](docs/descant.png)
![Vintage Tonewheel Organ, one of the five keyboards](docs/keyboards.png)

## Install

1. Install [AudiForm 2](https://github.com/AudiFormer/AudiForm2).
2. Install [Rust](https://rustup.rs). The installers use it to build the plug-ins.
3. Download this project: press the green **Code** button at the top of this page, choose **Download ZIP**, and unzip it.
4. Run the installer for what you want. You can run both.

   | To get | Open this folder | Windows | Mac or Linux |
   |---|---|---|---|
   | Cutroom, Ambit and Descant | the main folder | `install.ps1` | `sh install.sh` |
   | The five keyboards | `keyboards` | `install-af2.ps1` | `sh install-af2.sh` |

   - **Windows:** right-click the file and choose **Run with PowerShell**. If Windows blocks it, open PowerShell in that folder and run `powershell -ExecutionPolicy Bypass -File install.ps1`, with the name of the file you need.
   - **Mac or Linux:** open a terminal in that folder and run the command.
5. In AudiForm 2, open the **Audio Plug-In Manager** and press **Reload Native Plug-ins**.

Where to find them in AudiForm 2:

- **Cutroom** is under **Mastering**, **Ambit** is under **Stereo**, and **Descant** is under **Pitch and Time**. Pick a ready-made preset from the row at the top of the plug-in window.
- **The keyboards** are in the instrument menu of a MIDI track. Pick a preset from the list at the top right of the instrument's panel.

## Learn the plug-ins

The **[plug-in guide](docs/plugins.md)** explains what each plug-in does, what its main controls are for, and how to play the keyboards.

## For developers

The plug-ins are written in Rust. The repository holds two separate Cargo workspaces:

| Folder | What's inside | Run the tests |
|---|---|---|
| Main folder | `cutroom-dsp` (the sound of Cutroom and Ambit), `descant-dsp` (the sound of Descant), and `cutroom`, `ambit` and `descant` (the plug-ins and their panels) | `cargo test` |
| `keyboards` | The five instruments, as AudiForm 2 and VST3 plug-ins | `cargo test -p keys-dsp` |

Run each command from the folder it belongs to. The [keyboards page](keyboards/README.md#for-developers) covers that workspace's layout and build.

## Licence

Free to use, change and share, under your choice of the [MIT](LICENSE-MIT) or [Apache 2.0](LICENSE-APACHE) licence.
