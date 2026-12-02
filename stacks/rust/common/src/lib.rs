//! Shared database access, migration/seeding, Laravel-compatible validation,
//! JSON response shapes, and CPU-heavy workload used by every Rust framework
//! in the benchmark so that only the HTTP/framework layer differs.

use chrono::{DateTime, NaiveDateTime, Utc};
use rand::Rng;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sqlx::{postgres::PgPoolOptions, PgPool, Row};
use std::{collections::BTreeMap, env, hint::black_box, time::Duration};

#[derive(Debug, Clone, Serialize)]
pub struct Post {
    pub id: i64,
    pub title: String,
    pub body: String,
    pub created_at: Option<DateTime<Utc>>,
    pub updated_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct PostInput {
    pub title: Option<String>,
    pub body: Option<String>,
}

#[derive(Clone)]
pub struct AppState {
    pub db: PgPool,
    pub runtime: String,
    pub port: u16,
}

fn env_or(key: &str, default: &str) -> String {
    env::var(key)
        .ok()
        .filter(|v| !v.is_empty())
        .unwrap_or_else(|| default.to_string())
}

impl AppState {
    /// Connects to PostgreSQL (retrying up to 30s), ensures the `posts` table
    /// exists, and seeds 100 posts once under a Postgres advisory lock.
    pub async fn connect(default_runtime: &str) -> Self {
        let host = env_or("DB_HOST", "localhost");
        let port = env_or("DB_PORT", "5432");
        let db_name = env_or("DB_DATABASE", "web_bench");
        let user = env_or("DB_USERNAME", "bench");
        let pass = env_or("DB_PASSWORD", "secret");
        let max_conns: u32 = env_or("DB_MAX_CONNS", "50").parse().unwrap_or(50);

        let dsn = format!("postgres://{user}:{pass}@{host}:{port}/{db_name}");

        let mut pool = None;
        for attempt in 1..=30 {
            match PgPoolOptions::new()
                .max_connections(max_conns)
                .acquire_timeout(Duration::from_secs(10))
                .connect(&dsn)
                .await
            {
                Ok(p) => {
                    pool = Some(p);
                    break;
                }
                Err(err) => {
                    eprintln!("waiting for database (attempt {attempt}/30): {err}");
                    tokio::time::sleep(Duration::from_secs(1)).await;
                }
            }
        }

        let db = pool.expect("failed to connect to PostgreSQL after 30 attempts");
        migrate(&db).await.expect("database migration failed");

        let runtime = env_or("APP_RUNTIME", default_runtime);
        let listen_port: u16 = env_or("PORT", "8000").parse().unwrap_or(8000);

        Self {
            db,
            runtime,
            port: listen_port,
        }
    }

    /// Mirrors Laravel's `Post::latest()->limit(20)->get()`.
    pub async fn latest_posts(&self) -> Result<Vec<Post>, sqlx::Error> {
        let rows = sqlx::query(
            "SELECT id, title, body, created_at, updated_at FROM posts ORDER BY created_at DESC LIMIT 20",
        )
        .fetch_all(&self.db)
        .await?;

        Ok(rows.into_iter().map(row_to_post).collect())
    }

    pub async fn find_post(&self, id: i64) -> Result<Option<Post>, sqlx::Error> {
        let row = sqlx::query(
            "SELECT id, title, body, created_at, updated_at FROM posts WHERE id = $1",
        )
        .bind(id)
        .fetch_optional(&self.db)
        .await?;

        Ok(row.map(row_to_post))
    }

    pub async fn create_post(&self, title: &str, body: &str) -> Result<Post, sqlx::Error> {
        let now = Utc::now().naive_utc();
        let row = sqlx::query(
            "INSERT INTO posts (title, body, created_at, updated_at) \
             VALUES ($1, $2, date_trunc('second', $3::timestamp), date_trunc('second', $3::timestamp)) \
             RETURNING id, title, body, created_at, updated_at",
        )
        .bind(title)
        .bind(body)
        .bind(now)
        .fetch_one(&self.db)
        .await?;

        Ok(row_to_post(row))
    }

    pub fn health(&self) -> Value {
        json!({
            "status": "ok",
            "runtime": self.runtime,
            "timestamp": Utc::now().to_rfc3339(),
        })
    }
}

fn row_to_post(row: sqlx::postgres::PgRow) -> Post {
    let created_at: Option<NaiveDateTime> = row.get("created_at");
    let updated_at: Option<NaiveDateTime> = row.get("updated_at");
    Post {
        id: row.get("id"),
        title: row.get("title"),
        body: row.get("body"),
        created_at: created_at.map(|dt| dt.and_utc()),
        updated_at: updated_at.map(|dt| dt.and_utc()),
    }
}

/// Mirrors the Laravel `posts` migration and seeds 100 posts once using a
/// Postgres advisory lock so concurrent container startups never double-seed.
async fn migrate(pool: &PgPool) -> Result<(), sqlx::Error> {
    let mut conn = pool.acquire().await?;
    sqlx::query("SELECT pg_advisory_lock(42)")
        .execute(&mut *conn)
        .await?;

    let result = async {
        sqlx::query(
            "CREATE TABLE IF NOT EXISTS posts (
                id         BIGSERIAL PRIMARY KEY,
                title      VARCHAR(255) NOT NULL,
                body       TEXT NOT NULL,
                created_at TIMESTAMP(0) NULL,
                updated_at TIMESTAMP(0) NULL
            )",
        )
        .execute(&mut *conn)
        .await?;

        let count: i64 = sqlx::query_scalar("SELECT count(*) FROM posts")
            .fetch_one(&mut *conn)
            .await?;

        if count == 0 {
            let now = Utc::now().naive_utc();
            let seeds: Vec<(String, String)> = {
                let mut rng = rand::rng();
                (0..100)
                    .map(|_| (sentence(&mut rng), paragraphs(&mut rng, 3)))
                    .collect()
            };
            for (title, body) in seeds {
                sqlx::query(
                    "INSERT INTO posts (title, body, created_at, updated_at) \
                     VALUES ($1, $2, date_trunc('second', $3::timestamp), date_trunc('second', $3::timestamp))",
                )
                .bind(title)
                .bind(body)
                .bind(now)
                .execute(&mut *conn)
                .await?;
            }
            eprintln!("seeded 100 posts");
        }
        Ok::<(), sqlx::Error>(())
    }
    .await;

    let _ = sqlx::query("SELECT pg_advisory_unlock(42)")
        .execute(&mut *conn)
        .await;

    result
}

/// Applies Laravel's validation rules:
/// `title`: required|string|max:255
/// `body`: required|string
/// Returns `None` when valid, or a Laravel-shaped 422 JSON payload.
pub fn validate(input: &PostInput) -> Option<Value> {
    let mut errors: BTreeMap<&str, Vec<&str>> = BTreeMap::new();

    match &input.title {
        None => {
            errors.insert("title", vec!["The title field is required."]);
        }
        Some(t) if t.trim().is_empty() => {
            errors.insert("title", vec!["The title field is required."]);
        }
        Some(t) if t.chars().count() > 255 => {
            errors.insert(
                "title",
                vec!["The title field must not be greater than 255 characters."],
            );
        }
        Some(_) => {}
    }

    match &input.body {
        None => {
            errors.insert("body", vec!["The body field is required."]);
        }
        Some(b) if b.trim().is_empty() => {
            errors.insert("body", vec!["The body field is required."]);
        }
        Some(_) => {}
    }

    if errors.is_empty() {
        None
    } else {
        Some(json!({
            "message": "The given data was invalid.",
            "errors": errors,
        }))
    }
}

pub fn list_body(posts: Vec<Post>) -> Value {
    let count = posts.len();
    json!({ "data": posts, "count": count })
}

pub fn post_body(post: Post) -> Value {
    json!({ "data": post })
}

pub fn not_found_body() -> Value {
    json!({ "message": "Not found." })
}

pub fn server_error_body() -> Value {
    json!({ "message": "Server Error" })
}

pub fn invalid_json_body() -> Value {
    json!({ "message": "Invalid JSON body." })
}

#[derive(Serialize)]
struct HeavyNested {
    a: usize,
    b: usize,
}

#[derive(Serialize)]
struct HeavyItem {
    index: usize,
    value: String,
    nested: HeavyNested,
}

/// Same CPU-bound workload as Laravel/Go/JS `/api/heavy`:
/// recursive fibonacci(30) + 100 MD5 hashes + JSON encode/decode round-trip.
/// `black_box` prevents LLVM from constant-folding `fib(30)` at compile time.
pub fn heavy() -> Value {
    let result = fib(black_box(30));

    let mut data = Vec::with_capacity(100);
    for i in 0..100 {
        let digest = md5::compute(i.to_string().as_bytes());
        data.push(HeavyItem {
            index: i,
            value: format!("{digest:x}"),
            nested: HeavyNested { a: i * 2, b: i * 3 },
        });
    }

    let encoded = serde_json::to_string(&data).unwrap_or_default();
    let decoded: Vec<Value> = serde_json::from_str(black_box(&encoded)).unwrap_or_default();
    black_box(&decoded);

    json!({
        "fibonacci_30": result,
        "iterations": 100,
        "status": "computed",
    })
}

fn fib(n: u32) -> u64 {
    if n <= 1 {
        return n as u64;
    }
    fib(n - 1) + fib(n - 2)
}

const WORDS: &[&str] = &[
    "lorem", "ipsum", "dolor", "sit", "amet", "consectetur", "adipiscing", "elit", "sed", "do",
    "eiusmod", "tempor", "incididunt", "ut", "labore", "et", "dolore", "magna", "aliqua", "enim",
    "ad", "minim", "veniam", "quis", "nostrud", "exercitation", "ullamco", "laboris", "nisi",
    "aliquip", "ex", "ea", "commodo", "consequat", "duis", "aute", "irure", "in", "reprehenderit",
    "voluptate", "velit", "esse", "cillum", "fugiat", "nulla", "pariatur", "excepteur", "sint",
    "occaecat", "cupidatat", "non", "proident", "sunt", "culpa", "qui", "officia", "deserunt",
    "mollit", "anim", "id", "est", "laborum",
];

fn sentence(rng: &mut impl Rng) -> String {
    let n = rng.random_range(4..10);
    let mut parts = Vec::with_capacity(n);
    for _ in 0..n {
        parts.push(WORDS[rng.random_range(0..WORDS.len())]);
    }
    let mut s = parts.join(" ");
    if let Some(first) = s.get_mut(0..1) {
        first.make_ascii_uppercase();
    }
    s.push('.');
    s
}

fn paragraphs(rng: &mut impl Rng, count: usize) -> String {
    (0..count)
        .map(|_| {
            let n = rng.random_range(3..7);
            (0..n).map(|_| sentence(rng)).collect::<Vec<_>>().join(" ")
        })
        .collect::<Vec<_>>()
        .join("\n\n")
}
