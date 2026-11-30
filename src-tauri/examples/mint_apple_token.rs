use accord_lib::apple::token::{KeyConfig, MAX_LIFETIME_SECS, developer_token, parse_key};
use std::time::{SystemTime, UNIX_EPOCH};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [team_id, key_id, key_path] = args.as_slice() else {
        eprintln!("usage: mint_apple_token <TEAM_ID> <KEY_ID> <path-to-AuthKey.p8>");
        std::process::exit(2);
    };
    let config = KeyConfig::new(team_id, key_id).unwrap_or_else(|e| fail(&e));
    let pem = std::fs::read_to_string(key_path).unwrap_or_else(|e| fail(&format!("can't read {key_path}: {e}")));
    let key = parse_key(&pem).unwrap_or_else(|e| fail(&e));
    let now = SystemTime::now().duration_since(UNIX_EPOCH).expect("clock before 1970").as_secs();
    let token = developer_token(&key, &config, now, MAX_LIFETIME_SECS);
    eprintln!("valid for {} days", MAX_LIFETIME_SECS / 86_400);
    println!("{token}");
}

fn fail(message: &str) -> ! {
    eprintln!("{message}");
    std::process::exit(1);
}
