use axum::Router;

use crate::Estado;

pub fn rutas() -> Router<Estado> {
    Router::new()
}
