use crate::colors::*;

pub fn print_help() {
    println!("\n{ORANGE}{BOLD}=== Ferrite CLI Commands ==={RESET}");
    println!("  {BOLD}help{RESET}                                    Show this menu");
    println!("  {BOLD}engine <start|stop>{RESET}                     Start / Stop audio engine");
    println!("  {BOLD}engine help{RESET}                             Show engine help menu");
    println!("  {BOLD}fx help{RESET}                                 Show effects help menu");
    println!("  {BOLD}presets help{RESET}                            Show presets help menu");
    println!("  {BOLD}volume-mixer{RESET}                            Open the Windows Volume Mixer to route app audio");
    println!("  {BOLD}exit / quit{RESET}                             Stop engine and exit");
    println!("  {BOLD}exit / quit <disable>{RESET}                   Stop engine, exit, and disable voicemeeter and VB Cable devices\n");
}

pub fn print_engine_help() {
    println!("{DIM}  --- Engine ---{RESET}");
    println!("  {BOLD}help{RESET}                                    Show this menu");
    println!("  {BOLD}list{RESET}                                    Show channel slots and routing");
    println!("  {BOLD}meters{RESET}                                  Show live update of sample peak meters across slots");
    println!("  {BOLD}mic <device>{RESET}                            Switch/start Main Mic (Slot 0)");
    println!("  {BOLD}monitor <device>{RESET}                        Switch monitor output device");
    println!("  {BOLD}start <slot> <device>{RESET}                   Start/swap an auxiliary channel");
    println!("  {BOLD}stop <slot> <true/false>{RESET}                Stop a channel slot");
    println!("  {BOLD}name <slot> <name>{RESET}                      Set channel name");
    println!("  {BOLD}vol <slot> <0.0-2.0>{RESET}                    Set channel volume");
    println!("  {BOLD}pan <slot> <-1.0-1.0>{RESET}                   Set channel pan");
    println!("  {BOLD}mute <slot> <true/false>{RESET}                Mute or unmute channel");
    println!("  {BOLD}enable <slot> <true/false>{RESET}              Enable or disable channel processing");
    println!("  {BOLD}route <slot> <master|monitor> <bool>{RESET}    Toggle master or monitor send");
    println!("  {BOLD}master-vol <0.0-2.0>{RESET}                    Set master output volume");
    println!("  {BOLD}monitor-vol <0.0-2.0>{RESET}                   Set monitor output volume");
    println!("  {BOLD}fx help{RESET}                                 Show effects help menu");
    println!("  {BOLD}presets help{RESET}                            Show presets help menu");
    println!("  {BOLD}exit / quit{RESET}                             Stop engine and exit\n");
}

pub fn print_effects_help() {
    println!("{DIM}  --- Effects ---{RESET}");
    println!("  {BOLD}fx help{RESET}                                    Show this menu");
    println!("  {BOLD}fx <slot> list{RESET}                             List active effects in slot");
    println!("  {BOLD}fx <slot> clear{RESET}                            Clear all effects in slot");
    println!("  {BOLD}fx <slot> remove <idx>{RESET}                     Remove effect at index");
    println!("  {BOLD}fx <slot> add gain <val>{RESET}                   Gain (0.0 - 4.0)");
    println!("  {BOLD}fx <slot> add limiter <thresh>{RESET}             Limiter (0.05 - 1.0)");
    println!("  {BOLD}fx <slot> add gate <thresh> <rel_ms>{RESET}       Noise gate (thresh 0-0.5, release ms)");
    println!("  {BOLD}fx <slot> add lowpass <cutoff>{RESET}             Low-pass (0.01 - 1.0)");
    println!("  {BOLD}fx <slot> add highpass <cutoff>{RESET}            High-pass (0.0 - 0.99)");
    println!("  {BOLD}fx <slot> add delay <ms> <fb> <mix>{RESET}        Delay (ms, fb 0-0.95, mix 0-1)");
    println!("  {BOLD}fx <slot> add chorus <rate> <depth> <mix>{RESET}  Chorus (Hz, depth ms, mix 0-1)");
    println!("  {BOLD}fx <slot> add varispeed <speed>{RESET}            Varispeed (0.8 - 1.25)");
    println!("  {BOLD}fx <slot> add ringmod <freq>{RESET}               Ring mod (Hz)");
    println!("  {BOLD}fx <slot> add bitcrusher <bits> <ds>{RESET}       Bitcrusher (bits 2-24, downsample 1+)");
    println!("  {BOLD}fx <slot> add tremolo <rate> <depth>{RESET}       Tremolo (Hz, depth 0.0-1.0)");
    println!("  {BOLD}fx <slot> add distortion <drive>{RESET}           Distortion (1.0 - 50.0)");
}

pub fn print_presets_help() {
    println!("{DIM}  --- Presets ---{RESET}");
    println!("  {BOLD}presets help{RESET}                            Show this menu");
    println!("  {BOLD}presets list{RESET}                            List saved JSON configs");
    println!("  {BOLD}save <name>{RESET}                             Save current engine state to config");
    println!("  {BOLD}load <name>{RESET}                             Load a saved config into the engine");
}