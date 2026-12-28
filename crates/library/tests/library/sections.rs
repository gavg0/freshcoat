//! What hangs under the top, in which order, in every window.

use freshcoat_kit::{Rect, Showing, Size};
use freshcoat_library::{Layout, Mark, Plan};
use freshcoat_model::{Route, Section};
use freshcoat_wall::{Filter, Piece};
use gpui::{AppContext, AsyncApp};

use crate::{stand::Stand, tests};

tests!(
    yours_come_before_freshcoats,
    nothing_overlaps_in_any_window,
    a_filter_and_the_way_back,
    a_library_with_nothing_of_your_own,
    the_page_goes_on_with_the_library,
    a_section_is_asked_for_again,
);

const WINDOWS: [(f64, f64); 4] = [(900.0, 600.0), (1440.0, 900.0), (1728.0, 1080.0), (2560.0, 1080.0)];

fn plan(stand: &Stand, window: (f64, f64)) -> std::rc::Rc<Plan> {
    stand.page(|page, cx| page.hang_for(Size::new(window.0, window.1), cx))
}

fn is_own(piece: &Piece) -> bool {
    match piece {
        Piece::Collection(cover) => cover.is_own,
        Piece::Picture(item) => item.is_own,
    }
}

async fn yours_come_before_freshcoats(cx: AsyncApp) {
    let stand = Stand::new(1, cx);
    let plan = plan(&stand, WINDOWS[2]);
    let kinds: Vec<_> = plan.hung.pieces.iter().map(|(piece, _)| (!is_own(piece), matches!(piece, Piece::Picture(_)))).collect();
    assert!(kinds.is_sorted(), "your collections, your pictures, Freshcoat's collections, Freshcoat's pictures");
    assert_eq!(plan.hung.pieces[0].0.showing(), stand.desk());
    let own = plan.hung.pieces.iter().filter(|(piece, _)| is_own(piece) && matches!(piece, Piece::Picture(_)));
    let own: Vec<_> = own.map(|(piece, _)| piece.showing()).collect();
    assert_eq!(own.len(), 8);
    let all = stand.whole();
    assert_eq!(plan.hung.pieces.len(), all.pictures.len() + all.collections.len(), "everything there is hangs somewhere");
    let marks: Vec<_> = plan.marks.iter().map(|(mark, _)| *mark).collect();
    assert_eq!(marks, [Mark::Collections, Mark::New, Mark::Pictures, Mark::Add, Mark::Freshcoat]);
}

async fn nothing_overlaps_in_any_window(cx: AsyncApp) {
    let stand = Stand::new(1, cx);
    let check = |stand: &Stand| {
        for window in WINDOWS {
            let (plan, layout) = (plan(stand, window), Layout::new(Size::new(window.0, window.1)));
            let places: Vec<Rect> =
                plan.hung.pieces.iter().map(|(_, place)| *place).chain(plan.marks.iter().map(|(_, place)| *place)).collect();
            for (at, one) in places.iter().enumerate() {
                assert!(one.x >= -0.5 && one.max_x() <= layout.width + 0.5, "{window:?}: {one:?} is outside");
                assert!(one.max_y() <= plan.hung.height + 0.5, "{window:?}");
                for other in &places[at + 1..] {
                    let (x, y) = (one.max_x().min(other.max_x()) - one.x.max(other.x), one.max_y().min(other.max_y()) - one.y.max(other.y));
                    assert!(x < 0.5 || y < 0.5, "{window:?}: {one:?} and {other:?}");
                }
            }
        }
    };
    check(&stand);
    // Rows that are just full, and just not.
    for at in 0..5 {
        stand.go(|model, cx| model.new_collection(&format!("More {at}"), stand.ids[at..at + 2].to_vec(), freshcoat_kit::Mode::Sun, cx));
        check(&stand);
    }
}

async fn a_filter_and_the_way_back(cx: AsyncApp) {
    let stand = Stand::new(1, cx);
    let all = plan(&stand, WINDOWS[2]).hung.pieces.len();
    let filter = |filter: Filter| stand.page(|page, cx| page.wall().clone().update(cx, |wall, cx| wall.set_filter(filter, cx)));
    filter(Filter { is_loose: true, ..Filter::default() });
    let loose = plan(&stand, WINDOWS[2]);
    let pictures: Vec<_> = loose
        .hung
        .pieces
        .iter()
        .filter(|(piece, _)| is_own(piece) && matches!(piece, Piece::Picture(_)))
        .map(|(piece, _)| piece.showing())
        .collect();
    let expected: Vec<_> = (4..8).map(|at| stand.picture(at)).collect();
    assert!(expected.iter().all(|one| pictures.contains(one)) && pictures.len() == expected.len(), "{pictures:?}");
    assert!(loose.place(Mark::Collections).is_some() && loose.place(Mark::New).is_some(), "your collections stay");
    // None of yours fits: the words stand beside the dashed place, and the filter stays in reach.
    stand.go(|model, cx| model.delete_from_library(&stand.ids[4..8], cx));
    let none = plan(&stand, WINDOWS[2]);
    assert!(none.place(Mark::NoPictures).is_some() && none.place(Mark::Pictures).is_some());
    filter(Filter::default());
    assert_eq!(plan(&stand, WINDOWS[2]).hung.pieces.len(), all - 4);
}

async fn a_library_with_nothing_of_your_own(cx: AsyncApp) {
    let stand = Stand::new(1, cx);
    stand.go(|model, cx| {
        model.delete_collection(&stand.desk, cx);
        model.delete_from_library(&stand.ids, cx);
    });
    for window in WINDOWS {
        let plan = plan(&stand, window);
        let place = |mark: Mark| plan.place(mark).unwrap_or_else(|| panic!("{mark:?} is missing"));
        for mark in [Mark::Collections, Mark::New, Mark::NoCollections, Mark::Pictures, Mark::Add, Mark::NoPictures] {
            assert!(place(mark).max_y() < place(Mark::Freshcoat).y);
        }
        if window.0 > 1240.0 {
            let foot = Layout::new(Size::new(window.0, window.1)).foot(0.0) + Layout::UNDER;
            assert!(foot + place(Mark::Freshcoat).y + 40.0 < window.1, "{window:?}: Freshcoat's begin in the first view");
        }
    }
}

async fn the_page_goes_on_with_the_library(cx: AsyncApp) {
    let stand = Stand::new(1, cx);
    plan(&stand, WINDOWS[2]);
    let has = |showing: &Showing| {
        plan(&stand, WINDOWS[2]);
        stand.page(|page, _| page.hung()).contains(showing)
    };
    assert!(has(&stand.picture(6)));
    stand.go(|model, cx| model.delete_from_library(&stand.ids[6..7], cx));
    assert!(!has(&stand.picture(6)));
    stand.undo();
    assert!(has(&stand.picture(6)));
}

async fn a_section_is_asked_for_again(cx: AsyncApp) {
    let stand = Stand::new(1, cx);
    let go = |section: Section| {
        let navigator = stand.navigator.clone();
        stand.cx.clone().update_entity(&navigator, |navigator, cx| navigator.open(Route::Library(section), cx));
    };
    assert_eq!(stand.page(|page, _| page.take_goes()), None);
    for _ in 0..2 {
        go(Section::Pictures);
        assert_eq!(stand.page(|page, _| page.take_goes()), Some((Section::Pictures, true)));
    }
    go(Section::Screens);
    assert_eq!(stand.page(|page, _| page.take_goes()), Some((Section::Screens, true)));
}
