use std::io::{self, Write};

/// Helper to prompt the user for input with a default fallback option.
pub fn prompt_user(prompt: &str, default: &str) -> io::Result<String> {
    print!("{} [Default: '{}']: ", prompt, default);
    io::stdout().flush()?;
    
    let mut input = String::new();
    io::stdin().read_line(&mut input)?;
    let trimmed = input.trim();
    
    if trimmed.is_empty() {
        Ok(default.to_string())
    } else {
        Ok(trimmed.to_string())
    }
}