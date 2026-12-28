// CLGeocoder is deprecated since macOS 26, but it works without a permission and without loading MapKit.
#![expect(deprecated)]

use std::future::Future;

use block2::RcBlock;
use freshcoat_kit::Place;
use objc2::{AnyThread, rc::Retained};
use objc2_core_location::{CLGeocoder, CLPlacemark, kCLErrorDomain};
use objc2_foundation::{NSArray, NSError, NSString};

#[derive(Clone, Debug, PartialEq)]
pub struct PlaceHit {
    pub place: Place,
    /// "Hesse, Germany"
    pub region: String,
}

#[derive(Clone, Debug, PartialEq)]
pub enum PlaceSearch {
    Found(Vec<PlaceHit>),
    /// What to tell you.
    Failed(String),
}

const NETWORK: isize = 2;
const NOT_FOUND: [isize; 2] = [8, 9];

/// Ends the question when nobody waits for the answer any more.
struct Asking(Retained<CLGeocoder>);

impl Drop for Asking {
    fn drop(&mut self) {
        // SAFETY: allowed at any time.
        unsafe { self.0.cancelGeocode() };
    }
}

/// Asks Apple's map server for a city. Only the name leaves the Mac, and nothing asks where you are.
/// Call it on the main thread, once for each press of return; dropping the future ends it.
pub fn find_place(name: &str) -> impl Future<Output = PlaceSearch> + use<> {
    let name = name.trim().to_owned();
    let (send, receive) = async_channel::bounded(1);
    // SAFETY: a plain init.
    let asking = Asking(unsafe { CLGeocoder::init(CLGeocoder::alloc()) });
    let wanted = name.clone();
    let answer = RcBlock::new(move |marks: *mut NSArray<CLPlacemark>, error: *mut NSError| {
        // SAFETY: each is null or lives as long as this call.
        let (marks, error) = unsafe { (marks.as_ref(), error.as_ref()) };
        let hits = marks.map(|marks| marks.iter().filter_map(|mark| hit(&mark, &wanted)).take(5).collect::<Vec<_>>()).unwrap_or_default();
        send.try_send(if hits.is_empty() { failed(error, &wanted) } else { PlaceSearch::Found(hits) }).ok();
    });
    if !name.is_empty() {
        // SAFETY: the geocoder copies the block and calls it once, on the main thread.
        unsafe { asking.0.geocodeAddressString_completionHandler(&NSString::from_str(&name), RcBlock::as_ptr(&answer)) };
    }
    drop(answer);
    async move {
        let answer = receive.recv().await;
        drop(asking);
        answer.unwrap_or_else(|_| not_found(&name))
    }
}

fn hit(mark: &CLPlacemark, wanted: &str) -> Option<PlaceHit> {
    // SAFETY: plain properties.
    let (point, locality, name, area, country) =
        unsafe { (mark.location()?.coordinate(), mark.locality(), mark.name(), mark.administrativeArea(), mark.country()) };
    let name = locality.or(name).map_or_else(|| wanted.to_owned(), |name| name.to_string());
    let region = region(&name, [area, country].map(|part| part.map(|part| part.to_string())));
    Some(PlaceHit { place: Place::new(name, point.latitude, point.longitude), region })
}

/// A city that is its own state is named once.
fn region(name: &str, parts: [Option<String>; 2]) -> String {
    parts.into_iter().flatten().filter(|part| part != name).collect::<Vec<_>>().join(", ")
}

fn not_found(name: &str) -> PlaceSearch {
    PlaceSearch::Failed(format!("No city called {name} was found."))
}

fn failed(error: Option<&NSError>, name: &str) -> PlaceSearch {
    let Some(error) = error else { return not_found(name) };
    // SAFETY: a constant.
    let is_ours = unsafe { &*error.domain() == kCLErrorDomain };
    if is_ours && NOT_FOUND.contains(&error.code()) {
        not_found(name)
    } else if is_ours && error.code() == NETWORK {
        PlaceSearch::Failed("Apple's map server can't be reached. Check the connection and press return again.".into())
    } else {
        PlaceSearch::Failed(format!("That didn't work: {}", error.localizedDescription()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_city_that_is_a_state_is_named_once() {
        let parts = |area: &str, country: &str| [Some(area.to_owned()), Some(country.to_owned())];
        assert_eq!(region("Frankfurt", parts("Hesse", "Germany")), "Hesse, Germany");
        assert_eq!(region("Berlin", parts("Berlin", "Germany")), "Germany");
        assert_eq!(region("Somewhere", [None, None]), "");
    }

    #[test]
    fn says_what_went_wrong() {
        // SAFETY: a constant, and no user info that could be of a wrong type.
        let error = |code: isize| unsafe { NSError::new(code, kCLErrorDomain) };
        let said = |code: isize| match failed(Some(&error(code)), "Xyz") {
            PlaceSearch::Failed(text) => text,
            PlaceSearch::Found(_) => String::new(),
        };
        assert_eq!(said(8), "No city called Xyz was found.");
        assert!(said(2).starts_with("Apple's map server can't be reached."));
        assert!(said(1).starts_with("That didn't work: "));
        assert_eq!(failed(None, "Xyz"), not_found("Xyz"));
    }
}
