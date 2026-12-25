//! Fits a long series into the points a plot can show.

/// A pause this many times longer than usual is a gap, not a line.
const GAP_FACTOR: f64 = 10.0;
/// Shorter pauses are never a gap.
const MIN_GAP_S: f64 = 2.0;

#[derive(Debug, PartialEq)]
pub(crate) struct Thinned {
    pub times: Vec<f64>,
    pub values: Vec<Option<f64>>,
    pub thinned: bool,
}

/// The longest pause between messages that still counts as continuous.
pub(crate) fn gap(times: &[f64]) -> f64 {
    let mut steps: Vec<f64> = times.windows(2).map(|w| w[1] - w[0]).collect();
    if steps.is_empty() {
        return MIN_GAP_S;
    }
    let middle = steps.len() / 2;
    let (_, median, _) = steps.select_nth_unstable_by(middle, f64::total_cmp);
    (*median * GAP_FACTOR).max(MIN_GAP_S)
}

/// Keeps the lowest and the highest value of each slice of time, in the order
/// they came, so short peaks stay visible. A gap or a value that is not a
/// number breaks the line with a `None`. Breaks count as points too: with many
/// of them the slices get wider. When every sample fits, all are kept and the
/// breaks come on top. A limit below five can be passed: one slice may need two
/// values and a break before, between and after them.
pub(crate) fn thin(times: &[f64], values: &[f64], gap_s: f64, max_points: usize) -> Thinned {
    let mut slices = (max_points / 2).max(1);
    loop {
        let out = thin_into(slices, times, values, gap_s, max_points);
        let points = out.times.len();
        if !out.thinned || points <= max_points || slices == 1 {
            return out;
        }
        // At least a tenth less each time, so a few rounds are enough.
        slices = (slices * max_points / points).min(slices * 9 / 10).max(1);
    }
}

fn thin_into(slices: usize, times: &[f64], values: &[f64], gap_s: f64, max_points: usize) -> Thinned {
    let mut out = Thinned {
        times: Vec::new(),
        values: Vec::new(),
        thinned: times.len() > max_points,
    };
    let (Some(&first), Some(&last)) = (times.first(), times.last()) else {
        return out;
    };
    let width = (last - first) / slices as f64;
    let mut slice = Slice::default();
    let mut slice_index = 0usize;
    let mut previous = first;
    for (&t, &v) in times.iter().zip(values) {
        let value = v.is_finite().then_some(v);
        let pause = (t - previous > gap_s).then_some((previous + t) / 2.0);
        previous = t;
        if !out.thinned {
            if let Some(middle) = pause {
                out.push_break(middle);
            }
            match value {
                Some(_) => out.push(t, value),
                None => out.push_break(t),
            }
            continue;
        }
        let index = if width > 0.0 {
            // The last sample belongs to the last slice.
            (((t - first) / width) as usize).min(slices - 1)
        } else {
            0
        };
        let next_slice = index != slice_index;
        if next_slice {
            slice.flush(&mut out);
            slice_index = index;
        }
        match pause {
            Some(middle) if next_slice => out.push_break(middle),
            Some(middle) => slice.gaps.push(middle),
            None => {}
        }
        match value {
            Some(v) => slice.add(t, v),
            None => slice.missing = slice.missing.or(Some(t)),
        }
    }
    slice.flush(&mut out);
    out
}

impl Thinned {
    fn push(&mut self, t: f64, v: Option<f64>) {
        self.times.push(t);
        self.values.push(v);
    }

    /// One break is enough, however long it lasts.
    fn push_break(&mut self, t: f64) {
        if self.values.last() != Some(&None) {
            self.push(t, None);
        }
    }
}

/// Up to two values, the first missing one, and the gaps in time around them:
/// three points, or five where time has several gaps.
#[derive(Default)]
struct Slice {
    low: Option<(f64, f64)>,
    high: Option<(f64, f64)>,
    /// The first value that is not a number.
    missing: Option<f64>,
    /// Every gap in time. Those with no value between them become one break.
    gaps: Vec<f64>,
}

impl Slice {
    fn add(&mut self, t: f64, v: f64) {
        if self.low.is_none_or(|(_, low)| v < low) {
            self.low = Some((t, v));
        }
        if self.high.is_none_or(|(_, high)| v > high) {
            self.high = Some((t, v));
        }
    }

    fn flush(&mut self, out: &mut Thinned) {
        let low = self.low.take().map(|(t, v)| (t, Some(v)));
        let high = self.high.take().map(|(t, v)| (t, Some(v)));
        let missing = self.missing.take().map(|t| (t, None));
        let mut points: Vec<(f64, Option<f64>)> = [low, high.filter(|_| low != high), missing]
            .into_iter()
            .flatten()
            .chain(self.gaps.drain(..).map(|t| (t, None)))
            .collect();
        points.sort_by(|a, b| a.0.total_cmp(&b.0));
        for (t, v) in points {
            match v {
                Some(_) => out.push(t, v),
                None => out.push_break(t),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_every_sample_when_they_fit() {
        let r = thin(&[0.0, 1.0, 2.0], &[5.0, 6.0, 7.0], 10.0, 3);
        assert!(!r.thinned);
        assert_eq!(r.values, [Some(5.0), Some(6.0), Some(7.0)]);
    }

    #[test]
    fn a_single_spike_survives_thinning() {
        let times: Vec<f64> = (0..100_000).map(|i| f64::from(i) * 0.01).collect();
        let mut values = vec![1.0; times.len()];
        values[54_321] = 99.0;
        values[70_000] = -99.0;
        let r = thin(&times, &values, 2.0, 1000);
        assert!(r.thinned && r.times.len() <= 1000, "{}", r.times.len());
        assert!(r.times.is_sorted());
        let at = r.values.iter().position(|v| *v == Some(99.0)).unwrap();
        assert_eq!(r.times[at], times[54_321]);
        assert!(r.values.contains(&Some(-99.0)));
    }

    #[test]
    fn gaps_and_missing_values_break_the_line() {
        let times = [0.0, 0.1, 0.2, 60.0, 60.1, 60.2, 60.3];
        assert_eq!(gap(&times), MIN_GAP_S);
        let values = [1.0, 2.0, 3.0, 4.0, f64::NAN, f64::NAN, 5.0];
        for max in [100, 6] {
            let r = thin(&times, &values, gap(&times), max);
            let breaks: Vec<f64> = r
                .times
                .iter()
                .zip(&r.values)
                .filter(|(_, v)| v.is_none())
                .map(|(t, _)| *t)
                .collect();
            assert_eq!(breaks, [30.1, 60.1], "max {max}");
        }
    }

    #[test]
    fn no_line_crosses_a_gap_in_a_thinned_plot() {
        let times = [0.0, 1.0, 2.0, 10.0, 11.0, 20.0, 21.0, 30.0];
        for values in [
            [0.0, 1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0],
            [5.0, 5.0, 5.0, 0.0, 5.0, 9.0, 5.0, 5.0],
            [9.0, 5.0, 0.0, 5.0, 5.0, 5.0, 5.0, 5.0],
        ] {
            for max in [2, 4, 6] {
                let r = thin(&times, &values, 5.0, max);
                assert!(r.thinned && r.times.is_sorted());
                let known: Vec<_> = r.times.iter().zip(&r.values).collect();
                for w in known.windows(2) {
                    if let [(a, Some(_)), (b, Some(_))] = w {
                        let crossed = [6.0, 15.5, 25.5].iter().any(|gap| *a < gap && gap < *b);
                        assert!(!crossed, "max {max}: a line from {a} to {b}");
                    }
                }
            }
        }
    }

    #[test]
    fn breaks_stay_within_the_limit() {
        let steady: Vec<f64> = (0..200_000).map(|i| f64::from(i) * 0.01).collect();
        // Half a second of data, then a pause of five.
        let paused: Vec<f64> = (0..200_000)
            .map(|i| f64::from(i) * 0.01 + f64::from(i / 50) * 5.0)
            .collect();
        for (name, times) in [("steady", steady), ("paused", paused)] {
            for every in [1, 2, 7] {
                let values: Vec<f64> = (0..200_000)
                    .map(|i| if i % every == 0 { f64::from(i) } else { f64::NAN })
                    .collect();
                let r = thin(&times, &values, 2.0, 2000);
                let len = r.times.len();
                assert!((1000..=2000).contains(&len), "{name}, every {every}: {len}");
                assert!(r.times.is_sorted());
                assert!(r.values.contains(&Some(0.0)));
                assert_eq!(r.values.contains(&None), name == "paused" || every > 1);
            }
        }
    }

    #[test]
    fn a_tiny_limit_gives_five_points_at_most() {
        // Every pause is a gap, so the only slice holds 99 of them.
        let times: Vec<f64> = (0..100).map(|i| f64::from(i) * 3.0).collect();
        let rising: Vec<f64> = (0..100).map(f64::from).collect();
        let mut peaks = vec![5.0; 100];
        (peaks[30], peaks[60]) = (9.0, 0.0);
        for (values, points) in [(rising, 3), (peaks, 5)] {
            let r = thin(&times, &values, 2.0, 2);
            assert_eq!(r.times.len(), points, "{r:?}");
            let known: Vec<f64> = r.values.iter().flatten().copied().collect();
            assert!(known.contains(&values.iter().copied().fold(f64::MIN, f64::max)));
            assert!(known.contains(&0.0));
        }
    }

    #[test]
    fn a_message_written_rarely_has_no_gaps() {
        assert_eq!(gap(&[0.0, 30.0, 60.0, 95.0]), 300.0);
        assert_eq!(gap(&[1.0]), MIN_GAP_S);
        assert!(thin(&[], &[], 1.0, 10).times.is_empty());
    }
}
