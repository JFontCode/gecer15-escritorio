// GECER 15 para Windows: abre https://gecer15.vercel.app en su ventana, guarda el respaldo local en
// Documentos\GECER15-Respaldo, queda en la bandeja del sistema y se actualiza solo.
use std::path::{Component, Path, PathBuf};
use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Manager, WebviewUrl, WebviewWindowBuilder, WindowEvent};
use tauri_plugin_autostart::{MacosLauncher, ManagerExt as _};
use tauri_plugin_notification::NotificationExt;
use tauri_plugin_updater::UpdaterExt;

const SITIO: &str = "https://gecer15.vercel.app/panel";
const CARPETA: &str = "GECER15-Respaldo";

// Las notificaciones del sitio se muestran como notificaciones de Windows (WebView2 no las muestra solo).
const PUENTE: &str = r#"
(function () {
  function instalar() {
    if (!window.__TAURI__ || window.GECER_ESCRITORIO) return;
    var inv = window.__TAURI__.core.invoke;
    var N = function (t, o) { o = o || {}; inv('notificar', { titulo: String(t || 'GECER 15'), cuerpo: String(o.body || '') }); this.close = function () {}; };
    N.permission = 'granted';
    N.requestPermission = function (cb) { if (cb) cb('granted'); return Promise.resolve('granted'); };
    window.Notification = N;
    if (window.ServiceWorkerRegistration) ServiceWorkerRegistration.prototype.showNotification = function (t, o) { new N(t, o); return Promise.resolve(); };
    window.GECER_ESCRITORIO = true;
  }
  instalar();
  document.addEventListener('DOMContentLoaded', instalar);
})();
"#;

/// Documentos\GECER15-Respaldo del usuario (la carpeta Documentos real, también si está en OneDrive).
fn carpeta_base() -> Result<PathBuf, String> {
    let docs = dirs::document_dir().or_else(|| dirs::home_dir().map(|h| h.join("Documents"))).ok_or("No se encontró la carpeta Documentos")?;
    let c = docs.join(CARPETA);
    std::fs::create_dir_all(&c).map_err(|e| format!("No se pudo crear {}: {e}", c.display()))?;
    Ok(c)
}

/// Une la ruta relativa a la carpeta de respaldo sin permitir salir de ella ni nombres inválidos en Windows.
fn ruta_segura(relativa: &str) -> Result<PathBuf, String> {
    let mut out = carpeta_base()?;
    let mut partes = 0;
    for parte in relativa.split(['/', '\\']) {
        if parte.trim() == ".." { return Err("Ruta no válida".into()); }
        let limpia: String = parte.chars().map(|c| if "<>:\"|?*".contains(c) || (c as u32) < 32 { '_' } else { c }).collect();
        let limpia = limpia.trim().trim_end_matches('.').to_string();
        if limpia.is_empty() || limpia == "." { continue; }
        if limpia == ".." || Path::new(&limpia).components().any(|c| !matches!(c, Component::Normal(_))) { return Err("Ruta no válida".into()); }
        out.push(limpia.chars().take(150).collect::<String>());
        partes += 1;
    }
    if partes == 0 { return Err("Ruta vacía".into()); }
    Ok(out)
}

fn decodificar(s: &str) -> String {
    let b = s.as_bytes();
    let mut v = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() {
            if let Some(n) = std::str::from_utf8(&b[i + 1..i + 3]).ok().and_then(|h| u8::from_str_radix(h, 16).ok()) { v.push(n); i += 3; continue; }
        }
        v.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&v).into_owned()
}

#[tauri::command]
fn carpeta_respaldo() -> Result<String, String> {
    Ok(carpeta_base()?.display().to_string())
}

/// Guarda bytes en la carpeta de respaldo. Cuerpo: los bytes; cabecera «ruta»: ruta relativa (encodeURIComponent).
#[tauri::command]
fn guardar_archivo(request: tauri::ipc::Request<'_>) -> Result<String, String> {
    let tauri::ipc::InvokeBody::Raw(datos) = request.body() else { return Err("Se esperaban los bytes del archivo".into()) };
    let ruta = request.headers().get("ruta").and_then(|v| v.to_str().ok()).ok_or("Falta la ruta")?;
    let destino = ruta_segura(&decodificar(ruta))?;
    if let Some(padre) = destino.parent() { std::fs::create_dir_all(padre).map_err(|e| e.to_string())?; }
    // Se escribe aparte y se renombra: un corte de luz no deja archivos a medias
    let tmp = destino.with_extension("gecer-tmp");
    std::fs::write(&tmp, datos).map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, &destino).map_err(|e| e.to_string())?;
    Ok(destino.display().to_string())
}

#[tauri::command]
fn existe_archivo(ruta: String) -> bool {
    ruta_segura(&ruta).map(|p| p.exists()).unwrap_or(false)
}

#[tauri::command]
fn abrir_respaldo() -> Result<(), String> {
    std::process::Command::new("explorer").arg(carpeta_base()?).spawn().map(|_| ()).map_err(|e| e.to_string())
}

#[tauri::command]
fn notificar(app: AppHandle, titulo: String, cuerpo: String) {
    let _ = app.notification().builder().title(titulo).body(cuerpo).show();
}

/// Abrir GECER 15 al iniciar Windows: sin argumento solo consulta; con activar lo cambia.
#[tauri::command]
fn autoinicio(app: AppHandle, activar: Option<bool>) -> Result<bool, String> {
    let a = app.autolaunch();
    match activar {
        Some(true) => a.enable().map_err(|e| e.to_string())?,
        Some(false) => a.disable().map_err(|e| e.to_string())?,
        None => {}
    }
    a.is_enabled().map_err(|e| e.to_string())
}

#[tauri::command]
fn version(app: AppHandle) -> String {
    app.package_info().version.to_string()
}

fn mostrar(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.show();
        let _ = w.unminimize();
        let _ = w.set_focus();
    }
}

async fn actualizar(app: AppHandle) {
    let Ok(updater) = app.updater() else { return };
    if let Ok(Some(update)) = updater.check().await {
        let _ = app.notification().builder().title("GECER 15").body(format!("Instalando la versión {}…", update.version)).show();
        if update.download_and_install(|_, _| {}, || {}).await.is_ok() {
            app.restart();
        }
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| mostrar(app)))
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_autostart::init(MacosLauncher::LaunchAgent, Some(vec!["--oculto"])))
        .plugin(tauri_plugin_updater::Builder::new().build())
        .invoke_handler(tauri::generate_handler![carpeta_respaldo, guardar_archivo, existe_archivo, abrir_respaldo, notificar, autoinicio, version])
        .setup(|app| {
            let _ = carpeta_base(); // la carpeta se crea sola al iniciar
            let oculto = std::env::args().any(|a| a == "--oculto");
            let w = WebviewWindowBuilder::new(app, "main", WebviewUrl::External(SITIO.parse().unwrap()))
                .title("GECER 15")
                .inner_size(1280.0, 820.0)
                .min_inner_size(900.0, 600.0)
                .maximized(true)
                .visible(!oculto)
                .initialization_script(PUENTE)
                .build()?;
            // Cerrar la ventana la deja en la bandeja: el respaldo sigue funcionando
            let w2 = w.clone();
            w.on_window_event(move |e| {
                if let WindowEvent::CloseRequested { api, .. } = e {
                    api.prevent_close();
                    let _ = w2.hide();
                }
            });

            let abrir = MenuItem::with_id(app, "abrir", "Abrir GECER 15", true, None::<&str>)?;
            let carpeta = MenuItem::with_id(app, "carpeta", "Abrir la carpeta de respaldo", true, None::<&str>)?;
            let salir = MenuItem::with_id(app, "salir", "Salir", true, None::<&str>)?;
            let menu = Menu::with_items(app, &[&abrir, &carpeta, &salir])?;
            TrayIconBuilder::with_id("bandeja")
                .icon(app.default_window_icon().unwrap().clone())
                .tooltip("GECER 15 · respaldo activo")
                .menu(&menu)
                .show_menu_on_left_click(false)
                .on_menu_event(|app, e| match e.id.as_ref() {
                    "abrir" => mostrar(app),
                    "carpeta" => { let _ = abrir_respaldo(); }
                    "salir" => app.exit(0),
                    _ => {}
                })
                .on_tray_icon_event(|tray, e| {
                    if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = e {
                        mostrar(tray.app_handle());
                    }
                })
                .build(app)?;

            tauri::async_runtime::spawn(actualizar(app.handle().clone()));
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("no se pudo iniciar GECER 15");
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn no_sale_de_la_carpeta() {
        assert!(ruta_segura("../Windows/x.txt").is_err());
        assert!(ruta_segura("").is_err());
        let p = ruta_segura("2026/12-Diciembre/Expedientes recibidos/a:b?.pdf").unwrap();
        assert!(p.starts_with(carpeta_base().unwrap()));
        assert!(p.ends_with("a_b_.pdf"));
    }

    #[test]
    fn decodifica_tildes() {
        assert_eq!(decodificar("Expedientes%20recibidos%2Fa%C3%B1o.pdf"), "Expedientes recibidos/año.pdf");
    }
}
