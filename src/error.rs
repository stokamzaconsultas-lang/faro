//! Errores de las rutas: se loguean y se muestran como mensaje amable.

use axum::http::StatusCode;
use axum::response::{Html, IntoResponse, Response};

pub struct AppError {
    pub estado: StatusCode,
    pub mensaje: String,
}

pub type Res<T> = Result<T, AppError>;

impl AppError {
    pub fn prohibido() -> Self {
        Self { estado: StatusCode::FORBIDDEN, mensaje: "No tenés permiso para esto.".into() }
    }
    pub fn no_encontrado() -> Self {
        Self { estado: StatusCode::NOT_FOUND, mensaje: "No se encontró.".into() }
    }
    pub fn invalido(msg: impl Into<String>) -> Self {
        Self { estado: StatusCode::UNPROCESSABLE_ENTITY, mensaje: msg.into() }
    }
}

impl<E: Into<anyhow::Error>> From<E> for AppError {
    fn from(e: E) -> Self {
        let e = e.into();
        eprintln!("[error] {e:#}");
        Self { estado: StatusCode::INTERNAL_SERVER_ERROR, mensaje: format!("Algo salió mal: {e}") }
    }
}

impl IntoResponse for AppError {
    fn into_response(self) -> Response {
        let cuerpo = maud::html! {
            div class="alerta error" role="alert" { (self.mensaje) }
        };
        // HTMX ignora las respuestas con error: devolvemos 200 y redirigimos el contenido al área de avisos.
        let mut r = (StatusCode::OK, Html(cuerpo.into_string())).into_response();
        r.headers_mut().insert("HX-Retarget", "#avisos".parse().unwrap());
        r.headers_mut().insert("HX-Reswap", "innerHTML".parse().unwrap());
        r.headers_mut().insert("X-Faro-Estado", self.estado.as_u16().into());
        r
    }
}
