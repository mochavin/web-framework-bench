use axum::{
    extract::{rejection::JsonRejection, Path, State},
    http::StatusCode,
    response::IntoResponse,
    routing::get,
    Json, Router,
};
use bench_common::{
    heavy, invalid_json_body, list_body, not_found_body, post_body, server_error_body, validate,
    AppState, PostInput,
};
use std::sync::Arc;

async fn health(State(state): State<Arc<AppState>>) -> impl IntoResponse {
    (StatusCode::OK, Json(state.health()))
}

async fn list_posts(State(state): State<Arc<AppState>>) -> impl IntoResponse {
    match state.latest_posts().await {
        Ok(posts) => (StatusCode::OK, Json(list_body(posts))),
        Err(_) => (StatusCode::INTERNAL_SERVER_ERROR, Json(server_error_body())),
    }
}

async fn single_post(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
) -> impl IntoResponse {
    let Ok(post_id) = id.parse::<i64>() else {
        return (StatusCode::NOT_FOUND, Json(not_found_body()));
    };
    match state.find_post(post_id).await {
        Ok(Some(post)) => (StatusCode::OK, Json(post_body(post))),
        Ok(None) => (StatusCode::NOT_FOUND, Json(not_found_body())),
        Err(_) => (StatusCode::INTERNAL_SERVER_ERROR, Json(server_error_body())),
    }
}

async fn create_post(
    State(state): State<Arc<AppState>>,
    payload: Result<Json<PostInput>, JsonRejection>,
) -> impl IntoResponse {
    let Ok(Json(input)) = payload else {
        return (StatusCode::BAD_REQUEST, Json(invalid_json_body()));
    };
    if let Some(errs) = validate(&input) {
        return (StatusCode::UNPROCESSABLE_ENTITY, Json(errs));
    }
    let title = input.title.unwrap_or_default();
    let body = input.body.unwrap_or_default();
    match state.create_post(&title, &body).await {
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

#[tokio::main]
async fn main() {
    let state = Arc::new(AppState::connect("axum").await);
    let addr = format!("0.0.0.0:{}", state.port);

    let app = Router::new()
        .route("/api/health", get(health))
        .route("/api/posts", get(list_posts).post(create_post))
        .route("/api/posts/{id}", get(single_post))
        .route("/api/heavy", get(heavy_compute))
        .with_state(state);

    let listener = tokio::net::TcpListener::bind(&addr)
        .await
        .expect("failed to bind TCP listener");
    axum::serve(listener, app)
        .await
        .expect("axum server error");
}
