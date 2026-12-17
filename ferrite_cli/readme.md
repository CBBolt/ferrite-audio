# Ferrite CLI

Command-line version of Ferrite. It runs the same audio engine as the GUI and shares its presets: mix your microphone with audio from other apps, add effects, and send the result to Discord, OBS or a game as if it were a microphone.

## Requirements

- Windows 11
- [VB-Cable](https://vb-audio.com/Cable/)
- [Voicemeeter Banana](https://vb-audio.com/Voicemeeter/banana.htm) (only its audio devices are used; its app does not need to run)

Ferrite checks for both at startup. If they are installed but disabled, it offers to enable them, which needs admin access.

## Quick start: play a YouTube video through your mic

1. Run `engine start`. Pick your microphone, your headphones, and 1 aux channel.
2. Run `volume-mixer`. While the video is playing, set the browser's output device to **Voicemeeter In 1**.
3. Run `start 1` and pick the same **Voicemeeter In 1** device.
4. In Discord, OBS or your game, set the microphone to **CABLE Output**.
5. Run `route 1 monitor on` to hear the video yourself.

Run `meters` to check that sound is arriving, and `save youtube` to keep the setup. Next time, `load youtube` restores it.

## How audio flows

```
microphone ─────────────────────> slot 0 ─┬─> master  ─> CABLE Input ─> CABLE Output ─> other apps
app ─> Voicemeeter In 1 ─> slot 1 (aux) ──┴─> monitor ─> your headphones
```

**Master** is what other people hear. **Monitor** is what you hear. `route` decides where each slot goes; new channels go to master only.

## Commands

`<angle brackets>` are required and `[square brackets]` are optional. Slot 0 is the microphone; 1 to 6 are aux channels.

### Engine

| Command | What it does |
|---|---|
| `engine start` | Pick devices and start. Press Esc in a menu to cancel. |
| `engine stop` | Stop all audio. |
| `list` | Show every channel's name, state, device, volume, pan, effects and routing. |
| `meters [ms]` | Live level meters, updated every 25 to 1000 ms. Press Enter to leave. |
| `mic [device]` | Change the microphone. |
| `monitor [device]` | Change your headphones. |

Leave out `[device]` to choose from a menu. If you type a name, part of it is enough as long as only one device matches (`start 1 voicemeeter in 1`), and capitals don't matter.

### Channels

| Command | What it does |
|---|---|
| `start <slot> [device]` | Capture a device on an aux channel, or switch to another one. |
| `stop <slot>` | Stop the channel and release its device. |
| `name <slot> <name>` | Rename the channel. The name stays when you change devices. |
| `vol <slot> <0-2>` | Volume. 1 is unchanged. |
| `pan <slot> <-1 to 1>` | Pan. -1 is left, 0 is center, 1 is right. |
| `mute <slot> [on\|off]` | Silence the channel. |
| `enable <slot> [on\|off]` | Turn the channel on or off, keeping its device. |
| `route <slot> master\|monitor [on\|off]` | Choose where the channel is sent. |
| `master-vol <0-2>` | Overall volume that others hear. |
| `monitor-vol <0-2>` | Overall volume that you hear. |

Leave out `on` or `off` to toggle.

### Effects

| Command | What it does |
|---|---|
| `fx <slot> list` | Show the effects with their numbers and settings. |
| `fx <slot> add <effect> [settings]` | Add an effect. Settings you leave out use the default. |
| `fx <slot> set <number> [settings]` | Change a running effect. Without settings, shows the current ones. |
| `fx <slot> remove <number>` | Remove one effect. |
| `fx <slot> clear` | Remove all effects. |
| `fx help` | Show all effects, settings and limits. |

Give settings in order, by name, or both. `set` only changes what you mention:

```
ferrite-cli> fx 0 add delay 300 mix=0.5
Slot 0 + [0] delay time=300 feedback=0.4 mix=0.5
ferrite-cli> fx 0 set 0 feedback=0.2
Slot 0 [0] delay time=300 feedback=0.2 mix=0.5
```

Effects run in the order they are listed. For voice, add `gate` first and `limiter` last. Numbers shift down when you remove an effect, so check `fx <slot> list` first.

| Effect | Setting | Range | Default | Notes |
|---|---|---|---|---|
| `gain` | `gain` | 0 to 4 | 1 | Level, 1 is unchanged |
| `limiter` | `threshold` | 0.05 to 1 | 0.95 | Peak ceiling |
| `gate` | `threshold` | 0 to 0.5 | 0.02 | Level below which sound is silenced |
| `gate` | `release` | 5 to 2000 | 80 | Fade-out in ms |
| `lowpass` | `cutoff` | 0.01 to 1 | 0.5 | Lower is darker |
| `highpass` | `cutoff` | 0 to 0.99 | 0.5 | Higher is thinner |
| `delay` | `time` | 1 to 5000 | 250 | Ms between echoes |
| `delay` | `feedback` | 0 to 0.95 | 0.4 | How long echoes repeat |
| `delay` | `mix` | 0 to 1 | 0.3 | 0 is dry, 1 is only echo |
| `chorus` | `rate` | 0.05 to 10 | 1.2 | Speed in Hz |
| `chorus` | `depth` | 0.5 to 25 | 4 | Width in ms |
| `chorus` | `mix` | 0 to 1 | 0.35 | 0 is dry, 1 is only chorus |
| `varispeed` | `speed` | 0.8 to 1.25 | 1 | Below 1 is deeper |
| `ringmod` | `freq` | 5 to 2000 | 40 | Hz |
| `bitcrusher` | `bits` | 2 to 24 | 8 | Whole number, lower is rougher |
| `bitcrusher` | `downsample` | 1 to 32 | 2 | Whole number, higher is rougher |
| `tremolo` | `rate` | 0 to 30 | 4 | Speed in Hz |
| `tremolo` | `depth` | 0 to 1 | 0.7 | Strength |
| `distortion` | `drive` | 1 to 50 | 5 | Amount |

### Presets

| Command | What it does |
|---|---|
| `presets` | List saved presets. |
| `save <name>` | Save devices, names, volumes, routing and effects. An existing preset with that name is replaced. |
| `load <name>` | Restore a preset. Also starts the engine if it is not running. |
| `presets delete <name>` | Delete a preset, after asking you to confirm. |

Presets are JSON files in `%APPDATA%\FerriteStudio\FerriteStudio\config`. The GUI calls them configs and can open the same files.

### Other

| Command | What it does |
|---|---|
| `volume-mixer` | Open the Windows Volume Mixer. |
| `help` | Show the command list. |
| `exit` | Stop the engine and quit. |
| `exit disable` | Also hide the VB-Cable and Voicemeeter devices from Windows. Needs admin access. |

## Scripting

Commands can be piped in. Ferrite stops when the input ends, so a script that should keep audio running has to keep its input open.

```powershell
Get-Content commands.txt | .\ferrite_cli.exe
```

## Troubleshooting

| Problem | Check |
|---|---|
| Others can't hear you | Set the microphone in your chat app to CABLE Output. Then check with `list` that the slot is live and sent to master. |
| Music cuts out for others | Turn off noise suppression and echo cancellation in the chat app. |
| An aux meter stays empty | The app's output in the Volume Mixer must match the slot's device, and the app must be playing. |
| You can't hear an app | It now plays into a virtual cable. Run `route <slot> monitor on`. |
| An app is silent after you quit | Set its output back to Default in the Volume Mixer. |
| Echo or feedback | Use headphones, and don't capture the same device you use as monitor. |
