use axum::extract::Path;
use bench_common::{
    heavy, invalid_json_body, list_body, not_found_body, post_body, server_error_body, validate,
    AppState, PostInput,
};
use laravel::http::{Json, StatusCode};
use laravel::prelude::*;
use std::process::ExitCode;
use std::sync::{Arc, OnceLock};

static STATE: OnceLock<Arc<AppState>> = OnceLock::new();

fn app_state() -> &'static Arc<AppState> {
    STATE.get().expect("AppState not initialized")
}

#[laravel::input]
struct LaravelPostInput {
    title: Option<String>,
    body: Option<String>,
}

async fn health() -> impl IntoResponse {
    (StatusCode::OK, Json(app_state().health()))
}

async fn list_posts() -> impl IntoResponse {
    match app_state().latest_posts().await {
        Ok(posts) => (StatusCode::OK, Json(list_body(posts))),
        Err(_) => (StatusCode::INTERNAL_SERVER_ERROR, Json(server_error_body())),
    }
}

async fn single_post(Path(id): Path<String>) -> impl IntoResponse {
    let Ok(post_id) = id.parse::<i64>() else {
        return (StatusCode::NOT_FOUND, Json(not_found_body()));
    };
    match app_state().find_post(post_id).await {
        Ok(Some(post)) => (StatusCode::OK, Json(post_body(post))),
        Ok(None) => (StatusCode::NOT_FOUND, Json(not_found_body())),
        Err(_) => (StatusCode::INTERNAL_SERVER_ERROR, Json(server_error_body())),
    }
}

async fn create_post(request: Request) -> impl IntoResponse {
    let Ok(parsed) = request.json::<LaravelPostInput>() else {
        return (StatusCode::BAD_REQUEST, Json(invalid_json_body()));
    };
    let input = PostInput {
        title: parsed.title,
        body: parsed.body,
    };
    if let Some(errs) = validate(&input) {
        return (StatusCode::UNPROCESSABLE_ENTITY, Json(errs));
    }
    let title = input.title.unwrap_or_default();
    let body = input.body.unwrap_or_default();
    match app_state().create_post(&title, &body).await {
        Ok(post) => (StatusCode::CREATED, Json(post_body(post))),
        Err(_) => (StatusCode::INTERNAL_SERVER_ERROR, Json(server_error_body())),
    }
}

async fn heavy_compute() -> impl IntoResponse {
    let res = tokio::task::spawn_blocking(heavy)
        .await
        .unwrap_or_else(|_| server_error_body());
    (StatusCode::OK, Json(res))
}

fn api_routes(route: &mut Router) {
    route.get("/health", health);
    route.get("/posts", list_posts);
    route.post("/posts", create_post);
    route.get("/posts/{id}", single_post);
    route.get("/heavy", heavy_compute);
}

fn main() -> ExitCode {
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("failed to create init runtime");
    let state = Arc::new(rt.block_on(AppState::connect("laravel-rust")));
    let _ = STATE.set(state);

    Application::configure()
        .with_routing(|routing, _config| {
            routing.api(api_routes);
        })
        .run()
}
