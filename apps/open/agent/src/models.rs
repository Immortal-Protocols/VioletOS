//! Mac services come from authenticated snapshots. Phone models belong to the local session.
use serde_json::{json, Value};
use std::time::{Duration, Instant};
use violet::faceplate as fp;

pub const IDS: [&str; 4] = ["local", "codex", "claude", "antigravity"];
pub const REQUIRED_IDS: [&str; 2] = ["local", "codex"];
pub fn label(id: &str) -> &'static str {
    match id {
        "phone" => "ChatGPT · Phone",
        "mac" => "Use Mac",
        "account" => "ChatGPT account",
        "local" => "Inkling",
        "bro" => "Unavailable",
        "codex" => "ChatGPT",
        "claude" => "Claude",
        "antigravity" => "Antigravity",
        _ => "Model",
    }
}
pub fn level(id: &str) -> String {
    match id {
        "low" => "Low".into(),
        "medium" => "Medium".into(),
        "high" => "High".into(),
        "xhigh" => "Higher".into(),
        "max" => "Max".into(),
        _ => id.chars().take(1).flat_map(char::to_uppercase).chain(id.chars().skip(1)).collect(),
    }
}

/// One of a service's own models, and the levels of thinking it offers, lightest first.
#[derive(Clone, Debug, PartialEq)]
pub struct Model {
    pub id: String,
    pub name: String,
    pub levels: Vec<String>,
    /// The service still has it.
    pub usable: bool,
}

#[derive(Clone)]
pub struct ModelOption {
    pub id: String,
    pub available: bool,
    pub reason: String,
    pub models: Vec<Model>,
    pub model: Option<String>,
    pub level: Option<String>,
}
mod list;
pub struct ModelPicker {
    offset: f32,
    drag: Option<(f32,f32)>,
    pub selected: Option<String>,
    pub options: Vec<ModelOption>,
    pub revision: String,
    sequence: u64,
    pub ready: bool,
    pub open: bool,
    pub error: String,
    pub pending: Option<(String, Instant)>,
    pub uncertain: bool,
}
impl ModelPicker {
    pub fn new() -> Self {
        Self {
            offset: 0., drag: None,
            selected: None,
            options: Vec::new(),
            revision: String::new(),
            sequence: 0,
            ready: false,
            open: false,
            error: String::new(),
            pending: None,
            uncertain: false,
        }
    }
    fn local_option(id:&str)->ModelOption{
        ModelOption{id:id.into(),available:true,reason:String::new(),models:vec![],model:None,level:None}
    }
    pub fn phone_menu(&mut self) {
        self.options=["phone","mac","account"].map(Self::local_option).to_vec();
        self.selected=Some("phone".into());
        self.ready=true;
    }
    fn show_list(&self, studio: bool) -> bool {
        self.models_include_phone() || (studio && self.detailed())
    }
    pub(crate) fn models_include_phone(&self)->bool{self.options.iter().any(|o|o.id=="phone")}
    pub fn offer_phone(&mut self) {
        if !self.options.iter().any(|o|o.id=="phone") {self.options.insert(0,Self::local_option("phone"));}
    }
    pub fn disconnected(&mut self) {
        self.uncertain = self.pending.is_some() || self.uncertain;
        self.offset = 0.; self.drag = None;
        self.selected = None;
        self.options.clear();
        self.revision.clear();
        self.sequence = 0;
        self.ready = false;
        self.open = false;
        self.pending = None;
        self.error.clear();
    }
    pub fn pending(&self) -> bool {
        self.pending.is_some()
    }
    pub fn blocks_send(&self) -> bool {
        self.pending() || self.uncertain || self.selected.as_deref() == Some("bro")
    }
    pub fn receive(&mut self, value: &Value) -> bool {
        if let Some(request) = value["request_id"].as_str() {
            if self.pending.as_ref().map(|(id, _)| id.as_str()) != Some(request) {
                return false;
            }
        }
        let Some(selected) = value["selected"].as_str().filter(|id| IDS.contains(id) || *id == "bro") else {
            return false;
        };
        let Some(revision) = value["revision"]
            .as_str()
            .filter(|s| !s.is_empty() && s.len() <= 256)
        else {
            return false;
        };
        let Some(options) = value["options"].as_array() else {
            return false;
        };
        let mut parsed = Vec::new();
        for id in IDS {
            let Some(option) = options.iter().find(|o| o["id"] == id) else {
                if REQUIRED_IDS.contains(&id) {
                    return false;
                }
                continue;
            };
            let Some(available) = option["available"].as_bool() else {
                return false;
            };
        // (names go into a setting and a file: nothing but plain letters)
        let plain = |v: &Value, most: usize| v.as_str().filter(|s| !s.is_empty() && s.len() <= most && s.bytes().all(|b| b.is_ascii_alphanumeric() || b"._-:".contains(&b))).map(String::from);
        let models: Vec<Model> = option["models"].as_array().map_or(Vec::new(), |all| {
            all.iter()
                .filter_map(|m| {
                    let id = plain(&m["id"], 64)?;
                    let name: String = m["name"].as_str().unwrap_or(&id).split_whitespace().collect::<Vec<_>>().join(" ").chars().take(40).collect();
                    let levels = m["levels"].as_array().map_or(Vec::new(), |l| l.iter().filter_map(|v| plain(v, 16)).take(5).collect());
                    Some(Model { id, name, levels, usable: m["usable"] != false })
                })
                .take(12)
                .collect()
        });
        parsed.push(ModelOption {
            id: id.into(),
            available,
            reason: option["reason"]
                .as_str()
                .unwrap_or("")
                .chars()
                .take(100)
                .collect(),
            model: plain(&option["model"], 64).filter(|id| models.iter().any(|m| m.id == *id)),
            level: plain(&option["level"], 16),
            models,
        });
    }
        if selected != "bro" && !parsed.iter().any(|o| o.id == selected) {
            return false;
        }
        // Authenticated records can cross when the direct and relay paths
        // overlap. A late receipt may settle our request but cannot roll
        // selection back to an older snapshot.
        let sequence = value["sequence"].as_u64().unwrap_or(0);
        if self.sequence > 0 && sequence <= self.sequence {
            if value["request_id"].is_string() {
                self.pending = None;
                return true;
            }
            return false;
        }
        self.sequence = sequence;
        self.selected = Some(selected.into());
        self.revision = revision.into();
        self.options = parsed;
        self.ready = true;
        self.uncertain = false;
        if value["request_id"].is_string() {
            self.pending = None;
        }
        self.error = value["error"]
            .as_str()
            .unwrap_or("")
            .chars()
            .take(140)
            .collect();
        if selected == "bro" { self.error = "This model is unavailable. Choose another model.".into(); }
        if !self.error.is_empty() {
            self.open = true;
        }
        true
    }
    pub fn choose(&mut self, id: &str, now: Instant) -> Result<Value, String> {
        self.choose_detail(id, None, None, now)
    }
    fn choose_detail(&mut self, id: &str, model: Option<&str>, level: Option<&str>, now: Instant) -> Result<Value,String> {
        if !self.ready {
            return Err("Connect your Mac to choose a model.".into());
        }
        if self.pending() {
            return Err("Waiting for your Mac to change models…".into());
        }
        let Some(option) = self.options.iter().find(|option| option.id == id) else {
            return Err("Unknown model.".into());
        };
        if !option.available {
            return Err(if option.reason.is_empty() {
                "This model is unavailable on your Mac.".into()
            } else {
                option.reason.clone()
            });
        }
        if let Some(name) = model {
            let Some(m) = option.models.iter().find(|m| m.usable && m.id == name) else { return Err("Model unavailable.".into()) };
            if level.is_some_and(|l| !m.levels.iter().any(|x| x == l)) { return Err("Thinking level unavailable.".into()) }
        } else if level.is_some() { return Err("Choose a model first.".into()) }
        if self.selected.as_deref() == Some(id) && model.is_none() {
            self.open = false;
            return Err(String::new());
        }
        let request = super::secure::hex(&super::secure::random::<16>());
        self.pending = Some((request.clone(), now));
        self.error.clear();
        self.open = false;
        let mut packet = json!({"t":"select_chat_model","id":id,"revision":self.revision,"request_id":request});
        if let Some(m) = model { packet["model"] = m.into(); }
        if let Some(l) = level { packet["level"] = l.into(); }
        Ok(packet)
    }
    pub fn timed_out(&mut self, now: Instant) -> bool {
        if self
            .pending
            .as_ref()
            .is_some_and(|(_, at)| now.saturating_duration_since(*at) >= Duration::from_secs(15))
        {
            self.pending = None;
            self.ready = false;
            self.uncertain = true;
            self.error = "Model change timed out. Reconnect your Mac.".into();
            return true;
        }
        false
    }
    // Keep the right edge clear of the mic, with room for every full provider name.
    pub(super) fn button(studio: bool) -> (f32, f32) {
        let right = if studio { 244. } else { 260. };
        (right - 132., 132.)
    }
    fn visible_ids(&self) -> Vec<&'static str> {
        if self.options.is_empty() {
            return IDS.to_vec();
        }
        ["phone","mac","account","local","codex","claude","antigravity"].into_iter()
            .filter(|id| self.options.iter().any(|o| o.id == *id))
            .collect()
    }
    fn popup_layout(&self, tools_y: f32) -> (f32, f32, f32, Vec<&'static str>) {
        let visible = self.visible_ids();
        let row_h = 42.;
        let height = if visible.len() <= 4 {
            236.
        } else {
            44. + visible.len() as f32 * row_h + 24.
        };
        let top = tools_y - height - 10.;
        (top, height, row_h, visible)
    }
    pub fn draw(&self, cv: &mut violet::Canvas, f: &fp::Typography, tools_y: f32, studio: bool) {
        let (ink, dim, key) = if studio {
            (0xffececec, 0xff999999, 0xff2c2c2c)
        } else {
            let d = fp::look().opposite;
            (d.ink_1, d.ink_2, d.key_well)
        };
        let (x, width) = ModelPicker::button(studio);
        // Center the model control on the same axis as the round voice and send keys.
        let (center, height) = if studio { (tools_y + 22., 36.) } else { (tools_y + 19., 32.) };
        fp::plate(cv, fp::bounds(x, center - height / 2., width, height), key);
        let caption = if self.models_include_phone() {
            let device = if self.selected.as_deref() == Some("phone") { "Phone" } else { "Mac" };
            if self.ready { format!("{device} · {}", self.caption().trim_start_matches("GPT-")) }
            else { "Mac offline".into() }
        } else { self.caption() };
        let text = if self.pending() {
            "Changing"
        } else {
            &caption
        };
        f.label_mid(
            cv,
            fp::t().caption,
            &f.fit(fp::t().caption, text, width - 24.),
            x + 4.,
            x + width - 20.,
            center - 9.,
            if self.ready { ink } else { dim },
        );
        fp::icon(cv, "chevron-down", x + width - 18., center - 5., 10., dim);
        if !self.open { return; }
        if self.show_list(studio) { return self.paint_list(cv,f,tools_y); }
        let (top, height, row_h, visible) = self.popup_layout(tools_y);
        fp::plate(cv, fp::bounds(20., top, 320., height), key);
        f.label(cv, fp::t().label, "Choose model", 32., top + 12., ink);
        for (i, id) in visible.iter().enumerate() {
            let y = top + 44. + i as f32 * row_h;
            let option = self.options.iter().find(|option| option.id == *id);
            let available = (self.ready || *id=="phone") && option.is_some_and(|option| option.available);
            let title = if *id=="codex" && self.models_include_phone(){ "ChatGPT · Mac" } else {label(id)};
            if self.selected.as_deref() == Some(*id) {
                fp::icon(cv, "check", 312., y + 4., 12., ink);
            }
            f.label(
                cv,
                fp::t().body,
                title,
                32.,
                y,
                if available { ink } else { dim },
            );
            let reason = if !self.ready {
                ""
            } else {
                option
                    .filter(|o| !o.available)
                    .map(|o| {
                        if o.reason.is_empty() {
                            "Unavailable on your Mac"
                        } else {
                            o.reason.as_str()
                        }
                    })
                    .unwrap_or("")
            };
            if !reason.is_empty() {
                f.label(
                    cv,
                    fp::t().caption,
                    &f.fit(fp::t().caption, reason, 292.),
                    32.,
                    y + 21.,
                    dim,
                );
            }
        }
        let status = if self.pending() {
            "Waiting for your Mac…"
        } else if !self.ready && self.error.is_empty() {
            if self.models_include_phone() { "Mac offline · Phone is available" } else { "Connect your Mac to choose a model." }
        } else if self
            .options
            .iter()
            .any(|o| !o.available && o.reason == self.error)
        {
            ""
        } else {
            &self.error
        };
        if !status.is_empty() {
            f.label(
                cv,
                fp::t().caption,
                &f.fit(fp::t().caption, status, 292.),
                32.,
                top + height - 24.,
                dim,
            );
        }
    }
}
impl super::Agent {
    pub(crate) fn receive_chat_models(&mut self, value: &Value) {
        if self.session.is_some() && self.models.receive(value) {
            // Picker failures belong to the open picker. Copying them into
            // the composer would hide a send error and survive dismissal.
            if option_env!("VIOLET_CHATGPT_TRIAL")==Some("1"){self.models.offer_phone();}
            self.clear_model_wait_notice();
            self.dirty = true;
        }
    }
    fn clear_model_wait_notice(&mut self) {
        if matches!(
            self.composer.message.as_str(),
            "Model change timed out. Reconnect your Mac." | "Wait for the model change to finish."
        ) {
            self.composer.message.clear();
        }
    }
    pub(crate) fn invalidate_chat_models(&mut self) {
        self.clear_model_wait_notice();
        self.models.disconnected();
        if option_env!("VIOLET_CHATGPT_TRIAL")==Some("1"){self.models.offer_phone();}
    }
    fn show_picker_error(&mut self, message: &str) {
        self.models.open = true;
        self.models.error = message.into();
    }
    pub(crate) fn poll_chat_models(&mut self, now: Instant) {
        if self.models.timed_out(now) {
            self.composer.message = self.models.error.clone();
            if self.session.is_some() {
                self.send_json_sure(json!({"t":"chat_models"}));
            }
            self.dirty = true;
        }
    }
    fn submit_model_choice(&mut self, id: &str) {
        if !self.chat.pending.is_empty() {
            self.show_picker_error("Wait for your messages to send.");
            return;
        }
        if self.session.is_none() {
            self.show_picker_error("Connect your Mac to choose a model.");
            return;
        }
        match self.models.choose(id, Instant::now()) {
            Ok(request) => {
                self.send_json_sure(request);
            }
            Err(error) => {
                if !error.is_empty() {
                    self.show_picker_error(&error);
                }
            }
        }
    }
    pub(crate) fn model_tap(&mut self, x: f32, y: f32, tools_y: f32, studio: bool) -> bool {
        if self.models.open && self.models.show_list(studio) {
            let choice = self.models.at(x,y,tools_y);
            self.models.open = false;
            self.models.error.clear();
            if let Some((id,model,level)) = choice {
                if id == "phone" && self.phone.is_some() {
                    if let Some(model) = model { self.choose_phone_model(&model); }
                } else if matches!(id.as_str(), "phone" | "mac" | "account") {
                    self.phone_menu(&id);
                } else if !self.chat.pending.is_empty() { self.show_picker_error("Wait for your messages to send."); }
                else if self.session.is_none() { self.show_picker_error("Connect your Mac to choose a model."); }
                else {
                    match self.models.choose_detail(&id,model.as_deref(),level.as_deref(),Instant::now()) {
                        Ok(packet) => self.send_json_sure(packet),
                        Err(e) if !e.is_empty() => self.show_picker_error(&e),
                        _ => (),
                    }
                }
            }
            self.dirty = true;
            return true;
        }
        if self.models.open {
            let (top, _, row_h, visible) = self.models.popup_layout(tools_y);
            self.models.open = false;
            self.models.error.clear();
            let rows_end = top + 44. + visible.len() as f32 * row_h;
            if (20. ..340.).contains(&x) && (top + 44. ..rows_end).contains(&y) {
                let index = ((y - top - 44.) / row_h) as usize;
                if let Some(id) = visible.get(index) {
                    if matches!(*id,"phone"|"mac"|"account") {
                        if self.models.selected.as_deref()!=Some(*id){self.phone_menu(id);}
                        self.dirty=true;return true;
                    }
                    if !self.chat.pending.is_empty() {
                        self.show_picker_error("Wait for your messages to send.");
                    } else if self.session.is_none() || !self.models.ready {
                        self.show_picker_error("Connect your Mac to choose a model.");
                    } else if self.models.pending() {
                        self.models.open = true;
                    } else if let Some(option) =
                        self.models.options.iter().find(|option| option.id == *id)
                    {
                        if !option.available {
                            self.models.error.clear();
                            self.models.open = true;
                        } else if self.models.selected.as_deref() != Some(*id) {
                            self.submit_model_choice(id);
                        }
                    }
                }
            }
            self.dirty = true;
            return true;
        }
        let (left, width) = ModelPicker::button(studio);
        if (left..left + width).contains(&x) && (tools_y..tools_y + if studio { 44. } else { 38. }).contains(&y) {
            self.retry_phone_models();
            self.models.center_selection(tools_y);
            self.models.open = true;
            self.composer.attachment_menu = false;
            self.dirty = true;
            fp::feel::haptic("press");
            return true;
        }
        false
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn state() -> Value {
        json!({"t":"chat_models","selected":"local","revision":"r1","options":[{"id":"local","available":true},{"id":"bro","available":false,"reason":"Sign in on Mac"},{"id":"codex","available":true},{"id":"claude","available":true},{"id":"antigravity","available":true}]})
    }
    #[test]
    fn claude_can_be_chosen_and_acknowledged() {
        let mut picker = ModelPicker::new();
        assert!(picker.receive(&state()));
        let request = picker.choose("claude", Instant::now()).unwrap();
        assert_eq!(request["id"], "claude");
        let mut ack = state();
        ack["selected"] = json!("claude");
        ack["request_id"] = request["request_id"].clone();
        ack["revision"] = json!("r2");
        assert!(picker.receive(&ack));
        assert_eq!(picker.selected.as_deref(), Some("claude"));
        assert!(!picker.pending());
    }
    #[test]
    fn antigravity_can_be_chosen_and_acknowledged() {
        let mut picker = ModelPicker::new();
        assert!(picker.receive(&state()));
        let request = picker.choose("antigravity", Instant::now()).unwrap();
        assert_eq!(request["id"], "antigravity");
        let mut ack = state();
        ack["selected"] = json!("antigravity");
        ack["request_id"] = request["request_id"].clone();
        ack["revision"] = json!("r2");
        assert!(picker.receive(&ack));
        assert_eq!(picker.selected.as_deref(), Some("antigravity"));
        assert!(!picker.pending());
    }
    #[test]
    fn mac_ack_owns_selection_and_unavailable_choice_explains_why() {
        let mut picker = ModelPicker::new();
        assert!(picker.receive(&state()));
        assert_eq!(
            picker.choose("bro", Instant::now()).unwrap_err(),
            "Unknown model."
        );
        let request = picker.choose("codex", Instant::now()).unwrap();
        assert_eq!(picker.selected.as_deref(), Some("local"));
        assert!(picker.pending());
        let mut ack = state();
        ack["selected"] = json!("codex");
        ack["request_id"] = request["request_id"].clone();
        ack["revision"] = json!("r2");
        assert!(picker.receive(&ack));
        assert_eq!(picker.selected.as_deref(), Some("codex"));
        assert!(!picker.pending());
    }
    #[test]
    fn late_ack_does_not_overwrite_a_newer_mac_choice() {
        let mut p = ModelPicker::new();
        let mut v = state();
        v["sequence"] = json!(1);
        assert!(p.receive(&v));
        let request = p.choose("codex", Instant::now()).unwrap();
        v["revision"] = json!("new");
        v["sequence"] = json!(3);
        assert!(p.receive(&v));
        v["revision"] = json!("old");
        v["sequence"] = json!(2);
        v["selected"] = json!("codex");
        assert!(!p.receive(&v));
        v["request_id"] = request["request_id"].clone();
        assert!(p.receive(&v));
        assert!(!p.pending());
        assert_eq!(p.selected.as_deref(), Some("local"));
        assert_eq!(p.revision, "new");
        p.disconnected();
        v.as_object_mut().unwrap().remove("request_id");
        assert!(p.receive(&v));
        assert_eq!(p.selected.as_deref(), Some("codex"));
    }
    #[test]
    fn reconnect_and_timeout_reject_old_ack_and_prevent_offline_change() {
        let mut picker = ModelPicker::new();
        picker.receive(&state());
        let now = Instant::now();
        let request = picker.choose("codex", now).unwrap();
        assert!(picker.timed_out(now + Duration::from_secs(16)));
        assert!(!picker.ready);
        let mut ack = state();
        ack["request_id"] = request["request_id"].clone();
        assert!(!picker.receive(&ack));
        picker.disconnected();
        assert!(picker.selected.is_none());
        assert!(picker.choose("local", now).is_err());
        assert!(!picker.receive(&ack));
    }
}
