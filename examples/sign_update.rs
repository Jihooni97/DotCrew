//! Writes the signed note of a new version (see `src/signed.rs`). Not a part of the app.
//!
//! cargo run --example sign_update -- new-key <key file>
//! cargo run --example sign_update -- <key file> <mac|windows> <version> <file to install> <notes.json> <note to write>

#[path = "../src/signed.rs"]
mod signed;

use signed::{write, Offer};
use std::io::Write;
use std::path::Path;

fn new_key(path: &str) {
    let mut file = std::fs::OpenOptions::new();
    // Never over an existing key: the programs out there would refuse every version after that.
    file.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut file, 0o600);
    let secret = write::hex(&*ed25519_compact::Seed::generate());
    file.open(path).expect("a new file").write_all(secret.as_bytes()).expect("write the key");
    println!("{}", write::public_key(&secret).unwrap());
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        ["new-key", path] => new_key(path),
        [key, system @ ("mac" | "windows"), version, file, notes, out] => {
            let secret = std::fs::read_to_string(key).expect("the key");
            let bytes = std::fs::read(file).expect("the file");
            let notes: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(notes).expect("the notes")).expect("notes as JSON");
            assert_eq!(notes["version"], version, "the notes are about another version");
            let lines = |lang: &str| -> Vec<String> { serde_json::from_value(notes[system][lang].clone()).expect("lines") };
            let name = Path::new(file).file_name().unwrap().to_string_lossy().to_string();
            let offer = Offer { version: version.into(), system: system.into(), file: name, size: 0, signature: String::new(), ko: lines("ko"), en: lines("en") };
            let text = write::note(offer, &bytes, &secret).expect("a key");
            // A note that the programs out there cannot read must not go out.
            let public = std::env::var("DOTCREW_UPDATE_KEY").unwrap_or_else(|_| signed::KEY.into());
            let read = Offer::read(&text, &public).expect("this key does not fit the one in src/signed.rs");
            assert!(read.is_file(&bytes, &public));
            std::fs::write(out, text).expect("write the note");
            println!("wrote {out}");
        }
        _ => {
            eprintln!("see the top of examples/sign_update.rs");
            std::process::exit(2);
        }
    }
}
