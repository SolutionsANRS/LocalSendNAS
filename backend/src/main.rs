use localsendnas::{RunOptions, backup, config};
use std::path::PathBuf;

const HELP: &str = "LocalSendNAS - serveur de réception LocalSend pour NAS

Utilisation :
  localsendnas [run] [--data DIR] [--web-port PORT] [--verbose]
  localsendnas run --demo DIR          Mode démonstration (développement : NAS simulé, volumes dans DIR)
  localsendnas backup [--data DIR]     Créer une sauvegarde de la base
  localsendnas backups [--data DIR]    Lister les sauvegardes
  localsendnas restore NOM [--data DIR]  Restaurer une sauvegarde (service arrêté)
  localsendnas reset-admin [--data DIR]  Supprimer le code d'accès (l'assistant réapparaît)
  localsendnas convert-heic PHOTO.heic PHOTO.jpg  Convertir une photo HEIC en JPG
  localsendnas version

Le dossier de données par défaut est $SYNOPKG_PKGVAR, sinon $LSN_DATA_DIR, sinon ./data.";

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut cmd = "run".to_string();
    let mut data: Option<PathBuf> = None;
    let mut demo: Option<PathBuf> = None;
    let mut verbose = false;
    let mut web_port = None;
    let mut positional = Vec::new();
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--data" => {
                i += 1;
                data = args.get(i).map(PathBuf::from);
            }
            "--demo" => {
                i += 1;
                demo = args.get(i).map(PathBuf::from);
            }
            "--web-port" => {
                i += 1;
                web_port = args.get(i).and_then(|p| p.parse().ok());
            }
            "--verbose" | "-v" => verbose = true,
            "-h" | "--help" | "help" => {
                println!("{HELP}");
                return;
            }
            a if a.starts_with('-') => {
                eprintln!("option inconnue : {a}\n\n{HELP}");
                std::process::exit(2);
            }
            a => positional.push(a.to_string()),
        }
        i += 1;
    }
    if let Some(c) = positional.first() {
        cmd = c.clone();
    }
    let data_dir = data
        .or_else(|| std::env::var_os("SYNOPKG_PKGVAR").map(PathBuf::from))
        .or_else(|| std::env::var_os("LSN_DATA_DIR").map(PathBuf::from))
        .unwrap_or_else(|| PathBuf::from("data"));

    let code = match cmd.as_str() {
        "version" | "--version" => {
            println!(
                "LocalSendNAS {} ({})",
                config::VERSION,
                config::build_arch()
            );
            0
        }
        "run" => {
            let rt = tokio::runtime::Builder::new_multi_thread()
                .worker_threads(2)
                .max_blocking_threads(16)
                .thread_stack_size(1024 * 1024)
                .enable_all()
                .build()
                .expect("tokio runtime");
            match rt.block_on(localsendnas::run(RunOptions {
                data_dir,
                demo_root: demo,
                verbose,
                web_port,
            })) {
                Ok(()) => 0,
                Err(e) => {
                    eprintln!("Erreur : {e:#}");
                    1
                }
            }
        }
        "backup" => {
            localsendnas::install_crypto();
            match localsendnas::db::Db::open(&data_dir.join("localsendnas.db")) {
                Ok(db) => {
                    let dir = data_dir.join("backups");
                    let _ = std::fs::create_dir_all(&dir);
                    let p = dir.join(format!(
                        "{}-cli.db",
                        chrono::Local::now().format("%Y%m%d-%H%M%S")
                    ));
                    match db.backup_to(&p) {
                        Ok(()) => {
                            println!("{}", p.display());
                            0
                        }
                        Err(e) => {
                            eprintln!("Erreur : {e:#}");
                            1
                        }
                    }
                }
                Err(e) => {
                    eprintln!("Erreur : {e:#}");
                    1
                }
            }
        }
        "backups" => {
            for b in backup::list(&data_dir.join("backups")) {
                println!("{}\t{}\t{}", b.name, b.size, b.created);
            }
            0
        }
        "restore" => match positional.get(1) {
            Some(name) => match backup::restore(&data_dir, name) {
                Ok(()) => {
                    println!("Sauvegarde {name} restaurée. Redémarrez LocalSendNAS.");
                    0
                }
                Err(e) => {
                    eprintln!("Erreur : {e:#}");
                    1
                }
            },
            None => {
                eprintln!("Indiquez le nom de la sauvegarde (voir « localsendnas backups »).");
                2
            }
        },
        "reset-admin" => match localsendnas::db::Db::open(&data_dir.join("localsendnas.db")) {
            Ok(db) => {
                let r = db.with(|c| {
                    c.execute("DELETE FROM web_sessions", [])?;
                    c.execute("DELETE FROM users", [])?;
                    Ok(())
                });
                match r {
                    Ok(()) => {
                        println!(
                            "Code d'accès supprimé. Ouvrez l'interface web pour en choisir un nouveau."
                        );
                        0
                    }
                    Err(e) => {
                        eprintln!("Erreur : {e:#}");
                        1
                    }
                }
            }
            Err(e) => {
                eprintln!("Erreur : {e:#}");
                1
            }
        },
        "convert-heic" => match (positional.get(1), positional.get(2)) {
            (Some(src), Some(dst)) => localsendnas::heic::run_child(src.as_ref(), dst.as_ref()),
            _ => {
                eprintln!("Indiquez la photo HEIC et le fichier JPG à créer.");
                2
            }
        },
        other => {
            eprintln!("commande inconnue : {other}\n\n{HELP}");
            2
        }
    };
    std::process::exit(code);
}
