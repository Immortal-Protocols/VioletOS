//! User-mediated password requests. Only the active app can call these.
//! Call advertise on focus, then request from a user action. On focus return
//! consume the matching ticket once and recheck the document before filling.
mod wire;
use std::io;
#[cfg(target_os = "linux")]
use std::{fs::OpenOptions, os::fd::AsRawFd};
use wire::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum Role {
    Provider = PROVIDER,
    Browser = BROWSER,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Identity {
    pub app: String,
    pub digest: [u8; 32],
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Candidate {
    pub identity: Identity,
    pub role: Role,
    pub enabled: bool,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Ticket(u64);
/// Values are deliberately not Debug or Clone.
pub struct Login {
    pub username: String,
    pub password: String,
}
impl Drop for Login {
    fn drop(&mut self) {
        unsafe {
            wipe(self.username.as_bytes_mut());
            wipe(self.password.as_bytes_mut());
        }
    }
}
pub struct Request {
    pub ticket: Ticket,
    pub caller: Identity,
    pub origin: Option<String>,
    pub save: Option<Login>,
}
pub enum Outcome {
    Declined,
    Filled(Login),
    Saved,
}
pub enum Reply<'a> {
    Decline,
    Fill(&'a str, &'a str),
    Saved,
}

struct Frame(Vec<u8>);
impl Drop for Frame {
    fn drop(&mut self) {
        wipe(&mut self.0)
    }
}
fn invalid() -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, "invalid credential message")
}
impl Frame {
    fn new(op: u8) -> Self {
        let mut f = Self(vec![0; SIZE]);
        f.0[..2].copy_from_slice(&[VERSION, op]);
        f
    }
    fn with_ticket(op: u8, t: Ticket) -> Self {
        let mut f = Self::new(op);
        f.0[8..16].copy_from_slice(&t.0.to_le_bytes());
        f
    }
    #[cfg(not(target_os = "linux"))]
    fn call(&mut self) -> io::Result<()> {
        Err(io::ErrorKind::Unsupported.into())
    }
    #[cfg(target_os = "linux")]
    fn call(&mut self) -> io::Result<()> {
        let fd = OpenOptions::new()
            .read(true)
            .write(true)
            .open("/dev/violet/sys")?;
        if unsafe { libc::ioctl(fd.as_raw_fd(), COMMAND as _, self.0.as_mut_ptr()) } == 0 {
            Ok(())
        } else {
            Err(io::Error::last_os_error())
        }
    }
    fn identity(&self) -> io::Result<Identity> {
        Ok(Identity {
            app: get(&self.0[OWNER]).ok_or_else(invalid)?.into(),
            digest: self.0[HASH].try_into().unwrap(),
        })
    }
    fn login(&self) -> io::Result<Login> {
        Ok(Login {
            username: get(&self.0[USER]).ok_or_else(invalid)?.into(),
            password: get(&self.0[SECRET])
                .filter(|s| !s.is_empty())
                .ok_or_else(invalid)?
                .into(),
        })
    }
    fn set_login(&mut self, user: &str, pw: &str) -> io::Result<()> {
        if pw.is_empty() || user.chars().any(char::is_control) {
            return Err(invalid());
        }
        put(&mut self.0[USER], user).ok_or_else(invalid)?;
        put(&mut self.0[SECRET], pw).ok_or_else(invalid)
    }
}
/// Advertise only your own executable. This never grants permission.
pub fn advertise(role: Role) -> io::Result<()> {
    let mut f = Frame::new(ADVERTISE);
    f.0[2] = role as u8;
    f.call()
}
/// True only for this exact build of the selected password manager.
pub fn is_default() -> io::Result<bool> {
    let mut f = Frame::new(IS_DEFAULT);
    f.call()?;
    Ok(f.0[3] == 1)
}

/// Ask Settings to select this app after advertise(Role::Provider).
/// Success means the prompt opened or this app is already selected.
/// Check is_default on return. Do not repeat a declined prompt on launch.
pub fn request_default() -> io::Result<()> {
    Frame::new(REQUEST_DEFAULT).call()
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DefaultRequest {
    pub ticket: Ticket,
    pub requester: Identity,
}

/// System Settings only. Display the runtime-supplied app ID.
pub fn pending_default() -> io::Result<Option<DefaultRequest>> {
    let mut f = Frame::new(DEFAULT_PENDING);
    f.call()?;
    match f.0[2] {
        0 => Ok(None),
        CHOOSE_PROVIDER => Ok(Some(DefaultRequest {
            ticket: Ticket(ticket(&f.0)),
            requester: f.identity()?,
        })),
        _ => Err(invalid()),
    }
}

/// System Settings only. Resolve the original request and return focus.
pub fn decide_default(ticket: Ticket, approve: bool) -> io::Result<()> {
    let mut f = Frame::with_ticket(DEFAULT_DECIDE, ticket);
    f.0[3] = approve as u8;
    f.call()
}

/// Settings only.
pub fn candidates() -> io::Result<Vec<Candidate>> {
    let mut out = Vec::new();
    for i in 0..=32 {
        let mut f = Frame::new(LIST);
        f.0[4] = i;
        f.call()?;
        let role = match f.0[2] {
            0 => break,
            PROVIDER => Role::Provider,
            BROWSER => Role::Browser,
            _ => return Err(invalid()),
        };
        out.push(Candidate {
            identity: f.identity()?,
            role,
            enabled: f.0[3] == 1,
        });
    }
    Ok(out)
}
/// Settings only. Selecting a manager replaces any previous manager.
pub fn set_enabled(c: &Candidate, enabled: bool) -> io::Result<()> {
    let mut f = Frame::new(SET);
    f.0[2] = c.role as u8;
    f.0[3] = enabled as u8;
    put(&mut f.0[OWNER], &c.identity.app).ok_or_else(invalid)?;
    f.0[HASH].copy_from_slice(&c.identity.digest);
    f.call()
}
/// None requests only the calling app's own credentials. Only approved
/// browsers may supply Some(origin). No HTTP fallback or URL paths.
fn begin(origin: Option<&str>, save: Option<(&str, &str)>) -> io::Result<Ticket> {
    let mut f = Frame::new(BEGIN);
    if let Some(site) = origin {
        if !web_origin(site) {
            return Err(invalid());
        }
        put(&mut f.0[SITE], site).ok_or_else(invalid)?;
    }
    f.0[2] = if let Some((user, pw)) = save {
        f.set_login(user, pw)?;
        SAVE
    } else {
        FILL
    };
    f.call()?;
    Ok(Ticket(ticket(&f.0)))
}
pub fn request_fill(origin: Option<&str>) -> io::Result<Ticket> {
    begin(origin, None)
}
/// Offer a save or update after sign-in. A successful request only means the
/// manager opened. Wait for Outcome::Saved before reporting success.
pub fn request_save(origin: Option<&str>, username: &str, password: &str) -> io::Result<Ticket> {
    begin(origin, Some((username, password)))
}
pub fn cancel(t: Ticket) -> io::Result<()> {
    Frame::with_ticket(CANCEL, t).call()
}
pub fn take(t: Ticket) -> io::Result<Outcome> {
    let mut f = Frame::with_ticket(TAKE, t);
    f.call()?;
    match f.0[2] {
        DECLINED => Ok(Outcome::Declined),
        SAVED => Ok(Outcome::Saved),
        FILLED => Ok(Outcome::Filled(f.login()?)),
        _ => Err(invalid()),
    }
}
/// Manager only. Verify the calling identity or exact origin and prompt
/// before releasing a password or persisting a new or changed password.
pub fn pending() -> io::Result<Option<Request>> {
    let mut f = Frame::new(PENDING);
    f.call()?;
    let save = match f.0[2] {
        0 => return Ok(None),
        FILL => None,
        SAVE => Some(f.login()?),
        _ => return Err(invalid()),
    };
    let site = get(&f.0[SITE]).ok_or_else(invalid)?;
    Ok(Some(Request {
        ticket: Ticket(ticket(&f.0)),
        caller: f.identity()?,
        origin: (!site.is_empty()).then(|| site.to_owned()),
        save,
    }))
}
pub fn finish(t: Ticket, answer: Reply<'_>) -> io::Result<()> {
    let mut f = Frame::with_ticket(FINISH, t);
    f.0[2] = match answer {
        Reply::Decline => DECLINED,
        Reply::Saved => SAVED,
        Reply::Fill(user, pw) => {
            f.set_login(user, pw)?;
            FILLED
        }
    };
    f.call()
}
/// A process-local resume hint, not a credential. Only a foreground app
/// with an unlocked display can query this. Drop volatile unlock material
/// when generation changes, time expires, or the check is unavailable.
pub fn session_clock() -> io::Result<(u64, u64)> {
    let mut f = Frame::new(SESSION);
    f.call()?;
    Ok((
        ticket(&f.0),
        u64::from_le_bytes(f.0[16..24].try_into().unwrap()),
    ))
}

#[cfg(test)]
pub fn test_ticket() -> Ticket {
    Ticket(1)
}
