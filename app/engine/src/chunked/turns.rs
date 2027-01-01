//! A single VAD span can include a hand-off without a long silence.
//! Refine the final transcript only when the existing speaker clusters and
//! a natural break in the decoder's text agree. Do not decode a second time.

use super::Segment;
use crate::asr::{windows, SR};
use std::collections::BTreeSet;

pub(super) fn refine(
    segments: &mut Vec<Segment>,
    winners: &mut Vec<Option<usize>>,
    labels: &[Vec<usize>],
) {
    let established: BTreeSet<_> = winners.iter().flatten().copied().collect();
    if established.len() < 2 || segments.iter().all(|s| s.turn_breaks.is_empty()) {
        return;
    }
    let original = std::mem::take(segments);
    let votes = std::mem::take(winners);
    segments.reserve(original.len());
    winners.reserve(original.len());
    for ((mut turn, winner), frames) in original.into_iter().zip(votes).zip(labels) {
        if let Some(right) = split(&mut turn, frames, &established) {
            winners.extend([frames.first().copied(), frames.last().copied()]);
            segments.extend([turn, right]);
        } else {
            winners.push(winner);
            segments.push(turn);
        }
    }
}

fn split(turn: &mut Segment, frames: &[usize], established: &BTreeSet<usize>) -> Option<Segment> {
    if turn.turn_breaks.is_empty() || frames.len() != turn.embeddings.len() {
        return None;
    }
    let (a, b) = (frames.first()?, frames.last()?);
    if a == b || !established.contains(a) || !established.contains(b) {
        return None;
    }
    // Three consecutive 1.5 s windows cover three seconds. At most one
    // transition window may be uncertain. Never introduce a new speaker.
    let left = frames.iter().take_while(|x| *x == a).count();
    let right = frames.iter().rev().take_while(|x| *x == b).count();
    if left < 3 || right < 3 || left + right + 1 < frames.len() {
        return None;
    }
    let duration = turn.end_ms.checked_sub(turn.start_ms)?;
    if duration > 120_000 {
        return None;
    }
    let spans: Vec<_> = windows(duration as usize * (SR / 1000)).collect();
    if spans.len() != frames.len() {
        return None;
    }
    let center = |i: usize| (spans[i].0 + spans[i].1) as u64 * 500 / SR as u64;
    let proposed = (center(left - 1) + center(frames.len() - right)) / 2;
    let &(ms, byte) = turn
        .turn_breaks
        .iter()
        .filter(|&&(ms, _)| ms >= 2_000 && ms <= duration.saturating_sub(2_000))
        .min_by_key(|&&(ms, _)| ms.abs_diff(proposed))?;
    if ms.abs_diff(proposed) > 900
        || !turn.text.is_char_boundary(byte)
        || byte == 0
        || byte >= turn.text.len()
    {
        return None;
    }

    // Discard windows straddling the change. Neither side can inherit
    // the original mixed whole-turn vector for a name suggestion.
    let cut = ms as usize * (SR / 1000);
    let keep_left = spans.iter().take(left).take_while(|s| s.1 <= cut).count();
    let keep_right = spans
        .iter()
        .rev()
        .take(right)
        .take_while(|s| s.0 >= cut)
        .count();
    if keep_left < 2 || keep_right < 2 {
        return None;
    }
    let next = Segment {
        start_ms: turn.start_ms + ms,
        end_ms: turn.end_ms,
        text: turn.text.split_off(byte),
        embeddings: turn.embeddings.split_off(frames.len() - keep_right),
        turn_breaks: Vec::new(),
    };
    turn.text.truncate(turn.text.trim_end().len());
    turn.end_ms = next.start_ms;
    turn.embeddings.truncate(keep_left);
    turn.turn_breaks.clear();
    Some(next)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn example() -> Segment {
        Segment {
            start_ms: 1000,
            end_ms: 6250,
            text: "收到。稍等。".into(),
            embeddings: vec![vec![1., 0.]; 6],
            turn_breaks: vec![(2600, 9)],
        }
    }

    #[test]
    fn stable_handoff_retains_words_and_never_shares_voice_evidence() {
        let mut turn = example();
        turn.embeddings[3..].fill(vec![0., 1.]);
        let mut segments = vec![turn, example()];
        let mut votes = vec![Some(1), Some(2)];
        refine(
            &mut segments,
            &mut votes,
            &[vec![1, 1, 1, 2, 2, 2], vec![2; 6]],
        );
        assert_eq!(votes, [Some(1), Some(2), Some(2)]);
        let (a, b) = (&segments[0], &segments[1]);
        assert_eq!((&a.text[..], &b.text[..]), ("收到。", "稍等。"));
        assert_eq!(
            (a.start_ms, a.end_ms, b.start_ms, b.end_ms),
            (1000, 3600, 3600, 6250)
        );
        assert_eq!(a.embeddings, vec![vec![1., 0.]; 2]);
        assert_eq!(b.embeddings, vec![vec![0., 1.]; 2]);
        assert!(a.turn_breaks.is_empty() && b.turn_breaks.is_empty());
    }

    #[test]
    fn reject_switchbacks_unestablished_voices_and_unreliable_timing() {
        let known = BTreeSet::from([1, 2]);
        for frames in [[1, 1, 2, 2, 1, 2], [1, 1, 1, 3, 3, 3], [2, 2, 2, 2, 2, 2]] {
            assert!(split(&mut example(), &frames, &known).is_none());
        }
        for points in [vec![], vec![(1200, 9)], vec![(2600, 8)], vec![(2600, 99)]] {
            let mut s = example();
            s.turn_breaks = points;
            assert!(split(&mut s, &[1, 1, 1, 2, 2, 2], &known).is_none());
            assert_eq!(s.text, "收到。稍等。");
        }
    }
}
