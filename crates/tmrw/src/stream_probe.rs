//! `tmrw doctor stream <file>` reads the timestamps the chain of a streamed answer left
//! (`TMRW_STREAM_PROBE`, see [`tmrw_provider::probe`]); `tmrw doctor stream <url> [seconds]` is the
//! other end: it reads a stream of the daemon as a browser would, through whatever stands in the
//! way (a proxy), and tells how the pieces arrived. The URL needs a device token in
//! `TMRW_WEB_TOKEN` (`tmrw web pair --token <name>`).

use std::io::Write;
use std::time::{Duration, Instant};

use tmrw_provider::probe::{self, Stage};

/// The stages one piece goes through in order; `thinking`, `render` and `tool` hang off it and have no gap of their own.
const CHAIN: [Stage; 9] = [
    Stage::Turn,
    Stage::Ready,
    Stage::Sent,
    Stage::Provider,
    Stage::Core,
    Stage::Heard,
    Stage::Flush,
    Stage::Write,
    Stage::Client,
];
/// A silence of at least this long, followed by pieces that come together, is a buffered stream.
const STALL: Duration = Duration::from_secs(1);
/// Pieces this close to each other came together.
const TOGETHER: Duration = Duration::from_millis(20);
/// How many pieces make a burst after a stall.
const BURST: usize = 3;
/// The pieces that must have flowed before a stall for the burst after it to count: the pieces that
/// open an answer come together after the silence of the model, whatever stands in the way.
const FLOWING: usize = 5;
/// A stream whose pieces come this far apart, in the middle, is held back, even without a burst.
const SLUGGISH: Duration = Duration::from_millis(500);

/// The pieces seen at one stage: when (micros from the start of the run) and how big.
#[derive(Default)]
pub struct Series {
    pieces: Vec<(u128, usize)>,
}

impl Series {
    pub fn push(&mut self, micros: u128, bytes: usize) {
        self.pieces.push((micros, bytes));
    }

    fn gaps(&self) -> Vec<u128> {
        let mut at: Vec<u128> = self.pieces.iter().map(|(at, _)| *at).collect();
        at.sort_unstable();
        at.windows(2).map(|pair| pair[1] - pair[0]).collect()
    }

    /// The times a silence of [`STALL`] ended with [`BURST`] pieces or more in a breath.
    pub fn bursts(&self) -> usize {
        let mut at: Vec<u128> = self.pieces.iter().map(|(at, _)| *at).collect();
        at.sort_unstable();
        let (stall, together) = (STALL.as_micros(), TOGETHER.as_micros());
        let mut bursts = 0;
        let mut i = 1;
        while i < at.len() {
            if i >= FLOWING && at[i] - at[i - 1] >= stall {
                let mut run = 1;
                while i + run < at.len() && at[i + run] - at[i + run - 1] <= together {
                    run += 1;
                }
                if run >= BURST {
                    bursts += 1;
                }
                i += run;
            } else {
                i += 1;
            }
        }
        bursts
    }

    /// The pieces come further apart than the daemon sends them (every 50 ms): something holds them.
    pub fn sluggish(&self) -> bool {
        let mut gaps = self.gaps();
        gaps.sort_unstable();
        gaps.len() >= 2 && gaps[gaps.len() / 2] >= SLUGGISH.as_micros()
    }

    fn first(&self) -> Option<u128> {
        self.pieces.iter().map(|(at, _)| *at).min()
    }

    fn last(&self) -> Option<u128> {
        self.pieces.iter().map(|(at, _)| *at).max()
    }

    fn line(&self, name: &str, start: u128) -> String {
        let mut gaps = self.gaps();
        gaps.sort_unstable();
        let pick = |share: f64| {
            gaps.get(((gaps.len() as f64 * share) as usize).min(gaps.len().saturating_sub(1)))
                .copied()
                .unwrap_or(0)
        };
        let ms = |micros: u128| micros as f64 / 1000.0;
        format!(
            "{name:<9}{:>7}{:>9}{:>11.1}{:>10.1}{:>9.1}{:>9.1}{:>9.1}{:>8}",
            self.pieces.len(),
            self.pieces.iter().map(|(_, bytes)| bytes).sum::<usize>(),
            ms(self.first().unwrap_or(start).saturating_sub(start)),
            ms(pick(0.5)),
            ms(pick(0.95)),
            ms(gaps.last().copied().unwrap_or(0)),
            ms(self.last().unwrap_or(start).saturating_sub(start)),
            self.bursts(),
        )
    }
}

const HEAD: &str =
    "stage     pieces    bytes  first(ms)  gap p50  gap p95  gap max  last(ms)  bursts";

/// What the lines of a probe file say, stage by stage, and what each stage adds to the one before.
pub fn report(text: &str) -> String {
    let mut series: Vec<(Stage, Series)> = Stage::ALL
        .into_iter()
        .map(|stage| (stage, Series::default()))
        .collect();
    for line in text.lines() {
        let mut words = line.split_whitespace();
        let (Some(micros), Some(_pid), Some(stage), Some(bytes)) =
            (words.next(), words.next(), words.next(), words.next())
        else {
            continue;
        };
        let (Ok(micros), Some(stage), Ok(bytes)) = (
            micros.parse::<u128>(),
            Stage::parse(stage),
            bytes.parse::<usize>(),
        ) else {
            continue;
        };
        if let Some((_, series)) = series.iter_mut().find(|(known, _)| *known == stage) {
            series.push(micros, bytes);
        }
    }
    series.retain(|(_, series)| !series.pieces.is_empty());
    let Some(start) = series.iter().filter_map(|(_, series)| series.first()).min() else {
        return "no mark: run the daemon with TMRW_STREAM_PROBE=<file> and stream an answer\n"
            .into();
    };
    let mut out = format!("{HEAD}\n");
    for (stage, series) in &series {
        out.push_str(&series.line(stage.name(), start));
        out.push('\n');
    }
    out.push_str("\nwhat each stage adds (ms):  first piece / last piece\n");
    let chained: Vec<&(Stage, Series)> = series
        .iter()
        .filter(|(stage, _)| CHAIN.contains(stage))
        .collect();
    for pair in chained.windows(2) {
        let ms = |micros: Option<u128>, before: Option<u128>| match (micros, before) {
            (Some(at), Some(before)) => format!("{:+.1}", (at as f64 - before as f64) / 1000.0),
            _ => "?".into(),
        };
        out.push_str(&format!(
            "  {} -> {}: {} / {}\n",
            pair[0].0.name(),
            pair[1].0.name(),
            ms(pair[1].1.first(), pair[0].1.first()),
            ms(pair[1].1.last(), pair[0].1.last()),
        ));
    }
    if let Some((_, client)) = series.iter().find(|(stage, _)| *stage == Stage::Client) {
        out.push_str(&verdict(client, false));
    }
    out
}

fn verdict(arrivals: &Series, compressed: bool) -> String {
    if compressed {
        return "\nthe stream is compressed on the way: a compressor keeps the bytes of an event stream until its window is full, so the pieces come late and together. Turn the compression of the proxy off for /api/*\n".into();
    }
    if arrivals.sluggish() {
        return "\nhalf of the pieces came 0.5 s or more after the one before, where the daemon sends one every 50 ms: something between the daemon and the client holds the stream (proxy buffering or compression)\n".into();
    }
    match arrivals.bursts() {
        0 => "\nthe pieces reached the client as they came: the stream is not held back\n".into(),
        n => format!(
            "\n{n} burst(s): the pieces waited at least 1 s and came together; something between the daemon and the client holds the stream (proxy buffering or compression)\n"
        ),
    }
}

/// Reads the stream at `url` for `seconds` and tells what came, how, and through what.
pub async fn watch(url: &str, seconds: u64, out: &mut impl Write) -> Result<(), String> {
    let client = reqwest::Client::new();
    let started = Instant::now();
    let mut request = client
        .get(url)
        .header("accept", "text/event-stream")
        .header("accept-encoding", "gzip, deflate, br");
    // The daemon serves paired devices only: `tmrw web pair --token <name>` makes a token.
    if let Some(token) = std::env::var("TMRW_WEB_TOKEN")
        .ok()
        .filter(|token| !token.is_empty())
    {
        request = request.bearer_auth(token);
    }
    let mut response = request.send().await.map_err(|error| error.to_string())?;
    let _ = writeln!(
        out,
        "{} after {} ms",
        response.status(),
        started.elapsed().as_millis()
    );
    for name in [
        "content-type",
        "cache-control",
        "content-encoding",
        "transfer-encoding",
        "x-accel-buffering",
        "server",
        "via",
    ] {
        if let Some(value) = response
            .headers()
            .get(name)
            .and_then(|value| value.to_str().ok())
        {
            let _ = writeln!(out, "  {name}: {value}");
        }
    }
    let compressed = response.headers().contains_key("content-encoding");
    if compressed {
        let _ = writeln!(
            out,
            "  (compressed: a proxy that compresses an event stream holds it back)"
        );
    }
    let mut arrivals = Series::default();
    let deadline = Duration::from_secs(seconds);
    loop {
        let left = deadline.saturating_sub(started.elapsed());
        let chunk = match tokio::time::timeout(left, response.chunk()).await {
            Err(_) | Ok(Ok(None)) => break,
            Ok(Err(error)) => return Err(error.to_string()),
            Ok(Ok(Some(chunk))) => chunk,
        };
        probe::mark(Stage::Client, chunk.len());
        arrivals.push(started.elapsed().as_micros(), chunk.len());
    }
    let _ = writeln!(out, "\n{HEAD}\n{}", arrivals.line("client", 0));
    let _ = write!(out, "{}", verdict(&arrivals, compressed));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn series(at_ms: &[u128]) -> Series {
        let mut series = Series::default();
        for at in at_ms {
            series.push(at * 1000, 10);
        }
        series
    }

    #[test]
    fn gaps_skip_the_stages_off_the_chain() {
        let log = "1000 1 provider 5\n2000 1 thinking 5\n3000 1 core 5\n4000 1 tool 5\n";
        let out = report(log);
        assert!(out.contains("provider -> core"), "{out}");
        assert!(
            !out.contains("thinking ->") && !out.contains("-> tool"),
            "{out}"
        );
    }

    #[test]
    fn a_steady_stream_has_no_burst() {
        let steady: Vec<u128> = (0..100).map(|i| i * 50).collect();
        assert_eq!(series(&steady).bursts(), 0);
    }

    #[test]
    fn pieces_that_wait_then_come_together_are_a_burst() {
        let flowing: Vec<u128> = (0..6).map(|i| i * 50).collect();
        let held = [2000, 2001, 2002, 2003, 4500, 4501, 4502];
        assert_eq!(series(&[flowing, held.to_vec()].concat()).bursts(), 2);
    }

    #[test]
    fn the_pieces_that_open_an_answer_are_no_burst() {
        assert_eq!(series(&[0, 50, 9000, 9001, 9002, 9003, 9050]).bursts(), 0);
    }

    #[test]
    fn pieces_far_apart_are_sluggish() {
        assert!(series(&[0, 4000, 14000, 22000]).sluggish());
        let steady: Vec<u128> = (0..50).map(|i| i * 50).collect();
        assert!(!series(&steady).sluggish());
    }

    #[test]
    fn a_silence_with_one_piece_after_it_is_not_a_burst() {
        assert_eq!(series(&[0, 3000, 6000]).bursts(), 0);
    }

    #[test]
    fn the_report_reads_the_lines_and_skips_the_others() {
        let text = "1000000 7 provider 120\n1010000 7 core 4\nnoise\n1060000 8 write 90\n";
        let report = report(text);
        assert!(report.contains("provider"));
        assert!(report.contains("provider -> core: +10.0"));
        assert!(report.contains("core -> write: +50.0"));
        assert!(!report.contains("client "));
    }
}
