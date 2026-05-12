//! encode additional SSH keys to add to the Git host

use clap::Parser;
use fixer_upper::*;
use std::{collections::HashSet, io::Read, path::PathBuf};

#[derive(Debug, Parser)]
#[command(author, version, about)]
pub struct Args {
    /// File names, passed positionally
    #[arg(value_name = "FILE")]
    pub file: Vec<PathBuf>,

    /// Repeatable string argument, e.g. -r foo -r bar
    #[arg(short = 'r', value_name = "STRING")]
    pub raw: Vec<String>,
}

fn main() {
    let args = Args::parse();
    let mut keys: HashSet<Key> = HashSet::new();
    args.file
        .iter()
        .map(|path| {
            let mut buf = String::new();
            std::fs::File::open(path)
                .unwrap()
                .read_to_string(&mut buf)
                .unwrap();
            buf
        })
        .chain(args.raw.iter().cloned())
        .map(|x| Key::from(x.as_str()))
        .map(|k| {
            if keys.contains(&k) {
                panic!("duplicate key");
            }
            keys.insert(k.clone())
        })
        .for_each(drop);
    println!("{}", serde_json::to_string(&InjectedKeys(keys)).unwrap())
}
