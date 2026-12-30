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
fn installed_macos_voices() -> &'static [(String, String)] {
    MACOS_VOICES
        .get_or_init(|| {
            let Ok(output) = std::process::Command::new("say").args(["-v", "?"]).output() else {
                return Vec::new();
            };
            let text = String::from_utf8_lossy(&output.stdout);
            let mut voices = Vec::new();
            for line in text.lines() {
                // Format: "Samantha            en_US    # ..."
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
        })
        .as_slice()
}

#[cfg(target_os = "macos")]
fn pick_macos_voice(text: &str, accent: PronunciationAccent) -> Option<&'static str> {
    let voices = installed_macos_voices();
    if text_contains_cjk(text) {
        let preferred = ["Tingting", "Ting-Ting", "Meijia", "Sinji"];
        for p in preferred {
            if let Some((name, _)) = voices.iter().find(|(n, _)| n.eq_ignore_ascii_case(p)) {
                return Some(name.as_str());
            }
        }
        return voices
            .iter()
            .find(|(_, loc)| loc.starts_with("zh_"))
            .map(|(n, _)| n.as_str());
    }
    let (preferred, locale_prefix): (&[&str], &str) = match accent {
        PronunciationAccent::Us => (&["Samantha", "Ava", "Allison", "Alex", "Nicky"], "en_US"),
        PronunciationAccent::Uk => (&["Daniel", "Serena", "Oliver", "Kate", "Martha"], "en_GB"),
    };
    for p in preferred {
        if let Some((name, _)) = voices.iter().find(|(n, _)| n.eq_ignore_ascii_case(p)) {
            return Some(name.as_str());
        }
    }
    voices
        .iter()
        .find(|(_, loc)| loc.eq_ignore_ascii_case(locale_prefix))
        .or_else(|| voices.iter().find(|(_, loc)| loc.starts_with("en_")))
        .map(|(n, _)| n.as_str())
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
