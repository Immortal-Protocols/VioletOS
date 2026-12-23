//! What is on someone's mind, and where each thing stands. Pure: no clock, no screen, no files.
//! Days are counted since 1970.

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Status {
    Inbox,
    Next,
    Waiting,
    Someday,
    Done,
}

pub const STATUSES: [Status; 5] = [Status::Inbox, Status::Next, Status::Waiting, Status::Someday, Status::Done];

#[derive(Clone, PartialEq, Debug)]
pub struct Item {
    pub id: u32,
    pub title: String,
    pub status: Status,
    pub context: String,
    pub project: String,
    /// Who or what it waits for.
    pub waiting: String,
    pub due: Option<i64>,
}

/// The three words an item can carry.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tag {
    Context,
    Project,
    Waiting,
}

impl Item {
    pub fn tag(&self, tag: Tag) -> &String {
        match tag {
            Tag::Context => &self.context,
            Tag::Project => &self.project,
            Tag::Waiting => &self.waiting,
        }
    }
    pub fn tag_mut(&mut self, tag: Tag) -> &mut String {
        match tag {
            Tag::Context => &mut self.context,
            Tag::Project => &mut self.project,
            Tag::Waiting => &mut self.waiting,
        }
    }
    fn open(&self) -> bool {
        self.status != Status::Done
    }
}

#[derive(Clone, PartialEq, Debug, Default)]
pub struct List {
    pub items: Vec<Item>,
}

impl List {
    pub fn get(&self, id: u32) -> Option<&Item> {
        self.items.iter().find(|i| i.id == id)
    }
    pub fn get_mut(&mut self, id: u32) -> Option<&mut Item> {
        self.items.iter_mut().find(|i| i.id == id)
    }

    pub fn capture(&mut self, title: &str) -> u32 {
        let id = self.items.iter().map(|i| i.id).max().unwrap_or(0) + 1;
        self.items.push(Item { id, title: title.into(), status: Status::Inbox, context: String::new(), project: String::new(), waiting: String::new(), due: None });
        id
    }

    pub fn count(&self, status: Status) -> usize {
        self.items.iter().filter(|i| i.status == status).count()
    }

    /// The ids of one status in groups: the inbox and someday in one, next by context, waiting
    /// by who. Within a group what is due comes first, soonest first; then as captured. Groups
    /// stand by name, the one without a name last.
    pub fn groups(&self, status: Status) -> Vec<(String, Vec<u32>)> {
        let tag = match status {
            Status::Next => Some(Tag::Context),
            Status::Waiting => Some(Tag::Waiting),
            _ => None,
        };
        self.grouped(|i| i.status == status, tag)
    }

    /// Everything open that has a project, by project.
    pub fn projects(&self) -> Vec<(String, Vec<u32>)> {
        self.grouped(|i| i.open() && !i.project.is_empty(), Some(Tag::Project))
    }

    fn grouped(&self, of: impl Fn(&Item) -> bool, tag: Option<Tag>) -> Vec<(String, Vec<u32>)> {
        let mut items: Vec<&Item> = self.items.iter().filter(|i| of(i)).collect();
        items.sort_by_key(|i| (i.due.unwrap_or(i64::MAX), i.id));
        let mut out: Vec<(String, Vec<u32>)> = Vec::new();
        for i in items {
            let name = tag.map_or("", |t| i.tag(t).as_str());
            match out.iter_mut().find(|g| g.0.eq_ignore_ascii_case(name)) {
                Some(g) => g.1.push(i.id),
                None => out.push((name.into(), vec![i.id])),
            }
        }
        out.sort_by_key(|g| (g.0.is_empty(), g.0.to_lowercase()));
        out
    }

    /// The words already used for a tag that go with what is being typed, the most used first.
    pub fn words(&self, tag: Tag, typed: &str) -> Vec<String> {
        let typed = typed.trim().to_lowercase();
        let mut used: Vec<(String, usize)> = Vec::new();
        for i in self.items.iter().filter(|i| i.open()) {
            let word = i.tag(tag);
            if word.is_empty() || !word.to_lowercase().contains(&typed) {
                continue;
            }
            match used.iter_mut().find(|u| u.0.eq_ignore_ascii_case(word)) {
                Some(u) => u.1 += 1,
                None => used.push((word.clone(), 1)),
            }
        }
        used.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
        let mut words: Vec<String> = used.into_iter().map(|u| u.0).collect();
        if tag == Tag::Context {
            for known in ["Home", "Phone", "Computer", "Errands", "Work"] {
                if known.to_lowercase().contains(&typed) && !words.iter().any(|w| w.eq_ignore_ascii_case(known)) {
                    words.push(known.into());
                }
            }
        }
        words
    }

    /// The order of a review: what is due by today, the inbox, what waits, next, someday.
    pub fn review(&self, today: i64) -> Vec<u32> {
        let rank = |i: &Item| match i.status {
            _ if i.due.is_some_and(|d| d <= today) => 0,
            Status::Inbox => 1,
            Status::Waiting => 2,
            Status::Next => 3,
            _ => 4,
        };
        let mut items: Vec<&Item> = self.items.iter().filter(|i| i.open()).collect();
        items.sort_by_key(|i| (rank(i), i.due.unwrap_or(i64::MAX), i.id));
        items.iter().map(|i| i.id).collect()
    }

    // ------------------------------------------------------------ saved form

    /// One item a line, its fields apart by tabs; due is "-" when there is none.
    pub fn save(&self) -> String {
        let mut out = String::from("capta 1");
        for i in &self.items {
            let due = i.due.map_or("-".into(), |d| d.to_string());
            out += &format!("\n{}\t{}\t{due}\t{}\t{}\t{}\t{}", i.id, i.status as u8, i.context, i.project, i.waiting, i.title);
        }
        out
    }

    /// None when the text is not a list this version can read whole: it is then left alone.
    pub fn load(text: &str) -> Option<List> {
        let mut lines = text.split('\n');
        if lines.next()? != "capta 1" {
            return None;
        }
        let items = lines.map(|line| {
            let mut f = line.splitn(7, '\t');
            let mut next = || f.next().map(str::to_string);
            Some(Item {
                id: next()?.parse().ok()?,
                status: *STATUSES.get(next()?.parse::<usize>().ok()?)?,
                due: match next()?.as_str() {
                    "-" => None,
                    d => Some(d.parse().ok()?),
                },
                context: next()?,
                project: next()?,
                waiting: next()?,
                title: next()?,
            })
        }).collect::<Option<Vec<_>>>()?;
        Some(List { items })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn list() -> List {
        let mut l = List::default();
        for (title, status, context, waiting, due) in [
            ("a", Status::Next, "Phone", "", None),
            ("b", Status::Next, "", "", None),
            ("c", Status::Next, "home", "", Some(10)),
            ("d", Status::Next, "Home", "", Some(5)),
            ("e", Status::Waiting, "", "Marco", None),
            ("f", Status::Inbox, "", "", None),
            ("g", Status::Someday, "", "", Some(4)),
            ("h", Status::Done, "Phone", "", Some(1)),
        ] {
            let id = l.capture(title);
            let i = l.get_mut(id).unwrap();
            (i.status, i.context, i.waiting, i.due) = (status, context.into(), waiting.into(), due);
        }
        l
    }

    #[test]
    fn groups_by_context_with_what_is_due_first() {
        let l = list();
        let g = l.groups(Status::Next);
        assert_eq!(g.iter().map(|g| g.1.clone()).collect::<Vec<_>>(), [vec![4, 3], vec![1], vec![2]]);
        assert_eq!(l.groups(Status::Waiting), [("Marco".to_string(), vec![5])]);
        assert_eq!(l.groups(Status::Inbox), [(String::new(), vec![6])]);
        assert!(l.projects().is_empty());
    }

    #[test]
    fn review_starts_with_what_is_due() {
        assert_eq!(list().review(5), [7, 4, 6, 5, 3, 1, 2]);
    }

    #[test]
    fn words_offer_what_was_used_then_the_usual_ones() {
        let l = list();
        assert_eq!(l.words(Tag::Context, "")[0], "home");
        assert_eq!(l.words(Tag::Context, "ph"), ["Phone"]);
        assert_eq!(l.words(Tag::Waiting, "mar"), ["Marco"]);
        assert!(l.words(Tag::Project, "").is_empty());
    }

    #[test]
    fn saved_and_read_back() {
        let l = list();
        assert_eq!(List::load(&l.save()), Some(l));
        assert_eq!(List::load(&List::default().save()), Some(List::default()));
        for bad in ["", "capta 2", "capta 1\n1\t1", "capta 1\n1\t9\t-\t\t\t\tx", "capta 1\n1\t1\tq\t\t\t\tx"] {
            assert_eq!(List::load(bad), None, "{bad}");
        }
    }
}
