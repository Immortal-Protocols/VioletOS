//! Talk, touched where one is (28 December 2026, the owner: "when I click on Talk it should not open the talk screen, it should just show listening at the top dynamic island and then I can talk while still being on my home screen, apps etc.").
//!
//! - **Talk opens nothing.** The four go back into her button, the page is there again at once, and the word at the camera says that she hears: she is told to (`agent.cmd`), and says so herself (apps/open/agent/src/edge.rs), some
//!   hundredths of a second later. Nobody else says it for her: "Listening" stands there because the microphone is on.
//! - **Where she does not answer at once** (she did not run, and is started behind what is in front: `top calls`) it says "Connecting" until she does, and after a quarter of a minute that she cannot be had. Nothing opens for that either: only
//!   a phone without a Mac has a page to go to.
//! - **A touch on the word ends the talk**, and so does Talk touched once more, and pushing the word away: "Ended" stands there for a moment, and it goes back into the black. Pulled down it is her page, with this very talk.
//! - **What she says stands under her word**, as she says it (isle/speech.rs): the island opens for it by itself, up to three lines at a time, the page stays as light as it is and every touch beside it is the page's. When she is done it stands
//!   for a moment longer, and it is the word again. Pushed up it is that at once, and stays so until she says something else.
//! - **She does not hear on without a sign.** Whatever is done with the word: as long as she says that she hears it is there, or it is there again.
use super::*;

/// She was told to hear, and has said nothing for so long: it is said for her that she is on her way. (She asks ten times a second whether somebody wants her, so mostly she has.) And so long is she waited for, as she waits for her Mac.
const COMES: f64 = 0.25;
const WAITS: f64 = 15.0;
/// What she says is said under this.
const HERS: &str = "agent";
/// So long after it was ended she has said so, or she hears on, and the word is there again.
const HEARS_ON: f64 = 1.8;
/// What she said last can be read for so long once she is done.
const READ: f64 = 1.0;
/// Pulled down so far (points, with where it would have gone on to), what she says is her page.
const TO_HER: f32 = 40.0;
/// The word that says that it is over.
const ENDED: &str = ".ended";

#[derive(Default)]
pub struct Talk {
    pub(super) phone: violet::voice_hold::Hold,
    /// She was told to hear then, and has not said yet that she does.
    asked: Option<f64>,
    /// It was begun here, with Talk.
    pub(super) here: bool,
    /// It was ended then.
    over: Option<f64>,
    /// She is done, and what she said goes then; and somebody pushed it away.
    closes: Option<f64>,
    hid: bool,
    /// How often she was told anything: each time it is another word.
    count: u32,
}

impl Edge {
    /// Somebody talks with her, and she hears.
    pub fn talks(&self) -> bool {
        self.lasting.iter().any(|l| l.say.talk && !l.away)
    }
    /// She is told `verb` (agent/src/main.rs `handle_agent_cmd`), wherever she is.
    fn tells_her(&mut self, verb: &str) {
        self.talk.count += 1;
        let word = format!("set agent.cmd edge{}-{}:{verb}", std::process::id(), self.talk.count);
        self.sys(word);
    }
    /// Talk was touched: she hears from now on, or the talk that goes on is over. False: there is no Mac yet, and that is what her page is for.
    pub(super) fn talk(&mut self) -> bool {
        if violet::voice_hold::enabled() {
            self.tells_her("end");
            return true;
        }
        if self.facts.mac.is_none() {
            return false;
        }
        if self.talks() {
            self.ends_talk();
        } else if self.talk.asked.take().is_some() {
            // (touched twice, before she said anything)
            self.tells_her("end");
        } else {
            self.tells_her("talk");
            self.sys("top calls");
            (self.talk.asked, self.talk.over, self.talk.here) = (Some(self.now), None, true);
        }
        true
    }
    /// It is over, by a touch on what says that she hears.
    pub(super) fn ends_talk(&mut self) {
        let Some(l) = self.lasting.iter_mut().find(|l| l.say.talk) else { return };
        l.away = true;
        let key = l.key.clone();
        self.touch_signal("commit");
        if self.talk.asked.is_some() {
            self.gives_up();
        } else {
            self.tell(&key, "end");
            self.talk.over = Some(self.now);
        }
        let ended = Say::word("Ended", With::Nothing).sign("ring").opens(VIOLET).stays(1);
        self.say(ENDED, ended.clone());
        if self.liquid.isle.is_speech() {
            // (what she says goes with it, and the word is another one at once)
            self.liquid.isle.goes(false, 0.0, self.still);
            self.show(ENDED, Stands::Small(ended));
        }
    }
    /// What she says is there as long as she says it, wherever one is; on her own page it stands there.
    fn speech(&mut self) {
        let (now, clock) = (self.now, self.begun + Duration::from_secs_f64(self.now.max(0.0)));
        let here = self.front != VIOLET && self.seen && !self.open && self.hers.is_none() && self.to_her.is_none();
        let at_the_camera = self.card.as_ref().is_some_and(|c| c.stands.small() && c.stands.talk());
        let says = self.lasting.iter().find(|l| l.say.talk && !l.away).and_then(|l| l.say.says.as_ref());
        let isle = &mut self.liquid.isle;
        if !here {
            if isle.is_speech() && isle.open() && self.to_her.is_none() {
                isle.goes(false, 0.0, self.still);
            }
        } else if let Some(says) = says {
            self.talk.closes = None;
            if at_the_camera && !self.talk.hid && (!isle.is() || isle.is_speech()) {
                isle.speaks(says, (self.liquid.w.target, self.liquid.h.target), &self.f, clock);
                if !isle.open() && !isle.held() {
                    isle.goes(true, 0.0, self.still);
                    self.beside.go(self.still);
                    self.liquid.beside(None, self.still);
                }
            }
        } else {
            self.talk.hid = false;
            if isle.is_speech() && isle.open() {
                let closes = *self.talk.closes.get_or_insert(now + READ);
                if now >= closes {
                    self.talk.closes = None;
                    isle.goes(false, 0.0, self.still);
                }
            }
        }
        self.liquid.isle.speech_goes_on(clock, self.still);
    }
    /// A finger was on what she says, and has let go of it.
    pub(super) fn speech_let_go(&mut self, moved: bool, dy: f32, speed: f32, lost: bool) {
        if lost {
            self.liquid.isle.goes(self.liquid.isle.open(), 0.0, self.still);
        } else if !moved {
            self.ends_talk();
        } else if dy + speed * 0.12 > TO_HER {
            self.isle_to_her();
        } else {
            self.talk.hid = !self.liquid.isle.lets_go(speed);
            self.touch_signal("tick");
        }
    }
    /// She has not come, and need not any more.
    fn gives_up(&mut self) {
        self.talk.asked = None;
        self.tells_her("end");
        self.hush(HERS);
    }
    /// She said something of a talk.
    pub(super) fn talk_said(&mut self, s: &Say) {
        if s.talk {
            self.talk.here &= self.talk.asked.take().is_some() || self.lasting.iter().any(|l| l.say.talk);
        }
    }
    pub(super) fn talk_step(&mut self) {
        self.speech();
        if let Some(asked) = self.talk.asked {
            if self.now >= asked + WAITS {
                self.gives_up();
                self.say("notalk", Say::note("Violet does not answer", "Try again in a moment").sign("ring"));
            } else if self.now >= asked + COMES && !self.talks() {
                self.say(HERS, Say::word("Connecting", With::Dots).opens(VIOLET).talks(true));
                // (that was not her)
                (self.talk.asked, self.talk.here) = (Some(asked), true);
            }
        }
        if self.talk.over.is_some_and(|t| self.now >= t + HEARS_ON) {
            self.talk.over = None;
            if let Some(l) = self.lasting.iter_mut().find(|l| l.say.talk && l.away) {
                l.away = false;
                self.next_if_free();
            }
        }
    }
    pub(super) fn talk_due(&self) -> Option<f64> {
        self.talk.asked.map(|t| t + if self.talks() { WAITS } else { COMES }).into_iter().chain(self.talk.over.map(|t| t + HEARS_ON)).chain(self.talk.closes).reduce(f64::min)
    }
}
