//! Función de Vercel: todas las rutas pasan por acá (ver vercel.json) y las atiende el router de axum.

use bytes::Bytes;
use http_body_util::BodyExt;
use tower::ServiceExt;
use vercel_runtime::{AppState, Error, Request, Response, run, service_fn};

#[tokio::main]
async fn main() -> Result<(), Error> {
    let app = faro::App::desde_env()?;
    app.registrar_url_publica().await;
    let router = faro::router(app);

    run(service_fn(move |req: Request, estado: AppState| {
        let router = router.clone();
        async move {
            let (mut partes, cuerpo) = req.into_parts();
            restaurar_ruta(&mut partes.uri);
            let bytes = cuerpo.collect().await?.to_bytes();
            let mut req = axum::http::Request::from_parts(partes, axum::body::Body::from(bytes));
            req.extensions_mut().insert(faro::Fondo::Vercel(estado));

            let res = router.oneshot(req).await.expect("el router de axum es infalible");
            let (partes, cuerpo) = res.into_parts();
            let bytes = axum::body::to_bytes(cuerpo, usize::MAX).await?;
            Ok::<_, Error>(Response::from_parts(partes, Bytes::from(bytes)))
        }
    }))
    .await
}

/// vercel.json reescribe todo a /api/index?__ruta=/lo/original. Recuperamos la ruta original.
fn restaurar_ruta(uri: &mut axum::http::Uri) {
    let Some(query) = uri.query() else { return };
    let mut ruta = None;
    let mut resto = Vec::new();
    for par in query.split('&') {
        match par.strip_prefix("__ruta=") {
            Some(r) => ruta = urlencoding::decode(r).ok().map(|r| r.into_owned()),
            None if !par.is_empty() => resto.push(par),
            None => {}
        }
    }
    let Some(ruta) = ruta else { return };
    let ruta = if ruta.starts_with('/') { ruta } else { format!("/{ruta}") };
    let nueva = if resto.is_empty() { ruta } else { format!("{ruta}?{}", resto.join("&")) };
    if let Ok(u) = nueva.parse() {
        *uri = u;
    }
}
