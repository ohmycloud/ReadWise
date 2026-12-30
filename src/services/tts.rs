//! Cross-platform offline Text-to-Speech (macOS `say`, Windows PowerShell SAPI, Linux `spd-say`/`espeak`).

use std::sync::{LazyLock, Mutex};
#[cfg(target_os = "macos")]
use std::sync::OnceLock;

use readwise_core::settings::PronunciationAccent;

static ACTIVE_TTS_CHILD: LazyLock<Mutex<Option<std::process::Child>>> =
    LazyLock::new(|| Mutex::new(None));

#[cfg(target_os = "macos")]
static MACOS_VOICES: OnceLock<Vec<(String, String)>> = OnceLock::new();

fn sanitize_tts_text(text: &str) -> String {
    text.replace(['【', '】'], "").trim().to_string()
}

#[cfg(any(target_os = "macos", target_os = "windows", target_os = "linux"))]
fn text_contains_cjk(text: &str) -> bool {
    text.chars().any(|ch| {
        matches!(
            ch as u32,
            0x4E00..=0x9FFF | 0x3400..=0x4DBF | 0x3040..=0x30FF | 0xAC00..=0xD7AF
        )
    })
}

#[cfg(target_os = "macos")]
fn parse_macos_voices(raw: &str) -> Vec<(String, String)> {
    let mut voices = Vec::new();
    for line in raw.lines() {
        // Formats across macOS releases:
        //   "Samantha            en_US    # ..."
        //   "Samantha (English (US)) en_US    # ..."
        //   "Ava (Premium)       en_US    # ..."
        let line = line.split('#').next().unwrap_or(line).trim();
        let mut parts = line.rsplitn(2, char::is_whitespace);
        let Some(locale) = parts.next() else { continue };
        let Some(name) = parts.next().map(str::trim) else {
            continue;
        };
        if !name.is_empty() && locale.contains('_') {
            voices.push((name.to_string(), locale.to_string()));
        }
    }
    voices
}

#[cfg(target_os = "macos")]
fn installed_macos_voices() -> &'static [(String, String)] {
    MACOS_VOICES
        .get_or_init(|| {
            let Ok(output) = std::process::Command::new("say").args(["-v", "?"]).output() else {
                return Vec::new();
            };
            parse_macos_voices(&String::from_utf8_lossy(&output.stdout))
        })
        .as_slice()
}

/// Extract the base voice name before any parenthetical locale or quality suffix,
/// e.g. `"Samantha (English (US))"` -> `"Samantha"`, `"Ava (Premium)"` -> `"Ava"`.
#[cfg(target_os = "macos")]
fn macos_voice_base_name(name: &str) -> &str {
    name.split('(').next().unwrap_or(name).trim()
}

#[cfg(target_os = "macos")]
fn macos_voice_quality_rank(name: &str) -> u8 {
    let lower = name.to_ascii_lowercase();
    if lower.contains("(premium)") {
        3
    } else if lower.contains("(enhanced)") || lower.contains("(siri") {
        2
    } else {
        1
    }
}

/// Novelty/joke voices (e.g. `Albert`, `Boing`, `Bubbles`, `Zarvox`) and legacy robotic
/// Eloquence voices (`Eddy`, `Flo`, `Reed`, `Rocko`, `Sandy`, `Shelley`, `Grandma`, `Grandpa`)
/// shipped by macOS that sound severely distorted for normal English word pronunciation.
#[cfg(target_os = "macos")]
fn is_novelty_or_robotic_macos_voice(name: &str) -> bool {
    let base = macos_voice_base_name(name);
    const EXCLUDED: &[&str] = &[
        "Albert",
        "Bad News",
        "Bahh",
        "Bells",
        "Boing",
        "Bubbles",
        "Cellos",
        "Deranged",
        "Eddy",
        "Flo",
        "Fred",
        "Good News",
        "Grandma",
        "Grandpa",
        "Hysterical",
        "Jester",
        "Junior",
        "Kathy",
        "Organ",
        "Pipe Organ",
        "Princess",
        "Ralph",
        "Reed",
        "Rocko",
        "Sandy",
        "Shelley",
        "Superstar",
        "Trinoids",
        "Whisper",
        "Wobble",
        "Zarvox",
    ];
    EXCLUDED.iter().any(|ex| base.eq_ignore_ascii_case(ex))
}

#[cfg(target_os = "macos")]
fn select_macos_voice_from<'a>(
    voices: &'a [(String, String)],
    text: &str,
    accent: PronunciationAccent,
) -> Option<&'a str> {
    let pick_preferred = |preferred: &[&str], locale_prefix: &str| -> Option<&'a str> {
        let mut best: Option<(u8, &'a str)> = None;
        for p in preferred {
            for (name, loc) in voices {
                if !loc.to_ascii_lowercase().starts_with(&locale_prefix.to_ascii_lowercase()) {
                    continue;
                }
                if macos_voice_base_name(name).eq_ignore_ascii_case(p) {
                    let rank = macos_voice_quality_rank(name);
                    if best.is_none_or(|(best_rank, _)| rank > best_rank) {
                        best = Some((rank, name.as_str()));
                    }
                }
            }
            if let Some((_, chosen)) = best {
                return Some(chosen);
            }
        }
        None
    };

    if text_contains_cjk(text) {
        if let Some(v) = pick_preferred(&["Tingting", "Ting-Ting", "Lili", "Meijia", "Sinji"], "zh_")
        {
            return Some(v);
        }
        return voices
            .iter()
            .find(|(n, loc)| loc.starts_with("zh_") && !is_novelty_or_robotic_macos_voice(n))
            .or_else(|| voices.iter().find(|(_, loc)| loc.starts_with("zh_")))
            .map(|(n, _)| n.as_str());
    }

    let (preferred, locale_prefix): (&[&str], &str) = match accent {
        PronunciationAccent::Us => (
            &[
                "Ava", "Zoe", "Samantha", "Allison", "Nathan", "Evan", "Alex", "Nicky", "Tom",
                "Susan", "Noelle", "Victoria",
            ],
            "en_US",
        ),
        PronunciationAccent::Uk => (
            &[
                "Serena", "Daniel", "Oliver", "Kate", "Martha", "Jamie", "Stephanie", "Arthur",
            ],
            "en_GB",
        ),
    };

    if let Some(v) = pick_preferred(preferred, locale_prefix) {
        return Some(v);
    }

    // Fallback: pick any natural non-novelty voice in the requested locale, then any natural
    // English voice, avoiding distorted novelty voices like `Albert`.
    voices
        .iter()
        .find(|(n, loc)| {
            loc.eq_ignore_ascii_case(locale_prefix) && !is_novelty_or_robotic_macos_voice(n)
        })
        .or_else(|| {
            voices
                .iter()
                .find(|(n, loc)| loc.starts_with("en_") && !is_novelty_or_robotic_macos_voice(n))
        })
        .or_else(|| voices.iter().find(|(_, loc)| loc.eq_ignore_ascii_case(locale_prefix)))
        .or_else(|| voices.iter().find(|(_, loc)| loc.starts_with("en_")))
        .map(|(n, _)| n.as_str())
}

#[cfg(target_os = "macos")]
fn pick_macos_voice(text: &str, accent: PronunciationAccent) -> Option<&'static str> {
    select_macos_voice_from(installed_macos_voices(), text, accent)
}

pub fn stop_speaking() {
    if let Ok(mut guard) = ACTIVE_TTS_CHILD.lock()
        && let Some(mut child) = guard.take()
    {
        let _ = child.kill();
        let _ = child.wait();
    }
}

pub fn speak_text(text: String, accent: PronunciationAccent) {
    let cleaned = sanitize_tts_text(&text);
    if cleaned.is_empty() {
        return;
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows", target_os = "linux")))]
    let _ = accent;
    #[cfg(any(target_os = "macos", target_os = "windows", target_os = "linux"))]
    std::thread::spawn(move || {
        stop_speaking();
        let is_cjk = text_contains_cjk(&cleaned);
        let single_word = !cleaned.contains(char::is_whitespace);

        #[cfg(target_os = "macos")]
        let spawned = {
            let mut cmd = std::process::Command::new("say");
            if let Some(voice) = pick_macos_voice(&cleaned, accent) {
                cmd.args(["-v", voice]);
            }
            if !is_cjk {
                cmd.args(["-r", if single_word { "165" } else { "178" }]);
            }
            cmd.arg("--").arg(&cleaned).spawn()
        };

        #[cfg(target_os = "windows")]
        let spawned = {
            let locale = if is_cjk { "zh-CN" } else { accent.as_str() };
            let rate = if !is_cjk && single_word { "-1" } else { "0" };
            std::process::Command::new("PowerShell")
                .args([
                    "-NoProfile",
                    "-Command",
                    "Add-Type -AssemblyName System.Speech; $s=New-Object System.Speech.Synthesis.SpeechSynthesizer; try { $s.SelectVoiceByHints([System.Speech.Synthesis.VoiceGender]::NotSet, [System.Speech.Synthesis.VoiceAge]::NotSet, 0, [System.Globalization.CultureInfo]::new($args[1])) } catch {}; $s.Rate=[int]$args[2]; $s.Speak($args[0])",
                    "--",
                    &cleaned,
                    locale,
                    rate,
                ])
                .spawn()
        };

        #[cfg(target_os = "linux")]
        let spawned = {
            let spd_lang = if is_cjk { "zh" } else { accent.as_str() };
            let espeak_voice = if is_cjk {
                "zh"
            } else if accent == PronunciationAccent::Uk {
                "en-gb"
            } else {
                "en-us"
            };
            std::process::Command::new("spd-say")
                .args(["-l", spd_lang, "--", &cleaned])
                .spawn()
                .or_else(|_| {
                    std::process::Command::new("espeak-ng")
                        .args(["-v", espeak_voice, "--", &cleaned])
                        .spawn()
                })
                .or_else(|_| {
                    std::process::Command::new("espeak")
                        .args(["-v", espeak_voice, "--", &cleaned])
                        .spawn()
                })
        };

        if let Ok(child) = spawned
            && let Ok(mut guard) = ACTIVE_TTS_CHILD.lock()
        {
            *guard = Some(child);
        }
    });
}

#[cfg(all(test, target_os = "macos"))]
mod tests {
    use super::*;

    #[test]
    fn macos_voice_selection_matches_parenthesized_locale_names_and_avoids_albert() {
        let sample = "\
Albert              en_US    # Hello! My name is Albert.
Bad News            en_US    # Hello! My name is Bad News.
Boing               en_US    # Hello! My name is Boing.
Daniel (English (UK)) en_GB    # Hello! My name is Daniel.
Eddy (English (US)) en_US    # Hello! My name is Eddy.
Meijia              zh_TW    # 你好，我叫美佳。
Samantha (English (US)) en_US    # Hello! My name is Samantha.
Tingting (Chinese (China mainland)) zh_CN    # 你好！我叫婷婷。
Zarvox              en_US    # Hello! My name is Zarvox.
";
        let voices = parse_macos_voices(sample);
        assert_eq!(
            select_macos_voice_from(&voices, "autonomous", PronunciationAccent::Us),
            Some("Samantha (English (US))")
        );
        assert_eq!(
            select_macos_voice_from(&voices, "autonomous", PronunciationAccent::Uk),
            Some("Daniel (English (UK))")
        );
        assert_eq!(
            select_macos_voice_from(&voices, "点头示意", PronunciationAccent::Us),
            Some("Tingting (Chinese (China mainland))")
        );
    }

    #[test]
    fn macos_voice_selection_prefers_premium_and_skips_novelty_fallbacks() {
        let premium = parse_macos_voices(
            "\
Albert              en_US    # Hello!
Samantha (English (US)) en_US    # Hello!
Samantha (Enhanced) en_US    # Hello!
Ava (Premium)       en_US    # Hello!
",
        );
        assert_eq!(
            select_macos_voice_from(&premium, "nod", PronunciationAccent::Us),
            Some("Ava (Premium)")
        );

        let fallback = parse_macos_voices(
            "\
Albert              en_US    # Hello!
Boing               en_US    # Hello!
Eddy (English (US)) en_US    # Hello!
Karen               en_AU    # Hello!
",
        );
        assert_eq!(
            select_macos_voice_from(&fallback, "nod", PronunciationAccent::Us),
            Some("Karen")
        );
    }

    #[test]
    fn live_macos_us_voice_is_never_a_novelty_voice() {
        if let Some(voice) = pick_macos_voice("autonomous", PronunciationAccent::Us) {
            assert!(
                !is_novelty_or_robotic_macos_voice(voice),
                "US pronunciation selected distorted novelty voice: {voice}"
            );
        }
    }
}
