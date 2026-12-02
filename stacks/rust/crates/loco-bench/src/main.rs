use async_trait::async_trait;
use axum::{
    extract::{rejection::JsonRejection, Path},
    http::StatusCode,
    response::IntoResponse,
    routing::get,
    Json,
};
use bench_common::{
    heavy, invalid_json_body, list_body, not_found_body, post_body, server_error_body, validate,
    AppState, PostInput,
};
use loco_rs::{
    app::{AppContext, Hooks},
    bgworker::Queue,
    boot::{create_app, start, BootResult, ServeParams, StartMode},
    config::Config,
    controller::{AppRoutes, Routes},
    environment::Environment,
    task::Tasks,
    Result,
};
use std::sync::{Arc, OnceLock};

static STATE: OnceLock<Arc<AppState>> = OnceLock::new();

fn app_state() -> &'static Arc<AppState> {
    STATE.get().expect("AppState not initialized")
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

async fn create_post(payload: Result<Json<PostInput>, JsonRejection>) -> impl IntoResponse {
    let Ok(Json(input)) = payload else {
        return (StatusCode::BAD_REQUEST, Json(invalid_json_body()));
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

pub struct App;

#[async_trait]
impl Hooks for App {
    fn app_name() -> &'static str {
        "loco-bench"
    }

    fn app_version() -> String {
        "0.1.0".to_string()
    }

    async fn boot(
        mode: StartMode,
        environment: &Environment,
        config: Config,
    ) -> Result<BootResult> {
        create_app::<Self>(mode, environment, config).await
    }

    fn routes(_ctx: &AppContext) -> AppRoutes {
        AppRoutes::empty().add_route(
            Routes::new()
                .prefix("/api")
                .add("/health", get(health))
                .add("/posts", get(list_posts).post(create_post))
                .add("/posts/{id}", get(single_post))
                .add("/heavy", get(heavy_compute)),
        )
    }

    async fn connect_workers(_ctx: &AppContext, _queue: &Queue) -> Result<()> {
        Ok(())
    }

    fn register_tasks(_tasks: &mut Tasks) {}
}

#[tokio::main]
async fn main() -> Result<()> {
    let state = Arc::new(AppState::connect("loco").await);
    let port = state.port as i32;
    let _ = STATE.set(state);

    let environment = Environment::Production;
    let config = environment.load()?;
    let boot = App::boot(StartMode::ServerOnly, &environment, config).await?;
    let serve_params = ServeParams {
        port,
        binding: "0.0.0.0".to_string(),
    };
    start::<App>(boot, serve_params, true).await
}
