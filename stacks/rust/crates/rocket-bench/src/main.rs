use bench_common::{
    heavy, invalid_json_body, list_body, not_found_body, post_body, server_error_body, validate,
    AppState, PostInput,
};
use rocket::{
    config::LogLevel,
    get,
    http::Status,
    post, routes,
    serde::json::{Error as JsonError, Json},
    State,
};
use serde_json::Value;
use std::net::{IpAddr, Ipv4Addr};

#[get("/health")]
fn health(state: &State<AppState>) -> (Status, Json<Value>) {
    (Status::Ok, Json(state.health()))
}

#[get("/posts")]
async fn list_posts(state: &State<AppState>) -> (Status, Json<Value>) {
    match state.latest_posts().await {
        Ok(posts) => (Status::Ok, Json(list_body(posts))),
        Err(_) => (Status::InternalServerError, Json(server_error_body())),
    }
}

#[get("/posts/<id>")]
async fn single_post(state: &State<AppState>, id: &str) -> (Status, Json<Value>) {
    let Ok(post_id) = id.parse::<i64>() else {
        return (Status::NotFound, Json(not_found_body()));
    };
    match state.find_post(post_id).await {
        Ok(Some(post)) => (Status::Ok, Json(post_body(post))),
        Ok(None) => (Status::NotFound, Json(not_found_body())),
        Err(_) => (Status::InternalServerError, Json(server_error_body())),
    }
}

#[post("/posts", data = "<payload>")]
async fn create_post(
    state: &State<AppState>,
    payload: Result<Json<PostInput>, JsonError<'_>>,
) -> (Status, Json<Value>) {
    let Ok(Json(input)) = payload else {
        return (Status::BadRequest, Json(invalid_json_body()));
    };
    if let Some(errs) = validate(&input) {
        return (Status::UnprocessableEntity, Json(errs));
    }
    let title = input.title.unwrap_or_default();
    let body = input.body.unwrap_or_default();
    match state.create_post(&title, &body).await {
        Ok(post) => (Status::Created, Json(post_body(post))),
        Err(_) => (Status::InternalServerError, Json(server_error_body())),
    }
}

#[get("/heavy")]
async fn heavy_compute() -> (Status, Json<Value>) {
    let res = tokio::task::spawn_blocking(heavy)
        .await
        .unwrap_or_else(|_| server_error_body());
    (Status::Ok, Json(res))
}

#[rocket::main]
async fn main() -> Result<(), rocket::Error> {
    let state = AppState::connect("rocket").await;
    let config = rocket::Config {
        address: IpAddr::V4(Ipv4Addr::UNSPECIFIED),
        port: state.port,
        log_level: LogLevel::Critical,
        ..rocket::Config::release_default()
    };

    let _rocket = rocket::custom(config)
        .manage(state)
        .mount(
            "/api",
            routes![health, list_posts, single_post, create_post, heavy_compute],
        )
        .launch()
        .await?;

    Ok(())
}
