//! Dates and times as this Mac writes them: 24 hours or 12, day before month or after it.

use std::{cell::RefCell, collections::HashMap};

use freshcoat_kit::Date;
use objc2::{
    class, msg_send,
    rc::{Retained, autoreleasepool},
    runtime::AnyObject,
};
use objc2_foundation::NSString;

/// What is written, in the letters `NSDateFormatter` puts in this Mac's order. `j` is the hour as this Mac counts it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Kind {
    /// "Saturday 26 December", over the clock of the lock screen.
    Day,
    /// "Sat 26 Dec", in the menu bar.
    ShortDay,
    /// "26 Dec", in a list of files.
    Date,
    /// "12:52", or "12:52 pm".
    Time,
    /// "12:52" on every Mac: the lock screen leaves am and pm out.
    Clock,
}

impl Kind {
    fn letters(self) -> &'static str {
        match self {
            Self::Day => "EEEEdMMMM",
            Self::ShortDay => "EEEdMMM",
            Self::Date => "dMMM",
            Self::Time | Self::Clock => "jmm",
        }
    }
}

thread_local! {
    static WRITERS: RefCell<HashMap<Kind, Retained<AnyObject>>> = RefCell::default();
}

/// For each new introduction: somebody can have changed how this Mac writes them.
pub fn read_again() {
    WRITERS.take();
}

/// `NSDateFormatter`s are slow to make and fast to use.
fn writer(kind: Kind) -> Retained<AnyObject> {
    WRITERS.with_borrow_mut(|writers| {
        let make = || {
            // SAFETY: plain messages of Foundation with the types it documents.
            unsafe {
                let locale: Retained<AnyObject> = msg_send![class!(NSLocale), autoupdatingCurrentLocale];
                let letters = NSString::from_str(kind.letters());
                let format: Option<Retained<NSString>> =
                    msg_send![class!(NSDateFormatter), dateFormatFromTemplate: &*letters, options: 0usize, locale: &*locale];
                let mut format = format.map_or_else(|| "HH:mm".to_owned(), |format| format.to_string());
                if kind == Kind::Clock {
                    format = without_half(&format);
                }
                let writer: Retained<AnyObject> = msg_send![class!(NSDateFormatter), new];
                let _: () = msg_send![&writer, setLocale: &*locale];
                let _: () = msg_send![&writer, setDateFormat: &*NSString::from_str(&format)];
                writer
            }
        };
        writers.entry(kind).or_insert_with(make).clone()
    })
}

/// A format from its hour to its minutes: am and pm stand before or after that, and so do words in quotes.
fn without_half(format: &str) -> String {
    let mut is_quoted = false;
    let times = format.char_indices().filter(|(_, letter)| {
        is_quoted ^= *letter == '\'';
        !is_quoted && matches!(letter, 'h' | 'H' | 'k' | 'K' | 'm')
    });
    let times: Vec<usize> = times.map(|(at, _)| at).collect();
    let (Some(from), Some(to)) = (times.first(), times.last()) else { return format.to_owned() };
    format[*from..=*to].to_owned()
}

fn write(kind: Kind, date: Date, in_utc: bool) -> String {
    autoreleasepool(|_| {
        let writer = writer(kind);
        let seconds = date.as_microsecond() as f64 / 1e6;
        // SAFETY: as above. The zone is set before every use.
        unsafe {
            let zone: Retained<AnyObject> = if in_utc {
                msg_send![class!(NSTimeZone), timeZoneForSecondsFromGMT: 0isize]
            } else {
                msg_send![class!(NSTimeZone), localTimeZone]
            };
            let _: () = msg_send![&writer, setTimeZone: &*zone];
            let date: Retained<AnyObject> = msg_send![class!(NSDate), dateWithTimeIntervalSince1970: seconds];
            let text: Retained<NSString> = msg_send![&writer, stringFromDate: &*date];
            text.to_string()
        }
    })
}

/// Where the Mac is.
pub fn written(kind: Kind, date: Date) -> String {
    write(kind, date, false)
}

/// A time of a day in minutes, whatever day it is.
pub fn time_of(kind: Kind, minutes: u32) -> String {
    write(kind, Date::constant(i64::from(minutes % 1440) * 60, 0), true)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_clock_has_no_half_of_the_day() {
        for (format, clock) in [("h:mm a", "h:mm"), ("HH:mm", "HH:mm"), ("h:mm\u{202f}a", "h:mm"), ("a h:mm", "h:mm")] {
            assert_eq!(without_half(format), clock);
        }
        // Ewe, Occitan, Upper Sorbian, and a mark for the direction of the writing.
        for (format, clock) in
            [("a 'ga' h:mm", "h:mm"), ("h'h'mm a", "h'h'mm"), ("H:mm 'hodź'.", "H:mm"), ("\u{200f}h:mm\u{200f} a", "h:mm")]
        {
            assert_eq!(without_half(format), clock);
        }
    }

    #[test]
    fn a_changed_setting_is_read_for_the_next_introduction() {
        let fresh = time_of(Kind::Time, 13 * 60);
        // SAFETY: a plain message of Foundation with the type it documents.
        unsafe {
            let other = NSString::from_str("'as it was'");
            let _: () = msg_send![&writer(Kind::Time), setDateFormat: &*other];
        }
        assert_eq!(time_of(Kind::Time, 13 * 60), "as it was");
        read_again();
        assert_eq!(time_of(Kind::Time, 13 * 60), fresh);
    }

    #[test]
    fn writes_what_this_mac_would() {
        let digits = |text: &str| text.chars().filter(char::is_ascii_digit).collect::<String>();
        assert!(["0905", "905"].contains(&digits(&time_of(Kind::Clock, 9 * 60 + 5)).as_str()));
        assert!(digits(&time_of(Kind::Time, 21 * 60)).ends_with("00"));
        // 26 December 2026, noon in Greenwich: the 26th or the 27th everywhere.
        let day = written(Kind::Day, Date::constant(1_798_286_400, 0));
        assert!(day.contains("26") || day.contains("27"), "{day}");
    }
}
