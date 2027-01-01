use super::*;
use crate::{llm, Activity, Agent, Msg};
#[cfg(feature="phone-live")]
use std::time::{Duration,Instant};

pub(crate) struct Phone {
    page: Page,
    #[cfg(feature="phone-live")]
    live:live::Session,
    #[cfg(feature = "phone-voice")]
    speech: Option<speech::Turn>,
    #[cfg(feature = "phone-voice")]
    system_hold: bool,
    #[cfg(feature = "phone-voice")]
    voice_turn: bool,
    #[cfg(feature = "phone-voice")]
    hold_input: violet::voice_hold::Receiver,
    #[cfg(feature = "phone-voice")]
    playback: playback::Playback,
    tx: mpsc::SyncSender<Update>,
    rx: mpsc::Receiver<Update>,
    cancel: Arc<AtomicBool>,
    service: Option<app_model::Session>,
    down: Option<(i32, i32)>,
}
impl Phone {
    pub(crate) fn new(paired: bool) -> Self {
        let (tx, rx) = mpsc::sync_channel(32);
        Self {
            #[cfg(feature="phone-live")]
            live:Default::default(),
            #[cfg(feature = "phone-voice")]
            speech: None,
            #[cfg(feature = "phone-voice")]
            system_hold: false,
            #[cfg(feature = "phone-voice")]
            voice_turn: false,
            #[cfg(feature = "phone-voice")]
            hold_input: Default::default(),
            #[cfg(feature = "phone-voice")]
            playback: playback::Playback::default(),
            page: Page::new(auth::account(), paired),
            tx,
            rx,
            cancel: Arc::new(AtomicBool::new(false)),
            service: None,
            down: None,
        }
    }
    #[cfg(feature="phone-live")]
    pub(crate) fn warm_on_home(&self) {
        let now=Instant::now();
        #[cfg(feature="phone-timing")]
        println!("agent: warm home {}",violet::device::monotonic_us());
        super::warm_worker("live",5,now,live::warm);
        super::warm_worker("asr",6,now,speech::warm);
        self.playback.warm_on_home(now);
    }
    pub(crate) fn idle(&self) -> bool {
        #[cfg(feature = "phone-voice")]
        if self.speech.is_some() { return false; }
        self.page.busy == Busy::Idle && self.page.action.is_none()
    }
    pub(crate) fn close(&mut self) {
        phone_tools::stop_all();
        #[cfg(feature="phone-live")] self.live.stop();
        #[cfg(feature = "phone-voice")]
        { self.speech.take(); self.playback.close(); self.voice_turn=false; self.system_hold=false; self.hold_input.clear(); }
        self.service.take();
    }
}
pub(crate) struct Service {
    _mac: Option<llm::Server>,
}
impl Service {
    pub(crate) fn start(view: &mut Agent, owner: &llm::Owner) -> std::io::Result<Self> {
        if let Some(phone) = view.phone.as_mut() {
            phone.service = Some(app_model::Session::start(
                owner,
                phone.page.account.is_some(),
            )?);
            Ok(Self { _mac: None })
        } else {
            let (submit, cancel, wake) = (view.tx.clone(), view.tx.clone(), view.tx.clone());
            // Apps' live sessions are the Mac's only (docs/app-sessions.md): On-phone mode refuses them.
            view.live.set_wake(move || {
                let _ = wake.send(Msg::Live);
            });
            Ok(Self {
                _mac: Some(llm::serve_with_sessions(
                    owner,
                    move |r| submit.send(Msg::Llm(r)).is_ok(),
                    move |id| {
                        let _ = cancel.send(Msg::LlmCancel(id));
                    },
                    Some(view.live.clone()),
                )?),
            })
        }
    }
}
impl Agent {
    pub(crate) fn refresh_phone(&mut self) {
        let Some(phone) = self.phone.as_mut() else {
            return;
        };
        let page = &phone.page;
        if let Some(option) = self.models.options.iter_mut().find(|o| o.id == "phone") {
            let snapshot = page.models.snapshot();
            let rows = snapshot.and_then(Result::ok).unwrap_or_default();
            if option.models != rows {
                option.models = rows.to_vec();
            }
            option.model = page.models.selected().map(String::from);
            option.available = !matches!(snapshot, Some(Err(_)));
            option.reason = snapshot.and_then(Result::err).unwrap_or("").into();
        }
        self.lines.clone_from(&page.lines);
        self.partial = (!page.partial.is_empty()).then(|| page.partial.clone());
        self.activity = if matches!(page.busy, Busy::Reply | Busy::Install) {
            Activity::Thinking
        } else {
            Activity::Listening
        };
        if page.action.is_some() || page.retry { self.composer.typing = false; }
        self.composer.message = page.notice.into();
        #[cfg(feature = "phone-voice")]
        if page.notice.is_empty() && phone.playback.active() {
            self.composer.message = "Voice reply…".into();
        }
        if let Some(service) = &phone.service {
            service.available(page.account.is_some() && page.busy != Busy::Logout);
        }
        self.dirty = true;
    }
    #[cfg(feature = "phone-voice")]
    pub(crate) fn press_phone_mic(&mut self) { self.begin_phone_turn(false); }
    #[cfg(feature = "phone-voice")]
    fn begin_phone_turn(&mut self, system: bool) {
        let Some(phone) = self.phone.as_mut() else { return };
        if (!system && !self.focused) || !phone.idle() || phone.page.settings || phone.page.account.is_none()
            || phone.page.retry || self.models.open || self.change_route {
            self.composer.message = "Finish the current action first.".into();
        } else {
            #[cfg(feature="phone-live")] phone.live.pause();
            phone.playback.stop();
            match speech::Turn::start() {
                Ok(turn) => {
                    phone.speech = Some(turn);
                    phone.system_hold = system;
                    phone.voice_turn = true;
                    phone.playback.warm();
                    self.composer.message = "Listening… Release to send.".into();
                }
                Err(e) => self.composer.message = e.into(),
            }
        }
        self.dirty = true;
    }
    #[cfg(feature = "phone-voice")]
    pub(crate) fn release_phone_mic(&mut self) { self.release_phone_turn(false); }
    #[cfg(feature = "phone-voice")]
    fn release_phone_turn(&mut self, system: bool) {
        if self.phone.as_ref().filter(|p|p.system_hold == system).and_then(|p| p.speech.as_ref()).is_some_and(speech::Turn::release) {
            timing::release(false);
            self.composer.message = "Transcribing on phone…".into();
            self.dirty = true;
        }
    }
    #[cfg(feature = "phone-voice")]
    pub(crate) fn cancel_phone_mic(&mut self) {
        let Some(p) = self.phone.as_mut() else { return };
        if p.playback.active() { self.composer.message = p.page.notice.into(); }
        p.playback.stop();
        #[cfg(feature="phone-live")]
        { if p.live.enabled {self.dirty=true;} p.live.stop(); }
        p.voice_turn=false;
        p.system_hold=false;
        p.hold_input.clear();
        if p.speech.take().is_some() {
            self.composer.message = "Recording cancelled.".into();
            self.dirty = true;
        }
    }
    #[cfg(feature = "phone-voice")]
    fn poll_phone_mic(&mut self) {
        let phone = self.phone.as_mut().unwrap();
        let Some(result) = phone.speech.as_ref().and_then(speech::Turn::poll) else { return };
        phone.speech.take();
        if self.change_route || !phone.idle() || phone.page.settings
            || phone.page.retry || self.models.open || phone.page.account.is_none() {
            self.composer.message = "Voice input cancelled.".into();
        } else {
            match result {
                Ok(line) => {
                    timing::mark("asr_done",0);
                    // A voice message must preserve an unfinished typed message.
                    let p = self.phone.as_mut().unwrap();
                    let draft = std::mem::replace(&mut p.page.draft, line);
                    p.page.send(p.tx.clone(), false);
                    p.page.draft = draft;
                    p.playback.waiting = p.page.conversation.current_ticket();
                    self.refresh_phone();
                }
                Err(e) => self.composer.message = e.into(),
            }
        }
        self.dirty = true;
    }
    /// Chat and the system controls use the same capture/send engine.
    #[cfg(feature = "phone-voice")]
    pub(crate) fn phone_hold_input(&mut self, value: &str) {
        use violet::voice_hold::Action;
        let action = self.phone.as_mut().and_then(|p| p.hold_input.read(value));
        match action {
            Some(Action::Begin(_)) => {
                if let Some(p)=self.phone.as_mut() {
                    #[cfg(feature="phone-live")] p.live.stop();
                    p.speech.take(); p.playback.stop(); p.voice_turn=false;
                }
                self.begin_phone_turn(true);
            }
            Some(Action::Send) => self.release_phone_turn(true),
            Some(Action::Cancel) => self.cancel_phone_mic(),
            None => (),
        }
    }
    #[cfg(feature = "phone-voice")]
    pub(crate) fn phone_focus_lost(&mut self) {
        // Chat loses its touch release when focus moves. The side key and
        // other surfaces still own theirs while Agent is behind another app.
        if self.phone.as_ref().is_some_and(|p| p.speech.as_ref().is_some_and(speech::Turn::recording) && !p.system_hold) {
            self.cancel_phone_mic();
        }
    }
    #[cfg(feature="phone-live")]
    pub(crate) fn phone_live_command(&mut self,verb:&str){
        if !matches!(verb,"talk"|"barge"|"mute"|"end"){return;}
        if matches!(verb,"end"|"mute") {self.cancel_phone_mic();return;}
        let Some(p)=self.phone.as_mut() else{return;};
        if p.page.account.is_none() || p.page.settings || self.change_route {
            self.composer.message="Sign in to use Phone voice.".into();self.dirty=true;return;
        }
        if matches!(verb,"talk"|"barge") {
            if verb=="barge" {p.playback.stop();p.speech.take();p.live.pause();p.live.resume_after=Some(Instant::now()+Duration::from_millis(500));}
            p.live.enabled=true;p.playback.warm();self.dirty=true;
        }
    }
    #[cfg(feature="phone-live")]
    fn poll_phone_live(&mut self){
        let Some(p)=self.phone.as_mut()else{return;};
        if p.page.account.is_none() || p.page.settings || self.change_route {p.live.stop();return;}
        let can_listen=p.live.enabled && p.idle() && !p.playback.active() && p.playback.waiting.is_none()
            && !p.page.retry && !self.models.open && p.live.resume_after.is_none_or(|t|Instant::now()>=t);
        if !can_listen {p.live.pause();return;}
        if p.live.capture.is_none(){
            match live::Capture::start(){Ok(c)=>p.live.capture=Some(c),Err(e)=>{p.live.stop();p.page.notice=e;self.composer.message=e.into();}}
            self.dirty=true;
        }
        let result=p.live.capture.as_mut().and_then(live::Capture::poll);
        match result {
            Some(Ok(live::Signal::Ready)) => {
                p.live.resume_after = None;
                self.dirty = true;
            }
            Some(Ok(live::Signal::Audio(pcm)))=>{
                timing::release(true);
                p.live.pause();p.system_hold=true;p.voice_turn=true;
                match speech::Turn::transcribe(pcm){Ok(turn)=>p.speech=Some(turn),Err(e)=>{p.live.stop();p.page.notice=e;self.composer.message=e.into();}}
                self.dirty=true;
            }
            Some(Err(e))=>{p.live.stop();p.page.notice=e;self.composer.message=e.into();self.dirty=true;}
            None=>(),
        }
    }
    pub(crate) fn phone_caption(&self) -> (String, usize) {
        #[cfg(feature = "phone-voice")]
        if let Some(p) = &self.phone {
            return p.playback.caption();
        }
        (String::new(), 0)
    }
    pub(crate) fn phone_voice_phase(&self) -> &'static str {
        #[cfg(feature = "phone-voice")]
        if let Some(p)=self.phone.as_ref() {
            if p.voice_turn {
                if let Some(turn)=p.speech.as_ref() { return if turn.recording() { "listening" } else { "thinking" }; }
                if p.playback.active() { return "speaking"; }
                if p.playback.waiting.is_some() || p.page.busy != Busy::Idle { return "thinking"; }
            }
        }
        #[cfg(feature="phone-live")]
        if let Some(p)=self.phone.as_ref().filter(|p|p.live.enabled){
            if p.page.busy!=Busy::Idle {return "thinking";}
            // The speaker drain and mic reopen belong to the same live session.
            if p.playback.active() || p.live.resume_after.is_some() { return "speaking"; }
            return if p.live.capture.as_ref().is_some_and(|c| c.ready) { "listening" } else { "connecting" };
        }
        "idle"
    }
    pub(crate) fn phone_voice_ready(&self) -> bool {
        self.phone.as_ref().is_some_and(|p|p.page.account.is_some())
    }
    pub(crate) fn poll_phone(&mut self) {
        #[cfg(feature="phone-live")] self.poll_phone_live();
        #[cfg(feature = "phone-voice")]
        self.poll_phone_mic();
        let phone = self.phone.as_mut().unwrap();
        let mut changed = false;
        #[cfg(feature = "phone-voice")]
        if let Some(result) = phone.playback.poll() {
            // Audio's hardware queue holds up to a third of a second. Keep
            // the mic closed until that queue and the room tail have drained.
            #[cfg(feature="phone-live")]
            if phone.live.enabled {
                phone.live.resume_after = Some(Instant::now() + Duration::from_millis(500));
            }
            if let Err(e) = result { phone.page.notice = e; }
            changed = true;
        }
        while let Ok(event) = phone.rx.try_recv() {
            if let Update::Tool(_ticket) = &event {
                if timing::active() { timing::mark("tool", 0); }
                #[cfg(feature = "phone-voice")]
                phone.playback.invalidate(*_ticket);
                continue;
            }
            let terminal = matches!(&event, Update::Reply(ticket,_,_) if phone.page.conversation.accepts(*ticket));
            #[cfg(feature = "phone-voice")]
            let voice = match &event {
                Update::Reply(ticket, reply, _) if phone.page.conversation.accepts(*ticket)
                    && phone.playback.take(*ticket) => Some(matches!(reply, Ok(responses::Reply::Text(_)))),
                _ => None,
            };
            #[cfg(feature = "phone-voice")]
            let draft = match &event {
                Update::Delta(ticket,_) if !self.change_route
                    && phone.page.conversation.accepts(*ticket) => Some(*ticket),
                _ => None,
            };
            let partial = matches!(&event, Update::Delta(ticket,_) if phone.page.conversation.accepts(*ticket));
            // The receipt offers Open without creating a pending action that would
            // block further chat, handoffs or switching to the Mac.
            match &event {
                Update::Installed(Ok(()), name, title) => self.built = Some((name.clone(), title.clone())),
                Update::Installed(Err(_), ..) | Update::Logout(_) | Update::Login(_) => self.built = None,
                _ if terminal => self.built = None,
                _ => {}
            }
            phone.page.update(event, &phone.tx);
            if partial && timing::active() { timing::changed(phone.page.partial.len(),false); }
            #[cfg(feature = "phone-voice")]
            if let Some(ticket) = draft { phone.playback.prepare(ticket, &phone.page.partial); }
            #[cfg(feature = "phone-voice")]
            if let Some(is_text) = voice {
                match phone.page.lines.last() {
                    Some((false, text)) if !self.change_route
                        && !phone.page.retry && phone.page.busy == Busy::Idle => {
                        timing::changed(text.len(),true);
                        timing::mark("final_ui",text.len());
                        if let Err(e) = phone.playback.play(text.clone(),is_text) { phone.page.notice = e; }
                    }
                    _ => phone.playback.stop(),
                }
            }
            // Frame submission has its own pending mark. The first write can now
            // precede later deltas, completed, and the final UI update.
            if terminal { timing::end(); }
            changed = true;
        }
        let mut available = phone.idle() && !self.change_route && !phone.page.settings && !phone.page.retry;
        #[cfg(feature="phone-voice")]
        { available &= !phone.playback.active() && phone.playback.waiting.is_none(); }
        if available {
            if let Some(note)=phone_tools::announcement(phone.page.conversation.scope()) {
                #[cfg(feature="phone-live")]
                if phone.live.enabled {
                    phone.live.pause();
                    if let Err(e)=phone.playback.play(note.clone(),false){phone.page.notice=e;}
                }
                phone.page.lines.push((false,note));
                changed=true;
            }
        }
        let page = &mut phone.page;
        if page.account.is_some()
            && !page.settings
            && !page.loading_models
            && page.models.snapshot().is_none()
        {
            page.loading_models = true;
            let models = page.models.clone();
            let tx = phone.tx.clone();
            std::thread::spawn(move || {
                let _ = models.load();
                let _ = tx.send(Update::ModelsReady);
            });
        }
        if changed {
            self.refresh_phone();
        }
    }
    pub(crate) fn phone_send(&mut self, request: String) {
        let phone = self.phone.as_mut().unwrap();
        if !phone.idle() || phone.page.account.is_none() || phone.page.settings {
            self.composer.message = "Finish the current action first.".into();
            self.dirty = true;
            return;
        }
        #[cfg(feature = "phone-voice")]
        phone.playback.stop();
        self.built = None;
        phone.page.draft = request;
        phone.page.send(phone.tx.clone(), false);
        self.composer.draft.clear();
        self.composer.typing = false;
        self.composer.mod_package = None;
        self.composer.attachments.clear();
        self.refresh_phone();
    }
    pub(crate) fn phone_handoff(&mut self) {
        let phone = self.phone.as_mut().unwrap();
        if !self.composer.draft.is_empty() {
            return;
        }
        if let Some(auto) = phone
            .page
            .receive_handoff_from("/tmp/.faceplate-ask", violet::faceplate::AGENT_SEND)
        {
            if auto {
                phone.page.send(phone.tx.clone(), false);
            } else {
                self.composer.draft = std::mem::take(&mut phone.page.draft);
            }
            self.refresh_phone();
        }
    }
    pub(crate) fn choose_phone_model(&mut self, id: &str) {
        let Some(phone) = self.phone.as_mut() else {
            return;
        };
        if !phone.idle() {
            self.composer.message = "Finish the current request first.".into();
            return;
        }
        let page = &mut phone.page;
        page.notice = page
            .models
            .check_account()
            .and_then(|_| page.models.choose(id, std::path::Path::new("/data")))
            .err()
            .unwrap_or("");
        self.refresh_phone();
    }
    pub(crate) fn retry_phone_models(&mut self) {
        if let Some(phone) = self.phone.as_mut() {
            if matches!(phone.page.models.snapshot(), Some(Err(_))) {
                phone.page.models.invalidate();
                self.refresh_phone();
            }
        }
    }
    pub(crate) fn phone_menu(&mut self, id: &str) {
        self.dirty = true;
        if (!self.chat.pending.is_empty() && self.session.is_some())
            || self.home_session
            || self.models.pending()
            || self.phone.as_ref().is_some_and(|p| !p.idle())
        {
            self.composer.message = "Finish the current request first.".into();
            return;
        }
        #[cfg(feature = "phone-voice")]
        if let Some(p) = self.phone.as_mut() {
            if p.playback.active() { self.composer.message = p.page.notice.into(); }
            p.playback.stop();
            #[cfg(feature="phone-live")]
            if matches!(id,"phone"|"mac"|"account"){p.live.stop();}
        }
        match id {
            "phone" | "mac" => self.change_route = true,
            "account" => {
                if let Some(phone) = self.phone.as_mut() {
                    phone.page.settings = true;
                }
            }
            _ => {}
        }
    }
    pub(crate) fn set_phone_paired(&mut self, paired: bool) {
        if let Some(p) = &mut self.phone { p.page.paired = paired; }
    }
    pub(crate) fn phone_settings(&self) -> bool {
        self.phone.as_ref().is_some_and(|p| p.page.settings)
    }
    pub(crate) fn phone_overlay(&self) -> bool {
        self.phone
            .as_ref()
            .is_some_and(|p| p.page.settings || p.page.action.is_some() || p.page.retry)
    }
    pub(crate) fn draw_phone_overlay(&mut self, c: &mut Canvas, f: &Fonts) {
        if self.phone_overlay() && !self.models.open {
            self.phone.as_mut().unwrap().page.draw(c, f);
        }
    }
    pub(crate) fn phone_overlay_event(&mut self, e: &violet::Event) -> bool {
        if !self.phone_overlay() || self.models.open {
            return false;
        }
        let phone = self.phone.as_mut().unwrap();
        let (x, y) = (e.x, e.y);
        if e.kind == device::TOUCH_DOWN
            && (phone.page.settings
                || ACTION.contains(x, y)
                || CANCEL.contains(x, y)
                || RETRY.contains(x, y))
        {
            phone.down = Some((x, y));
        }
        let Some((sx, sy)) = phone.down else {
            return false;
        };
        if e.kind == device::TOUCH_UP {
            phone.down = None;
            if (x - sx).abs().max((y - sy).abs()) < 24 {
                self.phone_action(x, y);
                self.refresh_phone();
            }
        }
        true
    }
    pub(crate) fn setup_login_state(&self) -> (bool, &'static str) {
        let page = &self.phone.as_ref().unwrap().page;
        (page.busy == Busy::Login, page.notice)
    }
    pub(crate) fn cancel_setup_login(&mut self) {
        self.phone.as_ref().unwrap().cancel.store(true, Ordering::Release);
    }
    pub(crate) fn start_setup_login(&mut self) -> bool {
        let Some(phone) = self.phone.as_mut() else { return false };
        if !phone.idle() || phone.page.account.is_some() { return false; }
        let page = &mut phone.page;
        let cancel = &mut phone.cancel;
        let tx = phone.tx.clone();
        *cancel = Arc::new(AtomicBool::new(false));
        let stop = cancel.clone();
        page.notice = "";
        page.busy = Busy::Login;
        std::thread::spawn(move || {
            let _ = tx.send(Update::Login(auth::login(&stop)));
        });
        true
    }
    fn phone_action(&mut self, x: i32, y: i32) {
        let phone = self.phone.as_mut().unwrap();
        let tx = phone.tx.clone();
        let page = &mut phone.page;
        let cancel = &mut phone.cancel;
        let hit = |r: Rect| r.contains(x, y);
        if hit(violet::HOME_BOX) {
            violet::sys("home");
            return;
        }
        if page.busy == Busy::Login && hit(LOGIN) {
            cancel.store(true, Ordering::Release);
            return;
        }
        if page.busy != Busy::Idle {
            return;
        }
        if page.settings {
            if hit(MAC) {
                self.change_route = true;
                return;
            }
            if hit(LOGIN) {
                if page.account.is_some() {
                    page.settings = false;
                    page.notice = "";
                    return;
                }
                self.start_setup_login();
            } else if hit(DISCONNECT) && page.account.is_some() {
                if let Some(models) = &phone.service {
                    models.available(false);
                }
                phone_tools::stop_all();
                page.conversation.discard_memory();
                page.lines.clear();
                page.partial.clear();
                page.action = None;
                page.models = ChatModels::default();
                self.composer.draft.clear();
                self.composer.attachments.clear();
                self.composer.mod_package = None;
                page.busy = Busy::Logout;
                let tx = tx.clone();
                std::thread::spawn(move || {
                    let _ = tx.send(Update::Logout(auth::disconnect()));
                });
            }
        } else if page.action.is_some() {
            if hit(ACTION) {
                match page.action.take().unwrap() {
                    Action::Os(mut p) => {
                        page.busy = Busy::Install;
                        page.notice = "Waiting for trusted OS approval…";
                        let updates = tx.clone();
                        std::thread::spawn(move || {
                            let _ = updates.send(Update::OsTried(os::try_image(&mut p)));
                        });
                    }
                    Action::Install(plan) => page.start_install(plan, tx),
                }
            } else if hit(CANCEL) {
                page.action = None;
            }
        } else if page.retry && hit(CANCEL) {
            page.retry = false;
            page.notice = "";
        } else if page.retry && hit(RETRY) {
            page.send(tx.clone(), true);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[cfg(feature = "phone-live")]
    fn live_agent() -> Agent {
        let mut a = crate::test_agent();
        let mut p = Phone::new(false);
        p.page.account = Some("Test account".into());
        p.page.settings = false;
        p.live.enabled = true;
        p.live.capture = Some(live::Capture::queued_for_test(live::Signal::Ready));
        a.phone = Some(Box::new(p));
        a
    }
    #[cfg(feature = "phone-live")]
    #[test]
    fn live_capture_survives_background_but_end_discards_queued_audio_and_preserves_draft() {
        let mut a = live_agent();
        a.composer.draft = "unfinished typed request".into();
        a.focused = false;
        a.phone_focus_lost();
        a.poll_phone_live();
        assert_eq!(a.phone_voice_phase(), "listening");
        assert!(a.voice_session_active());
        a.phone.as_mut().unwrap().live.capture = Some(live::Capture::queued_for_test(live::Signal::Audio(vec![0.; 512])));
        a.phone_live_command("end");
        a.poll_phone_live();
        let p = a.phone.as_ref().unwrap();
        assert!(!p.live.enabled && p.live.capture.is_none() && p.speech.is_none());
        assert_eq!(a.phone_voice_phase(), "idle");
        assert_eq!(a.composer.draft, "unfinished typed request");
    }
    #[cfg(feature = "phone-live")]
    #[test]
    fn live_listening_pauses_for_a_turn_and_speaker_drain_without_losing_session() {
        let mut a = live_agent();
        a.phone.as_mut().unwrap().speech = Some(speech::Turn::held_for_test());
        a.poll_phone_live();
        let p = a.phone.as_ref().unwrap();
        assert!(p.live.enabled && p.live.capture.is_none());
        let p = a.phone.as_mut().unwrap();
        p.speech.take();
        p.live.capture = Some(live::Capture::queued_for_test(live::Signal::Ready));
        p.live.resume_after = Some(Instant::now() + Duration::from_secs(1));
        a.poll_phone_live();
        assert!(a.phone.as_ref().unwrap().live.capture.is_none());
        assert!(a.phone.as_ref().unwrap().live.enabled);
        assert_eq!(a.phone_voice_phase(), "speaking");
        let p = a.phone.as_mut().unwrap();
        p.live.resume_after = Some(Instant::now());
        p.live.capture = Some(live::Capture::queued_for_test(live::Signal::Ready));
        assert_eq!(a.phone_voice_phase(), "speaking");
        a.poll_phone_live();
        assert_eq!(a.phone_voice_phase(), "listening");
        a.cancel_phone_mic();
    }
    #[cfg(feature = "phone-live")]
    #[test]
    fn live_route_settings_and_signout_revoke_listening() {
        for condition in 0..3 {
            let mut a = live_agent();
            match condition {
                0 => a.change_route = true,
                1 => a.phone.as_mut().unwrap().page.settings = true,
                _ => a.phone.as_mut().unwrap().page.account = None,
            }
            a.poll_phone_live();
            let p = a.phone.as_ref().unwrap();
            assert!(!p.live.enabled && p.live.capture.is_none());
        }
    }
    #[cfg(feature = "phone-voice")]
    #[test]
    fn system_holds_survive_focus_loss_and_only_the_owner_can_send() {
        let mut a=crate::test_agent();
        let mut p=Phone::new(false);
        p.speech=Some(speech::Turn::held_for_test());
        p.system_hold=true;
        p.voice_turn=true;
        p.hold_input.read("power:down");
        a.phone=Some(Box::new(p));
        a.composer.draft="unfinished typed request".into();
        a.focused=false;
        a.phone_focus_lost();
        assert_eq!(a.phone_voice_phase(),"listening");
        assert!(a.voice_session_active());
        a.release_phone_mic(); // an unrelated lift inside Agent is not the side key
        assert!(a.phone.as_ref().unwrap().speech.as_ref().unwrap().recording());
        a.phone_hold_input("home:send");
        assert!(a.phone.as_ref().unwrap().speech.as_ref().unwrap().recording());
        a.phone_hold_input("power:send");
        assert!(!a.phone.as_ref().unwrap().speech.as_ref().unwrap().recording());
        assert_eq!(a.phone_voice_phase(),"thinking");
        a.cancel_phone_mic();
        assert_eq!(a.phone_voice_phase(),"idle");
        assert_eq!(a.composer.draft,"unfinished typed request");
        assert!(a.chat.pending.is_empty());
    }
    #[cfg(feature = "phone-voice")]
    #[test]
    fn losing_a_chat_touch_cancels_and_recording_does_not_resume_itself() {
        let mut a=crate::test_agent();
        let mut p=Phone::new(false);
        p.speech=Some(speech::Turn::held_for_test());
        p.voice_turn=true;
        a.phone=Some(Box::new(p));
        a.phone_focus_lost();
        assert!(a.phone.as_ref().unwrap().speech.is_none());
        assert_eq!(a.phone_voice_phase(),"idle");
        a.release_phone_mic();
        assert!(a.phone.as_ref().unwrap().speech.is_none());
        // Once released, transcription/reply belongs to the submitted turn,
        // so navigating to another app must not discard it.
        let p=a.phone.as_mut().unwrap();
        p.speech=Some(speech::Turn::held_for_test()); p.voice_turn=true;
        a.release_phone_mic(); a.phone_focus_lost();
        assert!(a.phone.as_ref().unwrap().speech.is_some());
        a.cancel_phone_mic();
        assert!(a.chat.pending.is_empty());
    }

    #[test]
    fn installed_shortcut_opens_the_received_package_only_when_the_composer_is_empty() {
        let mut a = crate::test_agent();
        let mut phone = Phone::new(false);
        phone.page.settings = false;
        a.phone = Some(Box::new(phone));
        a.built = Some(("counter".into(), "Counter".into()));
        a.sys_hook = Box::new(|cmd| {
            assert_eq!(cmd, "open /apps/counter explicit");
            "ok".into()
        });
        a.composer.draft = "keep me".into();
        assert!(a.installed_shortcut().is_none());
        a.composer.draft.clear();
        let r = a.installed_shortcut().unwrap();
        a.compose_tap((r.x0+r.x1)/2, (r.y0+r.y1)/2, &violet::faceplate::Typography::load());
        assert!(a.built.is_none());
    }
    #[test]
    fn install_receipt_offers_open_without_blocking_chat_or_switching() {
        let mut a = crate::test_agent();
        a.phone = Some(Box::new(Phone::new(false)));
        let tx = a.phone.as_ref().unwrap().tx.clone();
        for (result, success) in [(Ok(()), true), (Err("storage full".into()), false)] {
            tx.send(Update::Installed(result, "counter".into(), "Counter".into())).unwrap();
            a.poll_phone();
            assert_eq!(a.built.is_some(), success);
            assert!(a.phone.as_ref().unwrap().idle());
            assert_eq!(a.lines.last().unwrap().1.contains("Installed Counter"), success);
        }
    }
    #[test]
    fn phone_approvals_stay_below_the_transcript_and_account_returns_to_chat() {
        let mut a = crate::test_agent();
        a.phone = Some(Box::new(Phone::new(false)));
        a.models.phone_menu();
        let mut canvas = Canvas::new(720, 1600);
        let fonts = Fonts::load();
        a.draw_phone_overlay(&mut canvas, &fonts);
        assert_eq!(canvas.get(116, 959), WHITE);
        let page = &mut a.phone.as_mut().unwrap().page;
        page.account = Some("Test account".into());
        page.lines.push((true, "Keep this".into()));
        a.phone_action(360, 980);
        assert!(!a.phone_settings());
        a.composer.draft = "draft".into();
        a.composer.typing = true;
        a.phone.as_mut().unwrap().page.action = Some(Action::Install(AppPlan::Python(projects::test_install())));
        a.refresh_phone();
        assert!(!a.composer.typing);
        canvas.fill(canvas.bounds(), 0xffabcdef);
        a.draw_phone_overlay(&mut canvas, &fonts);
        assert_eq!(canvas.get(360, TRAY_TOP-1), 0xffabcdef);
        assert!(ACTION.y0 > TRAY_TOP && CANCEL.y0 > TRAY_TOP);
        a.phone_action(100, 1480);
        assert!(!a.phone_overlay());
        assert_eq!(a.composer.draft, "draft");
        assert_eq!(a.lines[0].1, "Keep this");
        assert!(!a.models.options.iter().any(|o| o.id == "new-phone"));
    }

    #[test]
    fn standalone_dropdown_selects_locally_in_both_layouts() {
        for studio in [false, true] {
            let mut a = crate::test_agent();
            a.phone = Some(Box::new(Phone::new(false)));
            a.models.phone_menu();
            let page = &mut a.phone.as_mut().unwrap().page;
            page.models.seed(&["first", "second"]);
            a.refresh_phone();
            a.composer.draft = "keep me".into();
            assert!(a.model_tap(160., 610., 600., studio));
            // Three rows ending at y=584, second row starts at 472.
            assert!(a.model_tap(100., 480., 600., studio));
            assert_eq!(a.models.options[0].model.as_deref(), Some("second"));
            assert_eq!(
                a.phone.as_ref().unwrap().page.models.selected(),
                Some("second")
            );
            assert_eq!(a.composer.draft, "keep me");
            assert!(!a.models.open && !a.models.pending() && !a.change_route);
            assert!(a.model_tap(160., 610., 600., studio));
            assert!(a.model_tap(220., 350., 600., studio));
            assert!(a.change_route);
        }
    }
    #[test]
    fn phone_chat_does_not_create_a_pairing_or_use_mac_outbox() {
        let mut a = crate::test_agent();
        a.phone = Some(Box::new(Phone::new(false)));
        a.models.phone_menu();
        assert!(a.shows_chat());
        assert!(!a.paired());
        a.composer.draft = "unfinished".into();
        a.phone.as_mut().unwrap().page.busy = Busy::Reply;
        a.typed_key(violet::keyboard::Key::Go);
        assert_eq!(a.composer.draft, "unfinished");
        assert!(a.chat.pending.is_empty());
        a.phone_menu("mac");
        assert!(!a.change_route);
        a.phone.as_mut().unwrap().page.busy = Busy::Idle;
        a.phone_menu("mac");
        assert!(a.change_route);
    }
    #[test]
    fn local_option_is_owned_by_phone_and_does_not_require_mac() {
        let mut a = crate::test_agent();
        a.models.offer_phone();
        a.models.offer_phone();
        assert_eq!(a.models.options.len(), 1);
        assert_eq!(a.models.options[0].id, "phone");
        a.phone_menu("phone");
        assert!(a.change_route);
        assert!(a.models.pending.is_none());
    }
}
