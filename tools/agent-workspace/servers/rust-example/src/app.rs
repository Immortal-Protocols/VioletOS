use super::*;

pub fn init(db: &Connection) -> Result<()> {
    db.execute_batch("CREATE TABLE IF NOT EXISTS items(text TEXT NOT NULL)")?;
    Ok(())
}

pub fn handle(req: &mut Request, db: &Connection) -> Result<(u16, String)> {
    match (req.method(), req.url()) {
        (&Method::Post, "/items") => {
            db.execute("INSERT INTO items(text) VALUES(?1)", params![value(req)?])?;
            Ok((201, String::new()))
        }
        (&Method::Get, "/items.txt") => {
            let mut rows = db.prepare("SELECT text FROM items ORDER BY rowid DESC LIMIT 50")?;
            let items = rows.query_map([], |r| r.get::<_, String>(0))?
                .collect::<rusqlite::Result<Vec<_>>>()?;
            Ok((200, items.join("\n")))
        }
        _ => Ok((404, String::new())),
    }
}
