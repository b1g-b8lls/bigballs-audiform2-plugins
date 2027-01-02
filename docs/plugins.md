# Plug-in guide

What each plug-in does and how to use it. To install them, see the [main page](../README.md#install).

- [Cutroom](#cutroom): the sound of a 1960s record
- [Ambit](#ambit): a wider stereo mix
- [Descant](#descant): harmony for chords and melodies
- [Vintage keyboards](#vintage-keyboards): five instruments to play

## Cutroom

![Cutroom](cutroom.png)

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

![Ambit](ambit.png)

A stereo widener. It adds a sense of space to the sides of the mix but leaves the centre and the bass alone.

- **Space** sets how much width it adds.
- **Distance** sets how far away the room sounds, from 0 to 30 feet.
- **Auto** adjusts the width for you, aiming for the **Target** shown on the meter.
- **Mono Guard** makes sure the mix sounds the same when played in mono.
- The **Phase** lamp warns you if the width could make the mix lose level in mono.

To use Ambit with Cutroom, load Cutroom's **Wide Hollywood for Ambit** preset, so the two don't both widen the mix.

## Descant

![Descant](descant.png)

Adds up to four harmony voices to whatever plays through it. It works out the notes in a chord and moves each one by its own amount, so the harmony stays in your key: C-E-G with a third above becomes E-G-B. Use it on pianos and other keyboards, guitars, lead lines and vocals. It is not meant for drums or whole mixes.

1. Put Descant on the track and press play.
2. Set the key on the round dial and the scale on the ivory tablets beside it. After a few seconds of music a jewel lights beside the key Descant hears; click the paper slip under the dial to use it. This works best in Studio.
3. Pick a preset, or pull out an organ stop (**I** to **IV**) to switch on a voice, and roll the drum beside it to an interval, such as *3rd up* or *Octave down*.

| Control | What it does |
|---|---|
| Left pedal: All notes / Melody only | Harmonise every note of a chord, or just the highest one |
| Harmony from | Drag the brass slide above the keys. Notes below it get no harmony, which keeps a pianist's left hand clear |
| Level, Pan, Detune, Delay | The place of each voice in the mix. A little detune and delay makes it sound like another player |
| Body | Keeps the instrument's own tone in the harmony, so high voices don't turn thin |
| Tone, Drift | Darker or brighter voices, and how much they wander in pitch, like singers |
| Original, Harmony, Output | The levels of what you played, the added voices, and both together |
| Middle pedal: Studio / Live | Studio is clearest and lags by about 90 ms, which AudiForm 2 makes up for on playback. Live halves the lag for playing through it, but low chords are less clear |

- The right pedal bypasses Descant, so you can compare with the original.
- **Fixed maj** and **Fixed min** ignore the key and move every note by the same interval.
- The paper roll records what happens, just above the keys it belongs to: amber holes for the notes Descant hears, and each voice's colour for the notes it adds.
- Presets leave your key as it is. **Close harmony quartet** and **Locked hands** put voices under the melody; **Barroom double** adds no new notes, only the detuned strings of an old upright.

## Vintage keyboards

![Vintage Tonewheel Organ, one of the five keyboards](keyboards.png)

Five instruments with the sound of classic stage and studio keyboards. Everything you hear is calculated live. Four of the six pianos are rebuilt from measurements of real ones, with their short hammer noises kept as recordings.

| Instrument | What it is |
|---|---|
| Vintage Tonewheel Organ | A drawbar organ with percussion, vibrato and a rotary speaker |
| Vintage Ladder Mono | A fat three-oscillator synth that plays one note at a time |
| Vintage Grand | Six pianos, from a concert grand to a tack upright, with a choice of microphones |
| Vintage String Machine | Strings and brass with a lush ensemble effect |
| Vintage Funk Clav | Funky struck strings with wah and phaser |

### Playing the keyboards

- Drag a knob up or down. Hold Shift for fine steps, and double-click to reset.
- The preset name at the top right opens the list; the arrows step through it.
- The panel scales when you resize the window.
- **Organ:** the mod wheel or the sustain pedal switches the rotary speaker between slow and fast. An expression pedal (CC 11) drives the preamp harder.
- **Ladder Mono:** the mod wheel brings in vibrato or filter movement from oscillator 3 and noise. The pitch wheel bends two semitones. Low cut, Bass, Tone and Width shape the finished sound like a mixing desk, and do nothing until you turn them. The presets Wide octave bass, Snappy pulse bass and Deep stacked bass use them: play short notes around and below middle C, as they sound up to two octaves lower.
- **Grand:** the concert grand, recital grand, home upright and tack upright are rebuilt from real pianos; the studio and felt uprights are modelled. Mic type, Mic position and Distance place simulated microphones around any of them. "As recorded" with Distance at zero leaves the piano untouched.
- **Funk Clav:** set Wah to Mod wheel to play the wah by hand.

To use the keyboards as VST3 plug-ins in other music software, see the [keyboards page](../keyboards/README.md#install-as-vst3).
