//! Diagnostic archive (ZIP). Never contains passwords, private keys,
//! certificates' keys, session tokens, PIN codes or GitHub tokens.

use crate::state::App;
use std::io::Write;

pub fn zip(app: &App) -> anyhow::Result<Vec<u8>> {
    let mut buf = std::io::Cursor::new(Vec::new());
    {
        let mut z = zip::ZipWriter::new(&mut buf);
        let opts = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated);
        let diag = crate::web::api::diagnostics_value(app);
        z.start_file("diagnostics.json", opts)?;
        z.write_all(serde_json::to_string_pretty(&diag)?.as_bytes())?;

        // Settings without secrets.
        let mut s = serde_json::to_value(app.settings.read().clone())?;
        if let Some(o) = s.as_object_mut() {
            o.insert(
                "github_token".into(),
                serde_json::json!(if app.settings.read().github_token.is_empty() {
                    ""
                } else {
                    "<défini>"
                }),
            );
        }
        z.start_file("settings.json", opts)?;
        z.write_all(serde_json::to_string_pretty(&s)?.as_bytes())?;

        // Destinations without certificates/keys/PIN.
        let dests: Vec<serde_json::Value> = crate::destinations::list(&app.db)?
            .into_iter()
            .map(|d| {
                let mut cfg = serde_json::to_value(&d.config).unwrap_or_default();
                if let Some(o) = cfg.as_object_mut() {
                    let has = !d.config.pin.is_empty();
                    o.insert("pin".into(), serde_json::json!(if has { "<défini>" } else { "" }));
                }
                serde_json::json!({"id": d.id, "alias": d.alias, "path": d.path, "enabled": d.enabled, "port": d.port, "fingerprint": d.fingerprint, "config": cfg})
            })
            .collect();
        z.start_file("destinations.json", opts)?;
        z.write_all(serde_json::to_string_pretty(&dests)?.as_bytes())?;

        let recent: Vec<serde_json::Value> = app.db.with(|c| {
            let mut st = c.prepare("SELECT destination_alias,sender_alias,status,file_count,total_size,received_bytes,created_at,finished_at,error FROM transfers ORDER BY created_at DESC LIMIT 200")?;
            let v = st
                .query_map([], |r| {
                    Ok(serde_json::json!({"destination": r.get::<_, String>(0)?, "sender": r.get::<_, String>(1)?, "status": r.get::<_, String>(2)?,
                        "files": r.get::<_, i64>(3)?, "size": r.get::<_, i64>(4)?, "received": r.get::<_, i64>(5)?, "created": r.get::<_, String>(6)?,
                        "finished": r.get::<_, Option<String>>(7)?, "error": r.get::<_, Option<String>>(8)?}))
                })?
                .collect::<rusqlite::Result<Vec<_>>>()?;
            Ok(v)
        })?;
        z.start_file("transfers.json", opts)?;
        z.write_all(serde_json::to_string_pretty(&recent)?.as_bytes())?;

        for (name, content) in crate::logging::recent_logs(&app.paths.logs, 3) {
            z.start_file(format!("logs/{name}"), opts)?;
            z.write_all(content.as_bytes())?;
        }
        z.finish()?;
    }
    Ok(buf.into_inner())
}
