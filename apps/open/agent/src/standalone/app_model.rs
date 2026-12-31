//! Installed apps use their existing consent-checked channel and their own model request.
use super::responses;
use crate::llm::{self, Request, WriterGuard};
use serde_json::{json, Value};
use std::{
    collections::HashMap,
    io,
    net::{Shutdown, TcpStream},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex,
    },
    thread,
    time::{Duration, Instant},
};
use violet::http;

const MAX_ACTIVE: usize = 4; // Paired AppModelService.maxPerPhone.
const MAX_TEXT: usize = 65536;
pub(super) struct TextQuestion {
    pub app: String,
    pub prompt: String,
    pub system: String,
    pub max_tokens: Option<u64>,
}
pub(super) struct Answer {
    pub text: String,
    pub model: String,
}
impl TextQuestion {
    fn from_request(r: &Request) -> Result<Self, Value> {
        if !r.header["speak"].is_null() {
            return Err(llm::error("unavailable", "Speech for apps needs the paired Mac."));
        }
        if !r.images.is_empty() || !r.header["schema"].is_null() {
            return Err(llm::error(
                "unsupported",
                "Standalone app model calls currently support text without images or JSON schemas.",
            ));
        }
        let prompt = r.header["prompt"]
            .as_str()
            .filter(|s| !s.trim().is_empty())
            .ok_or_else(|| llm::error("invalid", "The app request needs text."))?;
        let system = if r.header["system"].is_null() {
            ""
        } else {
            r.header["system"]
                .as_str()
                .ok_or_else(|| llm::error("invalid", "The app context must be text."))?
        };
        let max_tokens = if r.header["max_tokens"].is_null() {
            None
        } else {
            Some(
                r.header["max_tokens"]
                    .as_u64()
                    .filter(|n| *n > 0)
                    .ok_or_else(|| llm::error("invalid", "The token budget must be positive."))?,
            )
        };
        if prompt.len() + system.len() > llm::MAX_HEADER {
            return Err(llm::error("too_large", "The app request is too large."));
        }
        Ok(Self {
            app: r.app.clone(),
            prompt: prompt.into(),
            system: system.into(),
            max_tokens,
        })
    }
}
/// Only the Agent retains this transport handle. Cancellation closes the active
/// socket, including while TLS, headers or a streaming read is blocked.
pub(super) struct Control {
    until: Instant,
    stopped: AtomicBool,
    socket: Mutex<Option<TcpStream>>,
}
impl Control {
    fn new() -> Self {
        Self {
            until: Instant::now() + llm::TIMEOUT,
            stopped: AtomicBool::new(false),
            socket: Mutex::new(None),
        }
    }
    pub fn live(&self) -> bool {
        !self.stopped.load(Ordering::Acquire) && Instant::now() < self.until
    }
    fn stop(&self) {
        self.stopped.store(true, Ordering::Release);
        if let Ok(socket) = self.socket.lock() {
            if let Some(socket) = socket.as_ref() {
                let _ = socket.shutdown(Shutdown::Both);
            }
        }
    }
}
impl http::RequestControl for Control {
    fn remaining(&self) -> io::Result<Duration> {
        if !self.live() {
            return Err(io::Error::new(
                io::ErrorKind::Interrupted,
                "The app request ended.",
            ));
        }
        Ok(self.until.saturating_duration_since(Instant::now()))
    }
    fn connected(&self, socket: &TcpStream) -> io::Result<()> {
        let held = socket.try_clone()?;
        let mut active = self
            .socket
            .lock()
            .map_err(|_| io::Error::other("Request control unavailable."))?;
        if !self.live() {
            let _ = held.shutdown(Shutdown::Both);
            return Err(io::Error::new(
                io::ErrorKind::Interrupted,
                "The app request ended.",
            ));
        }
        *active = Some(held);
        Ok(())
    }
}
trait Backend: Send + Sync {
    fn answer(
        &self,
        q: &TextQuestion,
        control: &Arc<Control>,
        delta: &mut dyn FnMut(&str),
    ) -> Result<Answer, Value>;
}
struct Direct;
impl Backend for Direct {
    fn answer(
        &self,
        q: &TextQuestion,
        control: &Arc<Control>,
        delta: &mut dyn FnMut(&str),
    ) -> Result<Answer, Value> {
        responses::ask_app(q, control, delta).map_err(|e| llm::error("unavailable", e))
    }
}
struct Flight {
    app: String,
    reply: std::sync::mpsc::Sender<Value>,
    control: Arc<Control>,
    done: AtomicBool,
    epoch: u64,
    bytes: Mutex<usize>,
}
impl Flight {
    fn stop(&self, value: Value) {
        if !self.done.swap(true, Ordering::AcqRel) {
            let _ = self.reply.send(value);
        }
        self.control.stop();
    }
}
struct State {
    available: bool,
    closed: bool,
    epoch: u64,
    next: u32,
    requests: HashMap<u32, Arc<Flight>>,
}
struct Service {
    state: Mutex<State>,
    backend: Arc<dyn Backend>,
    _owner: WriterGuard,
    stopped: AtomicBool,
}
impl Service {
    fn new(owner: WriterGuard, available: bool, backend: Arc<dyn Backend>) -> Arc<Self> {
        Arc::new(Self {
            state: Mutex::new(State {
                available,
                closed: false,
                epoch: 0,
                next: 0,
                requests: HashMap::new(),
            }),
            backend,
            _owner: owner,
            stopped: AtomicBool::new(false),
        })
    }
    fn available(&self, available: bool) {
        let flights = {
            let Ok(mut state) = self.state.lock() else {
                return;
            };
            if state.closed || state.available == available {
                return;
            }
            state.available = available;
            state.epoch = state.epoch.wrapping_add(1);
            state.requests.values().cloned().collect::<Vec<_>>()
        };
        for flight in flights {
            flight.stop(llm::error(
                "unavailable",
                "The phone model connection changed.",
            ));
        }
    }
    fn close(&self) {
        self.stopped.store(true, Ordering::Release);
        let flights = {
            let Ok(mut state) = self.state.lock() else {
                return;
            };
            state.closed = true;
            state.available = false;
            state.epoch = state.epoch.wrapping_add(1);
            state.requests.values().cloned().collect::<Vec<_>>()
        };
        for flight in flights {
            flight.stop(llm::error("unavailable", "The phone model session ended."));
        }
    }
    fn admit(self: &Arc<Self>, r: Request) -> Option<Work> {
        let question = match TextQuestion::from_request(&r) {
            Ok(q) => q,
            Err(e) => {
                let _ = r.reply.send(e);
                return None;
            }
        };
        let mut state = match self.state.lock() {
            Ok(s) => s,
            Err(_) => {
                let _ = r.reply.send(llm::error(
                    "unavailable",
                    "The model service is unavailable.",
                ));
                return None;
            }
        };
        let error = if state.closed || !state.available {
            Some(llm::error(
                "unavailable",
                "Sign in to ChatGPT on the phone first.",
            ))
        } else if state.requests.len() >= MAX_ACTIVE
            || state.requests.values().filter(|f| f.app == r.app).count() >= llm::PER_APP
        {
            Some(llm::error(
                "busy",
                "The phone already has model requests in progress.",
            ))
        } else {
            None
        };
        if let Some(error) = error {
            let _ = r.reply.send(error);
            return None;
        }
        loop {
            state.next = state.next.wrapping_add(1).max(1);
            if !state.requests.contains_key(&state.next) {
                break;
            }
        }
        let id = state.next;
        let flight = Arc::new(Flight {
            app: r.app,
            reply: r.reply,
            control: Arc::new(Control::new()),
            done: AtomicBool::new(false),
            epoch: state.epoch,
            bytes: Mutex::new(0),
        });
        state.requests.insert(id, flight.clone());
        if r.id.send(id).is_err()
            || flight
                .reply
                .send(json!({"t":"status","message":"Asking ChatGPT…"}))
                .is_err()
        {
            flight.control.stop();
            state.requests.remove(&id);
            return None;
        }
        Some(Work {
            service: self.clone(),
            id,
            flight,
            question,
        })
    }
    fn submit(self: &Arc<Self>, r: Request) -> bool {
        if let Some(work) = self.admit(r) {
            let _ = thread::Builder::new()
                .name("app-model-inference".into())
                .spawn(move || work.run());
        }
        true
    }
    fn cancel(&self, id: u32) {
        let flight = self
            .state
            .lock()
            .ok()
            .and_then(|s| s.requests.get(&id).cloned());
        if let Some(flight) = flight {
            flight.stop(llm::error("cancelled", "The app request ended."));
        }
    }
    fn expire(&self, now: Instant) {
        let flights = self
            .state
            .lock()
            .ok()
            .map(|s| {
                s.requests
                    .values()
                    .filter(|f| now >= f.control.until)
                    .cloned()
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default();
        for flight in flights {
            flight.stop(llm::error(
                "timeout",
                "The phone model did not answer in time.",
            ));
        }
    }
    fn live(&self, id: u32, flight: &Arc<Flight>) -> bool {
        self.state.lock().is_ok_and(|s| {
            s.available
                && !s.closed
                && s.epoch == flight.epoch
                && !flight.done.load(Ordering::Acquire)
                && flight.control.live()
                && s.requests.get(&id).is_some_and(|f| Arc::ptr_eq(f, flight))
        })
    }
    fn delta(&self, id: u32, flight: &Arc<Flight>, text: &str) {
        let Ok(state) = self.state.lock() else { return };
        if !state.available
            || state.closed
            || state.epoch != flight.epoch
            || flight.done.load(Ordering::Acquire)
            || !flight.control.live()
            || !state
                .requests
                .get(&id)
                .is_some_and(|f| Arc::ptr_eq(f, flight))
        {
            return;
        }
        let Ok(mut count) = flight.bytes.lock() else {
            return;
        };
        if text.len() > MAX_TEXT.saturating_sub(*count) {
            flight.stop(llm::error("too_large", "The model reply is too large."));
            return;
        }
        *count += text.len();
        if flight.reply.send(json!({"t":"delta","text":text})).is_err() {
            flight.stop(llm::error("cancelled", "The app stopped reading."));
        }
    }
    fn finish(&self, id: u32, flight: &Arc<Flight>, answer: Result<Answer, Value>) {
        let Ok(mut state) = self.state.lock() else {
            flight.control.stop();
            return;
        };
        if !state
            .requests
            .get(&id)
            .is_some_and(|f| Arc::ptr_eq(f, flight))
        {
            return;
        }
        if state.available
            && !state.closed
            && state.epoch == flight.epoch
            && !flight.done.swap(true, Ordering::AcqRel)
        {
            let out = if !flight.control.live() {
                llm::error("timeout", "The app request ended before completion.")
            } else {
                match answer {
                    Ok(a) if !a.text.is_empty() && a.text.len() <= MAX_TEXT => {
                        json!({"t":"done","text":a.text,"model":a.model})
                    }
                    Ok(_) => llm::error("failed", "The model returned no usable text."),
                    Err(e) => e,
                }
            };
            let _ = flight.reply.send(out);
        }
        state.requests.remove(&id);
        flight.control.stop();
    }
}
struct Work {
    service: Arc<Service>,
    id: u32,
    flight: Arc<Flight>,
    question: TextQuestion,
}
impl Work {
    fn run(self) {
        if !self.service.live(self.id, &self.flight) {
            return;
        }
        let mut delta = |s: &str| self.service.delta(self.id, &self.flight, s);
        let result = self
            .service
            .backend
            .answer(&self.question, &self.flight.control, &mut delta);
        self.service.finish(self.id, &self.flight, result);
    }
}
impl Drop for Work {
    fn drop(&mut self) {
        self.service.finish(
            self.id,
            &self.flight,
            Err(llm::error("failed", "The model worker ended.")),
        );
    }
}
pub(super) struct Session {
    service: Arc<Service>,
    server: Option<llm::Server>,
    timer: Option<thread::JoinHandle<()>>,
}
impl Session {
    pub fn start(owner: &llm::Owner, available: bool) -> io::Result<Self> {
        let service = Service::new(owner.worker(), available, Arc::new(Direct));
        let (submit, cancel) = (service.clone(), service.clone());
        let server = llm::serve(
            owner,
            move |r| submit.submit(r),
            move |id| cancel.cancel(id),
        )?;
        let ticking = service.clone();
        let timer = thread::Builder::new()
            .name("app-model-deadline".into())
            .spawn(move || {
                while !ticking.stopped.load(Ordering::Acquire) {
                    ticking.expire(Instant::now());
                    thread::sleep(Duration::from_millis(20));
                }
            })?;
        Ok(Self {
            service,
            server: Some(server),
            timer: Some(timer),
        })
    }
    pub fn available(&self, available: bool) {
        self.service.available(available);
    }
}
impl Drop for Session {
    fn drop(&mut self) {
        self.service.close();
        drop(self.server.take());
        if let Some(timer) = self.timer.take() {
            let _ = timer.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{atomic::AtomicUsize, mpsc};
    struct Fake {
        calls: AtomicUsize,
    }
    impl Backend for Fake {
        fn answer(
            &self,
            q: &TextQuestion,
            control: &Arc<Control>,
            delta: &mut dyn FnMut(&str),
        ) -> Result<Answer, Value> {
            assert!(control.live());
            self.calls.fetch_add(1, Ordering::SeqCst);
            delta("answer");
            Ok(Answer {
                text: format!("{}:{}", q.app, q.prompt),
                model: "fake-model".into(),
            })
        }
    }
    fn service() -> (Arc<Service>, Arc<Fake>) {
        let fake = Arc::new(Fake {
            calls: AtomicUsize::new(0),
        });
        (
            Service::new(crate::llm::test_owner().worker(), true, fake.clone()),
            fake,
        )
    }
    fn request(app: &str) -> (Request, mpsc::Receiver<Value>, mpsc::Receiver<u32>) {
        let (reply, replies) = mpsc::channel();
        let (id, ids) = mpsc::channel();
        (
            Request {
                app: app.into(),
                header: json!({"prompt":"hello"}),
                images: vec![],
                reply,
                id,
            },
            replies,
            ids,
        )
    }
    fn terminal(rx: &mpsc::Receiver<Value>) -> Value {
        loop {
            let v = rx.recv_timeout(Duration::from_secs(1)).unwrap();
            if matches!(v["t"].as_str(), Some("done" | "error")) {
                return v;
            }
        }
    }
    #[test]
    fn two_apps_get_their_own_complete_sdk_reply() {
        let (s, fake) = service();
        for app in ["counter", "notes"] {
            let (r, rx, ids) = request(app);
            let work = s.admit(r).unwrap();
            assert!(ids.recv().unwrap() > 0);
            work.run();
            let frames: Vec<u8> = rx
                .try_iter()
                .flat_map(|v| llm::frame(v.to_string().as_bytes()))
                .collect();
            let answer =
                violet::agent::read_answers(&mut std::io::Cursor::new(frames), &mut |_| {})
                    .unwrap();
            assert_eq!(answer.text, format!("{app}:hello"));
            assert_eq!(answer.model, "fake-model");
        }
        assert_eq!(fake.calls.load(Ordering::SeqCst), 2);
        assert!(s.state.lock().unwrap().requests.is_empty());
    }
    #[test]
    fn canceled_queued_work_and_late_replies_do_not_escape_or_reuse_slots_early() {
        let (s, fake) = service();
        let (r, rx, ids) = request("counter");
        let work = s.admit(r).unwrap();
        let id = ids.recv().unwrap();
        let old = work.flight.clone();
        s.cancel(id);
        assert_eq!(terminal(&rx)["code"], "cancelled");
        assert_eq!(
            s.state.lock().unwrap().requests.len(),
            1,
            "a canceled worker still occupies its resource slot"
        );
        s.delta(id, &old, "late");
        work.run();
        assert_eq!(fake.calls.load(Ordering::SeqCst), 0);
        assert!(rx.try_recv().is_err());
        s.state.lock().unwrap().next = id - 1;
        let (r, next, ids) = request("notes");
        let fresh = s.admit(r).unwrap();
        assert_eq!(ids.recv().unwrap(), id);
        s.finish(
            id,
            &old,
            Ok(Answer {
                text: "old reply".into(),
                model: "old".into(),
            }),
        );
        fresh.run();
        assert_eq!(terminal(&next)["text"], "notes:hello");
    }
    #[test]
    fn deadline_logout_and_mode_exit_end_requests_before_inference() {
        for why in [0, 1, 2] {
            let (s, fake) = service();
            let (r, rx, ids) = request("counter");
            let work = s.admit(r).unwrap();
            let _id = ids.recv().unwrap();
            match why {
                0 => s.expire(Instant::now() + llm::TIMEOUT + Duration::from_secs(1)),
                1 => s.available(false),
                _ => s.close(),
            }
            assert_eq!(terminal(&rx)["t"], "error");
            work.run();
            assert_eq!(fake.calls.load(Ordering::SeqCst), 0);
            assert!(rx.try_recv().is_err());
            let (r, rx, _ids) = request("notes");
            if why == 0 {
                let next = s.admit(r).unwrap();
                next.run();
                assert_eq!(terminal(&rx)["t"], "done");
            } else {
                assert!(s.admit(r).is_none());
                assert_eq!(terminal(&rx)["code"], "unavailable");
            }
        }
    }
    #[test]
    fn unsupported_requests_and_exhausted_slots_do_not_start_inference() {
        let (s, fake) = service();
        let (mut schema, rx, _ids) = request("counter");
        schema.header["schema"] = json!({"type":"object"});
        assert!(s.admit(schema).is_none());
        assert_eq!(terminal(&rx)["code"], "unsupported");
        let (mut image, rx, _ids) = request("counter");
        image.images.push(llm::Image {
            kind: "png".into(),
            width: 1,
            height: 1,
            data: vec![],
        });
        assert!(s.admit(image).is_none());
        assert_eq!(terminal(&rx)["code"], "unsupported");
        let mut pending = vec![];
        for app in ["counter", "counter", "notes", "notes"] {
            let (r, _rx, ids) = request(app);
            pending.push(s.admit(r).unwrap());
            assert!(ids.recv().is_ok());
            if pending.len() == 2 {
                let (third, rx, _ids) = request("counter");
                assert!(s.admit(third).is_none());
                assert_eq!(terminal(&rx)["code"], "busy");
            }
        }
        let (r, rx, _ids) = request("other");
        assert!(s.admit(r).is_none());
        assert_eq!(terminal(&rx)["code"], "busy");
        assert_eq!(fake.calls.load(Ordering::SeqCst), 0);
        drop(pending);
        assert!(s.state.lock().unwrap().requests.is_empty());
    }
    #[test]
    fn transport_cancel_closes_the_registered_socket_and_refuses_new_io() {
        use std::io::Read;
        use violet::http::RequestControl;
        let listener = std::net::TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let client = TcpStream::connect(listener.local_addr().unwrap()).unwrap();
        let (mut peer, _) = listener.accept().unwrap();
        peer.set_read_timeout(Some(Duration::from_secs(1))).unwrap();
        let control = Control::new();
        control.connected(&client).unwrap();
        control.stop();
        assert!(control.remaining().is_err());
        assert_eq!(peer.read(&mut [0; 1]).unwrap(), 0);
        assert!(control.connected(&client).is_err());
    }
    struct Waiting {
        entered: Mutex<mpsc::Sender<()>>,
        release: Mutex<mpsc::Receiver<()>>,
    }
    impl Backend for Waiting {
        fn answer(
            &self,
            _: &TextQuestion,
            _: &Arc<Control>,
            delta: &mut dyn FnMut(&str),
        ) -> Result<Answer, Value> {
            self.entered.lock().unwrap().send(()).unwrap();
            self.release
                .lock()
                .unwrap()
                .recv_timeout(Duration::from_secs(2))
                .unwrap();
            delta("late text");
            Ok(Answer {
                text: "late answer".into(),
                model: "fake-model".into(),
            })
        }
    }
    #[test]
    fn active_inference_cannot_reply_after_cancel_logout_or_mode_exit() {
        for why in 0..3 {
            let (entered, ready) = mpsc::channel();
            let (resume, release) = mpsc::channel();
            let s = Service::new(
                crate::llm::test_owner().worker(),
                true,
                Arc::new(Waiting {
                    entered: Mutex::new(entered),
                    release: Mutex::new(release),
                }),
            );
            let (r, rx, ids) = request("counter");
            assert!(s.submit(r));
            let id = ids.recv().unwrap();
            ready.recv_timeout(Duration::from_secs(1)).unwrap();
            match why {
                0 => s.cancel(id),
                1 => s.available(false),
                _ => s.close(),
            }
            assert_eq!(terminal(&rx)["t"], "error");
            assert_eq!(s.state.lock().unwrap().requests.len(), 1);
            resume.send(()).unwrap();
            let until = Instant::now() + Duration::from_secs(1);
            while !s.state.lock().unwrap().requests.is_empty() && Instant::now() < until {
                thread::sleep(Duration::from_millis(2));
            }
            assert!(s.state.lock().unwrap().requests.is_empty());
            assert!(
                rx.try_recv().is_err(),
                "a late stream escaped its ended request"
            );
        }
    }
}
