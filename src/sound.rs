//! Звуковые сигналы напоминаний. Два варианта:
//! «мягкий» — два нарастающих тона, «звонкий» — настойчивый тройной сигнал.
//! Проигрывание всегда в фоновом потоке, чтобы не тормозить интерфейс.

use crate::model::SoundKind;

const GAP_MS: u64 = 70;

/// Проиграть сигнал в фоновом потоке (не блокирует вызывающий поток).
pub fn play(kind: SoundKind) {
    let tones: &[(u32, u32)] = match kind {
        SoundKind::Off => return,
        SoundKind::Soft => &[(660, 140), (880, 230)],
        SoundKind::Bell => &[(1245, 90), (1245, 90), (1245, 180)],
    };
    std::thread::spawn(move || play_sync(tones));
}

fn play_sync(tones: &[(u32, u32)]) {
    #[cfg(target_os = "windows")]
    {
        #[link(name = "kernel32")]
        extern "system" {
            fn Beep(freq: u32, duration_ms: u32) -> i32;
        }
        for &(freq, ms) in tones {
            unsafe { Beep(freq, ms) };
            std::thread::sleep(std::time::Duration::from_millis(GAP_MS));
        }
    }
    #[cfg(not(target_os = "windows"))]
    {
        let wav = build_wav(tones);
        let path = std::env::temp_dir().join("theraplan-alert.wav");
        if std::fs::write(&path, &wav).is_err() {
            return;
        }
        let players: &[&str] = if cfg!(target_os = "macos") {
            &["afplay"]
        } else {
            &["paplay", "aplay", "ffplay"]
        };
        for player in players {
            let ok = std::process::Command::new(player)
                .arg(&path)
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null())
                .spawn()
                .is_ok();
            if ok {
                return;
            }
        }
        // Плеер не нашёлся — тихо отказываемся от звука.
        let _ = std::fs::remove_file(&path);
    }
}

/// Синтез короткой последовательности тонов в PCM WAV (моно, 16 бит, 44.1 кГц).
#[cfg(not(target_os = "windows"))]
fn build_wav(tones: &[(u32, u32)]) -> Vec<u8> {
    const SR: u32 = 44_100;
    let mut samples: Vec<f32> = Vec::new();
    for &(freq, ms) in tones {
        let n = SR as usize * ms as usize / 1000;
        let fade = (SR as usize * 5 / 1000).max(1);
        for i in 0..n {
            let t = i as f32 / SR as f32;
            let mut env = 1.0_f32;
            if i < fade {
                env *= i as f32 / fade as f32;
            }
            if n - i < fade {
                env *= (n - i) as f32 / fade as f32;
            }
            samples.push((t * freq as f32 * 2.0 * std::f32::consts::PI).sin() * env * 0.45);
        }
        let gap = SR as usize * GAP_MS as usize / 1000;
        samples.extend(std::iter::repeat(0.0).take(gap));
    }

    let pcm: Vec<u8> = samples
        .iter()
        .map(|s| (*s * 32767.0) as i16)
        .flat_map(i16::to_le_bytes)
        .collect();

    let mut out = Vec::with_capacity(44 + pcm.len());
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(36 + pcm.len() as u32).to_le_bytes());
    out.extend_from_slice(b"WAVE");
    out.extend_from_slice(b"fmt ");
    out.extend_from_slice(&16_u32.to_le_bytes());
    out.extend_from_slice(&1_u16.to_le_bytes()); // PCM
    out.extend_from_slice(&1_u16.to_le_bytes()); // моно
    out.extend_from_slice(&SR.to_le_bytes());
    out.extend_from_slice(&(SR * 2).to_le_bytes());
    out.extend_from_slice(&2_u16.to_le_bytes());
    out.extend_from_slice(&16_u16.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&(pcm.len() as u32).to_le_bytes());
    out.extend_from_slice(&pcm);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    // build_wav существует только вне Windows — тест собираем с той же cfg.
    #[cfg(not(target_os = "windows"))]
    #[test]
    fn wav_header_is_consistent() {
        let wav = build_wav(&[(440, 100)]);
        assert_eq!(&wav[0..4], b"RIFF");
        assert_eq!(&wav[8..12], b"WAVE");
        let data_len = u32::from_le_bytes([wav[40], wav[41], wav[42], wav[43]]) as usize;
        assert_eq!(wav.len(), 44 + data_len);
        assert!(data_len > 1000);
    }

    #[test]
    fn play_off_is_noop() {
        play(SoundKind::Off); // не должно паниковать
    }
}
