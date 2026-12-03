//! Where a mark's two edges actually land (spec/04-prepare.md F1.11).

use crate::textfmt::Retake;
use crate::tools::mm_ss;
use crate::wave::Wave;

pub const WORD_PAD: f64 = 0.08;

pub const ENVELOPE_WINDOW: f64 = 4.0;

pub const EDGE_REACH: f64 = 0.8;

/// What is left of a sound at a cut once the envelope has placed it, in seconds.
pub const EDGE_PAD: f64 = 0.05;

pub const LATE_STAMP: f64 = 0.6;

pub const EDGE_TAIL_DB: f64 = 12.0;

pub const EDGE_TAIL_MAX: f64 = 0.25;

/// How far into the gap the quietest moment is looked for; a trough further off is a different gap.
pub const TROUGH_REACH: f64 = 0.4;

pub const MISPLACED_GAP_SECONDS: f64 = 0.2;

const ONSET_STEP_SECONDS: f64 = 0.005;
/// The pause parting a breath from the word after it; one word's syllables, or a stop before the next, are closer.
pub const MISPLACED_PAUSE_SECONDS: f64 = 0.1;
/// How far before a first word the sound is looked at for a voice already speaking ([`late_first_word`]).
pub const LATE_LOOK_SECONDS: f64 = 0.1;
/// A voice longer than this before the stamp is left alone.
pub const LATE_REACH_SECONDS: f64 = 2.0;
/// The quiet a voice starts out of: under a sixteenth of the words' level (24 dB down).
const LATE_QUIET_SHARE: i32 = 16;
/// In 5 ms buckets; a dip inside a word is shorter.
const LATE_QUIET_BUCKETS: usize = 8;
/// One step of the aligner's 80 ms grid either side of a touching boundary (`P.eng.partReachSeconds`).
pub const PART_REACH: f64 = 0.08;
/// Zero crossings per sample that make a 5 ms bucket an s, z or sch, not a vowel (30 in 80 samples).
pub const HISS_CROSSINGS: f64 = 0.375;
/// A hiss is only that loud a share of the loudest sound around it, so a breath or the room's noise is none.
const HISS_SHARE: i32 = 10;
/// Nor quieter than this on the s16 scale, whatever is around it.
const HISS_FLOOR: i32 = 300;
const HISS_MIN: f64 = 0.03;
const HISS_LOOK: f64 = 0.3;
/// Two word times this close are one boundary (`retakes.tsv` keeps two decimals).
const TOUCH: f64 = 0.006;

/// A recording's first word stamped too early: the corrected span, or `None` when it stands where it is.
pub fn misplaced_first_word(
    words: &[(f64, f64)],
    mut peak: impl FnMut(f64, f64) -> Option<i32>,
) -> Option<(f64, f64)> {
    let (first, next) = (*words.first()?, *words.get(1)?);
    if next.0 - first.1 < MISPLACED_GAP_SECONDS {
        return None;
    }
    let mut loud: Vec<i32> = words.iter().filter_map(|(s, e)| peak(*s, *e)).collect();
    loud.sort_unstable();
    let median = *loud.get(loud.len() / 2)?;
    let (own, in_gap) = (peak(first.0, first.1)?, peak(first.1, next.0)?);
    if in_gap * 2 < median || in_gap * 2 < own * 3 {
        return None;
    }
    let mut at = first.1;
    while at < next.0 {
        if peak(at, at + ONSET_STEP_SECONDS).is_some_and(|here| here * 2 >= in_gap) {
            // Only across a pause (under half the stamp's sound for MISPLACED_PAUSE_SECONDS); else it is on its word.
            let (mut quiet, mut longest, mut t) = (0.0f64, 0.0f64, first.1);
            while t < at {
                if peak(t, t + ONSET_STEP_SECONDS).unwrap_or(0) * 2 < own {
                    quiet += ONSET_STEP_SECONDS;
                    longest = longest.max(quiet);
                } else {
                    quiet = 0.0;
                }
                t += ONSET_STEP_SECONDS;
            }
            if longest < MISPLACED_PAUSE_SECONDS - 1e-9 {
                return None;
            }
            return Some((at, next.0));
        }
        at += ONSET_STEP_SECONDS;
    }
    None
}

/// A first word stamped late inside a voice already speaking: where that voice starts (back over short dips, never
/// before `from` nor past [`LATE_REACH_SECONDS`]), or `None` when the stamp is there.
pub fn late_first_word(
    words: &[(f64, f64)],
    from: f64,
    mut peak: impl FnMut(f64, f64) -> Option<i32>,
) -> Option<f64> {
    let first = *words.first()?;
    let mut loud: Vec<i32> = words
        .iter()
        .take(9)
        .filter_map(|(s, e)| peak(*s, *e))
        .collect();
    loud.sort_unstable();
    let median = *loud.get(loud.len() / 2)?;
    // A voice is the words' level less EDGE_TAIL_DB, as for a word's tail; a breath under that is none.
    let voice = (f64::from(median) * 10f64.powf(-EDGE_TAIL_DB / 20.0)).round() as i32;
    let earliest = from.max(first.0 - LATE_REACH_SECONDS);
    if peak((first.0 - LATE_LOOK_SECONDS).max(earliest), first.0)? < voice.max(1) {
        return None;
    }
    let quiet = (median / LATE_QUIET_SHARE).max(1);
    let (mut at, mut onset, mut run) = (first.0, first.0, 0usize);
    while at - ONSET_STEP_SECONDS >= earliest {
        if peak(at - ONSET_STEP_SECONDS, at).unwrap_or(0) < quiet {
            run += 1;
            if run >= LATE_QUIET_BUCKETS {
                // Only a stamp later than the start edge's own onset walk ([`EDGE_TAIL_MAX`]) moves.
                return (first.0 - onset > EDGE_TAIL_MAX).then_some(onset);
            }
        } else {
            run = 0;
            onset = at - ONSET_STEP_SECONDS;
        }
        at -= ONSET_STEP_SECONDS;
    }
    None
}

/// More than twice the trough's low and by more than the envelope's grain, so ripple is no rise.
fn rises(here: u8, low: u8) -> bool {
    u16::from(here) > (u16::from(low) * 2).max(u16::from(low) + TROUGH_RISE)
}

/// 5 ms buckets under the tail's level in a row that are still the word: a ripple, not its end.
pub const TAIL_DIP: i64 = 4;

pub const TROUGH_RISE: u16 = 6;

/// Within this of the last word's peak a sound after it is a voice coming back, not breathing or the room.
pub const BREATH_VOICE_DB: f64 = 17.0;

/// `P.eng.soundPauseSeconds`: a quiet this long ends a word: longer than the gap between two words said together.
pub const PAUSE_SECONDS: f64 = 0.25;

/// One bucket over the room is the envelope's ripple, two are something heard.
pub const SOUND_BACK_BUCKETS: i64 = 2;

#[derive(Debug, Clone)]
pub struct Lane {
    pub key: String,
    pub off: f64,
    pub size: i64,
    pub mtime: i64,
}

pub fn load(tree: &crate::layout::Tree, lanes: &[Lane]) -> Vec<(Lane, Edges)> {
    lanes
        .iter()
        .filter_map(|lane| {
            let mut wave = crate::wave::read(tree, &lane.key, lane.size, lane.mtime).ok()??;
            let voice = tree.voice16k_wav(&lane.key);
            // On the recording's own level: the 16-bit sound where there (same clock, 200 Hz), else the bytes.
            let levelled = crate::wave_build::read_wav_samples(&voice)
                .ok()
                .filter(|_| (wave.hz - crate::wave_build::PEAK_HZ).abs() < 1e-9)
                .map(|samples| crate::wave_build::levelled_peaks_from_s16(&samples))
                .or_else(|| {
                    wave.chans
                        .first()
                        .map(|peaks| crate::wave_build::levelled_peaks(peaks))
                });
            if let (Some(levelled), Some(first)) = (levelled, wave.chans.first_mut()) {
                *first = levelled;
            }
            let edges = Edges::new(wave, lane.off);
            let edges = if voice.is_file() {
                edges.with_voice(voice)
            } else {
                edges
            };
            Some((lane.clone(), edges))
        })
        .collect()
}

pub fn finder<'a>(held: &'a [(Lane, Edges)]) -> impl Fn(f64) -> Option<&'a Edges> + 'a {
    move |t: f64| {
        held.iter()
            .filter(|(lane, _)| lane.off <= t)
            .max_by(|(a, _), (b, _)| a.off.total_cmp(&b.off))
            .map(|(_, edges)| edges)
    }
}

/// Seconds, not samples: the conversion belongs to whoever read `words.aligned.json`.
#[derive(Debug, Clone, PartialEq)]
pub struct AlignedWord {
    pub word: String,
    pub s: f64,
    pub e: f64,
}

#[derive(Debug, Clone)]
pub struct Edges {
    /// 200 Hz peaks of the first channel, so a bucket is the 5 ms the spec counts silence in.
    pub wave: Wave,
    /// The session second this file's first sample lands on.
    pub off: f64,
    /// `voice16k.wav` on `wave`'s clock, for the hiss rule; `None` skips it.
    pub voice: Option<std::path::PathBuf>,
}

impl Edges {
    pub fn new(wave: Wave, off: f64) -> Self {
        Self {
            wave,
            off,
            voice: None,
        }
    }

    pub fn with_voice(mut self, voice: std::path::PathBuf) -> Self {
        self.voice = Some(voice);
        self
    }

    /// The hiss (s, z, sch) nearest session second `t`: 5 ms buckets crossing zero at [`HISS_CROSSINGS`] with sound, at
    /// least [`HISS_MIN`] long, holding `t` or ending within [`PART_REACH`]; `None` without the sound file.
    pub fn hiss(&self, t: f64) -> Option<(f64, f64)> {
        const RATE: f64 = crate::transcribe::SAMPLE_RATE as f64;
        let voice = self.voice.as_ref()?;
        let first = ((t - HISS_LOOK - self.off) * RATE).max(0.0) as usize;
        let last = ((t + HISS_LOOK - self.off) * RATE).max(0.0) as usize;
        let x = crate::wave_build::read_wav_span(voice, first, last.saturating_sub(first)).ok()?;
        let step = crate::wave_build::SAMPLES_PER_BUCKET;
        let buckets: Vec<(i32, f64)> = x
            .chunks_exact(step)
            .map(|b| {
                let peak = b
                    .iter()
                    .map(|v| i32::from(v.unsigned_abs()))
                    .max()
                    .unwrap_or(0);
                let crossings = b.windows(2).filter(|p| (p[0] < 0) != (p[1] < 0)).count();
                (peak, crossings as f64 / (step - 1) as f64)
            })
            .collect();
        let loudest = buckets.iter().map(|b| b.0).max()?;
        let hissing: Vec<bool> = buckets
            .iter()
            .map(|&(peak, rate)| {
                peak >= HISS_FLOOR.max(loudest / HISS_SHARE) && rate >= HISS_CROSSINGS
            })
            .collect();
        let at = |i: usize| self.off + (first + i * step) as f64 / RATE;
        let mut runs = Vec::new();
        let mut i = 0;
        while i < hissing.len() {
            if !hissing[i] {
                i += 1;
                continue;
            }
            let mut j = i;
            while j + 1 < hissing.len() && (hissing[j + 1] || hissing.get(j + 2) == Some(&true)) {
                j += 1;
            }
            runs.push((at(i), at(j + 1)));
            i = j + 1;
        }
        let away = |(a, b): (f64, f64)| {
            if t < a {
                a - t
            } else if t > b {
                t - b
            } else {
                0.0
            }
        };
        runs.into_iter()
            .filter(|&(a, b)| b - a >= HISS_MIN - 1e-9 && away((a, b)) <= PART_REACH)
            .min_by(|&p, &q| away(p).total_cmp(&away(q)))
    }

    fn peaks(&self) -> &[u8] {
        self.wave
            .chans
            .first()
            .map(Vec::as_slice)
            .unwrap_or_default()
    }

    fn at(&self, t: f64) -> i64 {
        let i = ((t - self.off) * self.wave.hz) as i64;
        if i < 0 || i >= self.peaks().len() as i64 {
            return -1;
        }
        i
    }

    /// Where two touching words part: the start of the quietest 5 ms in the valley at or downhill of `t`, within
    /// [`PART_REACH`]; `None` in a stretch that stays loud, or already at the quietest.
    pub fn parting(&self, t: f64) -> Option<f64> {
        let i = self.at(t);
        if i < 0 {
            return None;
        }
        let peaks = self.peaks();
        let level = |j: i64| i32::from(peaks[j as usize]);
        let reach = (PART_REACH * self.wave.hz).round() as i64;
        let lo = (i - reach).max(0);
        let hi = (i + reach).min(peaks.len() as i64 - 1);
        let loudest = (lo..=hi).map(level).max()?;
        // Nothing in reach to tell a word from the room by.
        if loudest < 8 {
            return None;
        }
        let quiet = |j: i64| level(j) * 2 < loudest;
        // Each step no louder than the last (a byte of give), at most two along a loud stretch that does not fall.
        let seed = if quiet(i) {
            Some(i)
        } else {
            [-1i64, 1]
                .into_iter()
                .filter_map(|dir| {
                    let (mut j, mut prev, mut flat) = (i, level(i), 0);
                    loop {
                        j += dir;
                        if j < lo || j > hi || level(j) > prev + 1 {
                            return None;
                        }
                        if quiet(j) {
                            return Some(j);
                        }
                        if level(j) >= prev {
                            flat += 1;
                            if flat > 2 {
                                return None;
                            }
                        }
                        prev = level(j);
                    }
                })
                .min_by_key(|j| (j - i).abs())
        }?;
        let (mut from, mut to) = (seed, seed);
        while from > lo && quiet(from - 1) {
            from -= 1;
        }
        while to < hi && quiet(to + 1) {
            to += 1;
        }
        let floor = (from..=to).map(level).min()?;
        let best = (0..=reach)
            .flat_map(|d| [i - d, i + d])
            .find(|&j| j >= from && j <= to && level(j) <= floor + 1)?;
        if best == i {
            return None;
        }
        Some(self.off + best as f64 / self.wave.hz)
    }

    pub fn peak_between(&self, from: f64, to: f64) -> Option<i32> {
        let peaks = self.peaks();
        let lo = ((from - self.off) * self.wave.hz).floor().max(0.0) as usize;
        let hi = ((to - self.off) * self.wave.hz).ceil().max(0.0) as usize;
        peaks
            .get(lo..hi.min(peaks.len()))?
            .iter()
            .map(|peak| i32::from(*peak))
            .max()
    }

    pub fn floor(&self, t: f64) -> u8 {
        let i = self.at(t);
        if i < 0 {
            return u8::MAX;
        }
        let peaks = self.peaks();
        let reach = (ENVELOPE_WINDOW * self.wave.hz) as usize;
        let (lo, hi) = (
            i as usize - (i as usize).min(reach),
            (i as usize + reach).min(peaks.len()),
        );
        let mut window: Vec<u8> = peaks[lo..hi].to_vec();
        window.sort_unstable();
        if window.is_empty() {
            return u8::MAX;
        }
        let quiet = u16::from(window[window.len() / 5]);
        (quiet * 3).max(quiet + 8).min(u16::from(u8::MAX)) as u8
    }

    fn sound(&self, i: i64, thr: u8) -> bool {
        let peaks = self.peaks();
        (0..peaks.len() as i64).contains(&i) && peaks[i as usize] >= thr
    }

    /// The word's own peak less [`EDGE_TAIL_DB`], never under the room.
    fn tail_level(&self, i0: i64, i1: i64) -> u8 {
        let peaks = self.peaks();
        let (start, end) = (
            i0.max(0) as usize,
            (i1.max(0) as usize).min(peaks.len().saturating_sub(1)),
        );
        let peak = peaks[start..=end].iter().copied().max().unwrap_or(0);
        // The envelope is linear, so EDGE_TAIL_DB under the peak is a factor of it.
        let thr = (f64::from(peak) * 10f64.powf(-EDGE_TAIL_DB / 20.0)).round() as i16;
        let room = self.floor(
            self.off + f64::from(i32::try_from(i0.max(0)).unwrap_or(i32::MAX)) / self.wave.hz,
        );
        thr.max(i16::from(room)).clamp(0, 255) as u8
    }

    pub fn end_after(&self, w: &AlignedWord, limit: f64) -> f64 {
        if limit <= w.e {
            // The fence has no width: the aligner's time is all there is, and the sound is never asked.
            return w.e;
        }
        let (i0, i1) = (self.at(w.s), self.at(w.e));
        if i0 < 0 || i1 < 0 {
            return (w.e + WORD_PAD).min(limit);
        }
        let lim = self.at(limit);
        let lim = if lim < 0 {
            self.peaks().len() as i64 - 1
        } else {
            lim
        };

        let thr = self.tail_level(i0, i1);
        let tail_end = (i1 + (EDGE_TAIL_MAX * self.wave.hz) as i64).min(lim);
        // A dip of up to TAIL_DIP buckets does not end the tail: a voice's 5 ms envelope ripples.
        let mut end = i1;
        while end < tail_end && (end..=end + TAIL_DIP).any(|k| self.sound(k, thr)) {
            end += 1;
        }
        // Into the first trough after the word, not the reach's quietest moment: what follows it belongs to the cut.
        let mut best = end;
        let trough_end = (end + (TROUGH_REACH * self.wave.hz) as i64).min(lim);
        for k in end..=trough_end {
            let (here, low) = (self.peaks()[k as usize], self.peaks()[best as usize]);
            if here < low {
                best = k;
            } else if rises(here, low) {
                break;
            }
        }
        // On the trough's floor, unpadded: a tail fades into it (a start keeps its pad: an onset is sharp).
        limit.min((self.off + best as f64 / self.wave.hz).max(w.e))
    }

    /// The same toward a word that starts again; `limit` is the last dropped word's end, never reached.
    pub fn start_before(&self, w: &AlignedWord, limit: f64) -> f64 {
        if limit >= w.s {
            return w.s;
        }
        let (i0, i1) = (self.at(w.s), self.at(w.e));
        if i0 < 0 || i1 < 0 {
            return (w.s - WORD_PAD).max(limit);
        }
        let lim = self.at(limit);
        let lim = if lim < 0 { 0 } else { lim };

        let thr = self.tail_level(i0, i1);
        let tail_start = (i0 - (EDGE_TAIL_MAX * self.wave.hz) as i64).max(lim);
        let mut start = i0;
        while start > tail_start && (start - 1 - TAIL_DIP..start).any(|k| self.sound(k, thr)) {
            start -= 1;
        }
        let mut best = start;
        // The pad never reaches back into the sound before the trough.
        let mut wall: Option<i64> = None;
        let trough_start = (start - (TROUGH_REACH * self.wave.hz) as i64).max(lim);
        for k in (trough_start..=start).rev() {
            let (here, low) = (self.peaks()[k as usize], self.peaks()[best as usize]);
            if here < low {
                best = k;
            } else if rises(here, low) {
                wall = Some(k);
                break;
            }
        }
        let floor = self.off + best as f64 / self.wave.hz;
        // EDGE_PAD ahead of the floor only where there is a trough, and never past the sound on its far side.
        let padded = if best < start {
            let held = wall.map_or(f64::MIN, |k| self.off + (k + 1) as f64 / self.wave.hz);
            (floor - EDGE_PAD).max(held)
        } else {
            floor
        };
        limit.max(padded.min(w.s))
    }

    /// The second a voice comes back after `word` ([`SOUND_BACK_BUCKETS`] over [`Self::floor`] and within
    /// [`BREATH_VOICE_DB`] of its peak), else `limit`; a second outside this recording answers `from`.
    pub fn quiet_until(&self, word: &AlignedWord, from: f64, limit: f64) -> f64 {
        let (start, last) = (self.at(from), self.at(limit));
        if start < 0 {
            return from;
        }
        let last = if last < 0 {
            self.peaks().len() as i64 - 1
        } else {
            last
        };
        let peak = self.peak_between(word.s, word.e).unwrap_or(0);
        let voice = (f64::from(peak) * 10f64.powf(-BREATH_VOICE_DB / 20.0))
            .round()
            .clamp(0.0, 255.0) as u8;
        let room = self.floor(from);
        let loud = room.max(voice);
        let mut run = 0;
        for k in start..=last {
            if self.sound(k, loud) {
                run += 1;
                if run >= SOUND_BACK_BUCKETS {
                    // Back to where that voice rose out of the room: its onset is part of it.
                    let mut onset = k + 1 - SOUND_BACK_BUCKETS;
                    while onset > start && self.sound(onset - 1, room) {
                        onset -= 1;
                    }
                    return (self.off + onset as f64 / self.wave.hz).clamp(from, limit);
                }
            } else {
                run = 0;
            }
        }
        limit
    }

    /// Where the sound starting at `from` first stops for [`PAUSE_SECONDS`] (its first bucket under the room's
    /// floor), else `limit`; `limit` outside this recording.
    pub fn sound_ends_by(&self, from: f64, limit: f64) -> f64 {
        let (first, last) = (self.at(from), self.at(limit));
        if first < 0 || last < 0 {
            return limit;
        }
        let room = self.floor(from);
        let need = (PAUSE_SECONDS * self.wave.hz).ceil() as i64;
        let mut quiet = 0i64;
        for k in first..=last {
            if self.sound(k, room) {
                quiet = 0;
            } else {
                quiet += 1;
                if quiet >= need {
                    return (self.off + (k + 1 - quiet) as f64 / self.wave.hz).clamp(from, limit);
                }
            }
        }
        limit
    }

    pub fn end_before(&self, t: f64) -> f64 {
        let i = self.at(t);
        if i < 0 {
            return t;
        }
        let thr = self.floor(t);
        let limit = (EDGE_REACH * self.wave.hz) as i64;

        let mut j = i;
        while j >= 0 && i - j <= limit && self.sound(j, thr) {
            j -= 1;
        }
        while j >= 0 && i - j <= limit && !self.sound(j, thr) {
            j -= 1;
        }
        if j < 0 || i - j > limit {
            return t;
        }
        self.off + (j + 1) as f64 / self.wave.hz + EDGE_PAD
    }

    pub fn start_at(&self, t: f64) -> f64 {
        let i = self.at(t);
        if i < 0 {
            return t;
        }
        let thr = self.floor(t);
        let limit = (EDGE_REACH * self.wave.hz) as i64;

        let mut j = i;
        if !self.sound(i, thr) {
            // Back over a quiet short enough to be a late stamp's tail.
            let late = (LATE_STAMP * self.wave.hz) as i64;
            while j > 0 && i - j <= late && !self.sound(j - 1, thr) {
                j -= 1;
            }
            if j == 0 || !self.sound(j - 1, thr) {
                return t;
            }
        }
        while j > 0 && i - j <= limit && self.sound(j - 1, thr) {
            j -= 1;
        }
        if i - j > limit {
            return t;
        }
        (self.off).max(self.off + j as f64 / self.wave.hz - EDGE_PAD)
    }
}

/// A boundary with no sound asked of it (§F1.11).
fn touching(words: &[AlignedWord], t: f64) -> bool {
    words.iter().any(|w| (w.e - t).abs() <= TOUCH) && words.iter().any(|w| (w.s - t).abs() <= TOUCH)
}

fn last_word(words: &[AlignedWord], t: f64) -> Option<&AlignedWord> {
    words
        .iter()
        .filter(|w| w.e <= t)
        .max_by(|a, b| a.e.total_cmp(&b.e))
}

fn words_between(words: &[AlignedWord], from: f64, to: f64) -> bool {
    words.iter().any(|w| w.s > from && w.s < to)
}

/// The word starting closest to `t`, within one [`WORD_PAD`].
fn word_at(words: &[AlignedWord], t: f64) -> Option<&AlignedWord> {
    words
        .iter()
        .filter(|w| (w.s - t).abs() <= WORD_PAD)
        .min_by(|a, b| (a.s - t).abs().total_cmp(&(b.s - t).abs()))
}

/// Other recordings' rows count: a mark cannot resume over somebody else's sentence.
fn spoken_between(spoken: &[(f64, f64)], from: f64, to: f64) -> bool {
    spoken.iter().any(|(s, e)| *e > from && *s < to)
}

fn hiss_first(word: &str) -> bool {
    let mut letters = word.chars();
    match letters.next() {
        Some('s' | 'z' | 'x' | 'ß') => true,
        Some('c') => matches!(letters.next(), Some('e' | 'i' | 'y')),
        _ => false,
    }
}

fn hiss_last(word: &str) -> bool {
    word.ends_with(['s', 'z', 'x', 'ß']) || word.ends_with("sch") || word.ends_with("ce")
}

/// A hiss shared by both words parts in its middle; one word's hiss goes whole to its side. `keep_after`: the word
/// after `t` is kept. The edge never moves to take in more of a dropped word.
fn hiss_parting(edges: &Edges, words: &[AlignedWord], t: f64, keep_after: bool) -> Option<f64> {
    let before = words.iter().rfind(|w| (w.e - t).abs() <= TOUCH)?;
    let after = words.iter().find(|w| (w.s - t).abs() <= TOUCH)?;
    let (ends, starts) = (hiss_last(&before.word), hiss_first(&after.word));
    if !ends && !starts {
        return None;
    }
    let (a, b) = edges.hiss(t)?;
    let at = match (ends, starts, keep_after) {
        (true, true, _) => (a + b) / 2.0,
        // The hiss is the word before's: kept → the clip ends after it; dropped → the clip resumes after it.
        (true, false, _) => b.max(t),
        // The word after's: dropped → the clip ends before it; kept → the clip resumes before it.
        _ => a.min(t),
    };
    ((at - t).abs() > 1e-9).then_some(at)
}

/// Under this share of its letters' time at the speaker's pace a word is squeezed; [`crate::retime`] times it again.
pub const SQUEEZED_SHARE: f64 = 0.35;
/// A shorter word ("die", "the") fits one 80 ms aligner step and is no evidence of a misplaced boundary.
pub const SQUEEZED_MIN_LETTERS: usize = 4;
pub const PACE_REACH_SECONDS: f64 = 30.0;

/// Median seconds per letter (or character) of the words within [`PACE_REACH_SECONDS`]: any language, any speaker.
pub fn pace(words: &[AlignedWord], t: f64) -> Option<f64> {
    let mut each: Vec<f64> = words
        .iter()
        .filter(|w| (w.s - t).abs() <= PACE_REACH_SECONDS)
        .filter_map(|w| {
            let letters = crate::word_list::bare(&w.word).chars().count();
            (letters >= 2 && w.e > w.s).then(|| (w.e - w.s) / letters as f64)
        })
        .collect();
    if each.len() < 5 {
        return None;
    }
    each.sort_by(f64::total_cmp);
    Some(each[each.len() / 2])
}

fn hiss_note(was: f64, at: f64) -> String {
    format!(
        ">>> {}: the cut moves {:+.0} ms to where the two words part in the hiss between them",
        mm_ss(at),
        (at - was) * 1000.0
    )
}

fn parting_note(was: f64, at: f64) -> String {
    format!(
        ">>> {}: the cut moves {:+.0} ms to where the two words part, off the aligner's boundary",
        mm_ss(at),
        (at - was) * 1000.0
    )
}

/// S1–S7: every mark's two edges moved onto the sound.
pub fn place_edges<'a>(
    marks: Vec<Retake>,
    words: &[AlignedWord],
    mut edge_of: impl FnMut(f64) -> Option<&'a Edges>,
    spoken: &[(f64, f64)],
) -> (Vec<Retake>, Vec<String>) {
    let mut notes = Vec::new();
    let marks = marks
        .into_iter()
        .map(|mut mark| {
            if !words.is_empty() {
                if let Some(w) = last_word(words, mark.s).filter(|w| w.e < mark.s) {
                    let before = mark.s;
                    let mut s = (w.e + WORD_PAD).min(before);
                    if let Some(e) = edge_of(w.e) {
                        s = e.end_after(w, before);
                    }
                    mark.s = s;
                    notes.push(format!(
                        ">>> {}: the cut ends {:.2}s earlier, after the last word that stays",
                        mm_ss(mark.s),
                        before - s
                    ));
                } else if touching(words, mark.s) {
                    // Touching words part where the sound does: in the hiss at the boundary, else the quietest moment.
                    if let Some(e) = edge_of(mark.s) {
                        if let Some(at) = hiss_parting(e, words, mark.s, false) {
                            notes.push(hiss_note(mark.s, at));
                            mark.s = at;
                        } else if let Some(at) = e.parting(mark.s) {
                            notes.push(parting_note(mark.s, at));
                            mark.s = at;
                        }
                    }
                }
                if mark.again > mark.e && !words_between(words, mark.e, mark.again) {
                    let mut to = (mark.again - WORD_PAD).max(mark.e);
                    if let Some(w) = word_at(words, mark.again) {
                        if let Some(e) = edge_of(mark.again) {
                            to = e.start_before(w, mark.e);
                        }
                    }
                    if to > mark.to {
                        notes.push(format!(
                            ">>> {}: the cut resumes at {}, just before the retake's first word",
                            mm_ss(mark.s),
                            mm_ss(to)
                        ));
                        mark.to = to;
                    }
                }
                if mark.to > mark.s && touching(words, mark.to) {
                    if let Some(e) = edge_of(mark.to) {
                        let hissed =
                            hiss_parting(e, words, mark.to, true).filter(|at| *at > mark.s);
                        if let Some(at) = hissed {
                            notes.push(hiss_note(mark.to, at));
                            mark.to = at;
                        } else if let Some(at) = e.parting(mark.to).filter(|at| *at > mark.s) {
                            notes.push(parting_note(mark.to, at));
                            mark.to = at;
                        }
                    }
                }
                return mark;
            }

            if let Some(e) = edge_of(mark.s) {
                let s = e.end_before(mark.s);
                if s != mark.s {
                    let before = mark.s;
                    notes.push(format!(
                        ">>> {}: the cut ends {:.2}s earlier, where the sound before it stops",
                        mm_ss(s),
                        before - s
                    ));
                    mark.s = s;
                }
            }
            if mark.again > 0.0 && !spoken_between(spoken, mark.e, mark.again) {
                let mut to = mark.again;
                if let Some(e) = edge_of(mark.again) {
                    to = e.start_at(mark.again).clamp(mark.e, mark.again);
                }
                if to > mark.to {
                    notes.push(format!(
                        ">>> {}: the cut resumes at {}, where the retake starts to sound",
                        mm_ss(mark.s),
                        mm_ss(to)
                    ));
                    mark.to = to;
                }
            }
            mark
        })
        .collect();
    (marks, notes)
}
