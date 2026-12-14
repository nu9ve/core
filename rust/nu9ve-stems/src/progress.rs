//! Demucs' progress bars, read from its output.
//!
//! The command line draws a tqdm bar per model of the bag and per shift, over the audio's chunks,
//! in seconds of audio (`5.85/17.549999999999997 [00:17<00:35,  2.99s/seconds]`). Before that,
//! stdout says how many models there are (`Selected model is a bag of 4 models.`). A first run may
//! also draw PyTorch's download bar, in bytes (`9.62M/80.2M [00:00<00:01, 50.4MB/s]`). tqdm redraws
//! a bar with `\r`, so the output is cut at `\r` as well as `\n`.
use crate::request::Request;

/// What the output says, as it changes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Event {
    /// Loading the engine and the model, downloading its weights the first time. Only the worker
    /// says so (`nu9ve-stems-worker-v1`); the Demucs command line has no such line.
    Loading,
    /// A model's weights are downloading: how much of that file, 0 to 1. Only the Demucs command
    /// line draws it.
    Downloading { fraction: f64 },
    /// How much of the whole separation is done, 0 to 1, every bar counted. Never goes down.
    Separating { fraction: f64 },
    /// Writing the stems. Only the worker says so.
    Writing,
}

/// What a bar counts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BarKind {
    /// Seconds of audio: a separation pass.
    Separating,
    /// Bytes: a download.
    Downloading,
    /// Anything else.
    Other,
}

/// One drawing of a tqdm bar.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bar {
    /// Done, 0 to 1: `n/total` when both are plain numbers, else the percentage.
    pub fraction: f64,
    pub kind: BarKind,
}

/// Reads one drawing of a tqdm bar: `<pct>%|<bar>| <n>/<total> [<elapsed><<remaining>, <rate>]`.
pub fn parse_bar(text: &str) -> Option<Bar> {
    let mark = text.find("%|")?;
    let percent: f64 = text[..mark].split_whitespace().next_back()?.parse().ok()?;
    let after = &text[mark + 2..];
    let rest = &after[after.find('|')? + 1..];
    let counts = rest.split_whitespace().next().unwrap_or_default();
    let ratio = counts.split_once('/').and_then(|(n, total)| {
        let (n, total) = (n.parse::<f64>().ok()?, total.parse::<f64>().ok()?);
        (total > 0.0 && n.is_finite() && total.is_finite()).then_some(n / total)
    });
    let rate = rest
        .find('[')
        .map(|start| &rest[start..])
        .unwrap_or_default();
    let kind = if rate.contains("seconds") {
        BarKind::Separating
    } else if rate.contains("B/s") {
        BarKind::Downloading
    } else {
        BarKind::Other
    };
    let fraction = ratio.unwrap_or(percent / 100.0);
    fraction.is_finite().then_some(Bar {
        fraction: fraction.clamp(0.0, 1.0),
        kind,
    })
}

/// Longest unfinished piece of output kept while waiting for its end.
const PENDING_LIMIT: usize = 64 * 1024;

/// Turns Demucs' output, as it arrives, into [`Event`]s.
#[derive(Clone, Debug)]
pub struct Tqdm {
    passes: usize,
    bars: usize,
    finished: usize,
    current: f64,
    /// The current bar reached 100 %; the next drawing below that is the next bar.
    done: bool,
    reported: f64,
    downloaded: Option<f64>,
    seen: u64,
    pending: Vec<u8>,
    /// The pending drawing was already read, before its end arrived.
    read_early: bool,
}

impl Tqdm {
    /// `models` in the bag, `passes` (shifts) per model: one bar each.
    pub fn new(models: usize, passes: usize) -> Self {
        let passes = passes.max(1);
        Self {
            passes,
            bars: models.max(1) * passes,
            finished: 0,
            current: 0.0,
            done: false,
            reported: 0.0,
            downloaded: None,
            seen: 0,
            pending: Vec::new(),
            read_early: false,
        }
    }

    /// The bars a request draws ([`Request::bars`]).
    pub fn for_request(request: &Request) -> Self {
        Self::new(request.model.bag(), request.passes())
    }

    /// The whole separation, 0 to 1.
    pub fn fraction(&self) -> f64 {
        self.reported
    }

    /// How many bar drawings it has read: when this grows, Demucs is working.
    pub fn seen(&self) -> u64 {
        self.seen
    }

    /// Reads the next bytes of output and answers the last event they changed, if any.
    pub fn feed(&mut self, bytes: &[u8]) -> Option<Event> {
        self.pending.extend_from_slice(bytes);
        let mut event = None;
        let mut start = 0;
        let pending = std::mem::take(&mut self.pending);
        for (index, byte) in pending.iter().enumerate() {
            if *byte == b'\r' || *byte == b'\n' {
                if !std::mem::take(&mut self.read_early) {
                    event = self.segment(&pending[start..index]).or(event);
                }
                start = index + 1;
            }
        }
        let mut rest = pending[start..].to_vec();
        // tqdm writes a whole drawing and flushes, and the `\r` that ends it comes with the next
        // one: read it now, and not again when its end arrives.
        if !self.read_early && rest.ends_with(b"]") {
            event = self.segment(&rest).or(event);
            self.read_early = true;
        }
        if rest.len() > PENDING_LIMIT {
            rest.clear();
            self.read_early = false;
        }
        self.pending = rest;
        event
    }

    fn segment(&mut self, bytes: &[u8]) -> Option<Event> {
        let text = String::from_utf8_lossy(bytes);
        if let Some(models) = bag_size(&text) {
            self.bars = models.max(1) * self.passes;
            return None;
        }
        let bar = parse_bar(&text)?;
        match bar.kind {
            BarKind::Separating => self.separating(bar.fraction),
            BarKind::Downloading => {
                self.seen += 1;
                if self.downloaded == Some(bar.fraction) {
                    return None;
                }
                self.downloaded = Some(bar.fraction);
                Some(Event::Downloading {
                    fraction: bar.fraction,
                })
            }
            BarKind::Other => None,
        }
    }

    fn separating(&mut self, fraction: f64) -> Option<Event> {
        self.seen += 1;
        if self.done {
            if fraction >= 1.0 {
                // tqdm draws the last state again when it closes.
                return None;
            }
            self.done = false;
            self.current = fraction;
        } else if fraction + 1e-9 < self.current {
            // A new bar began before the last one was seen at 100 %.
            self.finished += 1;
            self.current = fraction;
        } else {
            self.current = fraction;
        }
        if self.current >= 1.0 {
            self.finished += 1;
            self.done = true;
            self.current = 0.0;
        }
        let whole = ((self.finished as f64 + self.current) / self.bars as f64).min(1.0);
        if whole > self.reported {
            self.reported = whole;
            return Some(Event::Separating { fraction: whole });
        }
        None
    }
}

/// `Selected model is a bag of 4 models. You will see that many progress bars per track.`
fn bag_size(text: &str) -> Option<usize> {
    let rest = &text[text.find("is a bag of ")? + "is a bag of ".len()..];
    rest.split_whitespace().next()?.parse().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A real run of Demucs 4.0.0, `-n htdemucs --shifts 2`, on 12 s of a synthetic tone.
    const SHIFTS_TWO: &[u8] = include_bytes!("../tests/data/demucs-4.0.0-htdemucs-shifts2.log");

    fn separating(events: &[Event]) -> Vec<f64> {
        events
            .iter()
            .filter_map(|event| match event {
                Event::Separating { fraction } => Some((fraction * 1000.0).round() / 1000.0),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn reads_drawings_of_both_kinds() {
        let separation = parse_bar(
            " 33%|█████                | 5.85/17.549999999999997 [00:17<00:35,  2.99s/seconds]",
        )
        .unwrap();
        assert_eq!(separation.kind, BarKind::Separating);
        assert!((separation.fraction - 5.85 / 17.549999999999997).abs() < 1e-12);
        let start =
            parse_bar("  0%|          | 0.0/17.549999999999997 [00:00<?, ?seconds/s]").unwrap();
        assert_eq!(start.kind, BarKind::Separating);
        assert_eq!(start.fraction, 0.0);
        let download = parse_bar(" 12%|█▏        | 9.62M/80.2M [00:00<00:01, 50.4MB/s]").unwrap();
        assert_eq!(download.kind, BarKind::Downloading);
        assert_eq!(download.fraction, 0.12, "a scaled count falls back to %");
        assert_eq!(
            parse_bar(" 50%|█████     | 5/10 [00:01<00:01, 4.2it/s]")
                .unwrap()
                .kind,
            BarKind::Other
        );
        assert_eq!(parse_bar("Separating track in.wav"), None);
        assert_eq!(parse_bar("100%"), None);
    }

    #[test]
    fn a_real_run_with_two_shifts_counts_two_bars() {
        let mut tqdm = Tqdm::new(1, 2);
        let mut events = Vec::new();
        events.extend(tqdm.feed(SHIFTS_TWO));
        // One feed answers only the last change.
        assert_eq!(separating(&events), [1.0]);

        let mut tqdm = Tqdm::new(1, 2);
        let events: Vec<Event> = SHIFTS_TWO
            .chunks(1)
            .filter_map(|byte| tqdm.feed(byte))
            .collect();
        assert_eq!(separating(&events), [0.167, 0.333, 0.5, 0.667, 0.833, 1.0]);
        assert_eq!(tqdm.fraction(), 1.0);
        assert_eq!(tqdm.seen(), 10);
    }

    #[test]
    fn the_bag_line_wins_over_the_guess() {
        // Guessed one model; Demucs says four.
        let mut tqdm = Tqdm::new(1, 1);
        let mut events = Vec::new();
        events.extend(tqdm.feed(
            b"Selected model is a bag of 4 models. You will see that many progress bars per track.\n",
        ));
        let bar = |n: f64| {
            format!(
                "\r{:>3}%|##| {n}/10.0 [00:01<00:01, 3.1seconds/s]",
                n * 10.0
            )
        };
        for _ in 0..4 {
            for n in [0.0, 5.0, 10.0, 10.0] {
                events.extend(tqdm.feed(bar(n).as_bytes()));
            }
            events.extend(tqdm.feed(b"\n"));
        }
        assert_eq!(
            separating(&events),
            [0.125, 0.25, 0.375, 0.5, 0.625, 0.75, 0.875, 1.0]
        );
    }

    #[test]
    fn a_bar_that_restarts_without_100_counts_once() {
        let mut tqdm = Tqdm::new(2, 1);
        let mut events = Vec::new();
        for drawing in [
            "\r 50%|#| 5.0/10.0 [00:01<00:01, 3.1seconds/s]",
            "\r 90%|#| 9.0/10.0 [00:01<00:01, 3.1seconds/s]",
            "\r  0%|#| 0.0/10.0 [00:00<?, ?seconds/s]",
            "\r 50%|#| 5.0/10.0 [00:01<00:01, 3.1seconds/s]",
        ] {
            events.extend(tqdm.feed(drawing.as_bytes()));
        }
        assert_eq!(separating(&events), [0.25, 0.45, 0.5, 0.75]);
    }

    #[test]
    fn downloads_are_reported_apart_and_never_move_the_separation() {
        let mut tqdm = Tqdm::new(1, 1);
        let output = "Downloading: \"https://example.invalid/model.th\" to /cache/model.th\n\
                      \r  0%|          | 0.00/80.2M [00:00<?, ?B/s]\
                      \r 50%|#####     | 40.1M/80.2M [00:01<00:01, 40.1MB/s]\
                      \r100%|##########| 80.2M/80.2M [00:02<00:00, 40.1MB/s]\n";
        let events: Vec<Event> = output
            .as_bytes()
            .chunks(7)
            .filter_map(|chunk| tqdm.feed(chunk))
            .collect();
        assert_eq!(
            events,
            [
                Event::Downloading { fraction: 0.0 },
                Event::Downloading { fraction: 0.5 },
                Event::Downloading { fraction: 1.0 }
            ]
        );
        assert_eq!(tqdm.fraction(), 0.0);
    }

    #[test]
    fn more_bars_than_expected_stop_at_one() {
        let mut tqdm = Tqdm::new(1, 1);
        for _ in 0..3 {
            tqdm.feed(b"\r  0%|#| 0.0/4.0 [00:00<?, ?seconds/s]");
            tqdm.feed(b"\r100%|#| 4.0/4.0 [00:01<00:00, 3.1seconds/s]\n");
        }
        assert_eq!(tqdm.fraction(), 1.0);
    }

    #[test]
    fn junk_is_ignored_and_kept_short() {
        let mut tqdm = Tqdm::new(1, 1);
        assert_eq!(tqdm.feed(&vec![b'x'; PENDING_LIMIT + 10]), None);
        assert_eq!(tqdm.feed(b"\xff\xfe%| not a bar ]\n"), None);
        assert_eq!(
            tqdm.feed(b"\r 50%|#| 2.0/4.0 [00:01<00:01, 3.1seconds/s]"),
            Some(Event::Separating { fraction: 0.5 })
        );
    }
}
