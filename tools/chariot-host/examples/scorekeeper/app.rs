use super::*;

pub fn init(db: &Connection) -> Result<()> {
    db.execute_batch("CREATE TABLE IF NOT EXISTS score(id INTEGER PRIMARY KEY, points INTEGER NOT NULL);
                      INSERT OR IGNORE INTO score VALUES(1, 0);")?;
    Ok(())
}

pub fn handle(req: &mut Request, db: &Connection) -> Result<(u16, String)> {
    match (req.method(), req.url()) {
        (&Method::Post, "/point") => {
            db.execute("UPDATE score SET points = points + 1 WHERE id=1", [])?;
        }
        (&Method::Get, "/score") => {}
        _ => return Ok((404, String::new())),
    }
    let score: i64 = db.query_row("SELECT points FROM score WHERE id=1", [], |row| row.get(0))?;
    Ok((200, score.to_string()))
}
