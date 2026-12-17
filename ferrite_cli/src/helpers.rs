use crate::colors::*;
use crate::fx::EFFECTS;

fn section(title: &str) {
    println!("\n{ORANGE}{BOLD}{title}{RESET}");
}

fn row(command: &str, about: &str) {
    println!("  {BOLD}{command:<38}{RESET} {about}");
}

pub fn print_help() {
    section("Engine");
    row("engine start | stop", "Pick devices and start, or stop all audio");
    row("list", "Show channels, devices and routing");
    row("meters [ms]", "Live level meters (Enter to leave)");
    row("mic [device]", "Change the microphone (slot 0)");
    row("monitor [device]", "Change your headphones");

    section("Channels");
    println!("  {DIM}Slot 0 is the mic, 1-6 are aux channels. Leave out on|off to toggle.{RESET}");
    row("start <slot> [device]", "Capture a device on an aux channel");
    row("stop <slot>", "Stop a channel and release its device");
    row("name <slot> <name>", "Rename a channel");
    row("vol <slot> <0-2>", "Volume, 1 = unchanged");
    row("pan <slot> <-1 to 1>", "Left / right, 0 = center");
    row("mute <slot> [on|off]", "Silence a channel");
    row("enable <slot> [on|off]", "Turn a channel on or off");
    row("route <slot> master|monitor [on|off]", "Master = others hear it, monitor = you do");
    row("master-vol <0-2>, monitor-vol <0-2>", "Overall volumes");

    section("Effects and presets");
    row("fx <slot> list", "Show a channel's effects");
    row("fx help", "All effect commands, settings and limits");
    row("presets", "List saved presets");
    row("save <name>, load <name>", "Store or restore the whole setup");
    row("presets delete <name>", "Delete a preset");

    section("Other");
    row("volume-mixer", "Open the Windows Volume Mixer");
    row("help", "Show this menu");
    row("exit [disable]", "Quit, optionally hiding the virtual devices");

    println!("\n  {YELLOW}In Discord, OBS, etc. set the microphone to CABLE Output so others hear Ferrite.{RESET}\n");
}

pub fn print_effects_help() {
    section("Effect commands");
    row("fx <slot> list", "Show effects with their number and settings");
    row("fx <slot> add <effect> [settings]", "Add an effect to the end of the chain");
    row("fx <slot> set <number> [settings]", "Change an effect while it runs");
    row("fx <slot> remove <number>", "Remove one effect");
    row("fx <slot> clear", "Remove all effects");
    println!("\n  Give settings in order or by name:");
    println!("    {DIM}fx 1 add delay 300 0.4 0.3{RESET}");
    println!("    {DIM}fx 1 set 0 mix=0.5{RESET}");

    section("Effects");
    println!("  {DIM}{:<12} {:<11} {:<14} {:<9}{RESET}", "effect", "setting", "range", "default");
    for fx in &EFFECTS {
        for (i, p) in fx.params.iter().enumerate() {
            let name = if i == 0 { fx.name } else { "" };
            let range = format!("{} to {}", p.min, p.max);
            println!("  {BOLD}{name:<12}{RESET} {:<11} {range:<14} {:<9} {DIM}{}{RESET}", p.name, p.default, p.about);
        }
    }
    println!();
}
