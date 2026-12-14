pub mod manager;
pub mod session;

use crate::domain::UserId;
use crate::handlers::ws::manager::ConnectionManager;
use crate::handlers::ws::session::ws_session_loop;
use actix_web::{web, HttpRequest, HttpResponse};
use tokio::sync::mpsc;

pub async fn ws_upgrade_handler(
    req: HttpRequest,
    body: web::Payload,
    manager: web::Data<ConnectionManager>,
    path: web::Path<String>,
) -> Result<HttpResponse, actix_web::Error> {
    let user_id_str = path.into_inner();
    let _user_uuid = match uuid::Uuid::parse_str(&user_id_str) {
        Ok(u) => u,
        Err(_) => return Ok(HttpResponse::BadRequest().body("Invalid UUID")),
    };
    // Public odds only. Key each socket independently of its client-supplied path.
    let user_id = UserId(uuid::Uuid::new_v4());
    let (response, session, msg_stream) = actix_ws::handle(&req, body)?;

    let (tx, rx) = mpsc::channel(128);

    let manager_clone = manager.get_ref().clone();
    let _metrics_guard = manager_clone.add_client(user_id, tx);

    actix_web::rt::spawn(async move {
        let _active_connection_guard = _metrics_guard;
        ws_session_loop(user_id, session, msg_stream, manager_clone, rx).await;
    });

    Ok(response)
}
