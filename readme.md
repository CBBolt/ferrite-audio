![Ferrite Logo](/ferrite_gui/assets/ferrite.svg)

## Ferrite Audio Engine

This is an audio engine using Rust and VoiceMeeter / VB Cable to route audio. This project is meant for Windows specifically.

_Note: Please install VoiceMeeter Banana and VB Cable before running. Instructions are within the CLI and GUI version, but the link can be found here: (https://vb-audio.com/Cable/)_

> VoiceMeeter / VB Cable are just installed for routing, the actual app that comes with VoiceMeeter is not needed.

> __Bluetooth devices are not supported at this time. Please use wired mics for best quality__

---

The foundation of this app uses VoiceMeeter and VB virtual audio cables to route & capture audio from apps or the whole computer. Windows does routing within the Volume Mixer and that is used to capture / send audio through different cables. This app leverages that by capturing audio and then routing it through VB Cable (VB CABLE Input / Output). 

> To use the mixer, set the microphone as VB CABLE Output

The additional aux channels (0 - 6) allow for capturing other audio apart from the main mic. A monitor output device (typically headphones) is used to listen to what the main output is.

This app also acts as a simple modulation board with effects that can be added & tuned for each channel (mic and aux channels)

## Releases

Included are both GUI / CLI projects that both run from the same audio engine. Instructions & commands are outlined within each project.