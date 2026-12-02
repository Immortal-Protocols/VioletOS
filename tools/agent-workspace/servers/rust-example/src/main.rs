mod app;
// A small shared feed. The router owns and supplies an already-bound listener.
use rusqlite::{params, Connection, OptionalExtension};
use std::error::Error;
use std::io::Read;
use std::net::TcpListener;
use std::os::fd::FromRawFd;
use std::path::Path;
use std::time::Duration;
use tiny_http::{Method, Request, Response, Server};

type Result<T> = std::result::Result<T, Box<dyn Error + Send + Sync>>;

fn value(request: &mut Request) -> Result<String> {
    let mut bytes = Vec::new();
    request.as_reader().take(4097).read_to_end(&mut bytes)?;
    if bytes.len() > 4096 {
        return Err("value exceeds 4096 bytes".into());
    }
    Ok(String::from_utf8(bytes)?)
}

fn handle(req: &mut Request, db: &Connection, data: &Path) -> Result<(u16, String)> {
    match (req.method(), req.url()) {
        (&Method::Get, "/health") => Ok((200, "ok".into())),
        (&Method::Get, "/profile") => Ok((200, db.query_row(
            "SELECT name FROM profile WHERE id=1", [], |row| row.get(0)
        ).optional()?.unwrap_or_default())),
        (&Method::Post, "/profile") => {
            db.execute("INSERT OR REPLACE INTO profile VALUES(1, ?1)", params![value(req)?])?;
            Ok((200, String::new()))
        }
        (&Method::Get, "/file") => match std::fs::read_to_string(data.join("shared.txt")) {
            Ok(text) => Ok((200, text)),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok((404, String::new())),
            Err(e) => Err(e.into()),
        },
        (&Method::Post, "/file") => {
            use std::io::Write;
            let mut tmp = tempfile::NamedTempFile::new_in(data)?;
            tmp.write_all(value(req)?.as_bytes())?;
            tmp.as_file().sync_all()?;
            tmp.persist(data.join("shared.txt"))?;
            Ok((200, String::new()))
        }
        _ => app::handle(req, db),
    }
}

fn main() -> Result<()> {
    let db = Connection::open(std::env::var("DATABASE_PATH")?)?;
    db.busy_timeout(Duration::from_secs(5))?;
    db.execute_batch("CREATE TABLE IF NOT EXISTS profile(id INTEGER PRIMARY KEY, name TEXT);")?;
    app::init(&db)?;
    let data = std::env::var("DATA_DIR")?;
    // The Chariot host starts each release with its private TCP listener on stdin.
    let listener = unsafe { TcpListener::from_raw_fd(0) };
    let server = Server::from_listener(listener, None)?;
    for mut request in server.incoming_requests() {
        let (status, text) = handle(&mut request, &db, Path::new(&data))
            .unwrap_or_else(|_| (400, "request failed".into()));
        let _ = request.respond(Response::from_string(text).with_status_code(status));
    }
    Ok(())
}
