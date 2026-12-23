/// Turns a remote file name into one that is safe to create on Windows.
///
/// A name from the server is untrusted input: a name like `..\..\x` must not lead to writing
/// outside the download folder.
pub fn windows_safe_name(name: &str) -> String {
    let mut safe: String = name
        .chars()
        .map(|c| match c {
            '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*' => '_',
            c if c.is_control() => '_',
            c => c,
        })
        .collect();

    // Windows silently drops trailing dots and spaces; this also neutralizes `..`.
    let kept = safe.trim_end_matches(['.', ' ']).len();
    let trimmed = safe.len() - kept;
    safe.truncate(kept);
    safe.extend(std::iter::repeat_n('_', trimmed));

    let stem = safe.split('.').next().unwrap_or_default().trim_end().to_ascii_uppercase();
    let is_numbered = |prefix: &str| {
        stem.strip_prefix(prefix)
            .is_some_and(|n| matches!(n, "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" | "¹" | "²" | "³"))
    };
    if matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$")
        || is_numbered("COM")
        || is_numbered("LPT")
        || safe.is_empty()
    {
        safe.insert(0, '_');
    }
    safe
}

/// Key that sorts file names by the Turkish alphabet and by numeric value: `çay` and `dosya` land
/// in the right place, and `dosya2` comes before `dosya10`.
pub fn sort_key(name: &str) -> Vec<u32> {
    const ALPHABET: &str = "abcçdefgğhıijklmnoöpqrsştuüvwxyz";
    const DIGITS: u32 = 0x100;
    const LETTERS: u32 = 0x200;
    let mut key = Vec::with_capacity(name.len() + 2);
    let mut chars = name.chars().peekable();
    while let Some(c) = chars.next() {
        if c.is_ascii_digit() {
            let mut digits = vec![c as u32];
            while let Some(next) = chars.next_if(char::is_ascii_digit) {
                digits.push(next as u32);
            }
            let zeros = digits.iter().take_while(|d| **d == '0' as u32).count().min(digits.len() - 1);
            // The digit count is compared first, so the numeric value decides the order.
            key.push(DIGITS);
            key.push((digits.len() - zeros) as u32);
            key.extend(&digits[zeros..]);
            continue;
        }
        let lower = match c {
            'I' | 'İ' => 'i',
            c => c.to_lowercase().next().unwrap_or(c),
        };
        key.push(match ALPHABET.chars().position(|a| a == lower) {
            Some(at) => LETTERS + at as u32,
            None if (lower as u32) < DIGITS => lower as u32,
            None => LETTERS + 0x100 + lower as u32,
        });
    }
    key
}

#[cfg(test)]
mod tests {
    use super::{sort_key, windows_safe_name};

    #[test]
    fn sorts_like_a_person_would() {
        let mut names = ["zar", "dosya10", "Çay", "dosya2", "cam", "ışık", "ilk", "İki", ".env", "dosya002b"];
        names.sort_by_cached_key(|n| sort_key(n));
        assert_eq!(
            names,
            [".env", "cam", "Çay", "dosya2", "dosya002b", "dosya10", "ışık", "İki", "ilk", "zar"]
        );
    }

    #[test]
    fn keeps_ordinary_names() {
        for name in ["index.html", ".env", "çalışma günlüğü.txt", "a.tar.gz", "console.log"] {
            assert_eq!(windows_safe_name(name), name);
        }
    }

    #[test]
    fn neutralizes_traversal_and_separators() {
        assert_eq!(windows_safe_name(".."), "__");
        assert_eq!(windows_safe_name("..\\..\\evil.exe"), ".._.._evil.exe");
        assert_eq!(windows_safe_name("C:\\x"), "C__x");
    }

    #[test]
    fn avoids_reserved_and_trimmed_names() {
        assert_eq!(windows_safe_name("con"), "_con");
        assert_eq!(windows_safe_name("COM1.txt"), "_COM1.txt");
        assert_eq!(windows_safe_name("not. "), "not__");
        assert_eq!(windows_safe_name(""), "_");
    }
}
