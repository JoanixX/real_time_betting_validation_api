use crate::handlers::account::{history, matches, profile};
use crate::handlers::{health_check, login, register, validate_bet, ws_upgrade_handler};
use actix_web::web;

pub fn configure_routes(cfg: &mut web::ServiceConfig) {
    cfg.route("/health_check", web::get().to(health_check));
    cfg.route("/ws/{user_id}", web::get().to(ws_upgrade_handler));
}

pub fn configure_rate_limited_routes(cfg: &mut web::ServiceConfig) {
    cfg.route("/matches", web::get().to(matches));
    cfg.route("/users/me", web::get().to(profile));
    cfg.route("/bets/history", web::get().to(history));
    cfg.route("/bets", web::post().to(validate_bet));
    cfg.route("/register", web::post().to(register));
    cfg.route("/logout", web::post().to(crate::handlers::account::logout));
    cfg.route("/login", web::post().to(login));
}
