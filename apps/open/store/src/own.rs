//! What the store says of one application, and the pages it says that on, the same whoever made it (violet::shop::product, violet::shop::versions; My Violet has them too, said with what it knows).
//! Until 27 December one of one's own had a second page here, with its sign in a tile and its versions in rows with a key each. The owner: "I want that one to look like the App Store's detail page
//! of an app".
//!
//! **Which version there is to have** is worked out here as well: which one the phone has, whether there is a newer one (`update`), and what GitHub knows of all of them (`figures`). What is on
//! this phone the store follows, whoever made it, so that its row in My apps can say Update.
//!
//! **Made by me** (the owner, 27 December: "I don't like in the App Store the 'made by me' that the apps are the screens and not the icons"): each is its sign, as on Home, with its name and one
//! line that is true, in rows as what is installed and as "Mod an app" has them. (On tiles of two across it was looked at too, with 3 and with 17 of them: every game has the same sign, so they
//! said nothing but the name, and an odd number leaves a hole.)
use super::*;
use violet::{
    faceplate::ask::Row,
    shop::{
        product::{self, Act, Fact, Fork, From, Product},
        versions::{self, Version, Versions},
    },
};

/// One of one's own in its row.
pub struct Mine {
    pub sign: String,
    pub name: String,
    pub line: String,
    /// How often it was fetched, at the end of its row.
    pub got: String,
    /// The room a key at the end of its row takes.
    pub end: f32,
}

impl Front<'_> {
    /// An application's sign wherever it stands for that: Home's.
    pub fn marked(&self, app: &App) -> String {
        p::of_app(&app.id, &app.name)
    }

    /// What stands under "Made by me".
    pub(super) fn made_by_me(&self, page: &mut Page, f: &Typography) {
        Self::label(page, "Made by me");
        let mine = shelf::made(&self.apps, &self.me);
        for (i, app) in mine.iter().enumerate() {
            let n = self.no(app);
            let end = if app.own { p::pill_width(f, "Add") + 12.0 } else { 0.0 };
            let got = self.figures(app).filter(|f| !f.releases.is_empty()).and_then(|f| f.total()).map_or(String::new(), count);
            let room = TW - p::BY_SIGN - st::IN - end - if got.is_empty() { 0.0 } else { f.width(p::body(), &got) + 32.0 };
            Self::row(page, i == 0, p::ROW_H, El::Own(Own::Mine(Mine { sign: self.marked(app), name: app.name.clone(), line: self.last_of(f, app, room), got, end })), Some(Hit::App(n)));
            if app.own {
                Self::pill(page, p::ROW_H, "Add", Hit::Add(n));
            }
        }
        if mine.is_empty() {
            page.violet(0.0, MAKE, Hit::Make);
        }
    }
    /// Its newest version and the day that came out, as far as there is room; or how it stands with it.
    fn last_of(&self, f: &Typography, app: &App, room: f32) -> String {
        if app.own {
            return HERE_ALONE.into();
        }
        match self.figures(app).map(|f| f.releases.first()) {
            Some(Some(r)) => {
                let (number, day) = (version(&r.tag), if r.at > 0 { made::date(self.clock.day(r.at)) } else { String::new() });
                let ways = [format!("Version {number}, {day}"), format!("{number}, {day}"), format!("Version {number}")];
                ways.into_iter().skip(if day.is_empty() { 2 } else { 0 }).find(|line| f.width(p::body(), line) <= room).unwrap_or(number)
            }
            Some(None) => "No release yet".into(),
            None => "In the store".into(),
        }
    }

    // ------------------------------------------------------------ what is known of one

    /// It is in the store, for everybody to find.
    fn listed(app: &App) -> bool {
        !app.repo.is_empty() && (app.indexed || !app.since.is_empty())
    }
    /// Those the store asks GitHub about by itself: one's own, and what is on this phone of others'.
    pub(super) fn followed(&self) -> Vec<&App> {
        let mut all = shelf::made(&self.apps, &self.me);
        let others = shelf::here(&self.apps).into_iter().filter(|a| !a.own && !a.repo.is_empty() && !all.iter().any(|b| b.key == a.key)).collect::<Vec<_>>();
        all.extend(others);
        all
    }
    pub(super) fn follows(&self, app: &App) -> bool {
        app.own || self.mine(app) || app.here && app.removable
    }
    /// What GitHub said came out of it.
    pub(super) fn figures(&self, app: &App) -> Option<&made::Figures> {
        if app.indexed { return self.signed_figures.get(&app.key); }
        self.about.get(&app.key).and_then(|a| a.figures.as_ref()).or_else(|| self.kept.get(&app.repo))
    }
    /// Which version the phone has: its number, or "1.2+" for a build that came after that. None: it has none, or nobody knows which.
    pub(super) fn is(&self, app: &App) -> Option<String> {
        let figures = self.figures(app);
        if app.here && app.indexed {
            return self.entry(app)?.preview?.installed_tag().map(version);
        }
        let known = self.copies.get(&app.id).filter(|_| app.here && !app.own).and_then(|c| made::which(c, figures, app.pushed));
        // (one alone, and nobody knows of another build: that is it)
        let alone = || figures.filter(|f| app.here && f.releases.len() == 1).map(|f| version(&f.releases[0].tag));
        known.or_else(alone)
    }
    /// The version that would take the place of the one on the phone: the newest there is, if it is another one and can be had. None: nobody knows of any.
    pub(super) fn update(&self, app: &App) -> Option<String> {
        if !app.here || !app.removable || app.own || self.store.guarded.contains(&app.id) {
            return None;
        }
        if app.indexed || crate::github::index::enabled() {
            return self.entry(app)?.preview?.update().map(|r| version(&r.tag));
        }
        let newest = self.figures(app)?.releases.first().filter(|r| r.fits)?;
        let (is, number) = (self.is(app)?, version(&newest.tag));
        (is != number && !is.ends_with('+')).then_some(number)
    }
    /// Whether the phone has a newer build of one's own than everybody else gets.
    fn newer(&self, app: &App) -> bool {
        self.mine(app) && self.copies.get(&app.id).is_some_and(|c| made::newer(c, self.figures(app), app.pushed))
    }

    // ------------------------------------------------------------ its page

    pub(super) fn one(&self, f: &Typography, n: u16) -> Page {
        let Some(app) = self.app(n) else { return Page::new(800.0, true) };
        let (goal, does) = self.goal(app);
        let forks = self.about.get(&app.key).map_or(&[][..], |a| &a.forks);
        // (one that is in the store too has a page here; of the others at least who made it)
        let leads: Vec<Hit> = forks.iter().map(|k| self.apps.iter().find(|a| a.repo.eq_ignore_ascii_case(&k.repo)).map_or(Hit::Person(self.who(&k.by)), |a| Hit::App(self.no(a)))).collect();
        product::page(f, self.product(f, app, &goal, forks), &|act| match act {
            Act::Back => Hit::Back,
            Act::Look => Hit::Full,
            Act::Key => does,
            Act::ReleaseChoice => Hit::ReleaseChoice,
            Act::Star => Hit::Star,
            Act::Rest => Hit::Rest,
            Act::Versions(from) => Hit::Versions(from),
            Act::Forks => Hit::Forks,
            // (before them stands the app itself)
            Act::Fork(k) => leads.get((k as usize).wrapping_sub(1)).copied().unwrap_or(Hit::Forks),
            Act::Maker => Hit::Person(self.who(&app.by)),
            Act::Mod => Hit::Mod,
            Act::Share => Hit::Add(n),
            Act::Row(k) => Hit::Row(k),
            Act::Take(k) => Hit::Take(k),
        })
    }
    fn product(&self, f: &Typography, app: &App, goal: &Goal, forks: &[looks::Fork]) -> Product {
        let (figures, listed, mine) = (self.figures(app), Self::listed(app), self.mine(app));
        let releases = figures.map_or(&[][..], |f| &f.releases);
        let one = |n: u64, word: &str, act: Option<Act>| (count(n), format!("{word}{}", if n == 1 { "" } else { "s" }), act);
        let past = |from| (!releases.is_empty()).then_some(Act::Versions(from));
        let mut known = Vec::new();
        // (one that came by its address is on GitHub too, but not in the store: nobody has asked how many stars it has)
        if listed {
            known.push(one(self.stars.count(&app.repo, app.stars) as u64, "star", None));
        }
        match figures.and_then(|f| f.total()) {
            Some(n) if !releases.is_empty() || !mine => known.push(one(n, "download", past(From::Downloads))),
            None if listed && !mine => known.push(("\u{2013}".into(), "downloads".into(), past(From::Downloads))),
            _ => {}
        }
        match mine {
            true if !releases.is_empty() => known.push(one(releases.len() as u64, "version", past(From::Count))),
            false if listed => known.push(one(app.forks as u64, "fork", Some(Act::Forks))),
            _ => {}
        }
        let selected = self.entry(app).filter(|e| e.preview.is_some()).and_then(|e| e.status());
        let line = match (selected.as_ref().unwrap_or(&app.line), app.own) {
            (line, _) if !line.is_empty() => line.clone(),
            (_, true) => HERE_ALONE.into(),
            _ if app.by.is_empty() => String::new(),
            _ => format!("By @{}", app.by),
        };
        let itself = listed.then(|| Fork { name: app.name.clone(), by: format!("By @{}", app.by), ..Fork::default() });
        Product {
            name: app.name.clone(),
            line,
            pic: app.key.clone(),
            sign: self.sign_for(app),
            looks: self.pics.contains_key(&app.key),
            figures: known,
            key: Some((self.arrival(&app.key, goal), matches!(goal, Goal::Key(_)))),
            star: (listed && !mine).then(|| self.stars.given(&app.repo)),
            rest: !self.rest_of(app).is_empty(),
            // (what the line at its head says already is not said again)
            text: if app.text.trim_end_matches('.') == p::short(f, &app.line, product::LINE_W) { String::new() } else { app.text.clone() },
            maker: (!app.by.is_empty()).then(|| (format!("@{}", app.by), format!("{} in the store", counted(shelf::by(&self.apps, &app.by).len() as u64, "app")))),
            forks: itself.into_iter().chain(forks.iter().map(|k| Fork { name: k.name.clone(), by: format!("@{}", k.by), count: if k.stars > 0 { count(k.stars as u64) } else { String::new() }, leads: true })).collect(),
            modded: app.own || !app.repo.is_empty(),
            facts: self.facts(app, past(From::Row)),
        }
    }
    fn facts(&self, app: &App, past: Option<Act>) -> Vec<Fact> {
        let mut facts = vec![Fact::new("Category", KINDS[app.kind as usize].0)];
        if let Some(size) = app.size.or(self.figures(app).map(|f| f.size)).filter(|s| *s > 0) {
            facts.push(Fact::new("Size", crate::format_size(size)));
        }
        let entry = self.entry(app);
        let caps = entry.as_ref().filter(|e| e.preview.is_some()).map_or(&app.uses, |e| &e.uses);
        let uses: Vec<String> = caps.iter().map(|u| use_word(u)).filter(|u| !u.is_empty()).collect();
        if !uses.is_empty() {
            facts.push(Fact::new("Uses", uses.join(", ")));
        }
        if let Some(entry) = entry {
            if entry.revoked { facts.push(Fact::new("Installed", "Revoked")); }
            if let Some(p) = &entry.preview {
                if app.here {
                    if !entry.revoked {
                        facts.push(Fact::new("Installed", p.installed_label().unwrap_or_else(|| "Unknown".into())));
                    }
                    if let Some(mode) = p.preference() {
                        facts.push(Fact::new("Updates", mode).leads(Act::ReleaseChoice));
                    }
                    if let Some(dev) = p.alternative().filter(|r| Some(r.tag.as_str()) != p.installed_tag()) {
                        facts.push(Fact::new("Developer", format!("{} · Not reviewed", dev.tag)));
                    }
                } else if let Some(label) = p.other_label() {
                    facts.push(Fact::new("Version", label).leads(Act::ReleaseChoice));
                }
                let tag = p.offer().map_or("", |r| r.tag.as_str());
                facts.push(Fact::new("Release", format!("{tag} · {}", p.summary(None, entry.baseline.as_deref()))));
                if let Some(r) = p.offer().filter(|r| !r.why.is_empty()) {
                    facts.push(Fact::new("Reason", r.why.clone()));
                }
            } else if crate::github::index::enabled() && !app.repo.is_empty() {
                facts.push(Fact::new("Permissions", "Unavailable"));
                facts.push(Fact::new("Release", "Not reviewed"));
            }
        }
        let releases = self.figures(app).map_or(&[][..], |f| &f.releases);
        let is = if app.indexed {
            past.map(|_| "All versions".to_owned())
        } else {
            match self.is(app) {
                Some(is) => Some(is.strip_suffix('+').map_or(is.clone(), |n| format!("Newer than {n}"))),
                None if app.here && !releases.is_empty() => Some(counted(releases.len() as u64, "version")),
                None if app.repo.is_empty() && !app.removable => Some("Part of Violet".into()),
                None => releases.first().map(|r| version(&r.tag)),
            }
        };
        if let Some(is) = is {
            facts.push(Fact { act: past, ..Fact::new("Version", is) });
        }
        if !app.repo.is_empty() {
            facts.push(Fact::new("Code", "GitHub"));
        }
        // (Home leads here with "Open source": the way there is seen, and not only behind the dots)
        if app.own {
            facts.push(Fact::new("Open source", "Add to the App Store").leads(Act::Share));
        }
        facts
    }

    // ------------------------------------------------------------ its versions

    pub(super) fn past(&self, f: &Typography, n: u16) -> Page {
        let Some(app) = self.app(n) else { return Page::new(800.0, true) };
        versions::page(f, &self.versions(app).0, &self.opens, &|act| match act {
            Act::Row(k) => Hit::Row(k),
            Act::Take(k) => Hit::Take(k),
            _ => Hit::Back,
        })
    }
    /// Its versions, the newest first, and the number of each: before them the build on this phone, if that is newer than all of them.
    fn versions(&self, app: &App) -> (Versions, Vec<Option<String>>) {
        let (figures, now) = (self.figures(app), violet::time::now_utc());
        let releases = figures.map_or(&[][..], |f| &f.releases);
        let is = self.is(app);
        let here = releases.iter().position(|r| is.as_deref() == Some(version(&r.tag).as_str()));
        let (mut rows, mut numbers) = (Vec::new(), Vec::new());
        if let Some(number) = is.as_ref().filter(|_| here.is_none()) {
            let day = number.strip_suffix('+').map_or(format!("Version {number}"), |n| format!("Newer than {n}"));
            rows.push(Version { name: "On this phone".into(), day, here: true, key: if self.newer(app) { "Publish" } else { "" }, ..Version::default() });
            numbers.push(None);
        }
        // (while one comes no other one is asked for; and nobody can do anything about one that this phone cannot run)
        let free = self.comes(&app.key).is_none() && !self.store.guarded.contains(&app.id);
        for (n, r) in releases.iter().enumerate() {
            let number = version(&r.tag);
            let key = match here {
                _ if here == Some(n) || !free || (!app.indexed && !r.fits) => "",
                _ if !app.here => "Install",
                Some(h) if n < h => "Update",
                // (a build that is none of these came after the last of them, or before it: then that is newer. My Violet says the same: facts.rs `came_out`)
                None if n == 0 && is.as_ref().is_none_or(|is| !is.ends_with('+')) => "Update",
                _ => "Go back to this",
            };
            let (key, news) = match self.entry(app).filter(|_| crate::github::index::enabled()) {
                Some(e) => {
                    let summary = e.preview.as_ref().and_then(|p| p.for_tag(&r.tag, e.baseline.as_deref()));
                    let key = if e.preview.as_ref().is_none_or(|p| !p.permits(&r.tag)) { "" } else { key };
                    (key, format!("{}\n{}", summary.as_deref().unwrap_or("Not reviewed · Permissions unavailable"), r.news))
                }
                None => (key, r.news.clone()),
            };
            rows.push(Version { name: format!("Version {number}"), day: self.clock.when(r.at, now), got: r.downloads.map(count).unwrap_or_default(), here: here == Some(n), news, key });
            numbers.push(Some(number));
        }
        let all = figures.and_then(|f| f.total()).filter(|n| *n > 0).map(|n| {
            let lately = figures.and_then(|f| f.recent(self.clock.day(now)));
            (count(n), format!("download{}{}", if n == 1 { "" } else { "s" }, lately.map_or(String::new(), |l| format!(", {l}"))))
        });
        // (nobody has counted one: then the rows say nothing of it either)
        if figures.and_then(|f| f.total()) == Some(0) {
            rows.iter_mut().for_each(|r| r.got.clear());
        }
        let why = self.gone.get(&app.repo.to_lowercase()).copied().or(self.why).filter(|_| self.follows(app));
        let mut notes = made::note(figures.filter(|_| app.indexed || self.follows(app)).map_or(0, |f| f.at),
                                   why.filter(|_| !app.indexed), now, &self.clock);
        match figures.map(|f| f.sample) {
            Some(made::Sample::Truncated) => notes.push("Showing a partial download history".into()),
            Some(made::Sample::Unknown) => notes.push("Download totals unavailable".into()),
            _ => {}
        }
        (Versions { app: app.name.clone(), all, rows, notes }, numbers)
    }
    /// A row of them was touched: it opens, or closes.
    pub(super) fn opens_row(&mut self, f: &Typography, n: usize) {
        let Some(it) = self.shown().map(|a| self.versions(a).0) else { return };
        let (now, still, off) = (self.time(), self.still, self.list_ref().offset());
        let at = self.opens.touch(f, &it, n, [off, VIEW], now, still);
        self.fit(f);
        if let Some(at) = at {
            self.list().set(at);
        }
    }
    /// The rows of the versions go on to `now`, and the page with them. True: they moved.
    pub fn rows_go_on(&mut self, f: &Typography, now: Instant) -> bool {
        let Some(along) = self.opens.step(now) else { return false };
        self.fit(f);
        if let Some(at) = along {
            self.list().set(at);
        }
        true
    }
    /// The key in a version's row: that one takes the place of the one that is here, which the application's own page says; or the build on this phone goes into the store.
    pub(super) fn takes(&mut self, row: usize) -> Option<Ask> {
        let app = self.shown()?.clone();
        let number = self.versions(&app).1.into_iter().nth(row)?;
        let Some(number) = number else {
            self.renews(self.no(&app));
            return None;
        };
        let entry = self.entry(&app).filter(|_| self.comes(&app.key).is_none())?;
        self.store.message.clear();
        self.wrong = None;
        self.inspects(&app);
        self.store.request_number(&entry, &number);
        self.wants = Some((app.key.clone(), number.clone()));
        self.bringing = Some((app.key, number));
        Some(Ask::Close)
    }
    pub(super) fn adds(&mut self, n: u16) {
        let Some(name) = self.app(n).map(|a| a.name.clone()) else { return };
        self.ask(&format!("Put {name} into the App Store: its code and a finished build on my GitHub, under the topic violetos, with a picture of it as phone.png."));
    }
    fn renews(&mut self, n: u16) {
        let Some((name, repo)) = self.app(n).map(|a| (a.name.clone(), a.repo.clone())) else { return };
        self.ask(&format!("Update {name} in the App Store: put the code of the build that is on my phone and a finished build of it on github.com/{repo} as a new release."));
    }

    // ------------------------------------------------------------ the rest

    /// What else one does with it, each in a row.
    fn rest_of(&self, app: &App) -> Vec<(Row, Hit)> {
        let n = self.no(app);
        let mut rows = Vec::new();
        if app.own {
            rows.push((Row::new("Add to the App Store"), Hit::Add(n)));
        } else if !app.repo.is_empty() {
            rows.push((Row::new("Copy link"), Hit::Link(n)));
        }
        if app.here && app.removable && !self.store.removing.contains(&app.key) {
            rows.push((Row::new("Delete"), Hit::Delete(n)));
        }
        rows
    }
    /// The round key in the corner: the box with that.
    pub(super) fn shows_the_rest(&mut self) {
        let Some(app) = self.shown().cloned() else { return };
        let (rows, does) = self.rest_of(&app).into_iter().unzip();
        self.rest = does;
        self.question = Some((app.key, Question::list(fp::look::exchanged(), rows)));
    }
    /// One of them was chosen: Delete becomes the question, in the same box; everything else is done once that is away.
    pub fn chose(&mut self, f: &Typography, row: usize) {
        match self.rest.get(row) {
            Some(Hit::Delete(n)) => {
                let new = self.asks(f, *n);
                if let (Some((_, new)), Some((_, ask))) = (new, &mut self.question) {
                    ask.turns(new);
                }
            }
            hit => self.then = hit.copied(),
        }
    }
}
/// What there is to say of one that Violet made here, and nobody else has.
const HERE_ALONE: &str = "Only on this phone";
