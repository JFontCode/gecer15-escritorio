# GECER 15 para Windows

Programa de escritorio (Tauri 2) que abre https://gecer15.vercel.app y guarda el respaldo local
en `Documentos\GECER15-Respaldo`. Este repositorio es público solo para publicar los instaladores.
No contiene claves ni datos.

**Descargar:** https://github.com/JFontCode/gecer15-escritorio/releases/latest/download/GECER15-Instalador.exe

## Instalar
1. Descargue `GECER15-Instalador.exe` y ábralo.
2. Si aparece «Windows protegió su PC» (editor desconocido): pulse **Más información** › **Ejecutar de todas formas**.
3. Siga el asistente. Quedan accesos directos en el escritorio y en el menú Inicio.
4. Abra GECER 15 e inicie sesión. La carpeta `Documentos\GECER15-Respaldo` se crea sola.

## Nueva versión
Suba `version` en `src-tauri/tauri.conf.json` y `package.json`, haga commit y cree la etiqueta: `git tag v1.0.1 && git push --tags`.
Las computadoras instaladas se actualizan solas al abrir el programa.
