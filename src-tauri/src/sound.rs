//! Short, local recordings. The UI never supplies a path or sound bytes. The
//! eight match cues are selected by the native overlay, except for previews.
use serde_json::Value;
use std::{
    sync::{mpsc, LazyLock, Mutex, OnceLock},
    time::{Duration, Instant},
};
use windows::{
    core::PCSTR,
    Win32::Media::Audio::{PlaySoundA, SND_ASYNC, SND_MEMORY, SND_NODEFAULT, SND_SYNC},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cue {
    Tap,
    Switch,
    Main,
    Star,
    Lock,
    Release,
    Nap,
    Wake,
    Salute,
    SaluteVoice,
    Buy,
    Deploy,
    Restore,
    Equip,
    Position,
    Hold,
    Level,
    Roll,
    Recorded(crate::voice::Clip),
}

impl Cue {
    fn bytes(self) -> &'static [u8] {
        match self {
            Self::Tap => include_bytes!("../sounds/tap.wav"),
            Self::Switch => include_bytes!("../sounds/switch.wav"),
            Self::Main => include_bytes!("../sounds/main.wav"),
            Self::Star => include_bytes!("../sounds/star.wav"),
            Self::Lock => include_bytes!("../sounds/lock.wav"),
            Self::Release => include_bytes!("../sounds/release.wav"),
            Self::Nap => include_bytes!("../sounds/nap.wav"),
            Self::Wake => include_bytes!("../sounds/wake.wav"),
            Self::Salute => include_bytes!("../sounds/salute.wav"),
            Self::SaluteVoice => include_bytes!("../sounds/saluteVoice.wav"),
            Self::Buy => include_bytes!("../sounds/buy.wav"),
            Self::Deploy => include_bytes!("../sounds/deploy.wav"),
            Self::Restore => include_bytes!("../sounds/restore.wav"),
            Self::Equip => include_bytes!("../sounds/equip.wav"),
            Self::Position => include_bytes!("../sounds/position.wav"),
            Self::Hold => include_bytes!("../sounds/hold.wav"),
            Self::Level => include_bytes!("../sounds/level.wav"),
            Self::Roll => include_bytes!("../sounds/roll.wav"),
            Self::Recorded(clip) => clip.bytes,
        }
    }

    fn salute(self) -> bool {
        matches!(self, Self::Salute | Self::SaluteVoice)
    }

    fn duration(self) -> Duration {
        // All embedded samples use a 44-byte header and mono PCM16 at 32 kHz.
        Duration::from_secs_f64((self.bytes().len() - 44) as f64 / 64000.)
    }
}

pub fn from_ui(msg: &Value, preview: bool) -> Option<Cue> {
    Some(match msg["cue"].as_str()? {
        "tap" => Cue::Tap,
        "switch" => Cue::Switch,
        "main" => Cue::Main,
        "star" => Cue::Star,
        "lock" => Cue::Lock,
        "release" => Cue::Release,
        "nap" => Cue::Nap,
        "wake" => Cue::Wake,
        "salute" => Cue::Salute,
        "saluteVoice" => Cue::SaluteVoice,
        id if preview => return crate::voice::effect(id),
        _ => return None,
    })
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Priority {
    Button,
    Character,
    Preview,
    Match,
}

#[derive(Default)]
struct Channel {
    pending: Option<(Instant, Cue, Priority)>,
    active: Option<(Instant, Cue, Priority)>,
    stop: bool,
}

const STALE: Duration = Duration::from_millis(160);
impl Channel {
    fn queue(&mut self, now: Instant, cue: Cue, priority: Priority) {
        if priority == Priority::Match {
            // Cancel the salute even if the device stalls and this alert expires.
            self.stop_salute();
        }
        if self
            .active
            .is_some_and(|(end, _, p)| now < end && p > priority)
            || self
                .pending
                .is_some_and(|(at, _, p)| now.duration_since(at) <= STALE && p > priority)
        {
            return;
        }
        self.pending = Some((now, cue, priority));
    }

    fn cancel(&mut self, matches: impl Fn(Cue, Priority) -> bool) {
        self.pending.take_if(|(_, cue, p)| matches(*cue, *p));
        if self
            .active
            .take_if(|(_, cue, p)| matches(*cue, *p))
            .is_some()
        {
            self.stop = true;
        }
    }

    fn stop_salute(&mut self) {
        self.cancel(|cue, _| cue.salute());
    }

    fn stop_recognition_effect(&mut self) {
        self.cancel(|cue, p| p == Priority::Button && matches!(cue, Cue::Nap | Cue::Wake));
    }

    fn stop_match_voice(&mut self) {
        self.cancel(|cue, p| p == Priority::Match && matches!(cue, Cue::Recorded(_)));
    }

    fn discard_match_effect(&mut self) {
        // A stalled device must not start a retired prompt. Short effects
        // which have already begun finish normally, without an audible cut.
        self.pending
            .take_if(|(_, cue, p)| *p == Priority::Match && !matches!(cue, Cue::Recorded(_)));
    }

    // The device thread owns PlaySound. Replacing a clip also stops the
    // previous one, so a late cancellation can never silence the new cue.
    fn next(&mut self, now: Instant) -> Option<Playback> {
        if let Some((at, cue, p)) = self.pending.take() {
            if now.duration_since(at) <= STALE {
                self.active = Some((now + cue.duration(), cue, p));
                self.stop = false;
                return Some(Playback::Play(cue));
            }
        }
        std::mem::take(&mut self.stop).then_some(Playback::Stop)
    }
}

#[derive(Debug, PartialEq, Eq)]
enum Playback {
    Play(Cue),
    Stop,
}

static CHANNEL: LazyLock<Mutex<Channel>> = LazyLock::new(Default::default);

// Keep only the newest eligible cue. The wake-up signal contains no audio
// data, so a match alert can replace a pending click even with a full queue.
fn update(change: impl FnOnce(&mut Channel)) {
    if cfg!(any(test, feature = "smoke")) {
        return;
    }
    {
        let mut channel = CHANNEL.lock().unwrap();
        change(&mut channel);
        if channel.pending.is_none() && !channel.stop {
            return;
        }
    }
    static SENDER: OnceLock<mpsc::SyncSender<()>> = OnceLock::new();
    let tx = SENDER.get_or_init(|| {
        let (tx, rx) = mpsc::sync_channel(1);
        let _ = std::thread::Builder::new()
            .name("effects".into())
            .spawn(move || {
                crate::low_priority();
                while rx.recv().is_ok() {
                    let request = CHANNEL.lock().unwrap().next(Instant::now());
                    let (ptr, flags) = match request {
                        Some(Playback::Play(cue)) => (
                            PCSTR(cue.bytes().as_ptr()),
                            SND_MEMORY | SND_ASYNC | SND_NODEFAULT,
                        ),
                        Some(Playback::Stop) => (PCSTR::null(), SND_SYNC),
                        None => continue,
                    };
                    // The embedded bytes outlive asynchronous playback.
                    unsafe {
                        let _ = PlaySoundA(ptr, None, flags);
                    }
                }
            });
        tx
    });
    let _ = tx.try_send(());
}

pub fn play(cue: Cue) {
    update(|ch| ch.queue(Instant::now(), cue, Priority::Match));
}

pub fn play_ui(cue: Cue, preview: bool) {
    let priority = if preview {
        Priority::Preview
    } else if cue.salute() {
        Priority::Character
    } else {
        Priority::Button
    };
    update(|ch| ch.queue(Instant::now(), cue, priority));
}

pub fn stop_salute() {
    update(Channel::stop_salute);
}

pub fn stop_recognition_effect() {
    update(Channel::stop_recognition_effect);
}

pub fn stop_match_voice() {
    update(Channel::stop_match_voice);
}

pub fn discard_match_effect() {
    update(Channel::discard_match_effect);
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn only_previews_from_the_ui_can_select_a_match_cue() {
        for name in [
            "tap",
            "switch",
            "main",
            "star",
            "lock",
            "release",
            "nap",
            "wake",
            "salute",
            "saluteVoice",
        ] {
            let v = json!({"cue":name});
            assert!(from_ui(&v, false).is_some());
            assert_eq!(from_ui(&v, false), from_ui(&v, true));
        }
        for name in [
            "buy", "deploy", "restore", "equip", "position", "hold", "level", "roll",
        ] {
            let v = json!({"cue":name});
            assert!(from_ui(&v, false).is_none());
            assert!(from_ui(&v, true).is_some());
        }
        for v in [
            json!(null),
            json!({"cue":123}),
            json!({"cue":"hold.wav"}),
            json!({"cue":"saluteVoice.wav"}),
            json!({"cue":"stopSalute"}),
            json!({"cue":"../tap"}),
        ] {
            assert!(from_ui(&v, true).is_none());
        }
    }

    #[test]
    fn embedded_files_are_distinct_short_mono_pcm() {
        let mut heard = std::collections::HashSet::new();
        for cue in [
            Cue::Tap,
            Cue::Switch,
            Cue::Main,
            Cue::Star,
            Cue::Lock,
            Cue::Release,
            Cue::Nap,
            Cue::Wake,
            Cue::Salute,
            Cue::SaluteVoice,
            Cue::Buy,
            Cue::Deploy,
            Cue::Restore,
            Cue::Equip,
            Cue::Position,
            Cue::Hold,
            Cue::Level,
            Cue::Roll,
        ] {
            let wav = cue.bytes();
            assert!(heard.insert(wav), "{cue:?}");
            assert_eq!(&wav[..4], b"RIFF");
            assert_eq!(&wav[8..16], b"WAVEfmt ");
            assert_eq!(&wav[20..24], &[1, 0, 1, 0]);
            assert_eq!(&wav[34..36], &[16, 0]);
            assert_eq!(&wav[36..40], b"data");
            let n = |i| u32::from_le_bytes(wav[i..i + 4].try_into().unwrap()) as usize;
            assert_eq!(n(4) + 8, wav.len());
            assert_eq!(n(40) + 44, wav.len());
            assert_eq!(n(24), 32000);
            assert_eq!(n(24) * 2, n(28));
            if cue.salute() {
                assert_eq!(cue.duration(), Duration::from_millis(3360));
            } else {
                assert!((n(28) / 40..n(28)).contains(&n(40)));
            }
            let (samples, tail) = wav[44..].as_chunks::<2>();
            assert!(tail.is_empty(), "{cue:?}");
            let peak = samples
                .iter()
                .map(|&p| i16::from_le_bytes(p).unsigned_abs())
                .max()
                .unwrap();
            assert!((1000..30000).contains(&peak), "{cue:?}");
        }
    }

    #[test]
    fn salute_dialogue_is_shared_and_the_voice_track_has_no_impacts() {
        let both = &Cue::Salute.bytes()[44..];
        let voice = &Cue::SaluteVoice.bytes()[44..];
        let (start, end) = (1050 * 64, 2800 * 64);
        assert_eq!(&both[start..end], &voice[start..end]);
        for range in [0..start, end..voice.len()] {
            assert!(voice[range.clone()].iter().all(|&b| b == 0));
            assert!(both[range].iter().any(|&b| b != 0));
        }
        let peak = |a: usize, b: usize| {
            voice[a * 64..b * 64]
                .as_chunks::<2>()
                .0
                .iter()
                .map(|&p| i16::from_le_bytes(p).unsigned_abs())
                .max()
                .unwrap()
        };
        let first = peak(1100, 2050);
        let last = peak(2200, 2800);
        assert!((4500..11000).contains(&first));
        assert!((4500..11000).contains(&last));
        assert!(first.abs_diff(last) < 2500);
    }

    #[test]
    fn reversing_recognition_only_cancels_the_previous_gesture() {
        let t = Instant::now();
        let mut ch = Channel::default();
        for cue in [Cue::Nap, Cue::Wake] {
            ch.queue(t, cue, Priority::Button);
            ch.stop_recognition_effect();
            assert_eq!(ch.next(t), None);
            ch.queue(t, cue, Priority::Button);
            assert_eq!(ch.next(t), Some(Playback::Play(cue)));
            ch.stop_recognition_effect();
            assert_eq!(ch.next(t), Some(Playback::Stop));
        }
        for (cue, p) in [
            (Cue::Tap, Priority::Button),
            (Cue::Salute, Priority::Character),
            (Cue::Nap, Priority::Preview),
            (Cue::Wake, Priority::Preview),
            (Cue::Hold, Priority::Match),
        ] {
            ch.queue(t, cue, p);
            ch.stop_recognition_effect();
            assert_eq!(ch.next(t), Some(Playback::Play(cue)));
            ch.stop_recognition_effect();
            assert_eq!(ch.next(t), None);
        }
    }

    #[test]
    fn withdrawing_a_pending_effect_spares_started_sounds_and_other_channels() {
        let t = Instant::now();
        let mut ch = Channel::default();
        ch.queue(t, Cue::Buy, Priority::Match);
        ch.discard_match_effect();
        assert_eq!(ch.next(t), None);
        ch.queue(t, Cue::Hold, Priority::Match);
        assert_eq!(ch.next(t), Some(Playback::Play(Cue::Hold)));
        ch.discard_match_effect();
        assert_eq!(ch.next(t), None);
        assert!(ch.active.is_some());
        let line = Cue::Recorded(crate::voice::clips(&[("buy", Cue::Tap.bytes())])[0]);
        for (cue, p) in [
            (Cue::Buy, Priority::Preview),
            (Cue::Tap, Priority::Button),
            (Cue::SaluteVoice, Priority::Character),
            (line, Priority::Match),
        ] {
            let mut ch = Channel::default();
            ch.queue(t, cue, p);
            ch.discard_match_effect();
            assert_eq!(ch.next(t), Some(Playback::Play(cue)));
        }
    }

    #[test]
    fn cancelling_match_dialogue_spares_previews_salutes_and_newer_actions() {
        let t = Instant::now();
        let line = Cue::Recorded(crate::voice::clips(&[("buy", Cue::Tap.bytes())])[0]);
        let mut ch = Channel::default();
        ch.queue(t, line, Priority::Match);
        ch.stop_match_voice();
        assert_eq!(ch.next(t), None);
        ch.queue(t, Cue::Salute, Priority::Character);
        assert_eq!(ch.next(t), Some(Playback::Play(Cue::Salute)));
        ch.queue(t, line, Priority::Match);
        ch.stop_salute();
        assert_eq!(ch.next(t), Some(Playback::Play(line)));
        ch.queue(t, Cue::Salute, Priority::Character);
        ch.queue(t, Cue::Roll, Priority::Preview);
        assert_eq!(ch.next(t), None);
        ch.stop_match_voice();
        assert_eq!(ch.next(t), Some(Playback::Stop));
        for (cue, priority) in [
            (line, Priority::Preview),
            (Cue::SaluteVoice, Priority::Character),
            (Cue::Hold, Priority::Match),
        ] {
            let mut ch = Channel::default();
            ch.queue(t, cue, priority);
            ch.stop_match_voice();
            assert_eq!(ch.next(t), Some(Playback::Play(cue)));
            ch.stop_match_voice();
            assert_eq!(ch.next(t), None);
        }
        ch.queue(t, line, Priority::Match);
        assert_eq!(ch.next(t), Some(Playback::Play(line)));
        ch.queue(t, Cue::Hold, Priority::Match);
        ch.stop_match_voice();
        assert_eq!(ch.next(t), Some(Playback::Play(Cue::Hold)));
    }

    #[test]
    fn match_interrupts_but_cancelling_a_salute_never_mutes_it() {
        let mut ch = Channel::default();
        let t = Instant::now();
        ch.queue(t, Cue::Salute, Priority::Character);
        ch.stop_salute();
        assert_eq!(ch.next(t), None);
        ch.queue(t, Cue::SaluteVoice, Priority::Preview);
        assert_eq!(ch.next(t), Some(Playback::Play(Cue::SaluteVoice)));
        ch.stop_salute();
        assert_eq!(ch.next(t), Some(Playback::Stop));
        ch.queue(t, Cue::Salute, Priority::Character);
        assert_eq!(ch.next(t), Some(Playback::Play(Cue::Salute)));
        ch.queue(t, Cue::Tap, Priority::Button);
        assert_eq!(ch.next(t), None);
        ch.queue(t, Cue::Roll, Priority::Match);
        ch.queue(t, Cue::SaluteVoice, Priority::Preview);
        ch.stop_salute();
        assert_eq!(ch.next(t), Some(Playback::Play(Cue::Roll)));
        ch.stop_salute();
        ch.queue(t, Cue::Salute, Priority::Character);
        assert_eq!(ch.next(t), None);
        ch.queue(t, Cue::Buy, Priority::Match);
        assert_eq!(ch.next(t), Some(Playback::Play(Cue::Buy)));
        let later = t + Duration::from_secs(1);
        ch.queue(later, Cue::Salute, Priority::Character);
        assert_eq!(ch.next(later), Some(Playback::Play(Cue::Salute)));
        ch.stop_salute();
        ch.queue(later, Cue::Release, Priority::Button);
        assert_eq!(ch.next(later), Some(Playback::Play(Cue::Release)));
        ch.stop_salute();
        assert_eq!(ch.next(later), None);
        ch.queue(later, Cue::Wake, Priority::Button);
        assert_eq!(ch.next(later + STALE + Duration::from_millis(1)), None);
        ch.queue(later, Cue::Salute, Priority::Character);
        assert_eq!(ch.next(later), Some(Playback::Play(Cue::Salute)));
        ch.queue(later, Cue::Hold, Priority::Match);
        assert_eq!(
            ch.next(later + Duration::from_secs(1)),
            Some(Playback::Stop)
        );
    }
}
