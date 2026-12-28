use std::{
    collections::BTreeSet,
    time::{Duration, Instant},
};

use super::{TIPS, Up, Walk, is_of, number};

/// A visit with a clock of its own.
struct Visit {
    walk: Walk,
    now: Instant,
    known: BTreeSet<usize>,
    there: Vec<usize>,
    is_held: bool,
}

impl Visit {
    fn new(there: &[usize]) -> Self {
        let now = Instant::now();
        Self { walk: Walk::new(now), now, known: BTreeSet::new(), there: there.to_vec(), is_held: false }
    }

    fn look(&mut self) -> Option<Up> {
        let known = self.known.clone();
        self.walk.step(self.now, &self.there, |tip| known.contains(&tip), self.is_held)
    }

    fn after(&mut self, wait: Duration) -> Option<Up> {
        self.look();
        self.now += wait;
        self.look()
    }

    fn come_back(&mut self) {
        self.walk = Walk::new(self.now);
    }
}

fn up(tip: usize, at: usize, of: usize) -> Option<Up> {
    Some(Up { tip, at, of })
}

#[test]
fn the_page_settles_first() {
    let mut visit = Visit::new(&[0, 1]);
    assert_eq!(visit.after(Duration::from_millis(900)), None);
    assert_eq!(visit.walk.wakes(), Some(visit.now + Duration::from_millis(100)), "or nobody would draw it then");
    assert_eq!(visit.after(Duration::from_millis(100)), up(0, 1, 2));
    assert_eq!(visit.walk.wakes(), None);
}

#[test]
fn they_come_in_the_order_of_the_page_and_not_of_the_screen() {
    let mut visit = Visit::new(&[4, 2, 3]);
    for (at, tip) in [2, 3, 4].into_iter().enumerate() {
        assert_eq!(visit.after(Walk::SETTLES), up(tip, at + 1, 3));
        visit.known.insert(tip);
        assert_eq!(visit.look(), None, "a breath");
        assert_eq!(visit.after(Walk::BREATH - Duration::from_millis(1)), None);
    }
    assert_eq!(visit.after(Walk::SETTLES), None);
    assert_eq!(visit.walk.wakes(), None, "nothing is left to wait for");
}

#[test]
fn a_control_that_is_not_there_is_left_out_and_not_counted() {
    let mut visit = Visit::new(&[0, 3]);
    assert_eq!(visit.after(Walk::SETTLES), up(0, 1, 2));
    visit.known.insert(0);
    visit.look();
    assert_eq!(visit.after(Walk::BREATH), up(3, 2, 2));
    visit.there = vec![0];
    assert_eq!(visit.look(), None, "its control went away");
    assert_eq!(visit.after(Walk::SETTLES), None);
    visit.there = vec![0, 3];
    assert_eq!(visit.after(Walk::BREATH), up(3, 2, 2));
}

#[test]
fn one_that_was_done_before_its_turn_is_skipped_and_the_count_stays() {
    let mut visit = Visit::new(&[0, 1, 2]);
    assert_eq!(visit.after(Walk::SETTLES), up(0, 1, 3));
    visit.known.insert(1);
    assert_eq!(visit.look(), up(0, 1, 3), "the one that is up stays");
    visit.known.insert(0);
    visit.look();
    assert_eq!(visit.after(Walk::BREATH), up(2, 3, 3));
}

#[test]
fn an_earlier_one_that_turns_up_late_is_counted_after_what_was_read() {
    let mut visit = Visit::new(&[0, 2]);
    visit.after(Walk::SETTLES);
    visit.known.insert(0);
    visit.look();
    assert_eq!(visit.after(Walk::BREATH), up(2, 2, 2));
    visit.there = vec![0, 1, 2];
    assert_eq!(visit.look(), up(2, 2, 3), "it doesn't take the place of the one that is up");
    visit.known.insert(2);
    visit.look();
    assert_eq!(visit.after(Walk::BREATH), up(1, 3, 3));
}

#[test]
fn a_menu_puts_it_away_and_it_comes_back_after_a_breath() {
    let mut visit = Visit::new(&[0, 1]);
    assert_eq!(visit.after(Walk::SETTLES), up(0, 1, 2));
    visit.is_held = true;
    assert_eq!(visit.look(), None);
    // Nothing is drawn while it is open, and it was open for long.
    visit.now += Duration::from_secs(60);
    visit.is_held = false;
    assert_eq!(visit.look(), None, "not in the same moment it shuts");
    assert_eq!(visit.after(Walk::BREATH), up(0, 1, 2));
}

#[test]
fn coming_back_goes_on_with_what_nobody_knows() {
    let mut visit = Visit::new(&[0, 1, 2]);
    visit.after(Walk::SETTLES);
    visit.known.insert(0);
    visit.look();
    assert_eq!(visit.after(Walk::BREATH), up(1, 2, 3));
    visit.come_back();
    assert_eq!(visit.look(), None);
    assert_eq!(visit.after(Walk::SETTLES), up(1, 1, 2), "what an earlier visit read isn't counted");
    visit.known.extend([1, 2]);
    visit.come_back();
    assert_eq!(visit.after(Duration::from_secs(9)), None, "never again");
}

#[test]
fn every_page_has_two_or_three() {
    for page in ["stage", "shuffle", "studio", "library"] {
        let all: Vec<_> = TIPS.iter().filter(|tip| is_of(tip, page)).collect();
        // The Stage has one for each kind of timeline, and only one of them is there.
        assert!((2..=4).contains(&all.len()), "{page}");
        for tip in all {
            assert_eq!(number(tip.id).map(|at| TIPS[at].words), Some(tip.words), "{} is there twice", tip.id);
        }
    }
}
