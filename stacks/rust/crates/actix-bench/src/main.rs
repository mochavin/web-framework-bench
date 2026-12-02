use actix_web::{error, web, App, HttpResponse, HttpServer, Responder};
use bench_common::{
    heavy, invalid_json_body, list_body, not_found_body, post_body, server_error_body, validate,
    AppState, PostInput,
};

async fn health(state: web::Data<AppState>) -> impl Responder {
    HttpResponse::Ok().json(state.health())
}

async fn list_posts(state: web::Data<AppState>) -> impl Responder {
    match state.latest_posts().await {
        Ok(posts) => HttpResponse::Ok().json(list_body(posts)),
        Err(_) => HttpResponse::InternalServerError().json(server_error_body()),
    }
}

async fn single_post(state: web::Data<AppState>, path: web::Path<String>) -> impl Responder {
    let Ok(post_id) = path.into_inner().parse::<i64>() else {
        return HttpResponse::NotFound().json(not_found_body());
    };
    match state.find_post(post_id).await {
        Ok(Some(post)) => HttpResponse::Ok().json(post_body(post)),
        Ok(None) => HttpResponse::NotFound().json(not_found_body()),
        Err(_) => HttpResponse::InternalServerError().json(server_error_body()),
    }
}

async fn create_post(
    state: web::Data<AppState>,
    input: web::Json<PostInput>,
) -> impl Responder {
    let input = input.into_inner();
    if let Some(errs) = validate(&input) {
        return HttpResponse::UnprocessableEntity().json(errs);
    }
    let title = input.title.unwrap_or_default();
    let body = input.body.unwrap_or_default();
    match state.create_post(&title, &body).await {
        Ok(post) => HttpResponse::Created().json(post_body(post)),
        Err(_) => HttpResponse::InternalServerError().json(server_error_body()),
    }
}

async fn heavy_compute() -> impl Responder {
    match web::block(heavy).await {
        Ok(res) => HttpResponse::Ok().json(res),
        Err(_) => HttpResponse::InternalServerError().json(server_error_body()),
    }
}

#[actix_web::main]
async fn main() -> std::io::Result<()> {
    let state = AppState::connect("actix").await;
    let port = state.port;
    let data = web::Data::new(state);

    HttpServer::new(move || {
        let json_cfg = web::JsonConfig::default().error_handler(|err, _req| {
            let resp = HttpResponse::BadRequest().json(invalid_json_body());
            error::InternalError::from_response(err, resp).into()
        });

        App::new()
            .app_data(data.clone())
            .app_data(json_cfg)
            .route("/api/health", web::get().to(health))
            .route("/api/posts", web::get().to(list_posts))
            .route("/api/posts", web::post().to(create_post))
            .route("/api/posts/{id}", web::get().to(single_post))
            .route("/api/heavy", web::get().to(heavy_compute))
    })
    .backlog(4096)
    .bind(("0.0.0.0", port))?
    .run()
    .await
}
