//! Local-first personal data service. Every operation is scoped to an authenticated account.
use axum::{
    Json, Router,
    extract::{Path as UrlPath, Query, State},
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    routing::{get, post},
};
use rusqlite::{Connection, OptionalExtension, Transaction, TransactionBehavior, params};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    path::{Path, PathBuf},
    sync::Arc,
    time::{Duration, SystemTime, UNIX_EPOCH},
};
use uuid::Uuid;

pub struct Error(pub StatusCode, pub &'static str);
pub type Result<T> = std::result::Result<T, Error>;
impl std::fmt::Debug for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} {}", self.0, self.1)
    }
}
impl From<rusqlite::Error> for Error {
    fn from(e: rusqlite::Error) -> Self {
        if let rusqlite::Error::SqliteFailure(code, _) = e {
            eprintln!("database error: {:?}", code.code);
        }
        Self(StatusCode::INTERNAL_SERVER_ERROR, "database failure")
    }
}
impl IntoResponse for Error {
    fn into_response(self) -> Response {
        (self.0, Json(json!({"error":self.1}))).into_response()
    }
}
pub fn invalid(m: &'static str) -> Error {
    Error(StatusCode::BAD_REQUEST, m)
}
pub fn conflict(m: &'static str) -> Error {
    Error(StatusCode::CONFLICT, m)
}
pub fn missing() -> Error {
    Error(StatusCode::NOT_FOUND, "not found")
}
pub fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as i64
}
pub fn id() -> String {
    Uuid::new_v4().to_string()
}
pub fn secret() -> String {
    format!("{}{}", Uuid::new_v4().simple(), Uuid::new_v4().simple())
}
pub fn hash(s: &str) -> String {
    hex::encode(Sha256::digest(s.as_bytes()))
}
pub fn bearer(h: &HeaderMap) -> Result<&str> {
    h.get("authorization")
        .and_then(|v| v.to_str().ok())
        .and_then(|s| s.strip_prefix("Bearer "))
        .filter(|s| !s.is_empty() && s.len() <= 512)
        .ok_or(Error(StatusCode::UNAUTHORIZED, "authentication required"))
}
pub fn text(s: &str, max: usize) -> bool {
    !s.trim().is_empty() && s.len() <= max
}
pub fn key(s: &str) -> bool {
    text(s, 128)
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
}

#[derive(Clone)]
pub struct Store(Arc<PathBuf>);
impl Store {
    pub fn open(path: impl AsRef<Path>) -> Result<Self> {
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            let f = std::fs::OpenOptions::new()
                .create_new(true)
                .write(true)
                .mode(0o600)
                .open(path.as_ref());
            if f.is_err_and(|e| e.kind() != std::io::ErrorKind::AlreadyExists) {
                return Err(Error(
                    StatusCode::INTERNAL_SERVER_ERROR,
                    "cannot create database",
                ));
            }
        }
        let store = Store(Arc::new(path.as_ref().to_owned()));
        let c = store.connect()?;
        c.execute_batch("PRAGMA journal_mode=WAL;
 CREATE TABLE IF NOT EXISTS instance(id INTEGER PRIMARY KEY CHECK(id=1),uuid TEXT NOT NULL);
 CREATE TABLE IF NOT EXISTS accounts(id TEXT PRIMARY KEY,label TEXT NOT NULL,write_until INTEGER NOT NULL,quota INTEGER NOT NULL,rev INTEGER NOT NULL DEFAULT 0);
 CREATE TABLE IF NOT EXISTS devices(hash TEXT PRIMARY KEY,id TEXT UNIQUE NOT NULL,account TEXT NOT NULL REFERENCES accounts ON DELETE CASCADE,label TEXT NOT NULL);
 CREATE TABLE IF NOT EXISTS records(account TEXT NOT NULL REFERENCES accounts ON DELETE CASCADE,id TEXT NOT NULL,kind TEXT NOT NULL,body TEXT,rev INTEGER NOT NULL,PRIMARY KEY(account,id));
 CREATE INDEX IF NOT EXISTS record_cursor ON records(account,rev);
 CREATE TABLE IF NOT EXISTS conflict_receipts(account TEXT NOT NULL REFERENCES accounts ON DELETE CASCADE,mutation TEXT NOT NULL,copy TEXT NOT NULL,PRIMARY KEY(account,mutation));
 CREATE TABLE IF NOT EXISTS mutations(account TEXT NOT NULL REFERENCES accounts ON DELETE CASCADE,id TEXT NOT NULL,digest TEXT NOT NULL,rev INTEGER NOT NULL,PRIMARY KEY(account,id));")?;
        c.execute("INSERT OR IGNORE INTO instance VALUES(1,?)", [id()])?;
        Ok(store)
    }
    pub fn connect(&self) -> Result<Connection> {
        let c = Connection::open(self.0.as_ref())?;
        c.busy_timeout(Duration::from_secs(10))?;
        c.pragma_update(None, "foreign_keys", true)?;
        Ok(c)
    }
    pub async fn tx<T: Send + 'static>(
        &self,
        f: impl FnOnce(&Transaction) -> Result<T> + Send + 'static,
    ) -> Result<T> {
        let s = self.clone();
        tokio::task::spawn_blocking(move || {
            let mut c = s.connect()?;
            let t = c.transaction_with_behavior(TransactionBehavior::Immediate)?;
            let r = f(&t)?;
            t.commit()?;
            Ok(r)
        })
        .await
        .map_err(|_| Error(StatusCode::INTERNAL_SERVER_ERROR, "worker failure"))?
    }
}
pub fn device(t: &Transaction, a: &str, label: &str) -> Result<Value> {
    if !text(label, 100) {
        return Err(invalid("invalid device label"));
    }
    let n: i64 = t.query_row("SELECT count(*) FROM devices WHERE account=?", [a], |r| {
        r.get(0)
    })?;
    if n >= 64 {
        return Err(conflict("revoke an unused device first"));
    }
    let token = secret();
    let d = id();
    t.execute(
        "INSERT INTO devices VALUES(?,?,?,?)",
        params![hash(&token), d, a, label],
    )?;
    Ok(json!({"id":d,"account":a,"token":token}))
}
pub fn provision(t: &Transaction, label: &str, until: i64, quota: i64) -> Result<Value> {
    if !text(label, 160) || quota < 0 {
        return Err(invalid("invalid account"));
    }
    let a = id();
    t.execute(
        "INSERT INTO accounts(id,label,write_until,quota) VALUES(?,?,?,?)",
        params![a, label, until, quota],
    )?;
    device(t, &a, "primary")
}
pub fn account(t: &Transaction, token: &str) -> Result<String> {
    t.query_row(
        "SELECT account FROM devices WHERE hash=?",
        [hash(token)],
        |r| r.get(0),
    )
    .optional()?
    .ok_or(Error(StatusCode::UNAUTHORIZED, "unknown device"))
}
pub fn writable(t: &Transaction, a: &str) -> Result<()> {
    let until: i64 = t.query_row("SELECT write_until FROM accounts WHERE id=?", [a], |r| {
        r.get(0)
    })?;
    if until <= now() {
        return Err(Error(StatusCode::FORBIDDEN, "read only"));
    }
    Ok(())
}
#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Record {
    pub id: String,
    pub kind: String,
    pub body: Option<String>,
}
impl Record {
    fn validate(&self) -> Result<()> {
        if !key(&self.id)
            || !matches!(
                self.kind.as_str(),
                "note" | "bookmark" | "dictionary_ref" | "preference" | "conflict"
            )
            || self.body.as_ref().is_some_and(|v| {
                v.len()
                    > if self.kind == "conflict" {
                        512 * 1024
                    } else {
                        65536
                    }
            })
        {
            return Err(invalid("invalid record"));
        }
        Ok(())
    }
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Mutation {
    pub mutation: String,
    pub base: i64,
    #[serde(flatten)]
    pub record: Record,
}
fn revision(t: &Transaction, a: &str) -> Result<i64> {
    Ok(t.query_row("SELECT rev FROM accounts WHERE id=?", [a], |r| r.get(0))?)
}
fn put(t: &Transaction, a: &str, r: &Record) -> Result<i64> {
    r.validate()?;
    let rev = revision(t, a)? + 1;
    t.execute("UPDATE accounts SET rev=? WHERE id=?", params![rev, a])?;
    t.execute("INSERT INTO records VALUES(?,?,?,?,?) ON CONFLICT(account,id) DO UPDATE SET kind=excluded.kind,body=excluded.body,rev=excluded.rev",params![a,r.id,r.kind,r.body,rev])?;
    Ok(rev)
}
pub fn usage(t: &Transaction, a: &str) -> Result<i64> {
    Ok(t.query_row("SELECT COALESCE(SUM(length(CAST(body AS BLOB))+length(id)+length(kind)),0) FROM records WHERE account=? AND body IS NOT NULL",[a],|r|r.get(0))?)
}
fn check_quota(t: &Transaction, a: &str) -> Result<()> {
    let quota: i64 = t.query_row("SELECT quota FROM accounts WHERE id=?", [a], |r| r.get(0))?;
    if usage(t, a)? > quota {
        return Err(Error(StatusCode::INSUFFICIENT_STORAGE, "quota exceeded"));
    }
    Ok(())
}
fn apply(t: &Transaction, a: &str, m: Mutation) -> Result<Value> {
    if !key(&m.mutation) || m.base < 0 {
        return Err(invalid("invalid mutation"));
    }
    m.record.validate()?;
    if m.record.kind == "conflict" && m.record.body.is_some() {
        return Err(invalid("conflict copies are read only"));
    }
    let digest = hash(&serde_json::to_string(&m).map_err(|_| invalid("mutation"))?);
    if let Some((old, rev)) = t
        .query_row(
            "SELECT digest,rev FROM mutations WHERE account=? AND id=?",
            params![a, m.mutation],
            |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?)),
        )
        .optional()?
    {
        return if digest == old {
            let copy: Option<String> = t
                .query_row(
                    "SELECT copy FROM conflict_receipts WHERE account=? AND mutation=?",
                    params![a, m.mutation],
                    |r| r.get(0),
                )
                .optional()?;
            Ok(json!({"revision":rev,"conflict_copy":copy}))
        } else {
            Err(conflict("mutation id reused"))
        };
    }
    writable(t, a)?;
    let current: i64 = t
        .query_row(
            "SELECT rev FROM records WHERE account=? AND id=?",
            params![a, m.record.id],
            |r| r.get(0),
        )
        .optional()?
        .unwrap_or(0);
    let copy = if current != m.base {
        let copy = Record {
            id: id(),
            kind: "conflict".into(),
            body: Some(json!({"record":m.record,"base":m.base,"current":current}).to_string()),
        };
        t.execute(
            "INSERT INTO conflict_receipts VALUES(?,?,?)",
            params![a, m.mutation, copy.id],
        )?;
        Some(copy)
    } else {
        None
    };
    let rev = put(t, a, copy.as_ref().unwrap_or(&m.record))?;
    check_quota(t, a)?;
    t.execute(
        "INSERT INTO mutations VALUES(?,?,?,?)",
        params![a, m.mutation, digest, rev],
    )?;
    Ok(json!({"revision":rev,"conflict_copy":copy.map(|v|v.id)}))
}
#[derive(Serialize, Deserialize)]
pub struct Snapshot {
    pub version: u8,
    pub records: Vec<Record>,
}
pub fn snapshot(t: &Transaction, a: &str) -> Result<Snapshot> {
    let mut q = t.prepare(
        "SELECT id,kind,body FROM records WHERE account=? AND body IS NOT NULL ORDER BY id",
    )?;
    Ok(Snapshot {
        version: 1,
        records: q
            .query_map([a], |r| {
                Ok(Record {
                    id: r.get(0)?,
                    kind: r.get(1)?,
                    body: r.get(2)?,
                })
            })?
            .collect::<rusqlite::Result<_>>()?,
    })
}
pub fn restore(t: &Transaction, a: &str, base: i64, s: Snapshot) -> Result<i64> {
    writable(t, a)?;
    if base != revision(t, a)? {
        return Err(conflict("account changed since export"));
    }
    if s.version != 1 {
        return Err(invalid("snapshot version"));
    }
    let mut incoming = std::collections::HashSet::new();
    for r in &s.records {
        r.validate()?;
        if r.body.is_none() || !incoming.insert(r.id.as_str()) {
            return Err(invalid("duplicate or deleted record"));
        }
    }
    for mut r in snapshot(t, a)?.records {
        if !incoming.contains(r.id.as_str()) {
            r.body = None;
            put(t, a, &r)?;
        }
    }
    for r in s.records {
        put(t, a, &r)?;
    }
    check_quota(t, a)?;
    revision(t, a)
}
#[derive(Deserialize)]
struct Cursor {
    #[serde(default)]
    after: i64,
}
#[derive(Deserialize)]
struct Import {
    base: i64,
    snapshot: Snapshot,
}
#[derive(Deserialize)]
struct Label {
    label: String,
}
async fn capabilities(State(s): State<Store>) -> Result<Json<Value>> {
    s.tx(|t| {
        let instance: String = t.query_row("SELECT uuid FROM instance", [], |r| r.get(0))?;
        Ok(Json(json!({"instance":instance,"sync":1,"export":1})))
    })
    .await
}
async fn push(
    State(s): State<Store>,
    h: HeaderMap,
    Json(m): Json<Mutation>,
) -> Result<(StatusCode, Json<Value>)> {
    s.tx(move |t| {
        let a = account(t, bearer(&h)?)?;
        let v = apply(t, &a, m)?;
        let status = if v["conflict_copy"].is_string() {
            StatusCode::CONFLICT
        } else {
            StatusCode::OK
        };
        Ok((status, Json(v)))
    })
    .await
}
async fn pull(
    State(s): State<Store>,
    h: HeaderMap,
    Query(c): Query<Cursor>,
) -> Result<Json<Value>> {
    s.tx(move|t|{let a=account(t,bearer(&h)?)?;let head=revision(t,&a)?;if c.after<0||c.after>head{return Err(invalid("invalid cursor"))}
 let mut q=t.prepare("SELECT id,kind,body,rev FROM records WHERE account=? AND rev>? ORDER BY rev LIMIT 100")?;
 let rows=q.query_map(params![a,c.after],|r|Ok(json!({"id":r.get::<_,String>(0)?,"kind":r.get::<_,String>(1)?,"body":r.get::<_,Option<String>>(2)?,"revision":r.get::<_,i64>(3)?})))?.collect::<rusqlite::Result<Vec<_>>>()?;
 Ok(Json(json!({"records":rows,"head":head}))) }).await
}
async fn export(State(s): State<Store>, h: HeaderMap) -> Result<Json<Value>> {
    s.tx(move |t| {
        let a = account(t, bearer(&h)?)?;
        Ok(Json(
            json!({"base":revision(t,&a)?,"snapshot":snapshot(t,&a)?}),
        ))
    })
    .await
}
async fn import(
    State(s): State<Store>,
    h: HeaderMap,
    Json(i): Json<Import>,
) -> Result<Json<Value>> {
    s.tx(move |t| {
        let a = account(t, bearer(&h)?)?;
        Ok(Json(json!({"revision":restore(t,&a,i.base,i.snapshot)?})))
    })
    .await
}
async fn pair(State(s): State<Store>, h: HeaderMap, Json(i): Json<Label>) -> Result<Json<Value>> {
    s.tx(move |t| {
        let a = account(t, bearer(&h)?)?;
        writable(t, &a)?;
        device(t, &a, &i.label).map(Json)
    })
    .await
}
async fn devices(State(s): State<Store>, h: HeaderMap) -> Result<Json<Vec<Value>>> {
    s.tx(move |t| {
        let a = account(t, bearer(&h)?)?;
        let mut q = t.prepare("SELECT id,label FROM devices WHERE account=? ORDER BY id")?;
        let rows = q
            .query_map([a], |r| {
                Ok(json!({"id":r.get::<_,String>(0)?,"label":r.get::<_,String>(1)?}))
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(Json(rows))
    })
    .await
}
async fn revoke(
    State(s): State<Store>,
    h: HeaderMap,
    UrlPath(id): UrlPath<String>,
) -> Result<StatusCode> {
    s.tx(move |t| {
        let a = account(t, bearer(&h)?)?;
        if t.execute(
            "DELETE FROM devices WHERE account=? AND id=?",
            params![a, id],
        )? == 0
        {
            return Err(missing());
        }
        Ok(StatusCode::NO_CONTENT)
    })
    .await
}
pub fn router(store: Store) -> Router {
    Router::new()
        .route("/v1/capabilities", get(capabilities))
        .route("/v1/sync", post(push).get(pull))
        .route("/v1/export", get(export))
        .route(
            "/v1/import",
            post(import).layer(axum::extract::DefaultBodyLimit::max(128 * 1024 * 1024)),
        )
        .route("/v1/devices", post(pair).get(devices))
        .route("/v1/devices/{id}", axum::routing::delete(revoke))
        .with_state(store)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rejected_write_leaves_quota_cursor_and_mutation_id_untouched() {
        let tmp = std::env::temp_dir().join(format!("wikit-sync-test-{}.sqlite", id()));
        let store = Store::open(&tmp).unwrap();
        let mut c = store.connect().unwrap();
        let a = {
            let t = c.transaction().unwrap();
            let init = provision(&t, "reader", i64::MAX, 20).unwrap();
            t.commit().unwrap();
            init["account"].as_str().unwrap().to_owned()
        };
        let edit = |body: &str| Mutation {
            mutation: "retry".into(),
            base: 0,
            record: Record {
                id: "n".into(),
                kind: "note".into(),
                body: Some(body.into()),
            },
        };
        {
            let t = c.transaction().unwrap();
            assert_eq!(
                apply(&t, &a, edit("over the available quota"))
                    .unwrap_err()
                    .0,
                StatusCode::INSUFFICIENT_STORAGE
            );
        }
        let t = c.transaction().unwrap();
        assert_eq!(revision(&t, &a).unwrap(), 0);
        assert_eq!(apply(&t, &a, edit("fits")).unwrap()["revision"], 1);
        t.commit().unwrap();
        drop(c);
        std::fs::remove_file(tmp).unwrap();
    }
}
