use crate::{
    WelcomeDid::{self, Ending, Gone, Leaving},
    life::Life,
};

fn told(steps: &[Life]) -> Vec<WelcomeDid> {
    let mut life = Life::default();
    steps.iter().flat_map(|to| life.go(*to)).collect()
}

#[test]
fn everything_is_told_once_and_in_order() {
    assert_eq!(told(&[Life::Ends, Life::Leaves, Life::Gone]), [Ending, Leaving, Gone]);
}

#[test]
fn skipping_tells_that_it_ends_too() {
    assert_eq!(told(&[Life::Leaves]), [Ending, Leaving]);
}

#[test]
fn leaving_twice_is_leaving_once() {
    assert_eq!(told(&[Life::Leaves, Life::Leaves]), [Ending, Leaving]);
    assert_eq!(told(&[Life::Leaves, Life::Gone, Life::Leaves, Life::Gone]), [Ending, Leaving, Gone]);
}

#[test]
fn going_back_and_to_the_last_chapter_again_tells_nothing_new() {
    assert_eq!(told(&[Life::Ends, Life::Ends, Life::Leaves]), [Ending, Leaving]);
}

#[test]
fn it_never_comes_back() {
    let mut life = Life::default();
    assert!(life.is_here());
    _ = life.go(Life::Ends);
    assert!(life.is_here());
    _ = life.go(Life::Leaves);
    assert!(!life.is_here());
    _ = life.go(Life::Ends);
    assert_eq!(life, Life::Leaves);
}
