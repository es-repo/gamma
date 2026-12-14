use super::{now, token};
use rusqlite::{Connection, params};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::time::Instant;

type Result<T> = std::result::Result<T, String>;

#[derive(Clone, Deserialize, Serialize, PartialEq, Debug)]
pub struct Card {
    pub id: String,
    pub bout: String,
    pub round: u8,
    pub red: u8,
    pub blue: u8,
}
impl Card {
    fn valid(&self) -> bool {
        self.id.len() == 32
            && self.id.bytes().all(|b| b.is_ascii_hexdigit())
            && (7..=10).contains(&self.red)
            && (7..=10).contains(&self.blue)
    }
}

#[derive(Clone, Deserialize, Serialize)]
pub struct Setup {
    pub event: String,
    pub arena: String,
    pub number: u32,
    pub category: String,
    pub names: [String; 2],
    pub clubs: [String; 2],
    pub rounds: u8,
    pub seconds: u32,
    pub rest: u32,
}
#[derive(Clone, Deserialize, Serialize)]
pub struct Bout {
    pub id: String,
    pub setup: Setup,
    pub round: u8,
    pub extra: bool,
    pub resting: bool,
    pub open: bool,
    pub public: bool,
    pub running: bool,
    pub ms: u64,
    pub recovery: bool,
    pub cards: [[Option<Card>; 3]; 4],
    #[serde(default)]
    scoring_token: Option<String>,
    pub adjustments: [i32; 2],
    pub result: Option<Value>,
    pub rev: u64,
    pub started: bool,
}
impl Bout {
    fn initial() -> Self {
        Bout::fresh(Setup {
            event: "GAMMA ММА".into(),
            arena: "Арена 1".into(),
            number: 1,
            category: "Взрослые".into(),
            names: Default::default(),
            clubs: Default::default(),
            rounds: 3,
            seconds: 180,
            rest: 60,
        })
    }
    fn fresh(setup: Setup) -> Self {
        Self {
            id: token(),
            ms: setup.seconds as u64 * 1000,
            setup,
            round: 1,
            extra: false,
            resting: false,
            open: false,
            public: false,
            running: false,
            recovery: false,
            cards: Default::default(),
            scoring_token: None,
            adjustments: [0; 2],
            result: None,
            rev: 0,
            started: false,
        }
    }
    fn length(&self) -> u64 {
        1000 * if self.resting {
            self.setup.rest as u64
        } else if self.extra {
            120
        } else {
            self.setup.seconds as u64
        }
    }
    pub fn scoring_id(&self) -> &str {
        self.scoring_token.as_deref().unwrap_or(&self.id)
    }
    pub fn totals(&self) -> [[i32; 2]; 3] {
        std::array::from_fn(|i| {
            self.cards
                .iter()
                .filter_map(|row| row[i].as_ref())
                .fold(self.adjustments, |a, c| {
                    [a[0] + c.red as i32, a[1] + c.blue as i32]
                })
        })
    }
    fn complete(&self) -> bool {
        self.cards[..self.round as usize]
            .iter()
            .flatten()
            .all(Option::is_some)
    }
    pub fn decision(&self) -> Option<Value> {
        if self.round < self.setup.rounds || !self.complete() {
            return None;
        }
        let mut wins = [0; 2];
        for [r, b] in self.totals() {
            if r > b {
                wins[0] += 1
            } else if b > r {
                wins[1] += 1
            }
        }
        let winner = if wins[0] >= 2 {
            "red"
        } else if wins[1] >= 2 {
            "blue"
        } else {
            "draw"
        };
        let method = match wins {
            [3, 0] | [0, 3] => "Единогласное решение",
            [2, 1] | [1, 2] => "Раздельное решение",
            [2, 0] | [0, 2] => "Решение большинства",
            [0, 0] => "Единогласная ничья",
            [1, 1] => "Раздельная ничья",
            _ => "Ничья большинством",
        };
        Some(json!({"winner":winner,"method":method,"votes":wins}))
    }
    fn apply(&mut self, v: &Value) -> Result<()> {
        let action = v["action"].as_str().unwrap_or("");
        if action == "new" && self.result.is_some() {
            let mut s = self.setup.clone();
            s.number = s.number.saturating_add(1);
            s.names = Default::default();
            s.clubs = Default::default();
            *self = Self::fresh(s);
            return Ok(());
        }
        if self.result.is_some() {
            return Err("Результат зафиксирован".into());
        }
        if self.recovery && !matches!(action, "clock" | "reset") {
            return Err("Сверьте время после перезапуска".into());
        }
        if action != "setup" && self.setup.names.iter().any(|s| s.trim().is_empty()) {
            return Err("Введите имена обоих участников".into());
        }
        let bad = "Действие недоступно. Обновите табло.";
        match action {
            "setup" if !self.started => {
                let s: Setup =
                    serde_json::from_value(v["setup"].clone()).map_err(|_| "Проверьте поля")?;
                if s.names.iter().any(|n| n.trim().is_empty())
                    || !(2..=3).contains(&s.rounds)
                    || !(10..=900).contains(&s.seconds)
                    || !(10..=300).contains(&s.rest)
                    || s.number == 0
                    || v["setup"].to_string().len() > 2500
                {
                    return Err("Проверьте имена, номер и длительность".into());
                }
                self.open = false;
                self.ms = s.seconds as u64 * 1000;
                self.setup = s;
            }
            "start" if !self.running && self.ms > 0 && (!self.open || self.resting) => {
                self.running = true;
                self.started = true
            }
            "pause" if self.running => self.running = false,
            "clock" | "reset" if !self.running => {
                let ms = if action == "reset" {
                    self.length()
                } else {
                    v["seconds"]
                        .as_u64()
                        .filter(|s| *s <= self.length() / 1000)
                        .ok_or("Некорректное время")?
                        * 1000
                };
                self.ms = ms;
                self.recovery = false;
                if !self.resting
                    && self.cards[self.round as usize - 1]
                        .iter()
                        .all(Option::is_none)
                {
                    self.open = ms == 0;
                    self.started |= self.open
                }
            }
            "score" if !self.running => {
                self.open = true;
                self.started = true
            }
            "rest" if !self.running && !self.resting && self.round < self.setup.rounds => {
                self.started = true;
                self.open = true;
                self.resting = true;
                self.ms = self.length();
                self.running = true
            }
            "next" | "extra" if !self.running && self.complete() => {
                if action == "extra" {
                    if self.extra || self.decision().is_none_or(|x| x["winner"] != "draw") {
                        return Err("Экстра-раунд возможен при ничьей".into());
                    }
                    self.extra = true;
                } else if self.round >= self.setup.rounds {
                    return Err(bad.into());
                }
                self.round += 1;
                self.resting = false;
                self.open = false;
                self.ms = self.length();
            }
            "visibility" => self.public = !self.public,
            "swap" if self.started && !self.running => {
                self.setup.names.swap(0, 1);
                self.setup.clubs.swap(0, 1);
                self.adjustments.swap(0, 1);
                // A sleeping judge must never submit a card for the previous orientation.
                let key = token();
                for c in self.cards.iter_mut().flatten().flatten() {
                    std::mem::swap(&mut c.red, &mut c.blue);
                    c.bout.clone_from(&key);
                }
                self.scoring_token = Some(key);
            }
            "adjust" => {
                let corner = v["corner"].as_u64().filter(|x| *x <= 1).ok_or(bad)? as usize;
                let delta = v["delta"]
                    .as_i64()
                    .filter(|x| matches!(x, -1 | 1))
                    .ok_or(bad)?;
                if !(-10..=10).contains(&(self.adjustments[corner] + delta as i32)) {
                    return Err("Допустима поправка от −10 до +10".into());
                }
                self.started = true;
                self.adjustments[corner] += delta as i32;
            }
            "manual" => {
                let r = v["round"]
                    .as_u64()
                    .filter(|r| *r > 0 && *r <= self.round as u64)
                    .ok_or(bad)? as u8;
                if r == self.round && !self.open {
                    return Err("Сначала откройте приём оценок".into());
                }
                let i = v["seat"]
                    .as_u64()
                    .filter(|i| (1..=3).contains(i))
                    .ok_or(bad)? as usize
                    - 1;
                let card = Card {
                    id: token(),
                    bout: self.scoring_id().to_owned(),
                    round: r,
                    red: serde_json::from_value(v["red"].clone()).map_err(|_| bad)?,
                    blue: serde_json::from_value(v["blue"].clone()).map_err(|_| bad)?,
                };
                if !card.valid() {
                    return Err("Недопустимая оценка".into());
                }
                self.cards[r as usize - 1][i] = Some(card);
            }
            "decision" if !self.running => {
                self.result = Some(self.decision().ok_or("Нужны все оценки каждого раунда")?)
            }
            "stop" => {
                let m = v["method"].as_str().ok_or(bad)?;
                let w = v["winner"].as_str().ok_or(bad)?;
                if !(matches!(m, "KO" | "TKO" | "SUB" | "DQ") && matches!(w, "red" | "blue")
                    || m == "NC" && w == "nc")
                {
                    return Err(bad.into());
                }
                self.result = Some(json!({"winner":w,"method":m}));
            }
            _ => return Err("Сначала остановите таймер и проверьте оценки".into()),
        }
        if matches!(action, "manual" | "adjust" | "swap")
            && v["reason"]
                .as_str()
                .is_none_or(|x| x.trim().is_empty() || x.len() > 600)
        {
            return Err("Укажите причину изменения".into());
        }
        if self.result.is_some() {
            self.running = false;
            self.open = false;
            self.started = true
        }
        Ok(())
    }
}

pub struct Ring {
    pub bout: Bout,
    db: Connection,
    anchor: Instant,
    pub error: bool,
}
fn failure(e: impl std::fmt::Display) -> String {
    eprintln!("Storage: {e}");
    "Не удалось сохранить данные. Проверьте диск и другие экземпляры программы.".into()
}
impl Ring {
    pub fn load(mut db: Connection) -> Result<Self> {
        db.busy_timeout(std::time::Duration::from_millis(500))
            .map_err(failure)?;
        db.execute_batch("PRAGMA locking_mode=EXCLUSIVE; PRAGMA synchronous=FULL;
 CREATE TABLE IF NOT EXISTS bouts(id TEXT PRIMARY KEY,body TEXT NOT NULL);
 CREATE TABLE IF NOT EXISTS audit(seq INTEGER PRIMARY KEY, stamp INTEGER, bout TEXT, actor TEXT, detail TEXT, snapshot TEXT);
 BEGIN EXCLUSIVE; COMMIT;").map_err(failure)?;
        use rusqlite::OptionalExtension;
        let saved: Option<String> = db
            .query_row(
                "SELECT body FROM bouts ORDER BY rowid DESC LIMIT 1",
                [],
                |r| r.get(0),
            )
            .optional()
            .map_err(failure)?;
        let mut b: Bout = if let Some(s) = saved {
            serde_json::from_str(&s).map_err(failure)?
        } else {
            Bout::initial()
        };
        if b.running {
            b.running = false;
            b.recovery = true
        }
        Self::write(&mut db, &b, "system", &json!({"action":"load"}))?;
        Ok(Self {
            bout: b,
            db,
            anchor: Instant::now(),
            error: false,
        })
    }
    fn write(db: &mut Connection, b: &Bout, actor: &str, detail: &Value) -> Result<()> {
        let tx = db.transaction().map_err(failure)?;
        Self::insert(&tx, b, actor, detail)?;
        tx.commit().map_err(failure)
    }
    fn insert(tx: &rusqlite::Transaction<'_>, b: &Bout, actor: &str, detail: &Value) -> Result<()> {
        let body = serde_json::to_string(b).map_err(failure)?;
        tx.execute(
            "INSERT INTO bouts VALUES(?,?) ON CONFLICT(id) DO UPDATE SET body=excluded.body",
            params![b.id, body],
        )
        .map_err(failure)?;
        if detail["action"] != "checkpoint" {
            tx.execute(
                "INSERT INTO audit(stamp,bout,actor,detail,snapshot) VALUES(?,?,?,?,?)",
                params![now(), b.id, actor, detail.to_string(), body],
            )
            .map_err(failure)?;
        }
        Ok(())
    }
    pub fn current(&self) -> Bout {
        let mut b = self.bout.clone();
        if b.running {
            b.ms =
                b.ms.saturating_sub(self.anchor.elapsed().as_millis() as u64)
        }
        b
    }
    fn commit(&mut self, mut b: Bout, actor: &str, v: &Value) -> Result<()> {
        let instant = Instant::now();
        if v["action"] != "checkpoint" {
            b.rev += 1
        }
        if let Err(e) = Self::write(&mut self.db, &b, actor, v) {
            self.error = true;
            return Err(e);
        }
        self.bout = b;
        self.anchor = instant;
        self.error = false;
        Ok(())
    }
    pub fn tick(&mut self) {
        if !self.bout.running || self.anchor.elapsed().as_millis() < self.bout.ms.min(1000) as u128
        {
            return;
        }
        let mut b = self.current();
        let mut action = "checkpoint";
        if b.ms == 0 {
            b.running = false;
            b.open = true;
            action = "expired"
        }
        if self.commit(b, "system", &json!({"action":action})).is_err() {
            self.bout = self.current();
            self.bout.running = false;
            self.bout.recovery = true;
        }
    }
    fn check_revision(&self, v: &Value) -> Result<()> {
        let b = &self.bout;
        if v["bout"] != b.id || v["rev"] != b.rev {
            return Err("Данные изменились. Проверьте табло и повторите".into());
        }
        Ok(())
    }
    pub fn control(&mut self, v: &Value) -> Result<()> {
        self.check_revision(v)?;
        let mut b = self.current();
        b.apply(v)?;
        self.commit(b, "operator", v)
    }
    fn backup(&self) -> Result<String> {
        let error = "Не удалось создать и проверить резервную копию. Сброс отменён.";
        let path = std::path::Path::new(self.db.path().ok_or(error)?);
        let dir = path
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .ok_or(error)?
            .join("backups");
        std::fs::create_dir_all(&dir).map_err(|_| error)?;
        let file = dir.join(format!("arena-{}-{}.sqlite3", now(), &token()[..12]));
        self.db.backup("main", &file, None).map_err(|_| error)?;
        let copy = Connection::open_with_flags(&file, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)
            .map_err(|_| error)?;
        let check: String = copy
            .query_row("PRAGMA integrity_check", [], |r| r.get(0))
            .map_err(|_| error)?;
        let last: String = copy
            .query_row(
                "SELECT id FROM bouts ORDER BY rowid DESC LIMIT 1",
                [],
                |r| r.get(0),
            )
            .map_err(|_| error)?;
        if check != "ok" || last != self.bout.id {
            return Err(error.into());
        }
        Ok(file.display().to_string())
    }

    pub fn restart(&mut self, v: &Value) -> Result<Option<String>> {
        self.check_revision(v)?;
        if self.bout.running {
            return Err("Сначала остановите таймер.".into());
        }
        let mut fresh = Bout::initial();
        let backup = match v["action"].as_str() {
            Some("tournament") => {
                let name = v["event"].as_str().unwrap_or("").trim();
                if name.is_empty() || name.chars().count() > 75 {
                    return Err("Введите название турнира.".into());
                }
                fresh.setup.event = name.to_owned();
                None
            }
            Some("wipe") if v["confirmation"] == "СБРОС" => Some(self.backup()?),
            _ => return Err("Сброс не подтверждён.".into()),
        };
        // Deletion and the new initial bout must commit together.
        let tx = self.db.transaction().map_err(failure)?;
        if backup.is_some() {
            tx.execute_batch("DELETE FROM audit; DELETE FROM bouts;")
                .map_err(failure)?;
        }
        Self::insert(&tx, &fresh, "operator", &json!({"action":v["action"]}))?;
        tx.commit().map_err(failure)?;
        self.bout = fresh;
        self.anchor = Instant::now();
        self.error = false;
        Ok(backup)
    }
    pub fn score(&mut self, i: usize, c: Card) -> Value {
        let mut b = self.current();
        if c.bout != b.scoring_id() || !c.valid() {
            return json!({"type":"invalid"});
        }
        if let Some(old) = b
            .cards
            .iter()
            .filter_map(|r| r[i].as_ref())
            .find(|x| x.id == c.id)
        {
            return if *old == c {
                json!({"type":"ack","card":old})
            } else {
                json!({"type":"conflict"})
            };
        }
        if c.round != b.round || !b.open || b.result.is_some() || b.recovery {
            return json!({"type":"invalid"});
        }
        let slot = &mut b.cards[b.round as usize - 1][i];
        if slot.is_some() {
            return json!({"type":"conflict"});
        }
        *slot = Some(c.clone());
        if self
            .commit(
                b,
                &format!("judge-{}", i + 1),
                &json!({"action":"submit","card":c}),
            )
            .is_err()
        {
            return json!({"type":"storage"});
        }
        json!({"type":"ack","card":c})
    }
    pub fn archive(&self, audit: bool) -> Result<Vec<Value>> {
        let sql = if audit {
            "SELECT json_object('time',stamp,'actor',actor,'detail',json(detail),'bout',json(snapshot)) FROM audit ORDER BY seq DESC"
        } else {
            "SELECT body FROM bouts ORDER BY rowid DESC"
        };
        let mut q = self.db.prepare(sql).map_err(failure)?;
        let mut rows = q.query([]).map_err(failure)?;
        let mut out = vec![];
        while let Some(row) = rows.next().map_err(failure)? {
            let mut v: Value = serde_json::from_str(&row.get::<_, String>(0).map_err(failure)?)
                .map_err(failure)?;
            if !audit {
                let b: Bout = serde_json::from_value(v.clone()).map_err(failure)?;
                v["totals"] = json!(b.totals())
            }
            out.push(v)
        }
        Ok(out)
    }
}
