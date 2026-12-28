//! The key for releases, and signing with it. `scripts/RELEASE.md` says when. A private key is never shown and never copied.
//!
//! `new <key file>`                asks for a password, writes the private key there and says the public one
//! `throwaway <key file>`          the same without a password, for a try-out, and only inside target/
//! `file <key file> <file>`        writes <file>.minisig
//! `check <public key> <file>`     whether <file>.minisig is over this very file, as Freshcoat asks it
//!
//! These are files of minisign (https://jedisct1.github.io/minisign), whose own program does the same with them.

use std::{
    error::Error,
    fs::{self, File, OpenOptions},
    io::{self, Write},
    os::unix::fs::OpenOptionsExt,
    path::{Path, PathBuf},
    process::ExitCode,
};

use minisign::{KeyAlgorithm, KeyPair, PublicKey, SecretKey, SecretKeyBox};

type Done = Result<String, Box<dyn Error>>;

fn main() -> ExitCode {
    let words: Vec<String> = std::env::args().skip(1).collect();
    let done = match words.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        ["new", key] => new_key(Path::new(key), false),
        ["throwaway", key] => new_key(Path::new(key), true),
        ["file", key, file] => sign(Path::new(key), Path::new(file)),
        ["check", key, file] => check(key, Path::new(file)),
        _ => Err("new <key file> | throwaway <key file> | file <key file> <file> | check <public key> <file>".into()),
    };
    match done {
        Ok(said) => {
            println!("{said}");
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}

fn new_key(key: &Path, is_throwaway: bool) -> Done {
    let folder = key.parent().filter(|folder| !folder.as_os_str().is_empty()).unwrap_or(Path::new(".")).canonicalize()?;
    let sources = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..").canonicalize()?;
    if is_throwaway != folder.starts_with(sources.join("target")) || (!is_throwaway && folder.starts_with(&sources)) {
        return Err(
            if is_throwaway { "a throwaway key lives in target/" } else { "not in here: a private key stays out of the sources" }.into()
        );
    }
    let pair = if is_throwaway {
        KeyPair::generate_unencrypted_keypair(KeyAlgorithm::Ed25519)?
    } else {
        println!("Without this password the key is worth nothing. It goes into the password manager.");
        KeyPair::generate_encrypted_keypair(KeyAlgorithm::Ed25519, None)?
    };
    let text = pair.sk.to_box(Some("Freshcoat releases, private key"))?.into_string();
    // Only for its owner, and never over one that is there.
    let mut file = OpenOptions::new().write(true).create_new(true).mode(0o600).open(key)?;
    file.write_all(text.as_bytes())?;
    file.sync_all()?;
    Ok(pair.pk.to_base64())
}

fn sign(key: &Path, file: &Path) -> Done {
    let read = || -> Result<SecretKeyBox, Box<dyn Error>> { Ok(SecretKeyBox::from_string(&fs::read_to_string(key)?)?) };
    let key: SecretKey = match read()?.into_unencrypted_secret_key() {
        Ok(key) => key,
        Err(_) => read()?.into_secret_key(None)?,
    };
    let name = file.file_name().and_then(|name| name.to_str()).ok_or("no file")?;
    let signature = minisign::sign(None, &key, File::open(file)?, Some(name), Some("Freshcoat"))?;
    let beside = signature_of(file);
    fs::write(&beside, signature.into_string())?;
    let public = PublicKey::from_secret_key(&key)?.to_base64();
    check(&public, file)?;
    Ok(beside.display().to_string())
}

fn check(key: &str, file: &Path) -> Done {
    let key = minisign_verify::PublicKey::from_base64(key)?;
    let signature = minisign_verify::Signature::from_file(signature_of(file))?;
    let mut sum = key.verify_stream(&signature)?;
    struct Sum<'a, 'b>(&'a mut minisign_verify::StreamVerifier<'b>);
    impl Write for Sum<'_, '_> {
        fn write(&mut self, part: &[u8]) -> io::Result<usize> {
            self.0.update(part);
            Ok(part.len())
        }
        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }
    io::copy(&mut File::open(file)?, &mut Sum(&mut sum))?;
    sum.finalize()?;
    Ok("signed with this key".into())
}

fn signature_of(file: &Path) -> PathBuf {
    let mut name = file.as_os_str().to_owned();
    name.push(".minisig");
    name.into()
}
