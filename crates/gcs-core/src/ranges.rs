//! Which bytes of a file have arrived, shared by the FTP and log downloads.

/// Byte ranges received so far, sorted and merged, end exclusive.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub(crate) struct Ranges {
    list: Vec<(u32, u32)>,
    total: u32,
}

impl Ranges {
    pub(crate) fn insert(&mut self, start: u32, end: u32) {
        if start >= end {
            return;
        }
        // The ranges it overlaps or touches. With new data they are at the
        // end, so this stays quick for a log of a million packets.
        let from = self.list.partition_point(|r| r.1 < start);
        let to = self.list.partition_point(|r| r.0 <= end);
        let merged = self.list[from..to]
            .iter()
            .fold((start, end), |(s, e), r| (s.min(r.0), e.max(r.1)));
        let covered: u32 = self.list[from..to].iter().map(|(s, e)| e - s).sum();
        self.total += merged.1 - merged.0 - covered;
        self.list.splice(from..to, [merged]);
    }

    /// End of the highest range.
    pub(crate) fn end(&self) -> u32 {
        self.list.last().map_or(0, |r| r.1)
    }

    pub(crate) fn total(&self) -> u32 {
        self.total
    }

    /// The first hole below `limit`.
    pub(crate) fn first_gap(&self, limit: u32) -> Option<(u32, u32)> {
        let mut pos = 0;
        for &(s, e) in &self.list {
            if s > pos && pos < limit {
                return Some((pos, s.min(limit)));
            }
            pos = e;
            if pos >= limit {
                return None;
            }
        }
        (pos < limit).then_some((pos, limit))
    }

    /// The first hole below `limit`, stretched over the ones that follow
    /// closely: asking once for a bit too much beats one round trip each.
    pub(crate) fn first_gap_merged(&self, limit: u32, close: u32) -> Option<(u32, u32)> {
        let (start, mut end) = self.first_gap(limit)?;
        let from = self.list.partition_point(|r| r.0 < end);
        let mut later = self.list.iter().skip(from).peekable();
        while let Some(&(s, e)) = later.next() {
            let next_hole_end = later.peek().map_or(limit, |r| r.0).min(limit);
            if e >= limit || e - s > close {
                break;
            }
            end = next_hole_end;
        }
        Some((start, end))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ranges(list: &[(u32, u32)]) -> Ranges {
        let mut r = Ranges::default();
        for &(s, e) in list {
            r.insert(s, e);
        }
        r
    }

    #[test]
    fn merges_and_finds_holes() {
        let r = ranges(&[(0, 90), (180, 270), (90, 100), (500, 600)]);
        assert_eq!(r, ranges(&[(500, 600), (180, 270), (0, 100)]));
        assert_eq!((r.total(), r.end()), (290, 600));
        assert_eq!(r.first_gap(600), Some((100, 180)));
        assert_eq!(r.first_gap(120), Some((100, 120)));
        assert_eq!(r.first_gap(100), None);
        assert_eq!(ranges(&[(0, 10)]).first_gap(20), Some((10, 20)));
    }

    #[test]
    fn asks_for_close_holes_together() {
        let r = ranges(&[(0, 100), (200, 250), (300, 350), (400, 2000), (2100, 3000)]);
        assert_eq!(r.first_gap_merged(3000, 90), Some((100, 400)));
        assert_eq!(r.first_gap_merged(3000, 5), Some((100, 200)));
        assert_eq!(r.first_gap_merged(3000, 5000), Some((100, 2100)));
        assert_eq!(r.first_gap_merged(3100, 5000), Some((100, 3100)));
        assert_eq!(ranges(&[]).first_gap_merged(50, 90), Some((0, 50)));
    }

    #[test]
    fn ranges_merge_and_find_gaps() {
        let mut r = Ranges::default();
        r.insert(10, 20);
        r.insert(30, 40);
        r.insert(20, 25);
        assert_eq!(r.list, vec![(10, 25), (30, 40)]);
        assert_eq!(r.first_gap(50), Some((0, 10)));
        r.insert(0, 10);
        assert_eq!(r.first_gap(50), Some((25, 30)));
        r.insert(25, 30);
        assert_eq!(r.first_gap(40), None);
        assert_eq!(r.first_gap(50), Some((40, 50)));
        assert_eq!(r.total(), 40);
    }
}
