![Ferrite Logo](/ferrite_gui/assets/ferrite.svg)

# Ferrite

A live audio mixer and modulation board for Windows, written in Rust. Ferrite combines your microphone with audio from other apps, adds effects, and sends the result to Discord, OBS or a game as if it were a microphone.

For example, you can play a YouTube video through your mic, or add effects to your voice while you talk.

## Features

- One microphone channel and up to 6 aux channels that capture individual apps or the whole computer
- 12 effects you can stack on any channel and adjust live: gain, limiter, noise gate, low-pass, high-pass, delay, chorus, varispeed, ring modulator, bitcrusher, tremolo and distortion
- Volume, pan and mute for every channel
- Separate outputs for what others hear (Master) and what you hear (Monitor)
- Saved setups that work in both the GUI and the CLI
- Can hide the virtual audio devices from Windows when you are not using them

## Requirements

- Windows 11
- [VB-Cable](https://vb-audio.com/Cable/)
- [Voicemeeter Banana](https://vb-audio.com/Voicemeeter/banana.htm)

Both are used only for their virtual audio devices, so the Voicemeeter app does not need to be running. Ferrite checks for them at startup. If they are installed but disabled, it can enable them for you, which needs admin access.

## Download

Get the GUI or the CLI from the [releases page](https://github.com/CBBolt/rust-audio-mod/releases). Both use the same audio engine.

| Version | Best for | Instructions |
|---|---|---|
| **GUI** | Most people | Click **Start Here / Help** in the app |
| **CLI** | Power users and scripting | [CLI readme](ferrite_cli/readme.md) |

## Quick start

This example plays a browser tab through your mic, using the GUI. The [CLI readme](ferrite_cli/readme.md#quick-start-play-a-youtube-video-through-your-mic) has the same steps as commands.

1. Set **Aux Channels** to 1 and click **Launch Audio Engine**.
2. Start playing the video. In the Windows Volume Mixer, set the browser's output device to **Voicemeeter In 1**.
3. On the Aux 1 card, click **Choose device...** and pick **Voicemeeter In 1**.
4. In Discord, OBS or your game, set the microphone to **CABLE Output**.
5. Turn on **Monitor** on the Aux 1 card to hear the video yourself.

## How it works

```
microphone ─────────────────────> mic channel ─┬─> Master  ─> CABLE Input ─> CABLE Output ─> other apps
app ─> Voicemeeter In 1 ────────> aux channel ─┴─> Monitor ─> your headphones
```

Windows lets you choose an output device for each app. Ferrite uses that to capture an app: the app plays into a Voicemeeter device, and an aux channel picks it up from there. Each channel goes through its own effects, then to Master, Monitor or both. Master plays into VB-Cable, which other apps see as a microphone called CABLE Output.

## Building from source

Install [Rust](https://rustup.rs), then run from the project folder:

```
cargo run --release -p ferrite_gui
cargo run --release -p ferrite_cli
```

| Folder | Contents |
|---|---|
| `audio_core` | Audio engine, effects, presets and virtual device handling |
| `ferrite_gui` | Desktop app, built with egui |
| `ferrite_cli` | Command-line app |
