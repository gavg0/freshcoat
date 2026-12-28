//! Watches over the extension: is its process there, does it have surfaces, and is the last scene up? Decides when macOS's
//! wallpaper agent is ended so it starts the extension again, and when to stop trying. Only decides, does nothing itself.

/// What the extension says about itself with `notify_set_state`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Report {
    /// The scene that is up on every surface.
    pub revision: u16,
    pub surfaces: u8,
    pub playing: u8,
    /// 0 none, 1 private framework, 2 scene, 3 still, 4 loop, 5 context.
    pub problem: u8,
    pub layout: u8,
}

impl Report {
    const FILM: u8 = 4;

    pub fn has_broken_film(&self) -> bool {
        self.layout == 1 && self.problem == Self::FILM
    }

    pub fn read(bits: u64) -> Self {
        let [low, high, surfaces, playing, problem, layout, ..] = bits.to_le_bytes();
        Self { revision: u16::from_le_bytes([low, high]), surfaces, playing, problem, layout }
    }
}

/// How often the agent may be ended without anybody asking for it.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Budget {
    spent: usize,
    last: f64,
    /// The same moment in seconds since 1970, which go on during sleep.
    date: f64,
}

impl Budget {
    /// Seconds since the end before.
    const WAITS: [f64; 4] = [0.0, 30.0, 120.0, 480.0];
    /// So long after the last one there are new ones: a night, but not every time the displays wake. That is 24 a day at worst.
    const RESTS: f64 = 4.0 * 3600.0;

    pub fn allows(&self, now: f64) -> bool {
        self.wait(now).is_some_and(|wait| wait <= 0.0)
    }

    /// In how many seconds the next one may be. None when there is none left.
    pub fn wait(&self, now: f64) -> Option<f64> {
        let wait = Self::WAITS.get(self.spent)?;
        Some(if self.spent == 0 { 0.0 } else { self.last + wait - now })
    }

    pub fn is_spent(&self) -> bool {
        self.spent >= Self::WAITS.len()
    }

    pub fn spend(&mut self, now: f64, date: f64) {
        *self = Self { spent: self.spent + 1, last: now, date };
    }

    /// Nothing more before the next rest, however few it took to see that it doesn't work.
    pub fn run_out(&mut self, now: f64, date: f64) {
        *self = Self { spent: Self::WAITS.len(), last: now, date };
    }

    fn rest(&mut self, date: f64) {
        // A clock that was set back counts too, or it could take years.
        if (date - self.date).abs() >= Self::RESTS {
            *self = Self::default();
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Act {
    Nothing,
    /// Tell the extension about the scene once more.
    Post,
    /// The right picture is up, and the extension can't play its loop.
    LookAtFilms,
    /// End the agent, and the extension too when it is there but doesn't answer.
    Revive {
        reason: &'static str,
        extension_too: bool,
    },
    /// It doesn't work here: plain pictures again.
    GiveUp {
        reason: &'static str,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Up {
    Yes { playing: bool },
    Waiting,
    Late,
}

/// How things are at one moment.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Seen {
    pub now: f64,
    /// In seconds since 1970.
    pub date: f64,
    /// The displays are on and this is the login session in front.
    pub is_awake: bool,
    /// Not every display has a full-screen app in front: then macOS may not ask for a wallpaper.
    pub is_visible: bool,
    pub process: Option<i32>,
    pub report: Report,
    /// Of the scene that should be up.
    pub revision: u16,
}

#[derive(Debug, Default)]
pub(crate) struct Watch {
    pub budget: Budget,
    pub has_worked: bool,
    is_up: bool,
    playing: bool,
    /// The process, and since when it is this one.
    process: Option<(i32, f64)>,
    down: Option<f64>,
    gone: Option<f64>,
    empty: Option<f64>,
    behind: Option<(u16, f64)>,
    /// A loop that can't be played: in which scene, since when, and what was done about it.
    film: Option<(u16, f64, Act)>,
    posted: f64,
    /// There was a process since Freshcoat started.
    has_seen: bool,
    healthy: Option<f64>,
    slept: bool,
    now: f64,
}

impl Watch {
    const GONE: f64 = 8.0;
    /// After logging in macOS may still be on its way to starting it.
    const NEVER_THERE: f64 = 20.0;
    pub const LATE: f64 = 25.0;
    const POST_AGAIN: f64 = 5.0;
    const SILENT: f64 = 20.0;
    /// So long a new process has to say something. Until then what it left in the notification is from the one before.
    const FRESH: f64 = 3.0;
    /// Without trouble for this long, what was before counts as over.
    const HEALTHY: f64 = 600.0;
    /// One that never worked here gets fewer tries: until then the desktop shows something else.
    const FIRST_TRIES: usize = 2;

    pub fn new(has_worked: bool) -> Self {
        Self { has_worked, ..Self::default() }
    }

    /// Freshcoat was chosen, or the agent was ended to revive the extension: everything starts over but the number of tries, and
    /// for a revival how long the extension is missing.
    pub fn restart(&mut self, now: f64, is_revival: bool) {
        let down = self.down.filter(|_| is_revival).unwrap_or(now);
        let Self { budget, slept, has_seen, has_worked, .. } = *self;
        *self = Self { budget, slept, has_seen, has_worked, down: Some(down), now, ..Self::default() };
    }

    /// The Mac or its displays come back. Closing the lid stops everything at once, so nobody saw them go.
    pub fn has_slept(&mut self) {
        self.slept = true;
    }

    /// Whether the displays were asleep until now and there are new tries.
    pub fn wakes(&mut self, now: f64, date: f64, is_awake: bool) -> bool {
        if !is_awake {
            self.slept = true;
            return false;
        }
        let woke = std::mem::take(&mut self.slept);
        if woke {
            self.budget.rest(date);
            self.forget_times();
            self.down = (!self.is_up).then_some(now);
        }
        woke && self.budget.spent == 0
    }

    fn forget_times(&mut self) {
        (self.gone, self.empty, self.behind) = (None, None, None);
    }

    pub fn up(&self) -> Up {
        let down = self.down.map_or(0.0, |since| self.now - since);
        if self.is_up || (self.down.is_some() && self.gone.is_some() && self.has_been_up() && down < Self::GONE) {
            Up::Yes { playing: self.is_up && self.playing }
        } else if down < Self::LATE {
            Up::Waiting
        } else {
            Up::Late
        }
    }

    /// Since the last restart, or since this process is there.
    fn has_been_up(&self) -> bool {
        self.healthy.is_some()
    }

    /// What to do, and in how many seconds to look again.
    pub fn look(&mut self, seen: Seen) -> (Act, f64) {
        self.now = seen.now;
        self.wakes(seen.now, seen.date, seen.is_awake);
        if !seen.is_awake || !seen.is_visible {
            self.forget_times();
            self.down = self.down.map(|_| seen.now);
            return (Act::Nothing, 60.0);
        }
        self.note(&seen);
        let has_passed = |since: Option<f64>, span: f64| since.is_some_and(|since| seen.now - since >= span);
        let reason = if has_passed(self.gone, if self.has_seen { Self::GONE } else { Self::NEVER_THERE }) {
            Some(("the extension's process is gone", false))
        } else if has_passed(self.empty, Self::LATE) {
            Some(("the extension runs but shows nothing", true))
        } else if has_passed(self.behind.map(|(_, since)| since), Self::SILENT) {
            Some(("the extension doesn't take the new scene", true))
        } else {
            None
        };
        let Some((reason, extension_too)) = reason else {
            let is_silent = has_passed(self.behind.map(|(_, since)| since), Self::POST_AGAIN) && seen.now - self.posted >= Self::POST_AGAIN;
            if is_silent {
                self.posted = seen.now;
                return (Act::Post, 1.0);
            }
            let act = self.film_trouble(&seen);
            let is_waiting = self.gone.is_some() || self.empty.is_some() || self.behind.is_some() || self.process_is_fresh(seen.now);
            let is_looking = self.film.is_some_and(|(.., done)| done != Act::LookAtFilms);
            return (act, if is_waiting || is_looking { 1.0 } else { 20.0 });
        };
        // It answered, and the answer was that it can't. One that could before is started again first.
        if self.empty.is_some() && seen.report.problem != 0 && !self.has_been_up() {
            return (Act::GiveUp { reason: "the extension reports a problem and shows nothing" }, 20.0);
        }
        let is_out = self.budget.is_spent() || (!self.has_worked && self.budget.spent >= Self::FIRST_TRIES);
        if is_out {
            let is_over = seen.now - self.budget.last >= Self::LATE;
            return if is_over { (Act::GiveUp { reason }, 20.0) } else { (Act::Nothing, 1.0) };
        }
        if !self.budget.allows(seen.now) {
            return (Act::Nothing, 1.0);
        }
        self.budget.spend(seen.now, seen.date);
        (Act::Revive { reason, extension_too }, 1.0)
    }

    /// Somebody asked for new tries: a loop that can't be played is said and looked at once more.
    pub fn forgets_film(&mut self) {
        self.film = None;
    }

    /// Posting the scene again makes the extension open the loop once more. After that somebody has to look at the file.
    fn film_trouble(&mut self, seen: &Seen) -> Act {
        if !seen.report.has_broken_film() || self.behind.is_some() || self.process_is_fresh(seen.now) {
            self.film = None;
            return Act::Nothing;
        }
        let (since, done) = match self.film {
            Some((revision, since, done)) if revision == seen.revision => (since, done),
            _ => (seen.now, Act::Nothing),
        };
        let next = match done {
            Act::Nothing => Act::Post,
            _ => Act::LookAtFilms,
        };
        let is_due = done != Act::LookAtFilms && seen.now - since >= Self::POST_AGAIN;
        self.film = Some(if is_due { (seen.revision, seen.now, next) } else { (seen.revision, since, done) });
        if is_due { next } else { Act::Nothing }
    }

    fn process_is_fresh(&self, now: f64) -> bool {
        self.process.is_some_and(|(_, since)| now - since < Self::FRESH)
    }

    fn note(&mut self, seen: &Seen) {
        let now = seen.now;
        let Some(id) = seen.process else {
            (self.process, self.empty, self.behind) = (None, None, None);
            self.gone.get_or_insert(now);
            return self.goes_down(now);
        };
        (self.gone, self.has_seen) = (None, true);
        if self.process.is_none_or(|(known, _)| known != id) {
            self.process = Some((id, now));
            self.goes_down(now);
            self.healthy = None;
        }
        if self.process_is_fresh(now) {
            return;
        }
        // Another layout: a version that says it differently. That it runs is all there is to know.
        let is_known = seen.report.layout == 1;
        // One that had surfaces and has none now was let go by macOS after a few quiet minutes. That is no trouble, unless it
        // says that there is.
        let says_why = seen.report.problem != 0 && !seen.report.has_broken_film();
        if is_known && seen.report.surfaces == 0 && (says_why || !self.has_been_up()) {
            self.behind = None;
            self.empty.get_or_insert(now);
            return self.goes_down(now);
        }
        self.empty = None;
        // Without surfaces there is nothing a new scene could be up on, and it isn't acknowledged.
        let is_behind = is_known && seen.report.surfaces > 0 && seen.report.revision != seen.revision;
        self.behind = match self.behind {
            Some((revision, since)) if is_behind && revision == seen.revision => Some((revision, since)),
            _ => is_behind.then_some((seen.revision, now)),
        };
        // Surfaces alone are no picture: it may not be able to read the scene at all.
        if is_behind && !self.is_up {
            return self.goes_down(now);
        }
        (self.is_up, self.has_worked, self.down) = (true, true, None);
        self.playing = is_known && seen.report.playing > 0;
        if now - *self.healthy.get_or_insert(now) >= Self::HEALTHY && !is_behind {
            self.budget.rest(seen.date);
        }
    }

    fn goes_down(&mut self, now: f64) {
        if std::mem::take(&mut self.is_up) {
            // For `HEALTHY` it starts over when it comes back.
            self.healthy = Some(now);
        }
        self.down.get_or_insert(now);
    }
}
