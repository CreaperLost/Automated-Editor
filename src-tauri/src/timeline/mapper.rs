use crate::timeline::interval::SourceInterval;
use serde::{Deserialize, Serialize};

/// Shared non-destructive timeline time mapper.
/// Maps edited output time to source recording time through the cumulative lengths
/// of retained source intervals, **in list order**: the list is the timeline, so clips can
/// be reordered. Intervals never overlap in source time, so each source moment appears on
/// the timeline at most once, but later source time is not necessarily later edited time.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct TimelineMapper {
    intervals: Vec<SourceInterval>,
}

impl TimelineMapper {
    pub fn new(intervals: Vec<SourceInterval>) -> Self {
        Self::try_new(intervals).unwrap_or_else(|_| Self {
            intervals: Vec::new(),
        })
    }

    pub fn try_new(mut intervals: Vec<SourceInterval>) -> Result<Self, String> {
        intervals.retain(|i| i.end_us > i.start_us);
        // Only recording entries share one source timeline; media entries may repeat.
        let mut by_source: Vec<(u64, u64)> = intervals
            .iter()
            .filter(|i| i.is_recording())
            .map(|i| (i.start_us, i.end_us))
            .collect();
        by_source.sort_unstable();
        if by_source.windows(2).any(|pair| pair[1].0 < pair[0].1) {
            return Err("Retained intervals must be non-overlapping".into());
        }
        Ok(Self { intervals })
    }

    pub fn intervals(&self) -> &[SourceInterval] {
        &self.intervals
    }

    /// Total edited timeline duration across all retained intervals.
    pub fn total_edited_duration_us(&self) -> u64 {
        self.intervals.iter().map(|i| i.duration_us()).sum()
    }

    /// Maps an edited timeline position to source time for a decodable sample.
    /// The exclusive edited duration is not a sample and returns `None`.
    pub fn edited_to_source_us(&self, edited_us: u64) -> Option<u64> {
        let (interval, offset_us) = self.interval_at(edited_us)?;
        interval
            .is_recording()
            .then(|| interval.source_at(offset_us))
    }

    /// The interval playing at `edited_us`, and how far into it that is.
    fn interval_at(&self, edited_us: u64) -> Option<(&SourceInterval, u64)> {
        let mut accumulated_us: u64 = 0;
        for interval in &self.intervals {
            let dur = interval.duration_us();
            if edited_us < accumulated_us + dur {
                return Some((interval, edited_us - accumulated_us));
            }
            accumulated_us += dur;
        }
        None
    }

    /// The imported media playing at `edited_us`: asset id and the time within it.
    pub fn media_at(&self, edited_us: u64) -> Option<(&str, u64)> {
        let (interval, offset_us) = self.interval_at(edited_us)?;
        Some((interval.media.as_deref()?, interval.source_at(offset_us)))
    }

    /// Maps a half-open edited range onto source ranges, in edited order (not necessarily
    /// source order once clips are reordered), without using the exclusive end as a sample.
    pub fn edited_range_to_source(&self, start_us: u64, end_us: u64) -> Vec<(u64, u64)> {
        let mut ranges = Vec::new();
        let mut edited_cursor = 0u64;
        for interval in &self.intervals {
            let duration = interval.duration_us();
            let interval_end = edited_cursor + duration;
            let a = start_us.max(edited_cursor);
            let b = end_us.min(interval_end);
            if a < b && interval.is_recording() {
                let source_a = interval.source_at(a - edited_cursor);
                let source_b = interval.source_at(b - edited_cursor);
                ranges.push((source_a, source_b));
            }
            edited_cursor = interval_end;
        }
        ranges
    }

    /// Ripple-cuts a half-open edited range. One shared interval list applies to every track.
    pub fn ripple_cut_edited(
        &mut self,
        edited_start_us: u64,
        edited_end_us: u64,
    ) -> Result<(), String> {
        if edited_start_us >= edited_end_us {
            return Err("Cut must be a half-open interval".into());
        }
        let duration = self.total_edited_duration_us();
        if edited_end_us > duration {
            return Err("Cut exceeds edited duration".into());
        }
        // Cut in edited time, so media entries are cut as well as the recording.
        let mut kept = Vec::with_capacity(self.intervals.len() + 1);
        let mut cursor = 0u64;
        for interval in &self.intervals {
            let duration = interval.duration_us();
            let local_start = edited_start_us.saturating_sub(cursor).min(duration);
            let local_end = edited_end_us.saturating_sub(cursor).min(duration);
            if local_end <= local_start {
                kept.push(interval.clone());
            } else {
                kept.extend(interval.exclude_range(
                    interval.source_at(local_start),
                    interval.source_at(local_end),
                ));
            }
            cursor += duration;
        }
        self.intervals = kept;
        Ok(())
    }

    /// Keeps only the half-open edited range `[start, end)`.
    pub fn trim_edited(&mut self, edited_start_us: u64, edited_end_us: u64) -> Result<(), String> {
        if edited_start_us >= edited_end_us {
            return Err("Trim must be a half-open interval".into());
        }
        let duration = self.total_edited_duration_us();
        if edited_end_us > duration {
            return Err("Trim exceeds edited duration".into());
        }
        if edited_end_us < duration {
            self.ripple_cut_edited(edited_end_us, duration)?;
        }
        if edited_start_us > 0 {
            self.ripple_cut_edited(0, edited_start_us)?;
        }
        Ok(())
    }

    /// Maps a half-open source range onto edited ranges, in edited order. Cuts and
    /// reordered clips split the result; removed source time is omitted rather than
    /// interpolated.
    pub fn source_range_to_edited(&self, start_us: u64, end_us: u64) -> Vec<(u64, u64)> {
        let mut ranges = Vec::new();
        let mut edited_cursor = 0u64;
        for interval in &self.intervals {
            let duration = interval.duration_us();
            let a = start_us.max(interval.start_us);
            let b = end_us.min(interval.end_us);
            if a < b && interval.is_recording() {
                let edited_a = edited_cursor + interval.edited_offset(a);
                let edited_b = edited_cursor + interval.edited_offset(b);
                ranges.push((edited_a, edited_b));
            }
            edited_cursor += duration;
        }
        ranges
    }

    /// How much of source range `[start_us, end_us)` plays, in source time (a moment played
    /// twice counts twice). Unlike the edited length of [`Self::source_range_to_edited`], it
    /// does not shrink where a clip plays faster.
    pub fn source_kept_us(&self, start_us: u64, end_us: u64) -> u64 {
        self.intervals
            .iter()
            .filter(|i| i.is_recording())
            .map(|i| {
                end_us
                    .min(i.end_us)
                    .saturating_sub(start_us.max(i.start_us))
            })
            .sum()
    }

    /// The edited span of a short source range (a word), taken from the clip that holds its
    /// midpoint. Unlike the first/last of [`Self::source_range_to_edited`], this never
    /// stretches across clips that were reordered. `None` when the midpoint was cut.
    pub fn edited_span_of(&self, start_us: u64, end_us: u64) -> Option<(u64, u64)> {
        self.edited_span_in_clip(start_us, end_us)
            .map(|(_, a, b)| (a, b))
    }

    /// [`Self::edited_span_of`] with the index of the interval (clip) that plays it, so two
    /// words can be told apart as played by one clip or by two.
    pub fn edited_span_in_clip(&self, start_us: u64, end_us: u64) -> Option<(usize, u64, u64)> {
        let end_us = end_us.max(start_us + 1);
        let mid = start_us + (end_us - start_us) / 2;
        let mut accumulated_us: u64 = 0;
        for (i, interval) in self.intervals.iter().enumerate() {
            if interval.is_recording() && interval.contains_source_us(mid) {
                let a = start_us.max(interval.start_us);
                let b = end_us.min(interval.end_us);
                return Some((
                    i,
                    accumulated_us + interval.edited_offset(a),
                    accumulated_us + interval.edited_offset(b),
                ));
            }
            accumulated_us += interval.duration_us();
        }
        None
    }

    /// Maps a source recording timestamp `source_us` to its edited timeline position.
    /// Returns `None` if the source timestamp was cut/excluded.
    pub fn source_to_edited_us(&self, source_us: u64) -> Option<u64> {
        let mut accumulated_us: u64 = 0;

        for interval in &self.intervals {
            if interval.is_recording() && interval.contains_source_us(source_us) {
                return Some(accumulated_us + interval.edited_offset(source_us));
            }
            accumulated_us += interval.duration_us();
        }

        None
    }

    /// Applies a non-destructive ripple cut `[cut_start_us, cut_end_us)`.
    /// Excludes the range and ripples all subsequent material.
    pub fn apply_cut(&mut self, cut_start_us: u64, cut_end_us: u64) {
        let mut new_intervals = Vec::new();
        for interval in &self.intervals {
            let parts = interval.exclude_range(cut_start_us, cut_end_us);
            new_intervals.extend(parts);
        }
        self.intervals = new_intervals;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_timeline_mapping_and_ripple_cuts() {
        // Initial single 10-second interval: [0, 10_000_000)
        let mut mapper =
            TimelineMapper::new(vec![SourceInterval::new("int-1".into(), 0, 10_000_000)]);

        assert_eq!(mapper.total_edited_duration_us(), 10_000_000);
        assert_eq!(mapper.edited_to_source_us(4_000_000), Some(4_000_000));

        // Cut [2s, 5s) (3 seconds cut out)
        mapper.apply_cut(2_000_000, 5_000_000);

        // Retained intervals are now [0, 2s) and [5s, 10s)
        // Total duration is 2s + 5s = 7s (7_000_000 us)
        assert_eq!(mapper.total_edited_duration_us(), 7_000_000);

        // Edited time 1s maps to source 1s
        assert_eq!(mapper.edited_to_source_us(1_000_000), Some(1_000_000));

        // Edited time 2.5s falls in the second interval: 2s + (2.5s - 2s) = 5.5s in source time!
        assert_eq!(mapper.edited_to_source_us(2_500_000), Some(5_500_000));

        // Cut region (e.g. source 3s) is excluded
        assert_eq!(mapper.source_to_edited_us(3_000_000), None);
    }

    #[test]
    fn retained_example_and_exclusive_end_are_not_decoded() {
        let mapper = TimelineMapper::try_new(vec![
            SourceInterval::new("a".into(), 0, 2_000_000),
            SourceInterval::new("b".into(), 5_000_000, 10_000_000),
        ])
        .unwrap();
        assert_eq!(mapper.total_edited_duration_us(), 7_000_000);
        assert_eq!(mapper.edited_to_source_us(2_000_000), Some(5_000_000));
        assert_eq!(mapper.edited_to_source_us(2_500_000), Some(5_500_000));
        assert_eq!(mapper.edited_to_source_us(7_000_000), None);
        assert_eq!(mapper.edited_to_source_us(6_999_999), Some(9_999_999));

        let mut cut = mapper.clone();
        cut.ripple_cut_edited(1_000_000, 2_000_000).unwrap();
        assert_eq!(cut.total_edited_duration_us(), 6_000_000);
        assert_eq!(cut.edited_to_source_us(1_000_000), Some(5_000_000));
        assert_eq!(
            mapper.source_range_to_edited(1_000_000, 6_000_000),
            vec![(1_000_000, 2_000_000), (2_000_000, 3_000_000)]
        );
    }

    #[test]
    fn intervals_played_faster_or_slower_map_at_their_speed() {
        const S: u64 = 1_000_000;
        // Source [0, 4s) plays in 2 s (twice as fast), then source [10s, 11s) in 2 s.
        let mapper = TimelineMapper::try_new(vec![
            SourceInterval::new("a".into(), 0, 4 * S).with_edited_len(Some(2 * S)),
            SourceInterval::new("b".into(), 10 * S, 11 * S).with_edited_len(Some(2 * S)),
        ])
        .unwrap();
        assert_eq!(mapper.total_edited_duration_us(), 4 * S);
        assert_eq!(mapper.edited_to_source_us(S), Some(2 * S));
        assert_eq!(mapper.edited_to_source_us(3 * S), Some(10 * S + S / 2));
        assert_eq!(mapper.source_to_edited_us(3 * S), Some(S + S / 2));
        assert_eq!(
            mapper.source_to_edited_us(10 * S + S / 4),
            Some(2 * S + S / 2)
        );
        assert_eq!(
            mapper.source_range_to_edited(2 * S, 4 * S),
            vec![(S, 2 * S)]
        );
        assert_eq!(
            mapper.edited_range_to_source(S, 3 * S),
            vec![(2 * S, 4 * S), (10 * S, 10 * S + S / 2)]
        );
        assert_eq!(mapper.edited_span_of(10 * S, 11 * S), Some((2 * S, 4 * S)));
        // Kept source time does not shrink at 2x (check counts it so).
        assert_eq!(mapper.source_kept_us(2 * S, 4 * S), 2 * S);
        assert_eq!(mapper.source_kept_us(3 * S, 12 * S), 2 * S);
        // A cut keeps each part's speed.
        let mut cut = mapper.clone();
        cut.ripple_cut_edited(S, 2 * S).unwrap();
        assert_eq!(cut.total_edited_duration_us(), 3 * S);
        assert_eq!(cut.edited_to_source_us(S), Some(10 * S));
        assert_eq!(cut.intervals()[0].end_us, 2 * S);
    }

    #[test]
    fn reordered_intervals_map_in_list_order() {
        const S: u64 = 1_000_000;
        // Source [5s, 10s) plays first, then [0s, 2s).
        let mut mapper = TimelineMapper::try_new(vec![
            SourceInterval::new("b".into(), 5 * S, 10 * S),
            SourceInterval::new("a".into(), 0, 2 * S),
        ])
        .unwrap();
        assert_eq!(mapper.total_edited_duration_us(), 7 * S);
        assert_eq!(mapper.edited_to_source_us(0), Some(5 * S));
        assert_eq!(mapper.edited_to_source_us(5 * S), Some(0));
        assert_eq!(mapper.source_to_edited_us(S), Some(6 * S));
        assert_eq!(mapper.source_to_edited_us(7 * S), Some(2 * S));
        // A source range across both clips lands in two places, in edited order.
        assert_eq!(
            mapper.source_range_to_edited(S, 6 * S),
            vec![(0, S), (6 * S, 7 * S)]
        );
        assert_eq!(
            mapper.edited_range_to_source(4 * S, 6 * S),
            vec![(9 * S, 10 * S), (0, S)]
        );
        // A cut keeps the order.
        mapper.ripple_cut_edited(S, 2 * S).unwrap();
        let order: Vec<_> = mapper.intervals().iter().map(|i| i.start_us).collect();
        assert_eq!(order, vec![5 * S, 7 * S, 0]);
        // Overlap is still rejected, touching is fine.
        assert!(TimelineMapper::try_new(vec![
            SourceInterval::new("x".into(), 0, 5 * S),
            SourceInterval::new("y".into(), 4 * S, 6 * S),
        ])
        .is_err());
        assert!(TimelineMapper::try_new(vec![
            SourceInterval::new("x".into(), 5 * S, 6 * S),
            SourceInterval::new("y".into(), 0, 5 * S),
        ])
        .is_ok());
    }
}
